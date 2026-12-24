//! Using the bar with the keyboard. The keyboard focus is on a tab ([`ScreenBar::start_nav`]) or in the open
//! card, where it moves from element to element. It is GTK's own focus, so a screen reader follows it without
//! any help.

use crate::{
    area,
    canvas::Canvas,
    choices::{Choices, Move},
    elements,
    screen_bar::{MORE, ScreenBar, TabAt},
    sheet::Sheet,
    surface::Surface,
    tab::Use,
};
use gtk::{prelude::*, subclass::prelude::*};
use gtk4 as gtk;
use ostrobar_core::{
    card::Rect,
    keys::{Act, Key},
    layout::Edge,
    steps::Way,
};
use ostrobar_protocol::{
    message::{PointerButton, Value},
    view::Part,
};

impl ScreenBar {
    /// Moves the keyboard focus to the bar, or back from it.
    pub fn toggle_nav(&self) {
        if self.imp().nav.get().is_some() { self.leave() } else { self.start_nav() }
    }

    fn start_nav(&self) {
        let imp = self.imp();
        let stops = self.stops();
        // If a card is pinned, the user is looking at that, so the focus goes into it. Otherwise it goes to
        // the tab where the user wants to start.
        let pinned = imp.open.borrow().as_ref().filter(|s| s.part == Part::Full).map(|s| s.at);
        let Some(at) = pinned.or_else(|| self.first_stop(&stops)) else { return };
        if pinned.is_none() {
            self.close();
        }
        imp.nav.set(Some(at));
        self.hold();
        self.show_focus();
        if pinned.is_some() {
            if let Some(sheet) = imp.open.borrow().as_ref() {
                sheet.focus(true);
            }
        } else {
            self.nav_to(at);
        }
    }

    /// Moves the keyboard focus straight to a pill's tab. Returns false if the pill isn't on this bar.
    pub fn nav_onto(&self, pill: &str) -> bool {
        let at = self.stops().into_iter().find(|at| self.tab(*at).is_some_and(|t| t.pill == pill));
        let Some(at) = at else { return false };
        self.close();
        self.imp().nav.set(Some(at));
        self.hold();
        self.show_focus();
        self.nav_to(at);
        true
    }

    /// Gives up the keyboard focus, and closes what is open.
    pub fn leave(&self) {
        let imp = self.imp();
        imp.nav.set(None);
        self.unfold();
        self.queue_allocate();
        self.close();
        if let Some(root) = self.root() {
            root.set_focus(gtk::Widget::NONE);
        }
        self.hold();
    }

    /// Returns the tabs that can be used, in their order along the bar.
    fn stops(&self) -> Vec<TabAt> {
        let imp = self.imp();
        let mut all: Vec<_> = imp.tabs_at.borrow().clone();
        all.retain(|(at, _)| self.tab(*at).is_some_and(|t| t.button.is_sensitive() && t.pill != MORE));
        // The bar's own row comes first, and then the second row.
        let place = |r: &Rect| (r.y, r.x);
        all.sort_by(|(_, a), (_, b)| place(a).partial_cmp(&place(b)).unwrap_or(std::cmp::Ordering::Equal));
        all.into_iter().map(|(at, _)| at).collect()
    }

    /// Returns the tab to start on. The user's config decides if it is the one used last, the first, the
    /// last, the one in the middle of the bar, or a pill with a certain name. If that tab isn't there, it is
    /// the one in the middle.
    fn first_stop(&self, stops: &[TabAt]) -> Option<TabAt> {
        let imp = self.imp();
        let start = imp.manner.borrow().as_ref().map(|m| m.start.clone()).unwrap_or_default();
        let middle = || {
            let tabs = imp.tabs_at.borrow();
            let half = self.length() as f32 / 2.0;
            let off = |at: &TabAt| {
                tabs.iter().find(|(t, _)| t == at).map_or(f32::MAX, |(_, r)| (r.x + r.w / 2.0 - half).abs())
            };
            stops.iter().copied().min_by(|a, b| off(a).total_cmp(&off(b)))
        };
        match start.as_str() {
            "left" => stops.first().copied(),
            "right" => stops.last().copied(),
            "center" | "centre" => middle(),
            "last" => imp.last.get().filter(|at| stops.contains(at)).or_else(middle),
            name => {
                stops.iter().copied().find(|at| self.tab(*at).is_some_and(|t| t.pill == name)).or_else(middle)
            }
        }
    }

