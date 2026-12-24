//! A pill's tab on the bar: a button with the pill's view in it.

use crate::{
    bars::{Bars, Room},
    elements::Says,
    nodes::{self, Look},
    pane::{Form, Pane},
    playhead::Tint,
};
use gtk::{
    accessible::{Property, State},
    gdk,
    prelude::*,
};
use gtk4 as gtk;
use ostrobar_core::{keys::Key, side, spoken};
use ostrobar_protocol::{
    look::Color,
    message::{Place, PointerButton, Value},
    node::{Kind, Node},
    view::{Part, Style, View},
};
use serde_json::Value as Json;
use std::{
    cell::{Cell, Ref, RefCell},
    rc::Rc,
};

/// What the user or the bar does with a pill, which the pill is told.
#[derive(Debug, Clone)]
pub enum Use {
    /// A click on a tab that has no card to open.
    Click(PointerButton),
    /// The pointer has come to the tab, so a card may open soon.
    Prepare,
    /// A card has opened, with the number of text rows that a panel has room for.
    Opened(Part, u16),
    Closed {
        /// Whether a click on the tab closed the card.
        by_tab: bool,
    },
    Action(String, Option<Value>),
    /// A drawing that the pill makes itself has got its space. The texts are the drawing's action and the
    /// size.
    Laid(String, String),
    /// A key that nothing else in the card used, and the id of the element with the keyboard focus.
    Key(Key, Option<String>),
}

/// The cards that open from a pill.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cards {
    /// The card that opens when the pointer rests on the tab.
    pub peek: Option<View>,
    /// The card that opens on a click.
    pub full: Option<View>,
    /// The user's choice between a card and a panel, which replaces the pill's own.
    pub opens_as: Option<Style>,
}

impl Cards {
    /// Returns the view for this part. If a pill only has a peek, that is shown when the card is pinned too.
    pub fn view(&self, part: Part) -> Option<&View> {
        match part {
            Part::Full => self.full.as_ref().or(self.peek.as_ref()),
            _ => self.peek.as_ref(),
        }
    }
}

#[derive(Clone)]
pub struct Tab {
    pub button: gtk::Button,
    pub pill: String,
    pub instance: String,
    /// The name of this tab, if the pill's entry has several tabs.
    pub id: Option<String>,
    /// Whether the middle of this tab is at the middle of the screen, when its box is the one that is centred
    /// there.
    pub anchor: bool,
    cards: Rc<RefCell<Cards>>,
    /// Whether the user has opened the card.
    open: Rc<Cell<bool>>,
    /// Whether this tab is hidden before others when there is too little room.
    pub optional: bool,
    /// Whether this tab is hidden while a card from another box in its row is pinned.
    pub yields: bool,
    /// How the user wants times and percentages to be written in the cards.
    pub says: Says,
    /// The pill's own shortcuts, from "keys" in what the pill says about itself.
    pub keys: Option<Json>,
    /// Holds the full and the short form of the content, if the tab has both.
    forms: Rc<RefCell<Option<Pane>>>,
    /// The name that a screen reader says.
    named: Rc<RefCell<String>>,
    look: Look,
    used: Rc<dyn Fn(Use)>,
    /// What the tab shows now, so that nothing is done when the same thing is shown again.
    shown: Rc<RefCell<Option<Shown>>>,
}

#[derive(Debug, Clone, PartialEq)]
enum Shown {
    View(Option<Box<View>>, Option<String>),
    Trouble(String),
    Problems(usize, String),
}

