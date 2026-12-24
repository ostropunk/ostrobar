//! The single widget that a whole bar consists of: the boxes along it with their tabs, and the card or panel
//! that is open. It places them, draws what is around them, and knows what the pointer is on.
//!
//! When the pointer rests on a tab, its card opens as a peek, and closes again when the pointer leaves. A
//! click pins the card: it then has the keyboard focus, and stays open until the user clicks elsewhere or on
//! its tab again, or presses Esc.

use crate::{
    bars,
    cover::Cover,
    elements::{Kit, RESTED},
    nodes::{self, PART},
    sheet::{RING, Sheet},
    style::{ROW, rgba},
    tab::{Cards, Tab, Use},
};
use gtk::{cairo, gdk, glib, graphene, gsk, prelude::*, subclass::prelude::*};
use gtk4 as gtk;
use ostrobar_compositor::GivenBack;
use ostrobar_core::{
    card::{self, Bridge, Grow, Kind, Measures, Origin, Rect},
    give,
    keys::Keys,
    layout::Edge,
    place::{Anchor, Room, Rows, places, span},
    theme::Theme,
};
use ostrobar_protocol::{
    message::{Place, PointerButton, Value},
    view::{Part, Style, View},
};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    rc::Rc,
    time::{Duration, Instant},
};

/// A box with its tabs, in order.
#[derive(Clone)]
pub struct TabBox {
    pub name: String,
    /// Whether the box always stays on the bar, and never moves to the second row.
    pub stays: bool,
    pub anchor: bool,
    /// The direction in which its cards grow. None gives the usual one: away from the end of the bar that the
    /// box is at, or both ways from the centre.
    pub grow: Option<Grow>,
    pub tabs: Vec<Tab>,
}

/// The name of the pill in the ⋯ boxes. The start and the end of the bar each have such a box, on the side
/// towards the centre. One of them is shown when there is a second row.
pub const MORE: &str = "more";

/// Where the boxes and tabs have been placed.
#[derive(Default)]
struct Placed {
    tabs: Vec<(TabAt, Rect)>,
    boxes: Vec<((usize, usize), Rect)>,
}

/// The length of each tab in pixels, by its row, its box and its place in the box. If it is 0, the tab isn't
/// shown there.
type Lengths = [Vec<Vec<i32>>; 3];

/// How the space is shared: the tabs on the bar, the tabs in the second row, and the length of all the
/// content if the bar has to scroll. `scrolls` is None if it doesn't.
struct Shares {
    in_bar: Lengths,
    below: Lengths,
    scrolls: Option<i32>,
}

/// Returns every box, by its row and its place in the row.
fn each_box<T>(rows: &[Vec<T>; 3]) -> impl Iterator<Item = (usize, usize)> + use<T> {
    rows.each_ref()
        .map(Vec::len)
        .into_iter()
        .enumerate()
        .flat_map(|(r, boxes)| (0..boxes).map(move |b| (r, b)))
}

/// Returns the lengths of the boxes.
fn spans(of: &Lengths, gap: i32) -> [Vec<i32>; 3] {
    of.each_ref().map(|row| row.iter().map(|tabs| span(tabs, gap)).collect())
}

fn in_rows(boxes: &[Vec<i32>; 3]) -> Rows<'_> {
    Rows { start: &boxes[0], center: &boxes[1], end: &boxes[2] }
}

/// Returns which box in the middle row is centred on the screen, and which point of the box is at the middle.
/// That is the middle of the pill that the user's config centres, or else of the box itself.
fn anchor(row: &[TabBox], lengths: &[Vec<i32>], gap: i32) -> Option<Anchor> {
    let index = row.iter().position(|b| b.anchor)?;
    let tabs = &lengths[index];
    let pill = row[index].tabs.iter().position(|t| t.anchor).filter(|i| tabs[*i] > 0);
    let middle = match pill {
        Some(i) => span(&tabs[..=i], gap) - tabs[i] / 2,
        None => span(tabs, gap) / 2,
    };
    Some(Anchor { index, middle })
}

/// Used while the tabs are being placed.
struct Placing<'a> {
    bar: &'a ScreenBar,
    rows: &'a [Vec<TabBox>; 3],
    /// The thickness of a pill, in pixels.
    thick: i32,
    /// The gap between the tabs in a box, in pixels.
    gap: i32,
    placed: Placed,
}

impl Placing<'_> {
    fn put(&mut self, (r, b): (usize, usize), lengths: &[i32], mut along: i32, away: i32) {
        let thick = self.thick as f32;
        let rect = |along: i32, length: i32| Rect::new(along as f32, away as f32, length as f32, thick);
        let whole = span(lengths, self.gap);
        if whole > 0 {
            self.placed.boxes.push(((r, b), rect(along, whole)));
        }
        for (t, length) in lengths.iter().enumerate().filter(|(_, length)| **length > 0) {
            let tab = &self.rows[r][b].tabs[t];
            tab.button.set_child_visible(true);
            allocate(&tab.button, self.bar.turned(rect(along, *length)));
            let is_first = lengths[..t].iter().all(|l| *l <= 0);
            let is_last = lengths[t + 1..].iter().all(|l| *l <= 0);
            tab.set_ends((is_first, is_last));
            self.placed.tabs.push(((r, b, t), rect(along, *length)));
            along += length + self.gap;
        }
    }

    /// Places the second row. If everything fits on one line, it is divided into start, centre and end like
    /// the bar itself. Otherwise it gets as many lines as it needs. Returns where it ends, in pixels from the
    /// edge of the screen.
    fn put_second_row(&mut self, below: &Lengths, room: Room, top: i32) -> i32 {
        let boxes = spans(below, self.gap);
        let lengths = boxes.iter().map(|row| span(row, room.gap)).filter(|l| *l > 0);
        let all: i32 = lengths.map(|l| l + 2 * room.gap).sum();
        let mut last = 0;
        if room.before + all + room.after <= room.length {
            let at = places(in_rows(&boxes), room, None);
            for (r, b) in each_box(below) {
                self.put((r, b), &below[r][b], at[r][b], top);
            }
        } else {
            let lengths = boxes.concat();
            for ((r, b), (line, along)) in each_box(below).zip(give::lines(&lengths, room)) {
                self.put((r, b), &below[r][b], along, top + line * (self.thick + room.gap));
                last = last.max(line);
            }
        }
        top + (last + 1) * (self.thick + room.gap)
    }
}

/// A tab, by its row, its box and its place in the box.
pub type TabAt = (usize, usize, usize);

/// What all the bars share. Only one card can be pinned at a time. While one is, the bars get the pointer on
/// every screen, so that a click elsewhere closes the card, and so that a window that the pointer passes over
/// doesn't take the keyboard from it.
#[derive(Default)]
pub struct Shared {
    all: RefCell<Vec<glib::WeakRef<ScreenBar>>>,
    pinned: RefCell<Option<glib::WeakRef<ScreenBar>>>,
    /// Called when a card has opened or closed.
    on_open: RefCell<Option<Rc<dyn Fn()>>>,
    given_back: GivenBack,
}

impl Shared {
    pub fn new() -> Self {
        Self { given_back: GivenBack::watch(), ..Self::default() }
    }

    pub fn connect_open(&self, f: impl Fn() + 'static) {
        self.on_open.replace(Some(Rc::new(f)));
    }

    /// Tells that a card has opened or closed. This happens a moment later, because the function that is
    /// called looks at the bar.
    fn opened(&self) {
        if let Some(f) = self.on_open.borrow().clone() {
            glib::idle_add_local_once(move || f());
        }
    }

    fn pinned(&self) -> Option<ScreenBar> {
        self.pinned.borrow().as_ref().and_then(glib::WeakRef::upgrade)
    }
}

/// How long the pointer rests on a tab before its card opens, how long it is away before the card closes, and
/// how long the content of a card takes to fade in and out. The time for the frame's movement comes from the
/// theme.
#[derive(Debug, Clone, Copy, Default)]
pub struct Times {
    pub opens: Duration,
    pub closes: Duration,
    pub fade_in: Duration,
    pub fade_out: Duration,
}

/// How the cards behave, and what everything is drawn with.
#[derive(Clone)]
pub struct Manner {
    pub theme: Rc<Theme>,
    /// Whether a peek opens when the pointer rests on a tab.
    pub hover: bool,
    /// The keys that control the bar.
    pub keys: Rc<Keys>,
    pub times: Times,
    /// Whether a peek opens when the keyboard focus comes to a tab.
    pub keyboard_peek: bool,
    /// Where the keyboard focus starts on the bar: "left", "right", "center", "last" or the name of a pill.
    pub start: String,
    pub screen_name: String,
    /// What gives way when there is too little room, in order.
    pub give: Vec<String>,
    /// Whether boxes can move to a second row. Otherwise the bar scrolls.
    pub second_row: bool,
    /// The width and height of the screen in pixels, which limit the size of a card.
    pub screen: (i32, i32),
}

type Tell = RefCell<Option<Box<dyn Fn(bool)>>>;

pub(crate) mod imp {
    use super::*;