    /// Moves the keyboard focus to a tab. Its peek opens too, if the user's config says so.
    fn nav_to(&self, at: TabAt) {
        let imp = self.imp();
        let Some(tab) = self.tab(at) else { return };
        imp.nav.set(Some(at));
        imp.last.set(Some(at));
        // The second row is open while the keyboard focus is on the bar, so the tabs must be placed again.
        self.queue_allocate();
        self.scroll_to(at);
        // On a side bar, the pill folds out instead of opening its peek, if it has more to show that way.
        self.unfold();
        self.fold_out(at);
        let peeks =
            imp.manner.borrow().as_ref().is_some_and(|m| m.keyboard_peek) && imp.fold.borrow().is_none();
        if peeks && tab.cards().peek.is_some() {
            self.open(at, Part::Peek);
        } else {
            self.close();
        }
        tab.button.grab_focus();
    }

    fn nav_by(&self, step: isize) {
        let stops = self.stops();
        let Some(i) = self.imp().nav.get().and_then(|at| stops.iter().position(|s| *s == at)) else {
            return self.leave();
        };
        self.nav_to(stops[(i as isize + step).rem_euclid(stops.len() as isize) as usize]);
    }

    /// Opens the full card of the tab with the focus, and moves the focus into it. If the tab has no card and
    /// `click` is true, it is clicked instead.
    fn nav_in(&self, click: bool) {
        let Some((at, tab)) = self.imp().nav.get().and_then(|at| Some((at, self.tab(at)?))) else { return };
        if tab.cards().view(Part::Full).is_some() {
            self.open(at, Part::Full);
        } else if click {
            // The bar gives up the keyboard first, so that what the click opens can have it.
            self.leave();
            tab.tell(match tab.press() {
                Some(action) => Use::Action(action, None),
                None => Use::Click(PointerButton::Left),
            });
        }
    }

    /// Closes the card and moves the keyboard focus back to its tab.
    fn nav_out(&self) {
        let imp = self.imp();
        let at = imp.open.borrow().as_ref().map(|s| s.at);
        if at.is_some() {
            imp.nav.set(at);
            imp.last.set(at);
        }
        self.show_focus();
        self.close();
    }

    /// Moves the keyboard focus to another bar on the same screen.
    fn nav_beyond(&self, step: isize) {
        let here = self.beside();
        let Some(i) = here.iter().position(|r| r == self).filter(|_| here.len() > 1) else { return };
        let next = &here[(i as isize + step).rem_euclid(here.len() as isize) as usize];
        self.leave();
        next.start_nav();
    }

    fn show_focus(&self) {
        if let Some(window) = self.root().and_downcast::<gtk::Window>() {
            window.set_focus_visible(true);
        }
    }

    /// Tells what an arrow key means on this bar: the step along the bar, which is 1 for forward, -1 for back
    /// or None, and whether the arrow points into the screen.
    fn way_on_bar(&self, way: Way) -> (Option<isize>, bool) {
        let (back, forward, into) = match self.edge() {
            Edge::Top => (Way::Left, Way::Right, Way::Down),
            Edge::Bottom => (Way::Left, Way::Right, Way::Up),
            Edge::Left => (Way::Up, Way::Down, Way::Right),
            Edge::Right => (Way::Up, Way::Down, Way::Left),
        };
        let along = if way == back { Some(-1) } else { (way == forward).then_some(1) };
        (along, way == into)
    }