impl Tab {
    pub fn new(pill: &str, instance: &str, anchor: bool, look: Look, used: impl Fn(Use) + 'static) -> Self {
        let button = gtk::Button::new();
        button.add_css_class("tab");
        button.set_visible(false);
        let used: Rc<dyn Fn(Use)> = Rc::new(used);
        let others = gtk::GestureClick::builder().button(0).build();
        others.connect_released({
            let used = used.clone();
            move |gesture, _, x, y| {
                let which = match gesture.current_button() {
                    gdk::BUTTON_MIDDLE => PointerButton::Middle,
                    gdk::BUTTON_SECONDARY => PointerButton::Right,
                    _ => return,
                };
                // If the button is let go outside the tab, the user has changed their mind.
                if gesture.widget().is_some_and(|w| w.contains(x, y)) {
                    used(Use::Click(which));
                }
            }
        });
        button.add_controller(others);
        // The mouse wheel over the tab, if the root of the view has an action for it.
        let shown: Rc<RefCell<Option<Shown>>> = Rc::default();
        let wheel = gtk::EventControllerScroll::new(
            gtk::EventControllerScrollFlags::VERTICAL | gtk::EventControllerScrollFlags::DISCRETE,
        );
        wheel.connect_scroll({
            let (used, shown) = (used.clone(), shown.clone());
            move |_, _, down| match wheel_of(&shown.borrow()) {
                Some(action) => {
                    if down != 0.0 {
                        used(Use::Action(action, Some(Value::Number(-down))));
                    }
                    gtk::glib::Propagation::Stop
                }
                None => gtk::glib::Propagation::Proceed,
            }
        });
        button.add_controller(wheel);
        // If the name changes before the button is on the screen, GTK tells a screen reader that it is empty.
        // So the name is set again after that.
        let named: Rc<RefCell<String>> = Rc::default();
        button.connect_map({
            let named = named.clone();
            move |button| {
                let (button, named) = (button.clone(), named.clone());
                gtk::glib::idle_add_local_once(move || {
                    button.update_property(&[Property::Label(&named.borrow())]);
                });
            }
        });
        let (cards, open) = Default::default();
        Self {
            button,
            pill: pill.into(),
            instance: instance.into(),
            id: None,
            anchor,
            cards,
            open,
            optional: false,
            yields: false,
            says: Says::default(),
            keys: None,
            forms: Rc::default(),
            named,
            look,
            used,
            shown,
        }
    }