    #[derive(Default)]
    pub struct ScreenBar {
        /// The boxes at the start, in the centre and at the end of the bar.
        pub rows: RefCell<[Vec<TabBox>; 3]>,
        pub manner: RefCell<Option<Manner>>,
        pub edge: Cell<Option<Edge>>,
        pub thickness: Cell<i32>,
        /// Where each visible tab is. All places in here are given as if the bar was at the top of the
        /// screen.
        pub tabs_at: RefCell<Vec<(TabAt, Rect)>>,
        /// Where each visible box is.
        pub boxes_at: RefCell<Vec<((usize, usize), Rect)>>,
        /// The card that is open.
        pub open: RefCell<Option<Sheet>>,
        /// Whether the open card is waiting to be built again. It must be, because the theme or something
        /// else about its look has changed, but the user is dragging something in it. So it keeps its old
        /// look until the user lets go.
        pub waits: Cell<bool>,
        /// The cards that are closing, which are still drawn until they are gone.
        pub leaving: RefCell<Vec<Sheet>>,
        /// A peek that is already built for the tab the pointer is on, but not shown yet.
        pub ahead: RefCell<Option<Sheet>>,
        /// The tab that the pointer is on.
        pub on: Cell<Option<TabAt>>,
        /// Where the pointer is. None if it is outside the bar and its cards.
        pub pointer: Cell<Option<(f32, f32)>>,
        /// Whether a card was just closed while the pointer was on the bar or the card. While this is set, no
        /// peek opens, because the card would otherwise open again at once under a pointer that hasn't moved.
        /// It is cleared when the pointer moves to another tab or off the tab.
        pub held: Cell<bool>,
        /// The value of [`super::ScreenBar::away`].
        pub away: Cell<bool>,
        /// The tab that the keyboard focus is on, or whose card it is in. None if the user isn't controlling
        /// the bar with the keyboard.
        pub nav: Cell<Option<TabAt>>,
        /// Whether the user has moved around in the open card with the keyboard, or opened it from the
        /// keyboard. Until then, the pill's own shortcuts come before the bar's keys. After that, the keys
        /// that move in the card come first.
        pub walked: Cell<bool>,
        /// The part of a tab that the user is pressing, if that part can be clicked by itself, and its
        /// action.
        pub pressed: RefCell<Option<(TabAt, String)>>,
        /// The tab that the keyboard focus was on last, where it can start again.
        pub last: Cell<Option<TabAt>>,
        /// Whether the text field of a peek had the keyboard when this was last checked. It is kept to notice
        /// when that changes.
        pub typing: Cell<bool>,
        /// What the other bars were last told about whether this one holds the keyboard. It is kept to notice
        /// when that changes.
        pub holding: Cell<bool>,
        /// How many steps have been taken to save space, such as hiding or shortening tabs.
        pub taken: Cell<usize>,
        /// The boxes that are in the second row.
        pub moved: RefCell<Vec<(usize, usize)>>,
        /// The area of the second row, while it is open.
        pub more_at: Cell<Option<Rect>>,
        /// Whether a click on ⋯ keeps the second row open.
        pub more_pinned: Cell<bool>,
        /// Whether the pointer keeps the second row open.
        pub more_held: Cell<bool>,
        /// The timer that closes the second row when the pointer has left it.
        pub more_closing: RefCell<Option<glib::SourceId>>,
        /// How far the bar is scrolled, and the most it can be, in pixels.
        pub scroll: Cell<(f32, f32)>,
        /// On a side bar: the tab that is folded out over the screen, the widget with its content, and its
        /// length in pixels.
        pub fold: RefCell<Option<(TabAt, gtk::Widget, f32)>>,
        /// The timer that opens a peek when the pointer has rested on a tab.
        pub opening: RefCell<Option<glib::SourceId>>,
        /// The timer that closes the peek when the pointer has left it.
        pub closing: RefCell<Option<glib::SourceId>>,
        /// Whether something is moving, so that `step` runs at each frame.
        pub stepping: Cell<bool>,
        pub shared: RefCell<Rc<Shared>>,
        /// Called when the bar should take the keyboard or give it up.
        pub on_pinned: Tell,
        /// The tabs that there is no room for now, by pill and instance.
        pub hidden: RefCell<BTreeSet<(String, String)>>,
        /// Called when `hidden` changes.
        pub on_hidden: RefCell<Option<Rc<dyn Fn()>>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ScreenBar {
        const NAME: &'static str = "OstrobarScreenBar";
        type Type = super::ScreenBar;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for ScreenBar {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().listen();
        }
        fn dispose(&self) {
            self.obj().clear();
            self.obj().hold();
        }
    }

    impl WidgetImpl for ScreenBar {
        // The window decides how big the bar is.
        fn measure(&self, _: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            (1, 1, -1, -1)
        }

        fn size_allocate(&self, _: i32, _: i32, _: i32) {
            let Some(manner) = self.manner.borrow().clone() else { return };
            self.obj().place_tabs(&manner);
            self.obj().place_sheets(&manner);
            self.obj().make_room();
            self.obj().set_input();
        }