    /// Handles a key before anything in the card gets it. Returns true if the key was for the bar.
    pub fn key(&self, key: &Key) -> bool {
        let focus = self.root().and_then(|r| r.focus());
        if !self.holds() {
            return self.is_typing() && self.key_in_peek(key, focus.as_ref());
        }
        // The open list of a drop-down has keys of its own.
        if focus.as_ref().and_then(gtk::prelude::WidgetExt::native).is_some_and(|n| n.is::<gtk::Popover>()) {
            return false;
        }
        let act = self.imp().manner.borrow().as_ref().and_then(|m| m.keys.act(key));
        match act {
            Some(Act::NextBar) => self.nav_beyond(1),
            Some(Act::PreviousBar) => self.nav_beyond(-1),
            _ if self.pinned() => return self.key_in_card(act, key, focus),
            None => self.type_in_peek(key),
            _ => self.key_on_bar(act),
        }
        true
    }

    /// Handles a key in the text field of a peek. A key that leads further, such as Down or Tab, opens the
    /// full card.
    fn key_in_peek(&self, key: &Key, focus: Option<&gtk::Widget>) -> bool {
        let act = self.imp().manner.borrow().as_ref().and_then(|m| m.keys.act(key));
        let on = matches!(act, Some(Act::Down | Act::Next | Act::Previous)) || key.name() == "pagedown";
        if key.types() || focus.is_some_and(elements::composing) || !on && act != Some(Act::Back) {
            return false;
        }
        let at = self.imp().open.borrow().as_ref().map(|s| s.at);
        match at.filter(|_| on) {
            Some(at) => self.open(at, Part::Full),
            None => {
                // The peek must not open again just because the pointer is still on the tab.
                self.imp().held.set(true);
                self.close();
            }
        }
        true
    }

    /// Handles typing while the focus is on a tab. If its open peek has a field that is ready, the full card
    /// opens and the text goes into the field.
    fn type_in_peek(&self, key: &Key) {
        let at = self.imp().open.borrow().as_ref().filter(|s| s.is_ready()).map(|s| s.at);
        if let Some((at, text)) = at.zip(key.typed()) {
            self.open(at, Part::Full);
            if let Some(sheet) = self.imp().open.borrow().as_ref() {
                sheet.type_in(&text);
            }
        }
    }

    /// Whether this is one of the shortcuts of the pill whose card is pinned.
    fn is_own(&self, key: &Key) -> bool {
        let tab = self.open_full().and_then(|at| self.tab(at));
        tab.as_ref().is_some_and(|tab| {
            let manner = self.imp().manner.borrow();
            manner.as_ref().is_some_and(|m| m.keys.of_pill(&tab.pill, tab.keys.as_ref(), key).is_some())
        })
    }

    /// Handles a key in a list that has the keyboard focus itself. Returns None if the key isn't for the
    /// list.
    fn key_in_list(&self, act: Option<Act>, key: &Key, focus: &gtk::Widget) -> Option<bool> {
        let choices = focus.downcast_ref::<Choices>()?;
        let way = match (act, key.name()) {
            // Up from the first item leaves the list.
            (Some(Act::Up), _) if choices.at_start() => return None,
            (Some(Act::Up), _) => Move::Up,
            (Some(Act::Down), _) => Move::Down,
            (_, "pageup") => Move::PageUp,
            (_, "pagedown") => Move::PageDown,
            // Space may be one of the pill's own shortcuts.
            (Some(Act::Use), name) if name != "space" || !self.is_own(key) => return Some(choices.take()),
            _ => return None,
        };
        self.imp().walked.set(true);
        self.show_focus();
        let before = choices.current();
        let its = choices.key(way);
        if choices.current() != before {
            choices.said().iter().for_each(|said| elements::announce(choices.upcast_ref(), said));
        }
        Some(its)
    }

    /// Handles a key in a text field that controls a list or tiles. The keys that don't type anything go to
    /// the list. Returns None if the field doesn't control one, or if the key isn't for it.
    fn key_in_picks(&self, act: Option<Act>, key: &Key, focus: &gtk::Widget) -> Option<bool> {
        let choices = self.in_pinned(|sheet| sheet.picks(focus))?;
        if key.types() {
            choices.typed();
            return Some(false);
        }
        // The pill's own shortcuts come first here. Otherwise the bar would take a key such as Tab, and the
        // field a key such as Shift+Delete.
        if self.is_own(key) {
            self.own_key(key.clone());
            return Some(true);
        }
        let way = match (act, key.name()) {
            (Some(Act::Up), _) => Move::Up,
            (Some(Act::Down), _) => Move::Down,
            (Some(Act::Left), _) => Move::Left,
            (Some(Act::Right), _) => Move::Right,
            (_, "pageup") => Move::PageUp,
            (_, "pagedown") => Move::PageDown,
            (Some(Act::Use), _) => return Some(choices.take()),
            _ => return None,
        };
        let before = choices.current();
        let its = choices.key(way);
        if choices.current() != before {
            choices.said().iter().for_each(|said| elements::announce(choices.upcast_ref(), said));
        }
        Some(its)
    }

