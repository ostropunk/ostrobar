//! A pill's tab on the bar: a button with what the pill shows in it.

use crate::{
    bars::{Bars, Room},
    nodes::{self, Look},
    pane::{Form, Pane},
    playhead::Tint,
};
use gtk::{accessible::Property, gdk, prelude::*};
use gtk4 as gtk;
use ostrobar_core::{keys::Key, side, spoken};
use ostrobar_protocol::{
    look::Color,
    message::{Place, PointerButton, Value},
    node::{Kind, Node},
    view::{Part, Style, View},
};
use serde_json::Value as Json;
use std::{cell::RefCell, rc::Rc};

/// What's done with a pill.
#[derive(Debug, Clone)]
pub enum Use {
    /// A click that has no card to open.
    Click(PointerButton),
    /// The pointer came to it.
    Prepare,
    Opened(Part),
    Closed {
        by_tab: bool,
    },
    Action(String, Option<Value>),
    /// A key in its card that nothing else there took, and the id of what has the keyboard.
    Key(Key, Option<String>),
}

/// What opens from a pill.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cards {
    /// On hovering, and on a click.
    pub peek: Option<View>,
    pub full: Option<View>,
    /// The user's choice of card or panel, over the pill's.
    pub opens_as: Option<Style>,
}

impl Cards {
    /// What's shown in a part. A pill with only a peek shows that pinned too.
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
    /// Which of its tabs, for an entry that has several.
    pub id: Option<String>,
    /// The pill that's centred in its box, when one is.
    pub anchor: bool,
    pub cards: Rc<RefCell<Cards>>,
    /// It gives way first, and steps aside while another box in its row is pinned.
    pub optional: bool,
    pub yields: bool,
    /// Its clock has 12 hours.
    pub twelve: bool,
    /// The pill's own keys, as it has them (its "keys").
    pub keys: Option<Json>,
    /// Its content in full and short, when it has both.
    forms: Rc<RefCell<Option<Pane>>>,
    /// What a screen reader calls it.
    named: Rc<RefCell<String>>,
    look: Look,
    used: Rc<dyn Fn(Use)>,
    /// What it shows now: the same again changes nothing.
    shown: Rc<RefCell<Option<Shown>>>,
}

#[derive(Debug, Clone, PartialEq)]
enum Shown {
    View(Option<Box<View>>, Option<String>),
    Trouble(String),
    Nothing,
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
                // (let go outside it: changed one's mind)
                if gesture.widget().is_some_and(|w| w.contains(x, y)) {
                    used(Use::Click(which));
                }
            }
        });
        button.add_controller(others);
        // the wheel over it, when its root says what for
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
        // (a name that changes before it's on the screen, GTK tells a screen reader is empty: it's given after that)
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
        let cards = Rc::default();
        Self {
            button,
            pill: pill.into(),
            instance: instance.into(),
            id: None,
            anchor,
            cards,
            optional: false,
            yields: false,
            twelve: false,
            keys: None,
            forms: Rc::default(),
            named,
            look,
            used,
            shown,
        }
    }

    /// A click's own action, when its root is a `press`: then a click doesn't open its card.
    pub fn press(&self) -> Option<String> {
        match self.shown.borrow().as_ref()? {
            Shown::View(Some(view), None) => match &view.root.kind {
                Kind::Press { action, .. } => Some(action.clone()),
                _ => None,
            },
            _ => None,
        }
    }

    /// Whether it's that pill's tab at that place; a place without a tab: any of that entry's.
    pub fn at(&self, pill: &str, place: &Place) -> bool {
        self.pill == pill && self.instance == place.instance && (place.tab.is_none() || place.tab == self.id)
    }

    /// Tells the pill what's done with it. (Later: it may change the very bar that tells it.)
    pub fn tell(&self, what: Use) {
        let used = self.used.clone();
        gtk::glib::idle_add_local_once(move || used(what));
    }

    /// What the pill shows, or that it shows nothing now. `wrong`: in words, for one that shows this still
    /// but doesn't answer.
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
        // a side bar left it nothing: its name's first letter stands in
        let bare = self.look.side.is_some() && content.measure(way, -1).1 == 0;
        let content = if bare { self.look.glyph(&side::letter(&view.name), None) } else { content };
        let said = spoken::tab(view);
        match wrong {
            None => {
                // (short, there has to be something left)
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

    /// Nothing but its bars' values is another, many times a second: they're moved, and all else is left alone.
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

    /// A ⚠ for one that isn't running, and what that is in words.
    pub fn trouble(&self, wrong: &str) {
        if !self.is(Shown::Trouble(wrong.into())) {
            self.put(&self.warning(), wrong, true);
        }
    }

    /// There's no program for it yet: its name, faint.
    pub fn nothing(&self) {
        if self.is(Shown::Nothing) {
            return;
        }
        let faint = Color::theme("textFaint");
        let content = match self.look.side {
            Some(_) => self.look.glyph(&side::letter(&self.pill), Some(&faint)),
            None => self.look.text(&self.pill, Some(&faint)),
        };
        self.put(&content, &self.pill, false);
    }

    /// The ⚠ box's: how many things are wrong.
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

    /// Whether it shows this already; from now on it does.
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

    /// How long it is along the bar, in full and short; 0 when it shows nothing.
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

    /// Its colour, when it has one of its own.
    pub fn tint(&self) -> Option<gdk::RGBA> {
        self.tints().first().and_then(Tint::color)
    }

    fn tints(&self) -> Vec<Tint> {
        self.forms().into_iter().filter_map(|one| one.downcast().ok()).collect()
    }

    /// All of it, in full and short.
    fn forms(&self) -> Vec<gtk::Widget> {
        match self.forms.borrow().as_ref() {
            Some(both) => both.all(),
            None => self.button.child().into_iter().collect(),
        }
    }

    /// The bars on it, with the room they have beside a card; none: as on the bar.
    pub fn set_room(&self, room: Option<Room>) {
        for form in self.forms() {
            nodes::all_in::<Bars>(&form).iter().for_each(|bars| bars.set_room(room));
        }
    }

    /// Whether it's round at its start and at its end: a tab in the middle of its box isn't.
    pub fn set_ends(&self, ends: (bool, bool)) {
        let (inset, radius) = (self.look.theme.tab_inset(), self.look.theme.sizes.radius as f32);
        self.tints().iter().for_each(|tint| tint.fit(inset, radius, ends));
    }

    pub fn shorten(&self, short: bool) {
        if let Some(forms) = self.forms.borrow().as_ref() {
            forms.choose(short);
        }
    }

    /// Its content as on a top bar, for a side bar's fold-out.
    pub fn unfolded(&self) -> Option<gtk::Widget> {
        let look = Look { theme: self.look.theme.clone(), side: None, folded: true, ink: None };
        match self.shown.borrow().as_ref()? {
            Shown::View(Some(view), None) => Some(nodes::whole(&view.root, &look, false)),
            Shown::Nothing => Some(look.text(&self.pill, Some(&Color::theme("textFaint")))),
            _ => None,
        }
    }

    /// ⋯, for the second row.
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

    /// In the middle; a colour of its own covers all of a side bar's tab.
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

/// The action for the wheel over what's shown, when it has one.
fn wheel_of(shown: &Option<Shown>) -> Option<String> {
    match shown.as_ref()? {
        Shown::View(Some(view), None) => view.root.wheel.clone(),
        _ => None,
    }
}

/// The way a bar's things go.
fn way(side: bool) -> gtk::Orientation {
    if side { gtk::Orientation::Vertical } else { gtk::Orientation::Horizontal }
}

/// The view with its bars at 0, and what they were at.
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
