//! A bar's one widget: the boxes along it with their tabs, and the card or panel that's open. It lays
//! them out, draws what's round them, and knows what the pointer is on.
//!
//! Resting on a tab opens its card for a look, and leaving closes it. A click pins it: it has the
//! keyboard then, and stays until a click elsewhere, Esc, or another on its tab.

use crate::{
    elements::Kit,
    sheet::Sheet,
    style::rgba,
    tab::{Tab, Use},
};
use gtk::{cairo, gdk, glib, graphene, gsk, prelude::*, subclass::prelude::*};
use gtk4 as gtk;
use ostrobar_core::{
    card::{self, Bridge, Grow, Kind, Measures, Origin, Rect},
    keys::Keys,
    layout::Edge,
    place::{Anchor, Room, Rows, places, span},
    theme::Theme,
};
use ostrobar_protocol::{
    message::{PointerButton, Value},
    view::{Part, Style},
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

/// How long the pointer rests on a tab before its card opens, and is away before it closes.
const OPENS: Duration = Duration::from_millis(180);
const CLOSES: Duration = Duration::from_millis(400);

/// A box: its tabs, in order.
#[derive(Clone)]
pub struct TabBox {
    pub anchor: bool,
    /// Which way its card grows; none: away from the screen's edge.
    pub grow: Option<Grow>,
    pub tabs: Vec<Tab>,
}

/// A tab by its row, box and place in that.
pub type TabAt = (usize, usize, usize);

/// What all the bars share: only one card is pinned, and while it is the pointer is theirs on every screen. So a
/// click elsewhere closes it, and the window the pointer passes over doesn't take the keyboard from it.
#[derive(Default)]
pub struct Shared {
    all: RefCell<Vec<glib::WeakRef<Rail>>>,
    pinned: RefCell<Option<glib::WeakRef<Rail>>>,
}

impl Shared {
    fn pinned(&self) -> Option<Rail> {
        self.pinned.borrow().as_ref().and_then(glib::WeakRef::upgrade)
    }
}

/// How the cards behave, and what's drawn with.
#[derive(Clone)]
pub struct Manner {
    pub theme: Rc<Theme>,
    /// Hovering opens them.
    pub hover: bool,
    pub twelve: bool,
    /// The keyboard: its keys, whether moving on the bar opens the cards, and where it starts.
    pub keys: Rc<Keys>,
    pub keyboard_peek: bool,
    pub start: String,
    pub screen_name: String,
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
        pub leaving: RefCell<Vec<Sheet>>,
        pub ahead: RefCell<Option<Sheet>>,
        pub on: Cell<Option<TabAt>>,
        pub pointer: Cell<Option<(f32, f32)>>,
        /// Closed under the pointer: it stays so until that has been elsewhere.
        pub held: Cell<bool>,
        /// The keyboard is on the bar: on this tab, or in its card. And where it was last.
        pub nav: Cell<Option<TabAt>>,
        pub last: Cell<Option<TabAt>>,
        /// It has the keyboard, as far as the others know.
        pub holding: Cell<bool>,
        pub opening: RefCell<Option<glib::SourceId>>,
        pub closing: RefCell<Option<glib::SourceId>>,
        pub stepping: Cell<bool>,
        pub shared: RefCell<Rc<Shared>>,
        pub on_pinned: Tell,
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
        }
    }

    impl WidgetImpl for Rail {
        // (the window says how big it is)
        fn measure(&self, _: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            (1, 1, -1, -1)
        }

        fn size_allocate(&self, _: i32, _: i32, _: i32) {
            let Some(manner) = self.manner.borrow().clone() else { return };
            self.obj().place_tabs(&manner.theme);
            self.obj().place_sheets(&manner);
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

    pub fn set(&self, rows: [Vec<TabBox>; 3], manner: Manner, thickness: i32) {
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
        let imp = self.imp();
        imp.rows.replace(rows);
        imp.manner.replace(Some(manner));
        imp.thickness.set(thickness);
        self.queue_resize();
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

    pub fn tab(&self, (r, b, t): TabAt) -> Option<Tab> {
        Some(self.imp().rows.borrow().get(r)?.get(b)?.tabs.get(t)?.clone())
    }

    fn clear(&self) {
        let imp = self.imp();
        self.wait_no_more();
        if let Some(sheet) = imp.open.take() {
            if let Some(tab) = self.tab(sheet.at) {
                tab.tell(Use::Closed);
            }
            sheet.take_out();
        }
        imp.nav.set(None);
        self.hold();
        imp.ahead.take().iter().for_each(Sheet::take_out);
        imp.leaving.take().iter().for_each(Sheet::take_out);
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

    /// Something's pinned on another bar.
    fn blocked(&self) -> bool {
        self.imp().shared.borrow().pinned().is_some_and(|other| other != *self)
    }

    /// It's pinned, or driven by the keyboard: that's here then, and so is the pointer.
    pub fn holds(&self) -> bool {
        self.imp().nav.get().is_some() || self.pinned()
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
        let shown = self.imp().open.borrow().as_ref().is_some_and(|s| s.at == at && s.part == Part::Full);
        if shown {
            self.close();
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
        let kind = match cards.opens_as.unwrap_or(view.style) {
            _ if self.side() => Kind::Beside,
            Style::Card => Kind::Card,
            Style::Panel => Kind::Panel,
        };
        let used = move |action: &str, value: Option<Value>| tab.tell(Use::Action(action.into(), value));
        let kit = Kit { theme: manner.theme, twelve: manner.twelve, used: Box::new(used) };
        Some(Sheet::new(self, at, part, kind, view, Rc::new(kit)))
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
            && open.is_none_or(|(o, part)| o != at && part != Part::Full)
            && self.tab(at).is_some_and(|t| t.cards.borrow().peek.is_some())
    }

    pub fn open(&self, at: TabAt, part: Part) {
        let imp = self.imp();
        self.wait_no_more();
        let Some(tab) = self.tab(at) else { return };
        // pinned as it is: the same view, only kept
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
                let follows = (old.at.0, old.at.1, old.kind) == (at.0, at.1, sheet.kind)
                    && (sheet.kind == Kind::Card || old.at == at);
                if old.at != at
                    && let Some(tab) = self.tab(old.at)
                {
                    tab.tell(Use::Closed);
                }
                if follows {
                    sheet.from(old.now);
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
        self.mark_tabs();
        // (one pinned elsewhere is closed first)
        self.hold();
        tab.tell(Use::Opened(part));
        if let Some(sheet) = imp.open.borrow().as_ref().filter(|_| part == Part::Full) {
            sheet.focus(imp.nav.get().is_some());
        }
        self.queue_allocate();
        self.step();
    }

    /// A pill opens its own card. False: it isn't on this bar, or has none.
    pub fn open_for(&self, pill: &str, instance: &str, part: Part) -> bool {
        let at = self.imp().tabs_at.borrow().iter().map(|(at, _)| *at).find(|at| {
            self.tab(*at).is_some_and(|t| {
                t.pill == pill && t.instance == instance && t.cards.borrow().view(part).is_some()
            })
        });
        // (a look at it doesn't take the place of one that's pinned)
        if let Some(at) = at.filter(|_| part == Part::Full || !self.pinned() && !self.blocked()) {
            self.open(at, part);
        }
        at.is_some()
    }

    pub fn close_for(&self, pill: &str, instance: &str) {
        let open = self.imp().open.borrow().as_ref().map(|s| s.at);
        if open.and_then(|at| self.tab(at)).is_some_and(|t| t.pill == pill && t.instance == instance) {
            self.close();
        }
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
        let imp = self.imp();
        self.wait_no_more();
        let pinned = self.pinned();
        let Some(mut sheet) = imp.open.take() else { return };
        if let Some(tab) = self.tab(sheet.at) {
            tab.tell(Use::Closed);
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
        sheet.close();
        imp.leaving.borrow_mut().push(sheet);
        self.hold();
        self.mark_tabs();
        self.queue_allocate();
        self.step();
    }

    /// The tab whose card is open, and those along the same card.
    fn mark_tabs(&self) {
        let open = self.imp().open.borrow().as_ref().map(|s| (s.at, s.kind));
        for (r, row) in self.imp().rows.borrow().iter().enumerate() {
            for (b, one) in row.iter().enumerate() {
                for (t, tab) in one.tabs.iter().enumerate() {
                    let on = open.is_some_and(|(at, _)| at == (r, b, t));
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
            move |_, _, x, y| rail.pressed(x, y)
        ));
        self.add_controller(press);

        // the card's empty space: as a click on its tab
        let click = gtk::GestureClick::new();
        click.connect_released(glib::clone!(
            #[weak(rename_to = rail)]
            self,
            move |_, _, x, y| {
                let at = rail.imp().open.borrow().as_ref().map(|s| (s.at, s.now));
                let (x, y) = rail.straight((x, y));
                if let Some((at, frame)) = at
                    && frame.has(x, y)
                    && rail.tab_under(x, y).is_none()
                {
                    rail.clicked(at);
                }
            }
        ));
        self.add_controller(click);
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
        }
        let open = imp.open.borrow().as_ref().map(|s| (s.at, s.part));
        if self.holds() {
            return self.wait_no_more();
        }
        let within =
            at.is_some_and(|(x, y)| self.over_sheet(x, y)) || (on.is_some() && on == open.map(|o| o.0));
        if within || open.is_none() {
            stop(&imp.closing);
        } else if imp.closing.borrow().is_none() {
            self.later(&imp.closing, CLOSES, |rail| {
                rail.imp().closing.take();
                rail.close();
            });
        }
        match on.filter(|on| self.may_peek(*on)) {
            Some(on) if came || imp.opening.borrow().is_none() => {
                stop(&imp.opening);
                self.later(&imp.opening, OPENS, move |rail| {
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
        self.imp().tabs_at.borrow().iter().find(|(_, r)| r.has(x, y)).map(|(at, _)| *at)
    }

    /// On the open card, or on the way to it.
    fn over_sheet(&self, x: f32, y: f32) -> bool {
        let open = self.imp().open.borrow();
        let Some(sheet) = open.as_ref() else { return false };
        let way = self.from(sheet.at).map(|f| match sheet.kind {
            Kind::Card => f.boxed,
            _ => Rect { h: sheet.to.y - f.pill.y, ..f.pill },
        });
        sheet.to.has(x, y) || way.is_some_and(|w| w.has(x, y))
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

    fn place_tabs(&self, theme: &Theme) {
        let imp = self.imp();
        let side = self.side();
        let way = if side { gtk::Orientation::Vertical } else { gtk::Orientation::Horizontal };
        // a pill is the bar's thickness less the theme's room round it
        let thick = imp.thickness.get() - (theme.sizes.bar_height - theme.sizes.pill_height);
        let edge = (imp.thickness.get() - thick) / 2;
        let gap = theme.space(0.5);

        let rows = imp.rows.borrow();
        let tab_length = |tab: &Tab| {
            let across = if side { thick } else { -1 };
            if tab.button.is_visible() { tab.button.measure(way, across).1 } else { 0 }
        };
        let lengths: [Vec<Vec<i32>>; 3] =
            rows.each_ref().map(|row| row.iter().map(|b| b.tabs.iter().map(tab_length).collect()).collect());
        let boxes =
            lengths.each_ref().map(|row| row.iter().map(|b: &Vec<i32>| span(b, gap)).collect::<Vec<_>>());
        let anchor = rows[1].iter().position(|b| b.anchor).map(|index| {
            let tabs = &lengths[1][index];
            let pill = rows[1][index].tabs.iter().position(|t| t.anchor).filter(|i| tabs[*i] > 0);
            let middle = match pill {
                Some(i) => span(&[&tabs[..i], &[tabs[i]]].concat(), gap) - tabs[i] / 2,
                None => boxes[1][index] / 2,
            };
            Anchor { index, middle }
        });
        let at = places(
            Rows { start: &boxes[0], center: &boxes[1], end: &boxes[2] },
            Room {
                length: self.length(),
                before: theme.px(10.0),
                after: theme.space(2.0),
                gap: theme.sizes.box_gap,
            },
            anchor,
        );

        let rect =
            |along: i32, length: i32| Rect::new(along as f32, edge as f32, length as f32, thick as f32);
        let (mut tabs_at, mut boxes_at) = (Vec::new(), Vec::new());
        for (r, row) in rows.iter().enumerate() {
            for (b, one) in row.iter().enumerate() {
                let mut along = at[r][b];
                if boxes[r][b] > 0 {
                    boxes_at.push(((r, b), rect(along, boxes[r][b])));
                }
                for (t, tab) in one.tabs.iter().enumerate() {
                    let length = lengths[r][b][t];
                    if length > 0 {
                        let place = rect(along, length);
                        allocate(&tab.button, self.turned(place));
                        tabs_at.push(((r, b, t), place));
                        along += length + gap;
                    }
                }
            }
        }
        imp.tabs_at.replace(tabs_at);
        imp.boxes_at.replace(boxes_at);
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
            let Some(from) = self.from(sheet.at) else { continue };
            let open = self.place_sheet(sheet, from, manner);
            if sheet.now == Rect::default() {
                sheet.from(card::closed(sheet.kind, from, open));
            }
            if sheet.body.is_child_visible() {
                sheet.go(if sheet.closing { card::closed(sheet.kind, from, open) } else { open });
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
        let (length, depth) = if self.side() { (manner.screen.1, manner.screen.0) } else { manner.screen };
        let measures = Measures {
            length: length.min(self.length()) as f32,
            depth: depth as f32,
            margin: theme.sizes.panel_margin as f32,
            gap: if sheet.kind == Kind::Beside { theme.sizes.box_gap } else { theme.sizes.panel_gap } as f32,
        };
        // along the top of a card grown out of its box are the tabs, and its heading beside them
        let on_tabs = sheet.kind == Kind::Card && self.edge() == Edge::Top;
        let (pad, below) = (px(16.0), px(14.0));
        let above = if on_tabs { px(10.0) } else { px(36.0) };

        let wide = theme.card(sheet.view.width) as f32;
        let most =
            if self.side() { measures.depth - from.boxed.bottom() - measures.gap } else { measures.length };
        let wide = wide.min(most - 2.0 * measures.margin).max(if on_tabs { from.boxed.w } else { 0.0 });
        let inner = wide - 2.0 * pad;
        let high = sheet.body.measure(gtk::Orientation::Vertical, inner as i32).1 as f32;
        let high = high.min(card::room(sheet.kind, from.boxed, measures) - above - below).max(1.0);
        let frame = card::frame(sheet.kind, from, (wide, above + high + below), measures);

        let on_screen = self.turned(frame);
        let tabs = if on_tabs { from.boxed.h } else { 0.0 };
        allocate(&sheet.body, Rect::new(on_screen.x + pad, on_screen.y + tabs + above, inner, high));
        let heading = if on_tabs {
            card::beside_tabs(frame, from.boxed)
        } else {
            Rect::new(on_screen.x, on_screen.y + px(8.0), on_screen.w, px(26.0))
        };
        let room = heading.w - pad - px(10.0);
        sheet.heading.set_visible(!sheet.view.name.is_empty() && room > px(40.0));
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
        if imp.shared.borrow().pinned().is_some() {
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
            _ = region.union_rectangle(&int(sheet.to));
            if let Some(from) = self.from(sheet.at).filter(|_| sheet.kind != Kind::Card) {
                _ = region.union_rectangle(&int(Rect { h: sheet.to.y - from.pill.y, ..from.pill }));
            }
        }
        surface.set_input_region(Some(&region));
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
            let mut on = false;
            if let Some(sheet) = imp.open.borrow_mut().as_mut() {
                on |= sheet.step(time, takes);
            }
            let mut gone = Vec::new();
            for sheet in imp.leaving.borrow_mut().iter_mut() {
                on |= sheet.step(time, takes);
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
        let grown = |at: (usize, usize)| sheets().any(|s| s.kind == Kind::Card && (s.at.0, s.at.1) == at);
        let rows = imp.rows.borrow();
        let tabs_of = |(r, b): (usize, usize)| {
            for tab in rows[r][b].tabs.iter().filter(|t| t.button.is_visible()) {
                self.snapshot_child(&tab.button, snapshot);
            }
        };
        let boxes = imp.boxes_at.borrow();
        for (at, rect) in boxes.iter().filter(|(at, _)| !grown(*at)) {
            fill(snapshot, self.turned(*rect), radius, &bg);
            tabs_of(*at);
        }
        for sheet in sheets() {
            self.draw_sheet(snapshot, theme, sheet, &bg);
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
        let now = self.turned(sheet.now);
        let radius = match sheet.kind {
            // (its corners get rounder as it grows)
            Kind::Card => {
                let from = self.from(sheet.at).map_or(0.0, |f| f.boxed.h);
                round + (rounder - round) * ((sheet.now.h - from) / 40.0).clamp(0.0, 1.0)
            }
            _ => rounder.min(now.h / 2.0).min(now.w / 2.0),
        };
        let panel = sheet.kind == Kind::Panel;
        if panel {
            snapshot.push_opacity(f64::from(sheet.seen));
        }
        fill(snapshot, now, radius, bg);
        let frame = gsk::RoundedRect::from_rect(graphene::Rect::new(now.x, now.y, now.w, now.h), radius);
        let still =
            sheet.kind == Kind::Card && sheet.now.h <= self.from(sheet.at).map_or(0.0, |f| f.boxed.h) + 0.5;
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

    fn draw_bridge(
        &self,
        snapshot: &gtk::Snapshot,
        theme: &Theme,
        sheet: &Sheet,
        bg: &gdk::RGBA,
        border: &gdk::RGBA,
    ) {
        let Some(from) = self.from(sheet.at) else { return };
        let size = |n: i32| n as f32;
        let bridge = Bridge::new(
            from,
            sheet.now,
            size(theme.sizes.radius),
            size(theme.sizes.flare_top),
            size(theme.sizes.flare_bottom),
        );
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