    fn key_on_bar(&self, act: Option<Act>) {
        let Some(act) = act else { return };
        if let Some(way) = direction(act) {
            return match self.way_on_bar(way) {
                (Some(step), _) => self.nav_by(step),
                (None, true) => self.nav_in(false),
                _ => {}
            };
        }
        match act {
            Act::Next => self.nav_by(1),
            Act::Previous => self.nav_by(-1),
            Act::Use => self.nav_in(true),
            Act::Back => self.leave(),
            _ => {}
        }
    }

    fn key_in_card(&self, act: Option<Act>, key: &Key, focus: Option<gtk::Widget>) -> bool {
        if let Some(focus) = focus.as_ref() {
            if elements::composing(focus) {
                return false;
            }
            if let Some(done) = self.key_in_list(act, key, focus) {
                return done;
            }
            if let Some(done) = self.key_in_picks(act, key, focus) {
                return done;
            }
        }
        if let Some(surface) = focus.and_downcast_ref::<Surface>()
            && let Some(name) = drawn_key(act, key)
        {
            self.imp().walked.set(true);
            self.show_focus();
            surface.tell(format!("key {name}"));
            return true;
        }
        if let Some(canvas) = focus.and_downcast_ref::<Canvas>()
            && let Some(way) = act.and_then(direction)
            && canvas.step(way)
        {
            self.imp().walked.set(true);
            self.show_focus();
            return true;
        }
        // When the card was opened with the mouse, the pill's own shortcuts come first, until the user starts
        // to move around in the card with the keyboard.
        if !self.imp().walked.get() && !focus.as_ref().is_some_and(elements::is_text) && self.is_own(key) {
            self.own_key(key.clone());
            return true;
        }
        let Some(act) = act else { return false };
        // What the user types belongs to the text field, and so do the keys that move in its text.
        let typing = focus.as_ref().is_some_and(elements::is_text);
        // A field with several lines gets all keys except those that leave it.
        let lines = focus.as_ref().is_some_and(|f| f.is::<gtk::TextView>());
        if lines && !matches!(act, Act::Next | Act::Previous | Act::Back) {
            return false;
        }
        if typing && (key.types() || matches!(act, Act::Left | Act::Right | Act::Use)) {
            return false;
        }
        if let (Some(scale), Act::Left | Act::Right) = (focus.and_downcast_ref::<gtk::Scale>(), act) {
            let way = if act == Act::Left { -1.0 } else { 1.0 };
            let steps = self.in_pinned(|sheet| sheet.steps(scale.upcast_ref()));
            match steps.zip(self.open_full().and_then(|at| self.tab(at))) {
                Some((action, tab)) => tab.tell(Use::Action(action, Some(Value::Number(way)))),
                None => scale.set_value(scale.value() + way * scale.adjustment().step_increment()),
            }
            return true;
        }
        if direction(act).is_some() || matches!(act, Act::Next | Act::Previous) {
            self.imp().walked.set(true);
        }
        if let Some(way) = direction(act) {
            self.show_focus();
            self.step_in_card(way);
            return true;
        }
        match act {
            // If the pill has a step back inside the card, Esc does that.
            Act::Back if let Some(back) = focus.as_ref().and_then(|f| self.back(f)) => {
                if let Some(tab) = self.open_full().and_then(|at| self.tab(at)) {
                    // The pill may close the field, so it needs the last of what was typed before that.
                    focus.iter().for_each(area::tell_now);
                    tab.tell(Use::Action(back, None));
                }
            }
            // If the user came from the bar with the keyboard, the focus goes back there. If the card was
            // opened with the mouse, it closes.
            Act::Back if self.imp().nav.get().is_some() => self.nav_out(),
            Act::Back => self.leave(),
            Act::Next => {
                self.show_focus();
                self.child_focus(gtk::DirectionType::TabForward);
            }
            Act::Previous => {
                self.show_focus();
                let body = self.body();
                let moved = body.is_some_and(|b| b.child_focus(gtk::DirectionType::TabBackward));
                if !moved && self.imp().nav.get().is_some() {
                    self.nav_out();
                } else if !moved {
                    self.child_focus(gtk::DirectionType::TabBackward);
                }
            }
            // GTK waits a quarter of a second when it activates a button, and keys that are pressed quickly
            // would come before that. So the button is clicked directly.
            Act::Use => match focus.and_downcast_ref::<gtk::Button>() {
                Some(button) => button.emit_clicked(),
                None => _ = focus.is_some_and(|f| f.activate()),
            },
            _ => {}
        }
        true
    }

