//! A bar's one widget: the boxes along it with their tabs, and the card or panel that's open. It lays
//! them out, draws what's round them, and knows what the pointer is on.
//!
//! Resting on a tab opens its card for a look, and leaving closes it. A click pins it: it has the
//! keyboard then, and stays until a click elsewhere, Esc, or another on its tab.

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

/// A box: its tabs, in order.
#[derive(Clone)]
pub struct TabBox {
    pub name: String,
    /// It never goes to the second row.
    pub stays: bool,
    pub anchor: bool,
    /// Which way its card grows; none: away from the screen's edge.
    pub grow: Option<Grow>,
    pub tabs: Vec<Tab>,
}

/// The pill of the ⋯ boxes, one at each outer row's inner end: they show when there's a second row.
pub const MORE: &str = "more";

/// Where the boxes and tabs have been put.
#[derive(Default)]
struct Placed {
    tabs: Vec<(TabAt, Rect)>,
    boxes: Vec<((usize, usize), Rect)>,
}

/// How long each tab is, by its row, its box and its place in that; 0: it isn't shown there.
type Lengths = [Vec<Vec<i32>>; 3];

/// How the room is shared: the tabs in the bar, those in the second row, and the bar's length where it scrolls.
struct Shares {
    in_bar: Lengths,
    below: Lengths,
    scrolls: Option<i32>,
}

/// Every box, by its row and its place in that.
fn each_box<T>(rows: &[Vec<T>; 3]) -> impl Iterator<Item = (usize, usize)> + use<T> {
    rows.each_ref()
        .map(Vec::len)
        .into_iter()
        .enumerate()
        .flat_map(|(r, boxes)| (0..boxes).map(move |b| (r, b)))
}

/// How long the boxes are.
fn spans(of: &Lengths, gap: i32) -> [Vec<i32>; 3] {
    of.each_ref().map(|row| row.iter().map(|tabs| span(tabs, gap)).collect())
}

fn in_rows(boxes: &[Vec<i32>; 3]) -> Rows<'_> {
    Rows { start: &boxes[0], center: &boxes[1], end: &boxes[2] }
}

/// The middle row's box that's in the middle of the screen: by its pill that's to be there, else by its own middle.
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

/// The tabs being put in their places.
struct Placing<'a> {
    rail: &'a Rail,
    rows: &'a [Vec<TabBox>; 3],
    /// How thick a pill is, and the gap between a box's tabs.
    thick: i32,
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
            allocate(&tab.button, self.rail.turned(rect(along, *length)));
            let is_first = lengths[..t].iter().all(|l| *l <= 0);
            let is_last = lengths[t + 1..].iter().all(|l| *l <= 0);
            tab.set_ends((is_first, is_last));
            self.placed.tabs.push(((r, b, t), rect(along, *length)));
            along += length + self.gap;
        }
    }

    /// In the same three parts when it fits, else as many lines as it takes. Where it ends.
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

/// A tab by its row, box and place in that.
pub type TabAt = (usize, usize, usize);

/// What all the bars share: only one card is pinned, and while it is the pointer is theirs on every screen. So a
/// click elsewhere closes it, and the window the pointer passes over doesn't take the keyboard from it.
#[derive(Default)]
pub struct Shared {
    all: RefCell<Vec<glib::WeakRef<Rail>>>,
    pinned: RefCell<Option<glib::WeakRef<Rail>>>,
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

    /// (Later: what it calls looks at the bar.)
    fn opened(&self) {
        if let Some(f) = self.on_open.borrow().clone() {
            glib::idle_add_local_once(move || f());
        }
    }

    fn pinned(&self) -> Option<Rail> {
        self.pinned.borrow().as_ref().and_then(glib::WeakRef::upgrade)
    }
}

/// How long the pointer rests on a tab before its card opens, and is away before it closes; how long what's in a card
/// takes to come, and to go. (The frame's time is the theme's.)
#[derive(Debug, Clone, Copy, Default)]
pub struct Times {
    pub opens: Duration,
    pub closes: Duration,
    pub fade_in: Duration,
    pub fade_out: Duration,
}