    /// Returns the action of a click, if the root of the view is a `Press`. A click then doesn't open the
    /// card.
    pub fn press(&self) -> Option<String> {
        match self.shown.borrow().as_ref()? {
            Shown::View(Some(view), None) => match &view.root.kind {
                Kind::Press { action, .. } => Some(action.clone()),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn cards(&self) -> Ref<'_, Cards> {
        self.cards.borrow()
    }

    pub fn set_cards(&self, cards: Cards) {
        let had = self.cards.replace(cards).view(Part::Full).is_some();
        if had != self.cards().view(Part::Full).is_some() {
            self.tell_reader();
        }
    }

    pub fn set_open(&self, open: bool) {
        if self.open.replace(open) != open {
            self.tell_reader();
        }
    }

    /// Lets a screen reader say that the tab opens a card, and whether the card is open.
    fn tell_reader(&self) {
        let opens = self.cards().view(Part::Full).is_some();
        self.button.update_property(&[Property::HasPopup(opens)]);
        self.button.update_state(&[State::Expanded(opens.then(|| self.open.get()))]);
    }

    /// Whether this is the pill's tab at that place. If the place doesn't name a tab, any tab of the entry
    /// matches.
    pub fn at(&self, pill: &str, place: &Place) -> bool {
        self.pill == pill && self.instance == place.instance && (place.tab.is_none() || place.tab == self.id)
    }

    /// Tells the pill what has been done with it. This happens a moment later, because the pill's answer may
    /// change the very bar that this comes from.
    pub fn tell(&self, what: Use) {
        let used = self.used.clone();
        gtk::glib::idle_add_local_once(move || used(what));
    }

    /// Shows the pill's view, or hides the tab if the view is None. `wrong` says in words what is wrong, for
    /// a pill that doesn't answer but still shows its old view.
    pub fn show(&self, view: Option<&View>, wrong: Option<&str>) {
        let moved = view.filter(|_| wrong.is_none()).is_some_and(|view| self.only_moves(view));
        if self.is(Shown::View(view.cloned().map(Box::new), wrong.map(Into::into))) || moved {
            return;
        }
        let Some(view) = view else {
            self.button.set_visible(false);
            return;
        };
        let content = nodes::whole(&view.root, &self.look, false);
        let short = view.root.has_extra().then(|| nodes::whole(&view.root, &self.look, true));
        let way = way(self.look.side.is_some());
        // If nothing of the content fits on a side bar, the first letter of the pill's name is shown instead.
        let bare = self.look.side.is_some() && content.measure(way, -1).1 == 0;
        let content = if bare { self.look.glyph(&side::letter(&view.name), None) } else { content };
        let said = spoken::tab(view);
        match wrong {
            None => {
                // The short form is only used if something is left in it.
                let short = short.filter(|s| !bare && s.measure(way, -1).1 > 0);
                self.put(&content, &said, true);
                if let Some(short) = short {
                    self.put_both(&content, &short);
                }
            }
            Some(wrong) => {
                content.set_opacity(0.5);
                let both = gtk::Box::new(way, self.look.theme.space(1.5));
                both.append(&self.warning());
                both.append(&content);
                self.put(both.upcast_ref(), &format!("{wrong}. {said}"), true);
            }
        }
    }

    /// If only the values of its bars have changed, moves those bars, leaves everything else alone and
    /// returns true. This can happen many times a second.
    fn only_moves(&self, view: &View) -> bool {
        let mut now = Vec::new();
        let new = still(view, &mut now);
        let same = match self.shown.borrow().as_ref() {
            Some(Shown::View(Some(old), None)) if !now.is_empty() => still(old, &mut Vec::new()) == new,
            _ => false,
        };
        if same {
            for form in self.forms() {
                nodes::all_in::<Bars>(&form).iter().zip(&now).for_each(|(bars, now)| bars.set_values(now));
            }
        }
        same
    }

    /// Shows a ⚠ for a pill that isn't running. `wrong` says why, for screen readers.
    pub fn trouble(&self, wrong: &str) {
        if !self.is(Shown::Trouble(wrong.into())) {
            self.put(&self.warning(), wrong, true);
        }
    }

    /// Shows the ⚠ of the box for problems, with the number of problems if there are several.
    pub fn problems(&self, count: usize, said: &str) {
        if self.is(Shown::Problems(count, said.into())) {
            return;
        }
        let way = way(self.look.side.is_some());
        let both = gtk::Box::new(way, self.look.theme.space(1.5));
        both.append(&self.warning());
        if count > 1 {
            both.append(&self.look.text(&count.to_string(), None));
        }
        self.put(both.upcast_ref(), said, true);
    }

    /// Returns whether the tab already shows this, and remembers it as what is shown now.
    fn is(&self, shown: Shown) -> bool {
        self.shown.borrow().as_ref() == Some(&shown) || {
            self.shown.replace(Some(shown));
            false
        }
    }

    fn warning(&self) -> gtk::Widget {
        let icon = self.look.theme.icon("warning").unwrap_or("!");
        self.look.glyph(icon, Some(&Color::theme("warning")))
    }

    /// Returns the length along the bar of the full and the short form, in pixels. They are 0 if the tab
    /// shows nothing.
    pub fn lengths(&self) -> (i32, i32) {
        if !self.button.is_visible() {
            return (0, 0);
        }
        let way = way(self.look.side.is_some());
        let ends = 2 * self.look.theme.tab_inset();
        let long = |w: &gtk::Widget| w.measure(way, -1).1 + ends;
        match self.forms.borrow().as_ref().map(Pane::all).as_deref() {
            Some([full, short]) => (long(full), long(short)),
            _ => self.button.child().map_or((0, 0), |c| (long(&c), long(&c))),
        }
    }

    fn tints(&self) -> Vec<Tint> {
        self.forms().into_iter().filter_map(|one| one.downcast().ok()).collect()
    }

    /// Returns the whole content, as the full and the short form if there are two.
    fn forms(&self) -> Vec<gtk::Widget> {
        match self.forms.borrow().as_ref() {
            Some(both) => both.all(),
            None => self.button.child().into_iter().collect(),
        }
    }

    /// Tells the bars on the tab how much room they have beside a card. None makes them as high as the tab
    /// again.
    pub fn set_room(&self, room: Option<Room>) {
        for form in self.forms() {
            nodes::all_in::<Bars>(&form).iter().for_each(|bars| bars.set_room(room));
        }
    }

    /// Sets whether the tab is rounded at its start and at its end. A tab in the middle of its box isn't.
    pub fn set_ends(&self, ends: (bool, bool)) {
        let (inset, radius) = (self.look.theme.tab_inset(), self.look.theme.sizes.radius as f32);
        self.tints().iter().for_each(|tint| tint.fit(inset, radius, ends));
    }

    pub fn shorten(&self, short: bool) {
        if let Some(forms) = self.forms.borrow().as_ref() {
            forms.choose(short);
        }
    }

    /// Makes the content as it would look on a bar at the top, for folding it out from a side bar.
    pub fn unfolded(&self) -> Option<gtk::Widget> {
        let look = Look { theme: self.look.theme.clone(), side: None, folded: true, ink: None };
        match self.shown.borrow().as_ref()? {
            Shown::View(Some(view), None) => Some(nodes::whole(&view.root, &look, false)),
            _ => None,
        }
    }

    /// Shows ⋯, the button for the second row.
    pub fn more(&self, said: &str) {
        let icon = self.look.theme.icon("more").unwrap_or("…");
        self.put(&self.look.glyph(icon, None), said, true);
    }

    fn put_both(&self, full: &gtk::Widget, short: &gtk::Widget) {
        self.button.set_child(gtk::Widget::NONE);
        let both = Pane::new(Form::Either { second: false }, gtk::AccessibleRole::Generic);
        for one in [full, short] {
            one.set_halign(self.across(one));
            one.set_valign(if self.look.side.is_some() { gtk::Align::Center } else { gtk::Align::Fill });
            one.set_parent(&both);
        }
        both.choose(false);
        self.button.set_child(Some(&both));
        self.forms.replace(Some(both));
    }

    /// Returns how the content is placed across the tab: in the middle, except on a side bar, where a
    /// background or bars fill the whole width.
    fn across(&self, content: &gtk::Widget) -> gtk::Align {
        if self.look.side.is_some() && (content.is::<Tint>() || content.is::<Bars>()) {
            gtk::Align::Fill
        } else {
            gtk::Align::Center
        }
    }

    fn put(&self, content: &gtk::Widget, said: &str, usable: bool) {
        self.forms.take();
        content.set_halign(self.across(content));
        content.set_valign(if self.look.side.is_some() { gtk::Align::Center } else { gtk::Align::Fill });
        self.button.set_child(Some(content));
        if usable {
            self.button.remove_css_class("nothing");
        } else {
            self.button.add_css_class("nothing");
        }
        self.button.set_sensitive(usable);
        self.button.set_visible(true);
        self.named.replace(said.into());
        if self.button.is_mapped() {
            self.button.update_property(&[Property::Label(said)]);
        }
    }
}

/// Returns the action for the mouse wheel over the tab, if the view has one.
fn wheel_of(shown: &Option<Shown>) -> Option<String> {
    match shown.as_ref()? {
        Shown::View(Some(view), None) => view.root.wheel.clone(),
        _ => None,
    }
}

/// Returns the direction in which things follow each other on a bar.
fn way(side: bool) -> gtk::Orientation {
    if side { gtk::Orientation::Vertical } else { gtk::Orientation::Horizontal }
}

/// Returns the view with all its bars at 0, and puts their real values in `at`.
fn still(view: &View, at: &mut Vec<Vec<f32>>) -> View {
    fn rest(node: &mut Node, at: &mut Vec<Vec<f32>>) {
        if let Kind::Bars { values, .. } = &mut node.kind {
            let zeros = vec![0.0; values.len()];
            at.push(std::mem::replace(values, zeros));
        }
        node.children_mut().iter_mut().for_each(|child| rest(child, at));
    }
    let mut view = view.clone();
    rest(&mut view.root, at);
    view
}