        /// In a pinned card, the Tab key starts again at the top after the last element. It doesn't go to the
        /// tabs on the bar, because they aren't part of the card.
        fn focus(&self, way: gtk::DirectionType) -> bool {
            let body = self.open.borrow().as_ref().filter(|s| s.part == Part::Full).map(|s| s.body.clone());
            let Some(body) = body else { return self.parent_focus(way) };
            let round = matches!(way, gtk::DirectionType::TabForward | gtk::DirectionType::TabBackward);
            body.child_focus(way)
                || round && {
                    if let Some(root) = self.obj().root() {
                        root.set_focus(gtk::Widget::NONE);
                    }
                    body.child_focus(way)
                }
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            if let Some(manner) = self.manner.borrow().as_ref() {
                self.obj().draw(snapshot, &manner.theme);
            }
        }
    }
}

glib::wrapper! {
    pub struct ScreenBar(ObjectSubclass<imp::ScreenBar>) @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl ScreenBar {
    pub fn new(edge: Edge, shared: Rc<Shared>) -> Self {
        let bar: Self = glib::Object::new();
        bar.imp().edge.set(Some(edge));
        shared.all.borrow_mut().retain(|r| r.upgrade().is_some());
        shared.all.borrow_mut().push(bar.downgrade());
        bar.imp().shared.replace(shared);
        bar
    }

    pub fn connect_pinned(&self, f: impl Fn(bool) + 'static) {
        self.imp().on_pinned.replace(Some(Box::new(f)));
    }

    /// Calls `f` when the set of tabs that are hidden for lack of room changes.
    pub fn connect_hidden(&self, f: impl Fn() + 'static) {
        self.imp().on_hidden.replace(Some(Rc::new(f)));
    }

    /// Whether an instance has a tab on this bar that isn't hidden for lack of room.
    pub fn shows(&self, pill: &str, instance: &str) -> bool {
        let hidden = self.imp().hidden.borrow().iter().any(|(p, i)| p == pill && i == instance);
        let mut there = false;
        self.for_tabs(|tab| there |= tab.pill == pill && tab.instance == instance);
        there && !hidden
    }

    /// Sets the boxes and settings of the bar. If the pill of the open card is still there, the card stays
    /// open, and the keyboard focus stays too. The user may have changed the bar from that very card.
    pub fn set(&self, rows: [Vec<TabBox>; 3], manner: Manner, thickness: i32) {
        let imp = self.imp();
        let now = |tab: &Tab| {
            let same = |t: &Tab| t.pill == tab.pill && t.instance == tab.instance && t.id == tab.id;
            rows.iter().enumerate().find_map(|(r, row)| {
                row.iter().enumerate().find_map(|(b, one)| Some((r, b, one.tabs.iter().position(same)?)))
            })
        };
        let stays = |at: TabAt| self.tab(at).and_then(|tab| now(&tab));
        let nav = imp.nav.get().and_then(stays);
        let open = imp.open.borrow().as_ref().and_then(|s| stays(s.at));
        let open = open.and_then(|at| Some((at, imp.open.take()?)));
        self.clear();
        for (r, row) in rows.iter().enumerate() {
            for (b, one) in row.iter().enumerate() {
                for (t, tab) in one.tabs.iter().enumerate() {
                    tab.button.set_parent(self);
                    let bar = self.downgrade();
                    tab.button.connect_clicked(move |_| {
                        if let Some(bar) = bar.upgrade() {
                            bar.clicked((r, b, t));
                        }
                    });
                }
            }
        }
        imp.rows.replace(rows);
        imp.manner.replace(Some(manner));
        imp.thickness.set(thickness);
        imp.nav.set(nav);
        if let Some((at, sheet)) = open {
            self.open_again(at, sheet);
        }
        self.mark_tabs();
        self.hold();
        if let Some(tab) = nav.filter(|_| !self.pinned()).and_then(|at| self.tab(at)) {
            tab.button.grab_focus();
        }
        self.queue_resize();
    }

    /// Puts the card that was open back at the pill's new tab. The card is built again if its look has
    /// changed. If the user is dragging something in it, that waits until the user lets go, and its text has
    /// the old colours until then.
    fn open_again(&self, at: TabAt, mut sheet: Sheet) {
        let Some(tab) = self.tab(at) else { return sheet.take_out() };
        let cards = tab.cards().clone();
        let Some(view) = cards.view(sheet.part) else {
            tab.tell(Use::Closed { by_tab: false });
            return sheet.take_out();
        };
        let is_same = self.imp().manner.borrow().as_ref().is_some_and(|manner| sheet.looks(&manner.theme))
            && *sheet.says() == tab.says
            && sheet.kind == self.kind(&cards, view);
        if is_same || sheet.is_held() {
            sheet.at = at;
            sheet.set(view);
            if !is_same {
                self.anew_when_let_go();
            }
        } else if let Some(mut anew) = self.sheet(at, sheet.part) {
            let focus = self.root().and_then(|r| r.focus());
            anew.instead_of(&sheet, focus.as_ref());
            sheet.take_out();
            sheet = anew;
        }
        self.imp().open.replace(Some(sheet));
    }

    fn anew_when_let_go(&self) {
        if self.imp().waits.replace(true) {
            return;
        }
        let bar = self.downgrade();
        glib::timeout_add_local(RESTED, move || {
            let Some(bar) = bar.upgrade() else { return glib::ControlFlow::Break };
            if bar.imp().open.borrow().as_ref().is_some_and(Sheet::is_held) {
                return glib::ControlFlow::Continue;
            }
            bar.imp().waits.set(false);
            let open = bar.imp().open.take();
            if let Some(sheet) = open {
                bar.open_again(sheet.at, sheet);
                bar.queue_resize();
            }
            glib::ControlFlow::Break
        });
    }

    fn kind(&self, cards: &Cards, view: &View) -> Kind {
        match cards.opens_as.unwrap_or(view.style) {
            _ if self.side() => Kind::Beside,
            Style::Card | Style::Grown => Kind::Card,
            Style::Panel => Kind::Panel,
        }
    }

    pub fn for_tabs(&self, mut f: impl FnMut(&Tab)) {
        self.imp().rows.borrow().iter().flatten().flat_map(|b| &b.tabs).for_each(&mut f);
    }

    /// Updates the open card, and the one that is being prepared, when the pill's cards have changed.
    pub fn refresh(&self, tab: &Tab) {
        let imp = self.imp();
        let its = |sheet: &Option<Sheet>| {
            let at = sheet.as_ref()?.at;
            self.tab(at).filter(|t| t.button == tab.button).map(|_| at)
        };
        if its(&imp.ahead.borrow()).is_some() {
            self.build_ahead();
        }
        if its(&imp.open.borrow()).is_none() {
            return;
        }
        let there = {
            let mut open = imp.open.borrow_mut();
            let Some(sheet) = open.as_mut() else { return };
            let cards = tab.cards();
            match cards.view(sheet.part).filter(|_| tab.button.is_visible()) {
                Some(view) => {
                    sheet.set(view);
                    true
                }
                None => false,
            }
        };
        if there { self.queue_allocate() } else { self.close() }
    }

    /// Returns the bar's settings and thickness as they are now, for setting them again with other boxes.
    pub fn manner(&self) -> Option<(Manner, i32)> {
        Some((self.imp().manner.borrow().clone()?, self.imp().thickness.get()))
    }

    pub fn tab(&self, (r, b, t): TabAt) -> Option<Tab> {
        Some(self.imp().rows.borrow().get(r)?.get(b)?.tabs.get(t)?.clone())
    }

    fn clear(&self) {
        let imp = self.imp();
        self.wait_no_more();
        if let Some(sheet) = imp.open.take() {
            if let Some(tab) = self.tab(sheet.at) {
                tab.tell(Use::Closed { by_tab: false });
            }
            sheet.take_out();
        }
        imp.nav.set(None);
        imp.ahead.take().iter().for_each(Sheet::take_out);
        imp.leaving.take().iter().for_each(Sheet::take_out);
        self.unfold();
        imp.more_held.set(false);
        stop(&imp.more_closing);
        imp.on.set(None);
        imp.tabs_at.take();
        imp.boxes_at.take();
        for tab in imp.rows.take().iter().flatten().flat_map(|b| &b.tabs) {
            tab.button.unparent();
        }
    }

    // ── opening and closing ──

    pub fn pinned(&self) -> bool {
        self.imp().open.borrow().as_ref().is_some_and(|s| s.part == Part::Full)
    }

    /// Whether another window, such as the one from the keyring, is asking the user for something. What is
    /// open here then stays open, but it gives up the keyboard, and it only gets the pointer where it is on
    /// the screen.
    pub fn away(&self) -> bool {
        self.imp().away.get()
    }

    pub fn set_away(&self, away: bool) {
        self.imp().away.set(away);
        self.set_input();
    }

    /// Whether the compositor has given the keyboard back to a window by itself since this moment.
    pub fn given_back(&self, since: Instant) -> bool {
        self.imp().shared.borrow().given_back.since(since)
    }

    /// Whether a card is pinned on another bar.
    fn blocked(&self) -> bool {
        self.imp().shared.borrow().pinned().is_some_and(|other| other != *self)
    }

    /// Whether a card is pinned here, or the user is controlling this bar with the keyboard. The keyboard and
    /// the pointer then belong to this bar.
    pub fn holds(&self) -> bool {
        self.imp().nav.get().is_some() || self.pinned()
    }

    /// Whether a peek is open with a field that is ready to type in. The field has the keyboard, but the card
    /// still closes when the pointer leaves.
    pub fn is_typing(&self) -> bool {
        let ready = |sheet: &Sheet| sheet.part == Part::Peek && sheet.is_ready();
        !self.holds() && self.imp().open.borrow().as_ref().is_some_and(ready)
    }

    /// Whether this bar should have the keyboard now.
    pub fn takes_keys(&self) -> bool {
        self.holds() || self.is_typing()
    }

    fn heed(&self) {
        let typing = self.is_typing();
        if self.imp().typing.replace(typing) != typing
            && !self.holds()
            && let Some(f) = self.imp().on_pinned.borrow().as_ref()
        {
            f(false);
        }
    }

    /// Tells the other bars if this one has started or stopped holding the keyboard.
    pub fn hold(&self) {
        let holds = self.holds();
        if self.imp().holding.replace(holds) != holds {
            self.hold_is(holds);
        }
    }

    /// Returns the bars on this screen, in the order that the key for the next bar goes through them.
    pub fn beside(&self) -> Vec<Self> {
        let name = |bar: &Self| bar.imp().manner.borrow().as_ref().map(|m| m.screen_name.clone());
        let shared = self.imp().shared.borrow();
        let mut all: Vec<_> = shared.all.borrow().iter().filter_map(glib::WeakRef::upgrade).collect();
        all.retain(|bar| name(bar) == name(self) && bar.root().is_some());
        all.sort_by_key(|bar| match bar.edge() {
            Edge::Top => 0,
            Edge::Left => 1,
            Edge::Right => 2,
            Edge::Bottom => 3,
        });
        all
    }

    fn hold_is(&self, pinned: bool) {
        let shared = self.imp().shared.borrow().clone();
        let other = shared.pinned().filter(|other| other != self);
        if pinned {
            shared.pinned.replace(Some(self.downgrade()));
            if let Some(other) = other {
                other.leave();
            }
        } else if other.is_none() {
            shared.pinned.take();
        }
        for bar in shared.all.borrow().iter().filter_map(glib::WeakRef::upgrade) {
            bar.set_input();
        }
        if let Some(f) = self.imp().on_pinned.borrow().as_ref() {
            f(pinned);
        }
    }

    fn clicked(&self, at: TabAt) {
        // The user is using the mouse, so the keyboard no longer controls the bar.
        self.imp().nav.set(None);
        let Some(tab) = self.tab(at) else { return };
        if tab.pill == MORE {
            self.imp().more_pinned.set(!self.imp().more_pinned.get());
            self.hold();
            return self.queue_allocate();
        }
        let shown = self.imp().open.borrow().as_ref().is_some_and(|s| s.at == at && s.part == Part::Full);
        if let Some(action) = tab.press() {
            // The tab has a click action of its own, so the click is for the pill, and its card is only a
            // peek.
            if self.imp().open.borrow().as_ref().is_some_and(|s| s.at == at) {
                self.close_by(true);
            }
            tab.tell(Use::Action(action, None));
        } else if shown {
            self.close_by(true);
        } else if tab.cards().view(Part::Full).is_some() {
            self.open(at, Part::Full);
        } else {
            tab.tell(Use::Click(PointerButton::Left));
        }
        self.hold();
    }

    fn sheet(&self, at: TabAt, part: Part) -> Option<Sheet> {
        let tab = self.tab(at)?;
        let manner = self.imp().manner.borrow().clone()?;
        let cards = tab.cards().clone();
        let view = cards.view(part)?.clone();
        let kind = self.kind(&cards, &view);
        let grown =
            kind == Kind::Card && cards.opens_as.unwrap_or(view.style) == Style::Grown && self.is_at_end(at);
        let says = tab.says.clone();
        let tips = manner.keys.tips(&tab.pill, tab.keys.as_ref());
        let (bar, laid) = (self.downgrade(), tab.clone());
        let used = move |action: &str, value: Option<Value>| {
            // Enter in an empty field doesn't count as typing.
            let typed = matches!(&value, Some(Value::Text(text)) if !text.is_empty());
            tab.tell(Use::Action(action.into(), value));
            // The user has typed in a peek, so the card is in use now and is pinned. This is done after the
            // pill has been told, which also happens a moment later.
            if typed && let Some(bar) = bar.upgrade().filter(ScreenBar::is_typing) {
                glib::idle_add_local_once(move || {
                    if bar.is_typing() {
                        bar.open(at, Part::Full);
                    }
                });
            }
        };
        let [names, values] = [(); 2].map(|()| gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal));
        let laid = move |action: &str, room| laid.tell(Use::Laid(action.into(), room));
        let (used, laid) = (Box::new(used), Box::new(laid));
        let kit = Kit { theme: manner.theme, says, names, values, used, laid, tips };
        Some(Sheet::new(self, at, part, (kind, grown), view, Rc::new(kit)))
    }

    /// Builds the peek that the pointer is about to open, while the pointer rests on the tab.
    fn build_ahead(&self) {
        let imp = self.imp();
        imp.ahead.take().iter().for_each(Sheet::take_out);
        if let Some(at) = imp.on.get().filter(|at| self.may_peek(*at)) {
            imp.ahead.replace(self.sheet(at, Part::Peek));
        }
        self.queue_allocate();
    }

    fn may_peek(&self, at: TabAt) -> bool {
        let imp = self.imp();
        let open = imp.open.borrow().as_ref().map(|s| (s.at, s.part));
        imp.manner.borrow().as_ref().is_some_and(|m| m.hover)
            && !imp.held.get()
            && !self.blocked()
            && !self.holds()
            && self.part_under().is_none()
            && open.is_none_or(|(o, part)| o != at && part != Part::Full)
            && self.tab(at).is_some_and(|t| t.cards().peek.is_some())
    }

    pub fn open(&self, at: TabAt, part: Part) {
        let imp = self.imp();
        self.wait_no_more();
        let Some(tab) = self.tab(at) else { return };
        // If the same view is already open, it stays as it is and is only pinned.
        let mut goes_on = None;
        let same = {
            let mut open = imp.open.borrow_mut();
            let view = tab.cards().view(part).cloned();
            match open.as_mut().filter(|s| s.at == at && Some(&s.view) == view.as_ref()) {
                Some(sheet) => {
                    sheet.part = part;
                    true
                }
                None => false,
            }
        };
        if !same {
            let ahead = imp.ahead.take().filter(|s| {
                let fits = s.at == at && Some(&s.view) == tab.cards().view(part);
                if !fits {
                    s.take_out();
                }
                fits
            });
            let Some(mut sheet) = ahead.or_else(|| self.sheet(at, part)) else { return };
            sheet.part = part;
            if let Some(mut old) = imp.open.take() {
                // If the new card grows out of the same box, the frame continues from where it is.
                let follows = (old.at.0, old.at.1, old.kind, old.grown)
                    == (at.0, at.1, sheet.kind, sheet.grown)
                    && (sheet.kind == Kind::Card && !sheet.grown || old.at == at);
                if old.at != at
                    && let Some(tab) = self.tab(old.at)
                {
                    tab.tell(Use::Closed { by_tab: false });
                }
                if old.at == at {
                    goes_on = sheet.go_on_from(&old);
                }
                if follows {
                    sheet.follow(&old);
                    old.take_out();
                } else {
                    old.close();
                    imp.leaving.borrow_mut().push(old);
                }
            }
            sheet.body.set_child_visible(true);
            sheet.heading.set_child_visible(true);
            imp.open.replace(Some(sheet));
        }
        imp.walked.set(imp.nav.get().is_some());
        self.unfold();
        self.mark_tabs();
        // If a card is pinned on another bar, this closes it first.
        self.hold();
        tab.tell(Use::Opened(part, self.rows()));
        self.opened();
        self.heed();
        let typing = self.is_typing();
        if let Some(sheet) = imp.open.borrow().as_ref().filter(|_| part == Part::Full || typing) {
            sheet.focus(imp.nav.get().is_some());
            // If the field already has text, the user continues after it, instead of replacing it.
            match goes_on {
                Some((field, at)) => sheet.go_on_in(&field, at),
                None if sheet.is_ready() => sheet.go_on_at(-1),
                None => {}
            }
        }
        self.queue_allocate();
        self.step();
    }

    /// Opens a card because its pill asks for it. Returns false if the pill isn't on this bar, or has no such
    /// card.
    pub fn open_for(&self, pill: &str, place: &Place, part: Part) -> bool {
        let at =
            self.imp().tabs_at.borrow().iter().map(|(at, _)| *at).find(|at| {
                self.tab(*at).is_some_and(|t| t.at(pill, place) && t.cards().view(part).is_some())
            });
        // A peek doesn't replace a card that is pinned.
        if let Some(at) = at.filter(|_| part == Part::Full || !self.pinned() && !self.blocked()) {
            self.open(at, part);
        }
        at.is_some()
    }

    /// Closes a card because its pill asks for it. If `away` is true, the bar gives up the keyboard too.
    pub fn close_for(&self, pill: &str, place: &Place, away: bool) {
        let open = self.imp().open.borrow().as_ref().map(|s| s.at);
        if open.and_then(|at| self.tab(at)).is_some_and(|t| t.at(pill, place)) {
            // The peek must not open again just because the pointer is still on the tab.
            self.imp().held.set(self.imp().pointer.get().is_some());
            if away { self.leave() } else { self.close() }
        }
    }

    /// Makes a screen reader say this text, if the pill's card is open.
    pub fn announce_for(&self, pill: &str, place: &Place, text: &str) {
        if let Some(sheet) = self.imp().open.borrow().as_ref()
            && self.tab(sheet.at).is_some_and(|t| t.at(pill, place))
        {
            sheet.body.announce(text, gtk::AccessibleAnnouncementPriority::Medium);
        }
    }

    fn opened(&self) {
        self.imp().shared.borrow().opened();
    }

    pub fn is_open(&self) -> bool {
        self.imp().open.borrow().is_some()
    }

    /// Returns where a pill's popups of this size go, as if the bar was at the top. None if the pill has no
    /// tab here.
    pub fn under(&self, pill: &str, place: &Place, size: (i32, i32)) -> Option<Rect> {
        let tabs = self.imp().tabs_at.borrow().clone();
        let at =
            tabs.iter().map(|(at, _)| *at).find(|at| self.tab(*at).is_some_and(|t| t.at(pill, place)))?;
        let manner = self.imp().manner.borrow().clone()?;
        let kind = if self.side() { Kind::Beside } else { Kind::Panel };
        let (width, height) = (size.0 as f32, size.1 as f32);
        Some(card::frame(kind, self.from(at)?, (width, height), self.measures(kind, &manner)))
    }

    fn measures(&self, kind: Kind, manner: &Manner) -> Measures {
        let sizes = &manner.theme.sizes;
        let (length, depth) = if self.side() { (manner.screen.1, manner.screen.0) } else { manner.screen };
        Measures {
            length: length.min(self.length()) as f32,
            depth: depth as f32,
            margin: sizes.panel_margin as f32,
            gap: if kind == Kind::Beside { sizes.box_gap } else { sizes.panel_gap } as f32,
            flare: sizes.flare as f32,
            radius: sizes.card_radius as f32,
        }
    }

    /// Returns how many rows of text a panel has room for.
    fn rows(&self) -> u16 {
        let manner = self.imp().manner.borrow();
        let Some(manner) = manner.as_ref() else { return 0 };
        let measures = self.measures(Kind::Panel, manner);
        let bar = Rect::new(0.0, 0.0, 0.0, manner.theme.sizes.bar_height as f32);
        // The panel's heading and the space at its bottom are taken off.
        let high = card::room(Kind::Panel, bar, measures) - manner.theme.px(50.0) as f32;
        (high / manner.theme.px(ROW) as f32).max(0.0) as u16
    }

    /// Returns each visible tab with its place in the window, and which of its cards is open, if any.
    pub fn all(&self) -> Vec<(Tab, Rect, Option<Part>)> {
        let open = self.imp().open.borrow().as_ref().map(|s| (s.at, s.part));
        let tabs = self.imp().tabs_at.borrow();
        let one = |(at, rect): &(TabAt, Rect)| {
            Some((self.tab(*at)?, self.turned(*rect), open.filter(|(o, _)| o == at).map(|(_, part)| part)))
        };
        tabs.iter().filter_map(one).collect()
    }

    pub fn close(&self) {
        self.close_by(false);
    }

    fn close_by(&self, by_tab: bool) {
        let imp = self.imp();
        self.wait_no_more();
        let (pinned, typing) = (self.pinned(), self.is_typing());
        let Some(mut sheet) = imp.open.take() else { return };
        if let Some(tab) = self.tab(sheet.at) {
            tab.tell(Use::Closed { by_tab });
        }
        if pinned {
            imp.held.set(imp.pointer.get().is_some());
            // If the user came from the tab with the keyboard, the focus goes back there.
            let tab = imp.nav.get().and_then(|at| self.tab(at));
            if !tab.is_some_and(|t| t.button.grab_focus())
                && let Some(root) = self.root()
            {
                root.set_focus(gtk::Widget::NONE);
            }
        }
        if typing && let Some(root) = self.root() {
            root.set_focus(gtk::Widget::NONE);
        }
        sheet.close();
        imp.leaving.borrow_mut().push(sheet);
        self.opened();
        self.hold();
        self.heed();
        self.mark_tabs();
        self.queue_allocate();
        self.step();
    }

    /// Marks the tab whose card is open, and the other tabs in its box.
    fn mark_tabs(&self) {
        let open = self.imp().open.borrow().as_ref().map(|s| (s.at, s.kind, s.grown));
        // A peek doesn't count as open here. It comes and goes as the user moves along the bar.
        let pinned = open.filter(|_| self.pinned()).map(|open| open.0);
        // A tab that has grown into its card lies under the card, so clicks there are for the card.
        let is_card = open.filter(|open| open.2).map(|open| open.0);
        let open = open.filter(|open| !open.2).map(|(at, kind, _)| (at, kind));
        for (r, row) in self.imp().rows.borrow().iter().enumerate() {
            for (b, one) in row.iter().enumerate() {
                for (t, tab) in one.tabs.iter().enumerate() {
                    let on = open.is_some_and(|(at, _)| at == (r, b, t));
                    tab.set_open(pinned == Some((r, b, t)));
                    tab.button.set_can_target(is_card != Some((r, b, t)));
                    let near = open.is_some_and(|(at, kind)| kind == Kind::Card && (at.0, at.1) == (r, b));
                    for (class, is) in [("on", on), ("near", near && !on)] {
                        if is { tab.button.add_css_class(class) } else { tab.button.remove_css_class(class) }
                    }
                }
            }
        }
    }

    // ── the pointer ──

    fn listen(&self) {
        let motion = gtk::EventControllerMotion::new();
        motion.set_propagation_phase(gtk::PropagationPhase::Capture);
        motion.connect_enter(glib::clone!(
            #[weak(rename_to = bar)]
            self,
            move |_, x, y| bar.pointer(Some((x, y)))
        ));
        motion.connect_motion(glib::clone!(
            #[weak(rename_to = bar)]
            self,
            move |_, x, y| bar.pointer(Some((x, y)))
        ));
        motion.connect_leave(glib::clone!(
            #[weak(rename_to = bar)]
            self,
            move |_| bar.pointer(None)
        ));
        self.add_controller(motion);

        // A click on a field in a peek pins the card, so that it stays open while the field is used.
        let press = gtk::GestureClick::new();
        press.set_propagation_phase(gtk::PropagationPhase::Capture);
        press.connect_pressed(glib::clone!(
            #[weak(rename_to = bar)]
            self,
            move |press, _, x, y| {
                let part = bar.part_under();
                if part.is_some() {
                    // Takes the click before the tab gets it.
                    press.set_state(gtk::EventSequenceState::Claimed);
                }
                bar.imp().pressed.replace(part);
                bar.pressed(x, y);
            }
        ));
        press.connect_released(glib::clone!(
            #[weak(rename_to = bar)]
            self,
            move |_, _, _, _| {
                let part = bar.imp().pressed.take();
                if let Some((at, action)) = part.filter(|part| bar.part_under().as_ref() == Some(part))
                    && let Some(tab) = bar.tab(at)
                {
                    tab.tell(Use::Action(action, None));
                }
            }
        ));
        self.add_controller(press);

        // When the bar is longer than its screen, the mouse wheel scrolls it.
        let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
        wheel.connect_scroll(glib::clone!(
            #[weak(rename_to = bar)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, x, y| {
                let imp = bar.imp();
                let on_bar = imp.pointer.get().is_some_and(|(_, y)| y < imp.thickness.get() as f32);
                if !on_bar || imp.scroll.get().1 < 0.5 {
                    return glib::Propagation::Proceed;
                }
                bar.scroll_by((x + y) as f32 * 60.0);
                glib::Propagation::Stop
            }
        ));
        self.add_controller(wheel);

        // A click on the empty space of a card counts as a click on its tab.
        let click = gtk::GestureClick::new();
        click.connect_released(glib::clone!(
            #[weak(rename_to = bar)]
            self,
            move |_, _, x, y| {
                let at = bar.imp().open.borrow().as_ref().map(|s| (s.at, bar.frame(s, s.now)));
                let (x, y) = bar.straight((x, y));
                if let Some((on, _)) = bar.fold_at().filter(|(_, rect)| rect.has(x, y)) {
                    return bar.clicked(on);
                }
                if let Some((at, frame)) = at
                    && frame.has(x, y)
                    && bar.tab_under(x, y).is_none_or(|tab| tab == at)
                {
                    bar.clicked(at);
                }
            }
        ));
        self.add_controller(click);

        // A card that has grown out of its pill is still that pill, so the middle button does the same there
        // as on the tab.
        let middle = gtk::GestureClick::builder().button(gdk::BUTTON_MIDDLE).build();
        middle.connect_released(glib::clone!(
            #[weak(rename_to = bar)]
            self,
            move |_, _, x, y| {
                let (x, y) = bar.straight((x, y));
                let on =
                    bar.imp().open.borrow().as_ref().filter(|s| s.grown && s.now.has(x, y)).map(|s| s.at);
                if let Some(tab) = on.and_then(|at| bar.tab(at)) {
                    tab.tell(Use::Click(PointerButton::Middle));
                }
            }
        ));
        self.add_controller(middle);
    }