    /// Handles a key that nothing in the card used. It may be one of the pill's own shortcuts.
    pub fn own_key(&self, key: Key) {
        let focus = self.root().and_then(|r| r.focus());
        let on = self.imp().open.borrow().as_ref().zip(focus).and_then(|(s, f)| s.id_at(&f));
        if let Some(tab) = self.open_full().and_then(|at| self.tab(at)) {
            tab.tell(Use::Key(key, on));
        }
    }

    /// Returns the tab whose card is pinned.
    fn open_full(&self) -> Option<TabAt> {
        self.imp().open.borrow().as_ref().filter(|s| s.part == Part::Full).map(|s| s.at)
    }

    /// Returns the action that Esc sends in the pinned card when the keyboard focus is on `focus`.
    fn back(&self, focus: &gtk::Widget) -> Option<String> {
        self.in_pinned(|sheet| sheet.back(focus))
    }

    fn in_pinned<T>(&self, what: impl FnOnce(&Sheet) -> Option<T>) -> Option<T> {
        self.imp().open.borrow().as_ref().filter(|s| s.part == Part::Full).and_then(what)
    }

    fn body(&self) -> Option<gtk::Widget> {
        self.imp().open.borrow().as_ref().map(|s| s.body.clone().upcast())
    }

    fn step_in_card(&self, way: Way) {
        let imp = self.imp();
        let focus = self.root().and_then(|r| r.focus());
        let moved = match (imp.open.borrow().as_ref(), focus) {
            (Some(sheet), Some(focus)) => sheet.walk(&focus, way),
            _ => false,
        };
        if moved {
            return;
        }
        // There is nothing more in that direction. Towards the bar, the focus leaves the card. Left and
        // right, it goes on in reading order.
        let towards_bar = match self.edge() {
            Edge::Top => Way::Up,
            Edge::Bottom => Way::Down,
            Edge::Left => Way::Left,
            Edge::Right => Way::Right,
        };
        let read_on = |way| _ = self.body().is_some_and(|b| b.child_focus(way));
        match way {
            _ if way == towards_bar => self.nav_out(),
            Way::Left => read_on(gtk::DirectionType::TabBackward),
            Way::Right => read_on(gtk::DirectionType::TabForward),
            _ => {}
        }
    }
}

/// Returns the name of a key as a pill's own drawing is told it, or None if the key doesn't move or zoom
/// anything in the drawing.
fn drawn_key(act: Option<Act>, key: &Key) -> Option<&str> {
    let way = match act {
        Some(Act::Left) => "left",
        Some(Act::Right) => "right",
        Some(Act::Up) => "up",
        Some(Act::Down) => "down",
        _ => key.name(),
    };
    let moves =
        ["left", "right", "up", "down", "pageup", "pagedown", "home", "end", "plus", "minus", "equal"];
    moves.contains(&way).then_some(way)
}

fn direction(act: Act) -> Option<Way> {
    Some(match act {
        Act::Left => Way::Left,
        Act::Right => Way::Right,
        Act::Up => Way::Up,
        Act::Down => Way::Down,
        _ => return None,
    })
}