/// How the cards behave, and what's drawn with.
#[derive(Clone)]
pub struct Manner {
    pub theme: Rc<Theme>,
    /// Hovering opens them.
    pub hover: bool,
    /// The keyboard: its keys, whether moving on the bar opens the cards, and where it starts.
    pub keys: Rc<Keys>,
    pub times: Times,
    pub keyboard_peek: bool,
    pub start: String,
    pub screen_name: String,
    /// What gives way when there's too little room, and whether there's a second row for it (else it scrolls).
    pub give: Vec<String>,
    pub second_row: bool,
    /// The screen: how far a card may reach, along the bar and away from it.
    pub screen: (i32, i32),
}

type Tell = RefCell<Option<Box<dyn Fn(bool)>>>;

pub(crate) mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Rail {
        /// Its start, centre and end.
        pub rows: RefCell<[Vec<TabBox>; 3]>,
        pub manner: RefCell<Option<Manner>>,
        pub edge: Cell<Option<Edge>>,
        pub thickness: Cell<i32>,
        /// Where each shown tab and box is, as on a bar along the top.
        pub tabs_at: RefCell<Vec<(TabAt, Rect)>>,
        pub boxes_at: RefCell<Vec<((usize, usize), Rect)>>,
        /// What's open, what's closing, and what's built for the tab the pointer is on.
        pub open: RefCell<Option<Sheet>>,
        /// The card that's open is to be made anew once it's let go.
        pub waits: Cell<bool>,
        pub leaving: RefCell<Vec<Sheet>>,
        pub ahead: RefCell<Option<Sheet>>,
        pub on: Cell<Option<TabAt>>,
        pub pointer: Cell<Option<(f32, f32)>>,
        /// Closed under the pointer: it stays so until that has been elsewhere.
        pub held: Cell<bool>,
        /// [`super::Rail::away`].
        pub away: Cell<bool>,
        /// The keyboard is on the bar: on this tab, or in its card. And where it was last.
        pub nav: Cell<Option<TabAt>>,
        /// The keyboard has been moved about in the open card.
        pub walked: Cell<bool>,
        /// The part of a tab that's pressed, with a click of its own.
        pub pressed: RefCell<Option<(TabAt, String)>>,
        pub last: Cell<Option<TabAt>>,
        /// A card that's only hovered has the keyboard, in its field.
        pub typing: Cell<bool>,
        /// It has the keyboard, as far as the others know.
        pub holding: Cell<bool>,
        /// How many steps have given way, the boxes in the second row, where that is, and what keeps it open.
        pub taken: Cell<usize>,
        pub moved: RefCell<Vec<(usize, usize)>>,
        pub more_at: Cell<Option<Rect>>,
        pub more_pinned: Cell<bool>,
        pub more_held: Cell<bool>,
        pub more_closing: RefCell<Option<glib::SourceId>>,
        /// How far the bar is scrolled, and how far it can be.
        pub scroll: Cell<(f32, f32)>,
        /// A side bar's: the pill that's folded out over the screen, and how far.
        pub fold: RefCell<Option<(TabAt, gtk::Widget, f32)>>,
        pub opening: RefCell<Option<glib::SourceId>>,
        pub closing: RefCell<Option<glib::SourceId>>,
        pub stepping: Cell<bool>,
        pub shared: RefCell<Rc<Shared>>,
        pub on_pinned: Tell,
        /// The tabs there's no room for now, by pill and instance, and who's told when it's others.
        pub hidden: RefCell<BTreeSet<(String, String)>>,
        pub on_hidden: RefCell<Option<Rc<dyn Fn()>>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Rail {
        const NAME: &'static str = "OstrobarRail";
        type Type = super::Rail;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Rail {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().listen();
        }
        fn dispose(&self) {
            self.obj().clear();
            self.obj().hold();
        }
    }

    impl WidgetImpl for Rail {
        // (the window says how big it is)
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

        /// Tab goes round in a pinned card: the tabs on the bar aren't a part of it.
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
    pub struct Rail(ObjectSubclass<imp::Rail>) @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Rail {
    pub fn new(edge: Edge, shared: Rc<Shared>) -> Self {
        let rail: Self = glib::Object::new();
        rail.imp().edge.set(Some(edge));
        shared.all.borrow_mut().retain(|r| r.upgrade().is_some());
        shared.all.borrow_mut().push(rail.downgrade());
        rail.imp().shared.replace(shared);
        rail
    }

    pub fn connect_pinned(&self, f: impl Fn(bool) + 'static) {
        self.imp().on_pinned.replace(Some(Box::new(f)));
    }

    /// `f` is called when other tabs than before are hidden for room.
    pub fn connect_hidden(&self, f: impl Fn() + 'static) {
        self.imp().on_hidden.replace(Some(Rc::new(f)));
    }

    /// Whether an instance has a tab here that isn't hidden for room.
    pub fn shows(&self, pill: &str, instance: &str) -> bool {
        let hidden = self.imp().hidden.borrow().iter().any(|(p, i)| p == pill && i == instance);
        let mut there = false;
        self.for_tabs(|tab| there |= tab.pill == pill && tab.instance == instance);
        there && !hidden
    }

    /// The bar as it's to be. What's open stays, if its pill does, and so does the keyboard's place: it may well be
    /// what's in that card that changed the bar.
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
                    let rail = self.downgrade();
                    tab.button.connect_clicked(move |_| {
                        if let Some(rail) = rail.upgrade() {
                            rail.clicked((r, b, t));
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

    /// Puts the card that was open back on its pill's new tab: itself, or made anew when it's to look another way.
    /// One the pointer has hold of something in waits for that: until then its text has the old colours.
    fn open_again(&self, at: TabAt, mut sheet: Sheet) {
        let Some(tab) = self.tab(at) else { return sheet.take_out() };
        let cards = tab.cards.borrow().clone();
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
        let rail = self.downgrade();
        glib::timeout_add_local(RESTED, move || {
            let Some(rail) = rail.upgrade() else { return glib::ControlFlow::Break };
            if rail.imp().open.borrow().as_ref().is_some_and(Sheet::is_held) {
                return glib::ControlFlow::Continue;
            }
            rail.imp().waits.set(false);
            let open = rail.imp().open.take();
            if let Some(sheet) = open {
                rail.open_again(sheet.at, sheet);
                rail.queue_resize();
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

    /// A pill's cards have changed: so does the one that's open.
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
            let cards = tab.cards.borrow();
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

    /// How it's set now, and how thick: to set it again with other rows.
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

    /// Another window asks the user for something (the keyring's): what's open here stays, without the keyboard, and
    /// with the pointer only where it is.
    pub fn away(&self) -> bool {
        self.imp().away.get()
    }

    pub fn set_away(&self, away: bool) {
        self.imp().away.set(away);
        self.set_input();
    }

    /// The compositor has given the keyboard back to a window by itself since then.
    pub fn given_back(&self, since: Instant) -> bool {
        self.imp().shared.borrow().given_back.since(since)
    }

    /// Something's pinned on another bar.
    fn blocked(&self) -> bool {
        self.imp().shared.borrow().pinned().is_some_and(|other| other != *self)
    }

    /// It's pinned, or driven by the keyboard: that's here then, and so is the pointer.
    pub fn holds(&self) -> bool {
        self.imp().nav.get().is_some() || self.pinned()
    }

    /// What's hovered has a field that's ready: the keyboard is there, but nothing's kept open for it.
    pub fn is_typing(&self) -> bool {
        let ready = |sheet: &Sheet| sheet.part == Part::Peek && sheet.is_ready();
        !self.holds() && self.imp().open.borrow().as_ref().is_some_and(ready)
    }

    /// The keyboard is to be here.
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

    /// Tells the others when that changes.
    pub fn hold(&self) {
        let holds = self.holds();
        if self.imp().holding.replace(holds) != holds {
            self.hold_is(holds);
        }
    }

    /// The bars of this screen, in the order of F6.
    pub fn beside(&self) -> Vec<Self> {
        let name = |rail: &Self| rail.imp().manner.borrow().as_ref().map(|m| m.screen_name.clone());
        let shared = self.imp().shared.borrow();
        let mut all: Vec<_> = shared.all.borrow().iter().filter_map(glib::WeakRef::upgrade).collect();
        all.retain(|rail| name(rail) == name(self) && rail.root().is_some());
        all.sort_by_key(|rail| match rail.edge() {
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
        for rail in shared.all.borrow().iter().filter_map(glib::WeakRef::upgrade) {
            rail.set_input();
        }
        if let Some(f) = self.imp().on_pinned.borrow().as_ref() {
            f(pinned);
        }
    }

    fn clicked(&self, at: TabAt) {
        // (with the mouse: the keyboard drives it no more)
        self.imp().nav.set(None);
        let Some(tab) = self.tab(at) else { return };
        if tab.pill == MORE {
            self.imp().more_pinned.set(!self.imp().more_pinned.get());
            self.hold();
            return self.queue_allocate();
        }
        let shown = self.imp().open.borrow().as_ref().is_some_and(|s| s.at == at && s.part == Part::Full);
        if let Some(action) = tab.press() {
            // (its own: what it does is the pill's, its card only a look)
            if self.imp().open.borrow().as_ref().is_some_and(|s| s.at == at) {
                self.close_by(true);
            }
            tab.tell(Use::Action(action, None));
        } else if shown {
            self.close_by(true);
        } else if tab.cards.borrow().view(Part::Full).is_some() {
            self.open(at, Part::Full);
        } else {
            tab.tell(Use::Click(PointerButton::Left));
        }
        self.hold();
    }

    fn sheet(&self, at: TabAt, part: Part) -> Option<Sheet> {
        let tab = self.tab(at)?;
        let manner = self.imp().manner.borrow().clone()?;
        let cards = tab.cards.borrow().clone();
        let view = cards.view(part)?.clone();
        let kind = self.kind(&cards, &view);
        let grown =
            kind == Kind::Card && cards.opens_as.unwrap_or(view.style) == Style::Grown && self.is_at_end(at);
        let says = tab.says.clone();
        let tips = manner.keys.tips(&tab.pill, tab.keys.as_ref());
        let (rail, laid) = (self.downgrade(), tab.clone());
        let used = move |action: &str, value: Option<Value>| {
            // (Enter in an empty one isn't typing)
            let typed = matches!(&value, Some(Value::Text(text)) if !text.is_empty());
            tab.tell(Use::Action(action.into(), value));
            // (typed in what's only hovered: now it's in use. After the pill has been told, as that waits too)
            if typed && let Some(rail) = rail.upgrade().filter(Rail::is_typing) {
                glib::idle_add_local_once(move || {
                    if rail.is_typing() {
                        rail.open(at, Part::Full);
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

    /// Builds what the pointer is about to open, while it rests.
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
            && self.tab(at).is_some_and(|t| t.cards.borrow().peek.is_some())
    }

    pub fn open(&self, at: TabAt, part: Part) {
        let imp = self.imp();
        self.wait_no_more();
        let Some(tab) = self.tab(at) else { return };
        // pinned as it is: the same view, only kept
        let mut goes_on = None;
        let same = {
            let mut open = imp.open.borrow_mut();
            let view = tab.cards.borrow().view(part).cloned();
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
                let fits = s.at == at && Some(&s.view) == tab.cards.borrow().view(part);
                if !fits {
                    s.take_out();
                }
                fits
            });
            let Some(mut sheet) = ahead.or_else(|| self.sheet(at, part)) else { return };
            sheet.part = part;
            if let Some(mut old) = imp.open.take() {
                // in the same box the frame goes on from where it is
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
        // (one pinned elsewhere is closed first)
        self.hold();
        tab.tell(Use::Opened(part, self.rows()));
        self.opened();
        self.heed();
        let typing = self.is_typing();
        if let Some(sheet) = imp.open.borrow().as_ref().filter(|_| part == Part::Full || typing) {
            sheet.focus(imp.nav.get().is_some());
            // (a text that's there already is gone on with, not written over)
            match goes_on {
                Some((field, at)) => sheet.go_on_in(&field, at),
                None if sheet.is_ready() => sheet.go_on_at(-1),
                None => {}
            }
        }
        self.queue_allocate();
        self.step();
    }

    /// A pill opens its own card. False: it isn't on this bar, or has none.
    pub fn open_for(&self, pill: &str, place: &Place, part: Part) -> bool {
        let at = self.imp().tabs_at.borrow().iter().map(|(at, _)| *at).find(|at| {
            self.tab(*at).is_some_and(|t| t.at(pill, place) && t.cards.borrow().view(part).is_some())
        });
        // (a look at it doesn't take the place of one that's pinned)
        if let Some(at) = at.filter(|_| part == Part::Full || !self.pinned() && !self.blocked()) {
            self.open(at, part);
        }
        at.is_some()
    }

    /// `away`: the keyboard goes too.
    pub fn close_for(&self, pill: &str, place: &Place, away: bool) {
        let open = self.imp().open.borrow().as_ref().map(|s| s.at);
        if open.and_then(|at| self.tab(at)).is_some_and(|t| t.at(pill, place)) {
            // (one that's only hovered doesn't open again under a pointer that stays)
            self.imp().held.set(self.imp().pointer.get().is_some());
            if away { self.leave() } else { self.close() }
        }
    }

    /// Said by a screen reader, while the pill's card is open.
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

    /// Where a pill's popups go, this big: as on a bar along the top. None: it has no tab here.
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

    /// How many rows of text a panel has room for.
    fn rows(&self) -> u16 {
        let manner = self.imp().manner.borrow();
        let Some(manner) = manner.as_ref() else { return 0 };
        let measures = self.measures(Kind::Panel, manner);
        let bar = Rect::new(0.0, 0.0, 0.0, manner.theme.sizes.bar_height as f32);
        // (its heading, and the room below)
        let high = card::room(Kind::Panel, bar, measures) - manner.theme.px(50.0) as f32;
        (high / manner.theme.px(ROW) as f32).max(0.0) as u16
    }

    /// Each shown pill: where it is on the window, and whether its card is open (`peek`, `full`).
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
            // (back on its tab, when the keyboard came from there)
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

    /// The tab whose card is open, and those along the same card.
    fn mark_tabs(&self) {
        let open = self.imp().open.borrow().as_ref().map(|s| (s.at, s.kind, s.grown));
        // (one that has grown into its card lies under it: what's clicked there is the card)
        let is_card = open.filter(|open| open.2).map(|open| open.0);
        let open = open.filter(|open| !open.2).map(|(at, kind, _)| (at, kind));
        for (r, row) in self.imp().rows.borrow().iter().enumerate() {
            for (b, one) in row.iter().enumerate() {
                for (t, tab) in one.tabs.iter().enumerate() {
                    let on = open.is_some_and(|(at, _)| at == (r, b, t));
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
            #[weak(rename_to = rail)]
            self,
            move |_, x, y| rail.pointer(Some((x, y)))
        ));
        motion.connect_motion(glib::clone!(
            #[weak(rename_to = rail)]
            self,
            move |_, x, y| rail.pointer(Some((x, y)))
        ));
        motion.connect_leave(glib::clone!(
            #[weak(rename_to = rail)]
            self,
            move |_| rail.pointer(None)
        ));
        self.add_controller(motion);

        // a field used on a card that's only hovered: it's pinned, so it stays while it's in use
        let press = gtk::GestureClick::new();
        press.set_propagation_phase(gtk::PropagationPhase::Capture);
        press.connect_pressed(glib::clone!(
            #[weak(rename_to = rail)]
            self,
            move |press, _, x, y| {
                let part = rail.part_under();
                if part.is_some() {
                    // (before the tab gets it)
                    press.set_state(gtk::EventSequenceState::Claimed);
                }
                rail.imp().pressed.replace(part);
                rail.pressed(x, y);
            }
        ));
        press.connect_released(glib::clone!(
            #[weak(rename_to = rail)]
            self,
            move |_, _, _, _| {
                let part = rail.imp().pressed.take();
                if let Some((at, action)) = part.filter(|part| rail.part_under().as_ref() == Some(part))
                    && let Some(tab) = rail.tab(at)
                {
                    tab.tell(Use::Action(action, None));
                }
            }
        ));
        self.add_controller(press);

        // a bar that's longer than its screen: the wheel goes along it
        let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
        wheel.connect_scroll(glib::clone!(
            #[weak(rename_to = rail)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, x, y| {
                let imp = rail.imp();
                let on_bar = imp.pointer.get().is_some_and(|(_, y)| y < imp.thickness.get() as f32);
                if !on_bar || imp.scroll.get().1 < 0.5 {
                    return glib::Propagation::Proceed;
                }
                rail.scroll_by((x + y) as f32 * 60.0);
                glib::Propagation::Stop
            }
        ));
        self.add_controller(wheel);

        // the card's empty space: as a click on its tab
        let click = gtk::GestureClick::new();
        click.connect_released(glib::clone!(
            #[weak(rename_to = rail)]
            self,
            move |_, _, x, y| {
                let at = rail.imp().open.borrow().as_ref().map(|s| (s.at, rail.frame(s, s.now)));
                let (x, y) = rail.straight((x, y));
                if let Some((on, _)) = rail.fold_at().filter(|(_, rect)| rect.has(x, y)) {
                    return rail.clicked(on);
                }
                if let Some((at, frame)) = at
                    && frame.has(x, y)
                    && rail.tab_under(x, y).is_none_or(|tab| tab == at)
                {
                    rail.clicked(at);
                }
            }
        ));
        self.add_controller(click);

        // a card grown out of its pill is that pill still: the middle button does there what it does on the tab
        let middle = gtk::GestureClick::builder().button(gdk::BUTTON_MIDDLE).build();
        middle.connect_released(glib::clone!(
            #[weak(rename_to = rail)]
            self,
            move |_, _, x, y| {
                let (x, y) = rail.straight((x, y));
                let on =
                    rail.imp().open.borrow().as_ref().filter(|s| s.grown && s.now.has(x, y)).map(|s| s.at);
                if let Some(tab) = on.and_then(|at| rail.tab(at)) {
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
                // (a pill with a full view has its fields there)
                if self.tab(at).is_some_and(|t| t.cards.borrow().full.is_none()) {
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
            self.later(&imp.closing, self.times().closes, |rail| {
                rail.imp().closing.take();
                rail.close();
            });
        }
        // (folded out, it opens from the part over the screen: the tab itself only folds it out)
        let past = at.is_some_and(|(_, y)| y >= imp.thickness.get() as f32);
        let opens = past || imp.fold.borrow().is_none();
        match on.filter(|on| opens && self.may_peek(*on)) {
            Some(on) if came || imp.opening.borrow().is_none() => {
                stop(&imp.opening);
                self.later(&imp.opening, self.times().opens, move |rail| {
                    rail.imp().opening.take();
                    if rail.may_peek(on) {
                        rail.open(on, Part::Peek);
                    }
                });
            }
            Some(_) => {}
            None => stop(&imp.opening),
        }
    }

    fn later(&self, slot: &RefCell<Option<glib::SourceId>>, wait: Duration, f: impl FnOnce(&Self) + 'static) {
        let rail = self.downgrade();
        slot.replace(Some(glib::timeout_add_local_once(wait, move || {
            if let Some(rail) = rail.upgrade() {
                f(&rail);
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
        // (a card lies over the tabs that aren't its own)
        let open = self.imp().open.borrow();
        let over = open.as_ref().filter(|s| s.kind == Kind::Card && s.to.has(x, y));
        let seen = |at: TabAt| {
            over.is_none_or(|s| if s.grown { at == s.at } else { (at.0, at.1) == (s.at.0, s.at.1) })
        };
        self.imp().tabs_at.borrow().iter().find(|(at, r)| r.has(x, y) && seen(*at)).map(|(at, _)| *at)
    }

    /// The part of a tab with a click of its own that the pointer is on, and its action.
    fn part_under(&self) -> Option<(TabAt, String)> {
        let (x, y) = self.imp().pointer.get()?;
        let at = self.tab_under(x, y)?;
        let on = self.turned(Rect::new(x, y, 0.0, 0.0));
        let under = self.pick(on.x.into(), on.y.into(), gtk::PickFlags::DEFAULT);
        let part =
            std::iter::successors(under, gtk::prelude::WidgetExt::parent).find(|w| w.has_css_class(PART))?;
        Some((at, part.widget_name().into()))
    }

    /// On the open card, or on the way to it.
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
        // a pill is the bar's thickness less the theme's room round it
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

        let mut placing = Placing { rail: self, rows: &rows, thick, gap, placed: Placed::default() };
        for (r, b) in each_box(&in_bar) {
            placing.put((r, b), &in_bar[r][b], at[r][b] - scroll as i32, edge);
        }
        // (from the bar on, so there's no gap to cross)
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

    /// What gives way, and how long each tab is then. Those that are short for it are told, and what's moved is kept.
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

    /// Only those that aren't shown: hidden even for a moment, one loses the keyboard, or a click on its way.
    fn hide_the_rest(&self, rows: &[Vec<TabBox>; 3], shown: &[(TabAt, Rect)]) {
        let mut hidden = BTreeSet::new();
        for (r, b) in each_box(rows) {
            for (t, tab) in rows[r][b].tabs.iter().enumerate() {
                if !shown.iter().any(|(at, _)| *at == (r, b, t)) {
                    tab.button.set_child_visible(false);
                    // (one with nothing to show isn't hidden: it may be waiting for what it's to show)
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
            // (not while the tabs are being placed)
            glib::idle_add_local_once(move || tell());
        }
    }

    // ── the second row ──

    /// It's open while ⋯ is clicked, the pointer is on it or on ⋯, the keyboard drives the bar, or a card of
    /// it is open.
    fn more_is_open(&self) -> bool {
        let imp = self.imp();
        let its = |at: TabAt| imp.moved.borrow().contains(&(at.0, at.1));
        imp.more_pinned.get()
            || imp.more_held.get()
            || imp.nav.get().is_some()
            || imp.open.borrow().as_ref().is_some_and(|s| its(s.at))
    }

    /// The pointer on ⋯ opens it, and on it keeps it. Away from both it closes in a moment.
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
            self.later(&imp.more_closing, self.times().closes, |rail| {
                rail.imp().more_closing.take();
                rail.imp().more_held.set(false);
                rail.queue_allocate();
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

    /// Scrolls a tab into sight.
    pub fn scroll_to(&self, at: TabAt) {
        let rect = self.imp().tabs_at.borrow().iter().find(|(t, _)| *t == at).map(|(_, r)| *r);
        let ends = self.imp().manner.borrow().as_ref().map_or(0.0, |m| m.theme.px(24.0) as f32);
        if let Some(rect) = rect.filter(|r| r.y < self.imp().thickness.get() as f32) {
            let over = rect.right() - (self.length() as f32 - ends);
            self.scroll_by(if rect.x < ends { rect.x - ends } else { over.max(0.0) });
        }
    }

    /// ‹ › where there's more that way.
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

    /// Over the screen, as it would be on a top bar, its text too. Its place on the bar stays as it is.
    pub fn fold_out(&self, at: TabAt) {
        let imp = self.imp();
        if !self.side() || imp.open.borrow().as_ref().is_some_and(|s| s.at == at) {
            return;
        }
        let Some(content) = self.tab(at).filter(|t| t.pill != MORE).and_then(|t| t.unfolded()) else {
            return;
        };
        // (its tab says it already)
        content.update_state(&[gtk::accessible::State::Hidden(true)]);
        // (the pointer is the bar's here, never on the content: that may go while it's on it)
        content.set_can_target(false);
        // (so it's pointed at as long as it's there)
        content.add_css_class("lit");
        content.set_parent(self);
        let inset = imp.manner.borrow().as_ref().map_or(0, |m| m.theme.tab_inset());
        let long = (content.measure(gtk::Orientation::Horizontal, -1).1 + 2 * inset) as f32;
        let thick = imp.tabs_at.borrow().iter().find(|(t, _)| *t == at).map_or(0.0, |(_, r)| r.h);
        // nothing more to say than its tab does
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

    /// The pill that's folded out, and where: from the bar's edge over the screen.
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

    /// Its pill is at the end of its box that a card grows away from: nothing's beside it there.
    fn is_at_end(&self, at: TabAt) -> bool {
        let tabs = self.imp().tabs_at.borrow();
        let mut its = tabs.iter().map(|(t, _)| *t).filter(|t| (t.0, t.1) == (at.0, at.1));
        match self.from(at).map(|from| from.grow) {
            Some(Grow::Right) => its.next_back() == Some(at),
            Some(Grow::Left) => its.next() == Some(at),
            _ => false,
        }
    }

    /// Where an open card comes from: one grown out of its pill has that for its box.
    fn origin(&self, sheet: &Sheet) -> Option<Origin> {
        let from = self.from(sheet.at)?;
        Some(if sheet.grown { Origin { boxed: from.pill, ..from } } else { from })
    }

    /// A card's frame: one grown out of its pill takes in the box's other tabs, and what's under them.
    fn frame(&self, sheet: &Sheet, at: Rect) -> Rect {
        match self.from(sheet.at).filter(|_| sheet.grown) {
            Some(Origin { boxed, .. }) => {
                let x = at.x.min(boxed.x);
                Rect { x, w: at.right().max(boxed.right()) - x, ..at }
            }
            None => at,
        }
    }

    /// Bars on the tabs beside a card that has grown out of another use the room there.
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

    /// How far a grown card has come from being its pill: 0 to 1.
    fn grown_by(&self, theme: &Theme, sheet: &Sheet) -> f32 {
        let closed = self.from(sheet.at).map_or(0.0, |from| from.pill.h);
        ((sheet.now.h - closed) / theme.px(24.0) as f32).clamp(0.0, 1.0)
    }

    /// Where a tab's card comes from.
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
                        // (the square that's seen of it: on a tab it's as high as the tab)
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

    /// Lays out what's in it, at its final place, and gives its open frame.
    fn place_sheet(&self, sheet: &Sheet, from: Origin, manner: &Manner) -> Rect {
        let theme = &manner.theme;
        let px = |n: f64| theme.px(n) as f32;
        let measures = self.measures(sheet.kind, manner);
        // along the top of a card grown out of its box are the tabs, and its heading beside them
        let on_tabs = sheet.kind == Kind::Card && self.edge() == Edge::Top && !sheet.grown;
        // (the room for the ring is in what's in it)
        let ring = RING as f32;
        let (pad, below) = (px(16.0), px(14.0) - ring);
        // (grown out of its pill it has that's place too, and no heading)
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

    /// Where the pointer is the bar's: the bar itself, and what's open with the way to it. The rest of the
    /// window clicks through, while nothing's pinned.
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

    /// Moves what's on its way, a step for each frame.
    fn step(&self) {
        if self.imp().stepping.replace(true) {
            return;
        }
        self.add_tick_callback(|rail, clock| {
            let imp = rail.imp();
            let time = clock.frame_time();
            let takes = imp.manner.borrow().as_ref().map_or(0.0, |m| m.theme.animation as f32);
            let times = rail.times();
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
                rail.queue_allocate();
            }
            rail.make_room();
            rail.queue_draw();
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
        // (a pill that's a card now is drawn with that)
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
                // (its tab goes as it grows, and what it has of the tab's goes along)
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
            // (its corners get rounder as it grows)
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
        // (square where the bridge meets it)
        let square = match self.bridge(theme, sheet) {
            Some(bridge) if panel => bridge.corners(sheet.now, radius),
            _ => (false, false),
        };
        let corner = |square: bool| if square { 0.0 } else { radius };
        let size = |r: f32| graphene::Size::new(r, r);
        let (near, far) = ((size(corner(square.0)), size(corner(square.1))), (size(radius), size(radius)));
        // (beside the box's other tabs: square towards them, and round again where it goes on past them)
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

    /// The colour the other tabs have in an open card, running on down it and out into the card's own.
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