    fn pressed(&self, x: f64, y: f64) {
        let (along, away) = self.straight((x, y));
        if !self.over_sheet(along, away) && self.tab_under(along, away).is_none() {
            let pinned = self.imp().shared.borrow().pinned();
            return pinned.iter().for_each(Self::leave);
        }
        let Some(at) = self.imp().open.borrow().as_ref().filter(|s| s.part == Part::Peek).map(|s| s.at)
        else {
            return;
        };
        let mut under = self.pick(x, y, gtk::PickFlags::DEFAULT);
        while let Some(widget) = under {
            let field =
                widget.is::<gtk::Editable>() || widget.is::<gtk::Scale>() || widget.is::<gtk::DropDown>();
            if field {
                // If the pill has a full card too, its fields are meant to be used there, so the peek isn't
                // pinned.
                if self.tab(at).is_some_and(|t| t.cards().full.is_none()) {
                    self.open(at, Part::Full);
                    widget.grab_focus();
                }
                return;
            }
            under = widget.parent().filter(|p| p != self);
        }
    }

    fn pointer(&self, at: Option<(f64, f64)>) {
        let imp = self.imp();
        let at = at.map(|at| self.straight(at));
        imp.pointer.set(at);
        let on = at.and_then(|(x, y)| self.tab_under(x, y));
        let came = on != imp.on.get();
        if came {
            imp.on.set(on);
            imp.held.set(false);
            if let Some(tab) = on.and_then(|on| self.tab(on)) {
                tab.tell(Use::Prepare);
            }
            self.build_ahead();
            if !self.holds() {
                self.unfold();
                on.into_iter().for_each(|on| self.fold_out(on));
            }
        }
        self.hold_more(on, at);
        let open = imp.open.borrow().as_ref().map(|s| (s.at, s.part));
        if self.holds() {
            return self.wait_no_more();
        }
        let within =
            at.is_some_and(|(x, y)| self.over_sheet(x, y)) || (on.is_some() && on == open.map(|o| o.0));
        if within || open.is_none() {
            stop(&imp.closing);
        } else if imp.closing.borrow().is_none() {
            self.later(&imp.closing, self.times().closes, |bar| {
                bar.imp().closing.take();
                bar.close();
            });
        }
        // When a side bar's tab is folded out, the card only opens from the part that is over the screen.
        // Resting on the tab itself only folds it out.
        let past = at.is_some_and(|(_, y)| y >= imp.thickness.get() as f32);
        let opens = past || imp.fold.borrow().is_none();
        match on.filter(|on| opens && self.may_peek(*on)) {
            Some(on) if came || imp.opening.borrow().is_none() => {
                stop(&imp.opening);
                self.later(&imp.opening, self.times().opens, move |bar| {
                    bar.imp().opening.take();
                    if bar.may_peek(on) {
                        bar.open(on, Part::Peek);
                    }
                });
            }
            Some(_) => {}
            None => stop(&imp.opening),
        }
    }

    fn later(&self, slot: &RefCell<Option<glib::SourceId>>, wait: Duration, f: impl FnOnce(&Self) + 'static) {
        let bar = self.downgrade();
        slot.replace(Some(glib::timeout_add_local_once(wait, move || {
            if let Some(bar) = bar.upgrade() {
                f(&bar);
            }
        })));
    }

    fn wait_no_more(&self) {
        stop(&self.imp().opening);
        stop(&self.imp().closing);
    }

    fn tab_under(&self, x: f32, y: f32) -> Option<TabAt> {
        if let Some((at, _)) = self.fold_at().filter(|(_, rect)| rect.has(x, y)) {
            return Some(at);
        }
        // A card lies over the tabs that don't belong to it.
        let open = self.imp().open.borrow();
        let over = open.as_ref().filter(|s| s.kind == Kind::Card && s.to.has(x, y));
        let seen = |at: TabAt| {
            over.is_none_or(|s| if s.grown { at == s.at } else { (at.0, at.1) == (s.at.0, s.at.1) })
        };
        self.imp().tabs_at.borrow().iter().find(|(at, r)| r.has(x, y) && seen(*at)).map(|(at, _)| *at)
    }

    /// Returns the part of a tab under the pointer that can be clicked by itself, and its action.
    fn part_under(&self) -> Option<(TabAt, String)> {
        let (x, y) = self.imp().pointer.get()?;
        let at = self.tab_under(x, y)?;
        let on = self.turned(Rect::new(x, y, 0.0, 0.0));
        let under = self.pick(on.x.into(), on.y.into(), gtk::PickFlags::DEFAULT);
        let part =
            std::iter::successors(under, gtk::prelude::WidgetExt::parent).find(|w| w.has_css_class(PART))?;
        Some((at, part.widget_name().into()))
    }

    /// Whether this place is on the open card, or on the way from its tab to it.
    fn over_sheet(&self, x: f32, y: f32) -> bool {
        let open = self.imp().open.borrow();
        let Some(sheet) = open.as_ref() else { return false };
        let way = self.origin(sheet).map(|f| match sheet.kind {
            Kind::Card => f.boxed,
            _ => Rect { h: sheet.to.y - f.pill.y, ..f.pill },
        });
        self.frame(sheet, sheet.to).has(x, y) || way.is_some_and(|w| w.has(x, y))
    }

    // ── where things are ──

    pub fn edge(&self) -> Edge {
        self.imp().edge.get().unwrap_or(Edge::Top)
    }

    fn side(&self) -> bool {
        self.edge().is_side()
    }

    fn size(&self) -> (f32, f32) {
        (self.width() as f32, self.height() as f32)
    }

    fn straight(&self, (x, y): (f64, f64)) -> (f32, f32) {
        card::straightened((x as f32, y as f32), self.edge(), self.size())
    }

    fn turned(&self, r: Rect) -> Rect {
        card::turned(r, self.edge(), self.size())
    }

    pub fn length(&self) -> i32 {
        if self.side() { self.height() } else { self.width() }
    }

    fn place_tabs(&self, manner: &Manner) {
        let imp = self.imp();
        let theme = &*manner.theme;
        // A pill is as thick as the bar, minus the theme's space around it.
        let thick = imp.thickness.get() - (theme.sizes.bar_height - theme.sizes.pill_height);
        let edge = (imp.thickness.get() - thick) / 2;
        let gap = theme.space(0.5);
        let room = Room {
            length: self.length(),
            before: theme.px(10.0),
            after: theme.space(2.0),
            gap: theme.sizes.box_gap,
        };
        let rows = imp.rows.borrow();
        let Shares { in_bar, below, scrolls } = self.shares(&rows, manner, room, gap);

        let boxes = spans(&in_bar, gap);
        let anchor = anchor(&rows[1], &in_bar[1], gap);
        let long = scrolls.unwrap_or(room.length);
        let most = (long - room.length) as f32;
        let scroll = imp.scroll.get().0.clamp(0.0, most);
        imp.scroll.set((scroll, most));
        let at = places(in_rows(&boxes), Room { length: long, ..room }, anchor);

        let mut placing = Placing { bar: self, rows: &rows, thick, gap, placed: Placed::default() };
        for (r, b) in each_box(&in_bar) {
            placing.put((r, b), &in_bar[r][b], at[r][b] - scroll as i32, edge);
        }
        // The area starts on the bar itself, so there is no gap that the pointer has to cross.
        let area = self.more_is_open().then(|| {
            let bottom = placing.put_second_row(&below, room, imp.thickness.get() + theme.px(2.0));
            Rect::new(0.0, edge as f32, room.length as f32, (bottom - edge) as f32)
        });
        imp.more_at.set(area.filter(|_| !imp.moved.borrow().is_empty()));
        let placed = placing.placed;
        self.hide_the_rest(&rows, &placed.tabs);
        imp.tabs_at.replace(placed.tabs);
        imp.boxes_at.replace(placed.boxes);
        self.place_fold(theme);
    }

    /// Works out what gives way for lack of room, and how long each tab is then. The tabs are told whether to
    /// use their short form, and the boxes that move to the second row are saved in `moved`.
    fn shares(&self, rows: &[Vec<TabBox>; 3], manner: &Manner, room: Room, gap: i32) -> Shares {
        let imp = self.imp();
        let pinned = imp.open.borrow().as_ref().filter(|s| s.part == Part::Full).map(|s| s.at);
        let aside = |r: usize, b: usize| pinned.is_some_and(|(pr, pb, _)| pr == r && pb != b);
        let (mut of, mut boxes, mut more) = (Vec::new(), Vec::new(), 0);
        for (r, b) in each_box(rows) {
            let one = &rows[r][b];
            if one.name == MORE {
                more = one.tabs.iter().map(|t| t.lengths().0).sum();
                continue;
            }
            let pill = |tab: &Tab| {
                let (full, short) = if tab.yields && aside(r, b) { (0, 0) } else { tab.lengths() };
                give::Pill { name: tab.pill.clone(), full, short, optional: tab.optional }
            };
            of.push((r, b));
            let pills = one.tabs.iter().map(pill).collect();
            boxes.push(give::Boxed { name: one.name.clone(), row: r, stays: one.stays, pills });
        }
        let (steps, _) = give::steps(&boxes, &manner.give, manner.second_row);
        let fit = give::fit(&boxes, &steps, room, gap, more, imp.taken.get());
        imp.taken.set(fit.taken);

        let nothing = || rows.each_ref().map(|row| row.iter().map(|b| vec![0; b.tabs.len()]).collect());
        let (mut in_bar, mut below): (Lengths, Lengths) = (nothing(), nothing());
        for (((r, b), one), (forms, moved)) in of.iter().zip(&boxes).zip(fit.forms.iter().zip(&fit.moved)) {
            let there = if *moved { &mut below } else { &mut in_bar };
            there[*r][*b] = one.pills.iter().zip(forms).map(|(p, f)| give::pill_length(p, *f)).collect();
            for (tab, form) in rows[*r][*b].tabs.iter().zip(forms) {
                tab.shorten(*form == give::Form::Short);
            }
        }
        for (r, b) in each_box(rows).filter(|(r, b)| rows[*r][*b].name == MORE && fit.more == Some(*r)) {
            in_bar[r][b] = vec![more];
        }
        let moved: Vec<_> = of.iter().zip(&fit.moved).filter(|(_, m)| **m).map(|(at, _)| *at).collect();
        imp.moved.replace(moved);
        Shares { in_bar, below, scrolls: fit.scrolls }
    }

    /// Hides the tabs that weren't placed, and only those. A tab that was hidden even for a moment would lose
    /// the keyboard focus, or a click that is under way.
    fn hide_the_rest(&self, rows: &[Vec<TabBox>; 3], shown: &[(TabAt, Rect)]) {
        let mut hidden = BTreeSet::new();
        for (r, b) in each_box(rows) {
            for (t, tab) in rows[r][b].tabs.iter().enumerate() {
                if !shown.iter().any(|(at, _)| *at == (r, b, t)) {
                    tab.button.set_child_visible(false);
                    // A tab with nothing to show doesn't count as hidden, because it may be waiting for its
                    // content.
                    if tab.lengths().0 > 0 {
                        hidden.insert((tab.pill.clone(), tab.instance.clone()));
                    }
                }
            }
        }
        let imp = self.imp();
        if imp.hidden.replace(hidden.clone()) != hidden
            && let Some(tell) = imp.on_hidden.borrow().clone()
        {
            // This is done afterwards, because the tabs are being placed now.
            glib::idle_add_local_once(move || tell());
        }
    }

    // ── the second row ──

    /// Whether the second row is open. It is while ⋯ has been clicked, while the pointer is on ⋯ or on the
    /// row, while the keyboard controls the bar, and while a card from the row is open.
    fn more_is_open(&self) -> bool {
        let imp = self.imp();
        let its = |at: TabAt| imp.moved.borrow().contains(&(at.0, at.1));
        imp.more_pinned.get()
            || imp.more_held.get()
            || imp.nav.get().is_some()
            || imp.open.borrow().as_ref().is_some_and(|s| its(s.at))
    }

    /// Opens the second row when the pointer comes to ⋯, and keeps it open while the pointer is on ⋯ or on
    /// the row. When the pointer has left both, the row closes after a moment.
    fn hold_more(&self, on: Option<TabAt>, at: Option<(f32, f32)>) {
        let imp = self.imp();
        let on_button = on.and_then(|on| self.tab(on)).is_some_and(|t| t.pill == MORE);
        let thick = imp.thickness.get() as f32;
        let below = |(x, y): (f32, f32)| y >= thick && imp.more_at.get().is_some_and(|area| area.has(x, y));
        if on_button || imp.more_held.get() && at.is_some_and(below) {
            stop(&imp.more_closing);
            if !imp.more_held.replace(true) {
                self.queue_allocate();
            }
        } else if imp.more_held.get() && imp.more_closing.borrow().is_none() {
            self.later(&imp.more_closing, self.times().closes, |bar| {
                bar.imp().more_closing.take();
                bar.imp().more_held.set(false);
                bar.queue_allocate();
            });
        }
    }

    // ── a bar that scrolls ──

    pub fn scroll_by(&self, by: f32) {
        let (scroll, most) = self.imp().scroll.get();
        let to = (scroll + by).clamp(0.0, most);
        if to != scroll {
            self.imp().scroll.set((to, most));
            self.queue_allocate();
        }
    }

    /// Scrolls the bar until this tab is visible.
    pub fn scroll_to(&self, at: TabAt) {
        let rect = self.imp().tabs_at.borrow().iter().find(|(t, _)| *t == at).map(|(_, r)| *r);
        let ends = self.imp().manner.borrow().as_ref().map_or(0.0, |m| m.theme.px(24.0) as f32);
        if let Some(rect) = rect.filter(|r| r.y < self.imp().thickness.get() as f32) {
            let over = rect.right() - (self.length() as f32 - ends);
            self.scroll_by(if rect.x < ends { rect.x - ends } else { over.max(0.0) });
        }
    }

    /// Draws ‹ and › at the ends where there is more to scroll to. A side bar has arrows up and down instead.
    fn draw_ends(&self, snapshot: &gtk::Snapshot, theme: &Theme, bg: &gdk::RGBA) {
        let (scroll, most) = self.imp().scroll.get();
        let wide = theme.px(18.0) as f32;
        let thick = self.imp().thickness.get() as f32;
        let side = self.side();
        for (there, at, sign) in [
            (scroll > 0.5, 0.0, if side { "\u{2303}" } else { "\u{2039}" }),
            (most - scroll > 0.5, self.length() as f32 - wide, if side { "\u{2304}" } else { "\u{203a}" }),
        ] {
            if !there {
                continue;
            }
            let rect = self.turned(Rect::new(at, 0.0, wide, thick));
            fill(snapshot, rect, 0.0, &rgba(theme.role("bg"), bg.alpha().into()));
            let layout = self.create_pango_layout(Some(sign));
            let (w, h) = layout.pixel_size();
            let middle =
                graphene::Point::new(rect.x + (rect.w - w as f32) / 2.0, rect.y + (rect.h - h as f32) / 2.0);
            snapshot.save();
            snapshot.translate(&middle);
            snapshot.append_layout(&layout, &rgba(theme.role("textSoft"), 1.0));
            snapshot.restore();
        }
    }

    // ── a side bar's pill folded out ──

    /// Shows a side bar's tab over the screen, as it would look on a bar at the top, with its text too. Its
    /// place on the bar doesn't change.
    pub fn fold_out(&self, at: TabAt) {
        let imp = self.imp();
        if !self.side() || imp.open.borrow().as_ref().is_some_and(|s| s.at == at) {
            return;
        }
        let Some(content) = self.tab(at).filter(|t| t.pill != MORE).and_then(|t| t.unfolded()) else {
            return;
        };
        // The tab already gives a screen reader the same text.
        content.update_state(&[gtk::accessible::State::Hidden(true)]);
        // The bar itself handles the pointer here, and never this content, because the content may be removed
        // while the pointer is on it.
        content.set_can_target(false);
        // It is lit up as if the pointer was on it, for as long as it is shown.
        content.add_css_class("lit");
        content.set_parent(self);
        let inset = imp.manner.borrow().as_ref().map_or(0, |m| m.theme.tab_inset());
        let long = (content.measure(gtk::Orientation::Horizontal, -1).1 + 2 * inset) as f32;
        let thick = imp.tabs_at.borrow().iter().find(|(t, _)| *t == at).map_or(0.0, |(_, r)| r.h);
        // There is nothing more to show than what the tab already shows.
        if long <= thick + 1.0 {
            return content.unparent();
        }
        imp.fold.replace(Some((at, content, long)));
        self.queue_allocate();
    }

    pub fn unfold(&self) {
        if let Some((_, widget, _)) = self.imp().fold.take() {
            widget.unparent();
            self.queue_allocate();
        }
    }

    /// Returns the tab that is folded out and its area, which goes from the edge of the bar and over the
    /// screen.
    fn fold_at(&self) -> Option<(TabAt, Rect)> {
        let fold = self.imp().fold.borrow();
        let (at, _, long) = fold.as_ref()?;
        let tab = self.imp().tabs_at.borrow().iter().find(|(t, _)| t == at).map(|(_, r)| *r)?;
        let most = self.imp().manner.borrow().as_ref().map_or(f32::MAX, |m| m.screen.0 as f32 / 2.0);
        Some((*at, Rect { h: long.min(most), ..tab }))
    }

    fn place_fold(&self, theme: &Theme) {
        if let (Some((_, rect)), Some((_, widget, _))) = (self.fold_at(), self.imp().fold.borrow().as_ref()) {
            let rect = self.turned(rect);
            let inset = theme.tab_inset() as f32;
            allocate(widget, Rect::new(rect.x + inset, rect.y, rect.w - 2.0 * inset, rect.h));
        }
    }

    /// Whether the tab is at the end of its box that its card grows away from, so that nothing in the box is
    /// on that side of it.
    fn is_at_end(&self, at: TabAt) -> bool {
        let tabs = self.imp().tabs_at.borrow();
        let mut its = tabs.iter().map(|(t, _)| *t).filter(|t| (t.0, t.1) == (at.0, at.1));
        match self.from(at).map(|from| from.grow) {
            Some(Grow::Right) => its.next_back() == Some(at),
            Some(Grow::Left) => its.next() == Some(at),
            _ => false,
        }
    }

    /// Returns where a card comes from. If it has grown out of its pill alone, the pill counts as its box.
    fn origin(&self, sheet: &Sheet) -> Option<Origin> {
        let from = self.from(sheet.at)?;
        Some(if sheet.grown { Origin { boxed: from.pill, ..from } } else { from })
    }

    /// Returns the frame of a card. If it has grown out of its pill alone, the frame also covers the other
    /// tabs in the box, and what is below them.
    fn frame(&self, sheet: &Sheet, at: Rect) -> Rect {
        match self.from(sheet.at).filter(|_| sheet.grown) {
            Some(Origin { boxed, .. }) => {
                let x = at.x.min(boxed.x);
                Rect { x, w: at.right().max(boxed.right()) - x, ..at }
            }
            None => at,
        }
    }

    /// Lets the bars on a tab, such as those of a sound, use the room beside a card that has grown out of
    /// another tab in the same box.
    fn make_room(&self) {
        let imp = self.imp();
        let (open, leaving) = (imp.open.borrow(), imp.leaving.borrow());
        let tabs = imp.tabs_at.borrow();
        let place = |at: TabAt| tabs.iter().find(|(t, _)| *t == at).map(|(_, rect)| *rect);
        for (at, rect) in tabs.iter() {
            let beside = |s: &&Sheet| s.grown && s.at != *at && (s.at.0, s.at.1) == (at.0, at.1);
            let room = open.iter().chain(leaving.iter()).find(beside).and_then(|sheet| {
                let right = place(sheet.at)?.x > rect.x;
                Some(bars::Room { reach: sheet.now.h, right, up: self.edge() == Edge::Bottom })
            });
            if let Some(tab) = self.tab(*at) {
                tab.set_room(room);
            }
        }
    }

    /// Returns how far a card that grows out of its pill has come, from 0, when it is still the pill, to 1.
    fn grown_by(&self, theme: &Theme, sheet: &Sheet) -> f32 {
        let closed = self.from(sheet.at).map_or(0.0, |from| from.pill.h);
        ((sheet.now.h - closed) / theme.px(24.0) as f32).clamp(0.0, 1.0)
    }

    /// Returns where the card of a tab comes from: its box, its pill, and the direction in which it grows.
    fn from(&self, at: TabAt) -> Option<Origin> {
        let imp = self.imp();
        let boxed = imp.boxes_at.borrow().iter().find(|(b, _)| *b == (at.0, at.1))?.1;
        let pill = imp.tabs_at.borrow().iter().find(|(t, _)| *t == at)?.1;
        let own = imp.rows.borrow().get(at.0)?.get(at.1)?.grow;
        let grow = own.unwrap_or([Grow::Right, Grow::Both, Grow::Left][at.0.min(2)]);
        Some(Origin { boxed, pill, grow })
    }

    fn place_sheets(&self, manner: &Manner) {
        let imp = self.imp();
        let mut any = false;
        let mut sheets: Vec<_> = Vec::new();
        let (mut open, mut ahead, mut leaving) =
            (imp.open.borrow_mut(), imp.ahead.borrow_mut(), imp.leaving.borrow_mut());
        sheets.extend(open.as_mut());
        sheets.extend(ahead.as_mut());
        sheets.extend(leaving.iter_mut());
        for sheet in sheets {
            let Some(from) = self.origin(sheet) else { continue };
            let open = self.place_sheet(sheet, from, manner);
            if sheet.now == Rect::default() {
                sheet.from(card::closed(sheet.kind, from, open));
            }
            if sheet.body.is_child_visible() {
                sheet.go(if sheet.closing { card::closed(sheet.kind, from, open) } else { open });
                if let Some(tab) = self.tab(sheet.at).filter(|_| sheet.grown) {
                    let at = |cover: &Cover| {
                        let at = cover.compute_bounds(self)?;
                        // Only the square that is visible counts. On a tab the widget is as high as the tab,
                        // and the picture is in the middle of it.
                        let side = at.width().min(at.height());
                        let (x, y) = (at.width() - side, at.height() - side);
                        Some(Rect::new(at.x() + x / 2.0, at.y() + y / 2.0, side, side))
                    };
                    sheet.place_covers(&nodes::all_in(tab.button.upcast_ref()), at);
                }
                any = true;
            }
        }
        drop((open, ahead, leaving));
        if any {
            self.step();
        }
    }

    /// Places the content of a card where it is when the card is open. Returns the frame of the open card.
    fn place_sheet(&self, sheet: &Sheet, from: Origin, manner: &Manner) -> Rect {
        let theme = &manner.theme;
        let px = |n: f64| theme.px(n) as f32;
        let measures = self.measures(sheet.kind, manner);
        // A card that grows out of its box has the tabs along its top, and its heading beside them.
        let on_tabs = sheet.kind == Kind::Card && self.edge() == Edge::Top && !sheet.grown;
        // The content has room for the ring around the keyboard focus itself, so that is taken off here.
        let ring = RING as f32;
        let (pad, below) = (px(16.0), px(14.0) - ring);
        // A card that has grown out of its pill alone covers the pill's place too, and has no heading.
        let above = if on_tabs {
            px(10.0)
        } else if sheet.grown {
            below
        } else {
            px(36.0)
        } - ring;

        let wide = theme.card(sheet.view.width) as f32;
        let most =
            if self.side() { measures.depth - from.boxed.bottom() - measures.gap } else { measures.length };
        let wide = wide.min(most - 2.0 * measures.margin).max(if on_tabs { from.boxed.w } else { 0.0 });
        let inner = wide - 2.0 * pad;
        let high = sheet.body.measure(gtk::Orientation::Vertical, inner as i32).1 as f32;
        let own = if sheet.grown { from.boxed.h } else { 0.0 };
        let high = high.min(card::room(sheet.kind, from.boxed, measures) + own - above - below).max(1.0);
        let frame = card::frame(sheet.kind, from, (wide, above + high + below - own), measures);

        let on_screen = self.turned(frame);
        let tabs = if on_tabs { from.boxed.h } else { 0.0 };
        allocate(&sheet.body, Rect::new(on_screen.x + pad, on_screen.y + tabs + above, inner, high));
        let heading = if on_tabs {
            card::beside_tabs(frame, from.boxed)
        } else {
            Rect::new(on_screen.x, on_screen.y + px(8.0), on_screen.w, px(26.0))
        };
        let room = heading.w - pad - px(10.0);
        sheet.heading.set_visible(!sheet.grown && !sheet.view.name.is_empty() && room > px(40.0));
        if sheet.heading.is_visible() {
            allocate(&sheet.heading, Rect::new(heading.x + pad, heading.y, room, heading.h));
        }
        frame
    }

    /// Sets where the bar gets the pointer: on the bar itself, on what is open, and on the way between them.
    /// Clicks on the rest of the window go through it to what is below. While a card is pinned on any bar,
    /// the whole window gets the pointer.
    fn set_input(&self) {
        let Some(surface) = self.native().and_then(|n| n.surface()) else { return };
        let imp = self.imp();
        if imp.shared.borrow().pinned().is_some() && !imp.away.get() {
            let all = cairo::RectangleInt::new(0, 0, self.width(), self.height());
            return surface.set_input_region(Some(&cairo::Region::create_rectangle(&all)));
        }
        let int = |r: Rect| {
            let r = self.turned(r);
            let (x, y) = (r.x.floor(), r.y.floor());
            cairo::RectangleInt::new(
                x as i32,
                y as i32,
                (r.right() - x).ceil() as i32,
                (r.bottom() - y).ceil() as i32,
            )
        };
        let strip = Rect::new(0.0, 0.0, self.length() as f32, imp.thickness.get() as f32);
        let region = cairo::Region::create_rectangle(&int(strip));
        if let Some(sheet) = imp.open.borrow().as_ref() {
            _ = region.union_rectangle(&int(self.frame(sheet, sheet.to)));
            if let Some(from) = self.from(sheet.at).filter(|_| sheet.kind != Kind::Card) {
                _ = region.union_rectangle(&int(Rect { h: sheet.to.y - from.pill.y, ..from.pill }));
            }
        }
        for more in [imp.more_at.get(), self.fold_at().map(|(_, rect)| rect)].into_iter().flatten() {
            _ = region.union_rectangle(&int(more));
        }
        surface.set_input_region(Some(&region));
    }

    fn times(&self) -> Times {
        self.imp().manner.borrow().as_ref().map(|m| m.times).unwrap_or_default()
    }

    /// Moves everything that is on its way, one step for each frame of the screen.
    fn step(&self) {
        if self.imp().stepping.replace(true) {
            return;
        }
        self.add_tick_callback(|bar, clock| {
            let imp = bar.imp();
            let time = clock.frame_time();
            let takes = imp.manner.borrow().as_ref().map_or(0.0, |m| m.theme.animation as f32);
            let times = bar.times();
            let mut on = false;
            if let Some(sheet) = imp.open.borrow_mut().as_mut() {
                on |= sheet.step(time, takes, times);
            }
            let mut gone = Vec::new();
            for sheet in imp.leaving.borrow_mut().iter_mut() {
                on |= sheet.step(time, takes, times);
            }
            imp.leaving.borrow_mut().retain_mut(|sheet| {
                let stays = !sheet.gone();
                if !stays {
                    gone.push((sheet.body.clone(), sheet.heading.clone()));
                }
                stays
            });
            if !gone.is_empty() {
                gone.iter().for_each(|(body, heading)| {
                    body.unparent();
                    heading.unparent();
                });
                bar.queue_allocate();
            }
            bar.make_room();
            bar.queue_draw();
            if on {
                return glib::ControlFlow::Continue;
            }
            imp.stepping.set(false);
            glib::ControlFlow::Break
        });
    }

    // ── drawing ──

    fn draw(&self, snapshot: &gtk::Snapshot, theme: &Theme) {
        let imp = self.imp();
        let bg = rgba(theme.role("bg"), theme.opacity);
        let radius = theme.sizes.radius as f32;
        let (open, leaving) = (imp.open.borrow(), imp.leaving.borrow());
        let sheets = || leaving.iter().chain(open.as_ref());
        let in_card = |at: (usize, usize)| sheets().any(|s| s.kind == Kind::Card && (s.at.0, s.at.1) == at);
        // A tab that has grown into its card is drawn together with the card.
        let is_card = |at: TabAt| sheets().any(|s| s.grown && s.at == at);
        let rows = imp.rows.borrow();
        let tabs_of = |(r, b): (usize, usize)| {
            let shown = |t: &Tab| t.button.is_visible() && t.button.is_child_visible();
            for (t, tab) in rows[r][b].tabs.iter().enumerate().filter(|(_, tab)| shown(tab)) {
                if !is_card((r, b, t)) {
                    self.snapshot_child(&tab.button, snapshot);
                }
            }
        };
        let boxes = imp.boxes_at.borrow();
        for (at, rect) in boxes.iter().filter(|(at, _)| !in_card(*at)) {
            fill(snapshot, self.turned(*rect), radius, &bg);
            tabs_of(*at);
        }
        self.draw_ends(snapshot, theme, &bg);
        if let Some((_, rect)) = self.fold_at() {
            let (rect, line) = (self.turned(rect), if imp.nav.get().is_some() { "accent" } else { "bgHigh" });
            fill(snapshot, rect, radius, &rgba(theme.role("bg"), 1.0));
            let frame =
                gsk::RoundedRect::from_rect(graphene::Rect::new(rect.x, rect.y, rect.w, rect.h), radius);
            let wide = if imp.nav.get().is_some() { 2.0 } else { 1.0 };
            snapshot.append_border(&frame, &[wide; 4], &[rgba(theme.role(line), 1.0); 4]);
            if let Some((_, widget, _)) = imp.fold.borrow().as_ref() {
                self.snapshot_child(widget, snapshot);
            }
        }
        for sheet in sheets() {
            self.draw_sheet(snapshot, theme, sheet, &bg);
            if sheet.grown {
                // The tab fades out while the card grows. The pictures that both of them have move along with
                // the card.
                let by = self.grown_by(theme, sheet);
                if let Some(tab) = self.tab(sheet.at).filter(|_| by < 1.0) {
                    snapshot.push_opacity(f64::from(1.0 - by));
                    self.snapshot_child(&tab.button, snapshot);
                    snapshot.pop();
                }
                sheet.draw_covers(snapshot);
            }
            if sheet.kind == Kind::Card {
                tabs_of((sheet.at.0, sheet.at.1));
            }
        }
    }

    fn draw_sheet(&self, snapshot: &gtk::Snapshot, theme: &Theme, sheet: &Sheet, bg: &gdk::RGBA) {
        if sheet.now.h < 0.5 || sheet.now.w < 0.5 {
            return;
        }
        let border = rgba(theme.role("border"), 1.0);
        let (round, rounder) = (theme.sizes.radius as f32, theme.sizes.card_radius as f32);
        let now = self.turned(self.frame(sheet, sheet.now));
        let radius = match sheet.kind {
            // The corners get rounder while the card grows.
            Kind::Card => {
                let from = self.origin(sheet).map_or(0.0, |f| f.boxed.h);
                round + (rounder - round) * ((sheet.now.h - from) / 40.0).clamp(0.0, 1.0)
            }
            _ => rounder.min(now.h / 2.0).min(now.w / 2.0),
        };
        let panel = sheet.kind == Kind::Panel;
        if panel {
            snapshot.push_opacity(f64::from(sheet.seen));
        }
        // The corners are square where the bridge to the pill joins the panel.
        let square = match self.bridge(theme, sheet) {
            Some(bridge) if panel => bridge.corners(sheet.now, radius),
            _ => (false, false),
        };
        let corner = |square: bool| if square { 0.0 } else { radius };
        let size = |r: f32| graphene::Size::new(r, r);
        let (near, far) = ((size(corner(square.0)), size(corner(square.1))), (size(radius), size(radius)));
        // A corner beside the other tabs in the box is square. The corners at the far end get round as the
        // card grows past those tabs.
        let (near, far) = match self.from(sheet.at).filter(|_| sheet.grown) {
            Some(from) => {
                let by = self.grown_by(theme, sheet);
                let (first, last) = (from.pill.x <= from.boxed.x, from.pill.right() >= from.boxed.right());
                let side = |end: bool, by: f32| size(if end { radius } else { radius * by });
                ((side(first, 0.0), side(last, 0.0)), (side(first, by), side(last, by)))
            }
            None => (near, far),
        };
        let (top, bottom) = if self.edge() == Edge::Bottom { (far, near) } else { (near, far) };
        let rect = graphene::Rect::new(now.x, now.y, now.w, now.h);
        let frame = gsk::RoundedRect::new(rect, top.0, top.1, bottom.1, bottom.0);
        snapshot.push_rounded_clip(&frame);
        snapshot.append_color(bg, &rect);
        if sheet.grown {
            self.draw_beside(snapshot, theme, sheet);
        }
        snapshot.pop();
        let still =
            sheet.kind == Kind::Card && sheet.now.h <= self.origin(sheet).map_or(0.0, |f| f.boxed.h) + 0.5;
        if !still {
            snapshot.append_border(&frame, &[1.0; 4], &[border; 4]);
        }
        if panel {
            self.draw_bridge(snapshot, theme, sheet, bg, &border);
        }
        snapshot.push_rounded_clip(&frame);
        if !panel {
            snapshot.push_opacity(f64::from(sheet.seen));
        }
        self.snapshot_child(&sheet.body, snapshot);
        if sheet.heading.is_visible() {
            self.snapshot_child(&sheet.heading, snapshot);
        }
        if !panel {
            snapshot.pop();
        }
        snapshot.pop();
        if panel {
            snapshot.pop();
        }
    }

    /// Draws the background of the other tabs in the box, beside the open card. It continues down along the
    /// card and fades into the card's own colour.
    fn draw_beside(&self, snapshot: &gtk::Snapshot, theme: &Theme, sheet: &Sheet) {
        let Some(from) = self.from(sheet.at) else { return };
        let by = f64::from(self.grown_by(theme, sheet)) * theme.opacity;
        let raised = rgba(theme.role("bgRaised"), by);
        let (mut tab, mut fades) = (Rect { y: sheet.now.y, ..from.pill }, sheet.now);
        (fades.y, fades.h) = (tab.y + tab.h, sheet.now.h - tab.h);
        if fades.h <= 0.0 {
            return;
        }
        let sides = [(from.boxed.x, from.pill.x), (from.pill.right(), from.boxed.right())];
        for (start, end) in sides.into_iter().filter(|(start, end)| end > start) {
            for one in [&mut tab, &mut fades] {
                (one.x, one.w) = (start, end - start);
            }
            let flat = self.turned(tab);
            snapshot.append_color(&raised, &graphene::Rect::new(flat.x, flat.y, flat.w, flat.h));
            let down = self.turned(fades);
            let (top, bottom) =
                (graphene::Point::new(0.0, down.y), graphene::Point::new(0.0, down.y + down.h));
            let (near, far) = if self.edge() == Edge::Bottom { (bottom, top) } else { (top, bottom) };
            let stops = [gsk::ColorStop::new(0.0, raised), gsk::ColorStop::new(1.0, raised.with_alpha(0.0))];
            let rect = graphene::Rect::new(down.x, down.y, down.w, down.h);
            snapshot.append_linear_gradient(&rect, &near, &far, &stops);
        }
    }

    fn bridge(&self, theme: &Theme, sheet: &Sheet) -> Option<Bridge> {
        let sizes = &theme.sizes;
        Some(Bridge::new(self.from(sheet.at)?, sheet.now, sizes.radius as f32, sizes.flare as f32))
    }

    fn draw_bridge(
        &self,
        snapshot: &gtk::Snapshot,
        theme: &Theme,
        sheet: &Sheet,
        bg: &gdk::RGBA,
        border: &gdk::RGBA,
    ) {
        let Some(bridge) = self.bridge(theme, sheet) else { return };
        let (shape, line) = bridge.paths();
        snapshot.save();
        if self.edge() == Edge::Bottom {
            snapshot.translate(&graphene::Point::new(0.0, self.height() as f32));
            snapshot.scale(1.0, -1.0);
        }
        if let (Ok(shape), Ok(line)) = (gsk::Path::parse(&shape), gsk::Path::parse(&line)) {
            snapshot.append_fill(&shape, gsk::FillRule::Winding, bg);
            snapshot.append_stroke(&line, &gsk::Stroke::new(1.0), border);
        }
        snapshot.restore();
    }
}

fn stop(slot: &RefCell<Option<glib::SourceId>>) {
    if let Some(id) = slot.take() {
        id.remove();
    }
}

fn allocate(widget: &impl IsA<gtk::Widget>, r: Rect) {
    let at = gsk::Transform::new().translate(&graphene::Point::new(r.x.round(), r.y.round()));
    widget.allocate(r.w.round() as i32, r.h.round() as i32, -1, Some(at));
}

fn fill(snapshot: &gtk::Snapshot, r: Rect, radius: f32, color: &gdk::RGBA) {
    let rect = graphene::Rect::new(r.x, r.y, r.w, r.h);
    snapshot.push_rounded_clip(&gsk::RoundedRect::from_rect(rect, radius));
    snapshot.append_color(color, &rect);
    snapshot.pop();
}
