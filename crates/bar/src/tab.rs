//! A pill's tab on the bar: a button with the pill's view in it.

use crate::{
    bars::{Bars, CardRoom},
    elements::FormatSettings,
    nodes::{self, TabLook},
    pane::{Pane, PaneForm},
    playhead::TintedTab,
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
    message::{ElementValue, Place, PointerButton},
    node::{Kind, Node},
    view::{Part, Style, View},
};
use serde_json::Value as Json;
use std::{
    cell::{Cell, Ref, RefCell},
    collections::BTreeSet,
    rc::Rc,
};

/// What the user or the bar does with a pill, which the pill is told.
#[derive(Debug, Clone)]
pub enum TabEvent {
    /// A click on a tab that has no card to open.
    Click(PointerButton),
    /// The cursor has come to the tab, so a card may open soon.
    Prepare,
    /// A card has opened, with the number of text rows that a panel has room for.
    Opened(Part, u16),
    Closed {
        /// Whether a click on the tab closed the card.
        is_by_tab: bool,
    },
    Action(String, Option<ElementValue>),
    /// A drawing that the pill makes itself has got its space. The texts are the drawing's action and the
    /// size.
    SurfaceSized(String, String),
    /// A key that nothing else in the card used, and the id of the element with the keyboard focus.
    Key(Key, Option<String>),
}

/// The cards that open from a pill.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cards {
    /// The card that opens when the cursor rests on the tab.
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

/// The pill, the instance and the id of a tab.
pub type TabKey = (String, String, Option<String>);

/// Whether at least one of an instance's tabs isn't among the hidden ones.
pub fn has_shown_tab(
    mut tab_keys: impl Iterator<Item = TabKey>,
    hidden_tabs: &BTreeSet<TabKey>,
    tab_with_open_card: Option<&TabKey>,
    pill: &str,
    instance: &str,
) -> bool {
    tab_keys.any(|key| {
        let is_shown = !hidden_tabs.contains(&key) || tab_with_open_card == Some(&key);
        key.0 == pill && key.1 == instance && is_shown
    })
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
    pub is_centered: bool,
    cards: Rc<RefCell<Cards>>,
    /// Whether the user has opened the card.
    is_card_open: Rc<Cell<bool>>,
    /// Whether a mouse button is held down on this tab. The tab then counts the click, even if its card has opened.
    pub is_pressed: Rc<Cell<bool>>,
    /// Whether this tab is hidden before others when there is too little room.
    pub hides_first: bool,
    /// Whether this tab is hidden while a card from another box in its row is pinned.
    pub hides_for_pinned_card: bool,
    /// How the user wants times and percentages to be written in the cards.
    pub formats: FormatSettings,
    /// The pill's own shortcuts, from "keys" in what the pill says about itself.
    pub default_shortcuts: Option<Json>,
    /// Holds the full and the short form of the content, if the tab has both.
    form_pane: Rc<RefCell<Option<Pane>>>,
    /// The name that a screen reader says.
    accessible_name: Rc<RefCell<String>>,
    look: TabLook,
    on_event: Rc<dyn Fn(TabEvent)>,
    /// What the tab shows now, so that nothing is done when the same thing is shown again.
    shown_content: Rc<RefCell<Option<TabContent>>>,
}

#[derive(Debug, Clone, PartialEq)]
enum TabContent {
    View(Option<Box<View>>, Option<String>),
    NotRunning(String),
    Problems(usize, String),
}

impl Tab {
    pub fn key(&self) -> TabKey {
        (self.pill.clone(), self.instance.clone(), self.id.clone())
    }

    pub fn new(
        pill: &str,
        instance: &str,
        is_centered: bool,
        look: TabLook,
        on_event: impl Fn(TabEvent) + 'static,
    ) -> Self {
        let button = gtk::Button::new();
        button.add_css_class("tab");
        button.set_visible(false);
        let on_event: Rc<dyn Fn(TabEvent)> = Rc::new(on_event);
        let other_buttons = gtk::GestureClick::builder().button(0).build();
        let is_pressed: Rc<Cell<bool>> = Rc::default();
        other_buttons.connect_pressed({
            let is_pressed = is_pressed.clone();
            move |_, _, _, _| is_pressed.set(true)
        });
        other_buttons.connect_cancel({
            let is_pressed = is_pressed.clone();
            move |_, _| is_pressed.set(false)
        });
        other_buttons.connect_released({
            let (on_event, is_pressed) = (on_event.clone(), is_pressed.clone());
            move |gesture, _, x, y| {
                is_pressed.set(false);
                let pointer_button = match gesture.current_button() {
                    gdk::BUTTON_MIDDLE => PointerButton::Middle,
                    gdk::BUTTON_SECONDARY => PointerButton::Right,
                    _ => return,
                };
                // If the button is let go outside the tab, the user has changed their mind.
                if gesture.widget().is_some_and(|w| w.contains(x, y)) {
                    on_event(TabEvent::Click(pointer_button));
                }
            }
        });
        button.add_controller(other_buttons);
        // The mouse wheel over the tab, if the root of the view has an action for it.
        let shown_content: Rc<RefCell<Option<TabContent>>> = Rc::default();
        let wheel = gtk::EventControllerScroll::new(
            gtk::EventControllerScrollFlags::VERTICAL | gtk::EventControllerScrollFlags::DISCRETE,
        );
        wheel.connect_scroll({
            let (on_event, shown_content) = (on_event.clone(), shown_content.clone());
            move |_, _, scroll_delta| match wheel_action(&shown_content.borrow()) {
                Some(action) => {
                    if scroll_delta != 0.0 {
                        on_event(TabEvent::Action(action, Some(ElementValue::Number(-scroll_delta))));
                    }
                    gtk::glib::Propagation::Stop
                }
                None => gtk::glib::Propagation::Proceed,
            }
        });
        button.add_controller(wheel);
        // If the name changes before the button is on the screen, GTK tells a screen reader that it is empty.
        // So the name is set again after that.
        let accessible_name: Rc<RefCell<String>> = Rc::default();
        button.connect_map({
            let accessible_name = accessible_name.clone();
            move |button| {
                let (button, accessible_name) = (button.clone(), accessible_name.clone());
                gtk::glib::idle_add_local_once(move || {
                    button.update_property(&[Property::Label(&accessible_name.borrow())]);
                });
            }
        });
        let (cards, is_card_open) = Default::default();
        Self {
            button,
            pill: pill.into(),
            instance: instance.into(),
            id: None,
            is_centered,
            cards,
            is_card_open,
            is_pressed,
            hides_first: false,
            hides_for_pinned_card: false,
            formats: FormatSettings::default(),
            default_shortcuts: None,
            form_pane: Rc::default(),
            accessible_name,
            look,
            on_event,
            shown_content,
        }
    }

    /// Returns the action of a click, if the root of the view is a `Press`. A click then doesn't open the
    /// card.
    pub fn click_action(&self) -> Option<String> {
        match self.shown_content.borrow().as_ref()? {
            TabContent::View(Some(view), None) => match &view.root.kind {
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
        let had_full_card = self.cards.replace(cards).view(Part::Full).is_some();
        if had_full_card != self.cards().view(Part::Full).is_some() {
            self.update_accessible_state();
        }
    }

    pub fn set_card_open(&self, is_open: bool) {
        if self.is_card_open.replace(is_open) != is_open {
            self.update_accessible_state();
        }
    }

    /// Lets a screen reader say that the tab opens a card, and whether the card is open.
    fn update_accessible_state(&self) {
        let opens_card = self.cards().view(Part::Full).is_some();
        self.button.update_property(&[Property::HasPopup(opens_card)]);
        self.button.update_state(&[State::Expanded(opens_card.then(|| self.is_card_open.get()))]);
    }

    /// Whether this is the pill's tab at that place. If the place doesn't name a tab, any tab of the entry
    /// matches.
    pub fn is_at(&self, pill: &str, place: &Place) -> bool {
        self.pill == pill && self.instance == place.instance && (place.tab.is_none() || place.tab == self.id)
    }

    /// Tells the pill what has been done with it. This happens a moment later, because the pill's answer may
    /// change the very bar that this comes from.
    pub fn send_event(&self, event: TabEvent) {
        let on_event = self.on_event.clone();
        gtk::glib::idle_add_local_once(move || on_event(event));
    }

    /// Shows the pill's view, or hides the tab if the view is None. `problem` says in words what is wrong, for
    /// a pill that doesn't answer but still shows its old view.
    pub fn show_view(&self, view: Option<&View>, problem: Option<&str>) {
        let have_only_bars_moved =
            view.filter(|_| problem.is_none()).is_some_and(|view| self.try_update_bars_only(view));
        if self.was_already_shown(TabContent::View(view.cloned().map(Box::new), problem.map(Into::into)))
            || have_only_bars_moved
        {
            return;
        }
        let Some(view) = view else {
            self.button.set_visible(false);
            return;
        };
        let content = nodes::whole_tab(&view.root, &self.look, false);
        let short_content =
            view.root.has_extra_part().then(|| nodes::whole_tab(&view.root, &self.look, true));
        let orientation = bar_orientation(self.look.side.is_some());
        // If nothing of the content fits on a side bar, the first letter of the pill's name is shown instead.
        let is_bare = self.look.side.is_some() && content.measure(orientation, -1).1 == 0;
        let content = if is_bare { self.look.glyph(&side::first_letter(&view.title), None) } else { content };
        let accessible_text = spoken::tab_description(view);
        match problem {
            None => {
                // The short form is only used if something is left in it.
                let short_content = short_content.filter(|s| !is_bare && s.measure(orientation, -1).1 > 0);
                self.set_content(&content, &accessible_text);
                if let Some(short_content) = short_content {
                    self.set_both_forms(&content, &short_content);
                }
            }
            Some(problem) => {
                content.set_opacity(0.5);
                let warning_and_content = gtk::Box::new(orientation, self.look.theme.spacing(1.5));
                warning_and_content.append(&self.warning_icon());
                warning_and_content.append(&content);
                self.set_content(warning_and_content.upcast_ref(), &format!("{problem}. {accessible_text}"));
            }
        }
    }

    /// If only the values of its bars have changed, moves those bars, leaves everything else alone and
    /// returns true. This can happen many times a second.
    fn try_update_bars_only(&self, view: &View) -> bool {
        let mut bar_values = Vec::new();
        let new_view = take_bar_values(view, &mut bar_values);
        let have_only_bars_moved = match self.shown_content.borrow().as_ref() {
            Some(TabContent::View(Some(old_view), None)) if !bar_values.is_empty() => {
                take_bar_values(old_view, &mut Vec::new()) == new_view
            }
            _ => false,
        };
        if have_only_bars_moved {
            for form in self.forms() {
                nodes::find_all::<Bars>(&form)
                    .iter()
                    .zip(&bar_values)
                    .for_each(|(bars, bar_values)| bars.set_values(bar_values));
            }
        }
        have_only_bars_moved
    }

    /// Shows a ⚠ for a pill that isn't running. `problem` says why, for screen readers.
    pub fn show_not_running(&self, problem: &str) {
        if !self.was_already_shown(TabContent::NotRunning(problem.into())) {
            self.set_content(&self.warning_icon(), problem);
        }
    }

    /// Shows the ⚠ of the box for problems, with the number of problems if there are several.
    pub fn show_problems(&self, count: usize, accessible_text: &str) {
        if self.was_already_shown(TabContent::Problems(count, accessible_text.into())) {
            return;
        }
        let orientation = bar_orientation(self.look.side.is_some());
        let icon_and_count = gtk::Box::new(orientation, self.look.theme.spacing(1.5));
        icon_and_count.append(&self.warning_icon());
        if count > 1 {
            icon_and_count.append(&self.look.text_widget(&count.to_string(), None));
        }
        self.set_content(icon_and_count.upcast_ref(), accessible_text);
    }

    /// Returns whether the tab already shows this, and remembers it as what is shown now.
    fn was_already_shown(&self, content: TabContent) -> bool {
        self.shown_content.borrow().as_ref() == Some(&content) || {
            self.shown_content.replace(Some(content));
            false
        }
    }

    fn warning_icon(&self) -> gtk::Widget {
        let icon = self.look.theme.icon("warning").unwrap_or("!");
        self.look.glyph(icon, Some(&Color::theme("warning")))
    }

    /// Returns the length along the bar of the full and the short form, in pixels. They are 0 if the tab
    /// shows nothing.
    pub fn form_lengths(&self) -> (i32, i32) {
        if !self.button.is_visible() {
            return (0, 0);
        }
        let orientation = bar_orientation(self.look.side.is_some());
        let insets = 2 * self.look.theme.tab_padding();
        let length_of = |w: &gtk::Widget| w.measure(orientation, -1).1 + insets;
        match self.form_pane.borrow().as_ref().map(Pane::all_children).as_deref() {
            Some([full, short]) => (length_of(full), length_of(short)),
            _ => self.button.child().map_or((0, 0), |c| (length_of(&c), length_of(&c))),
        }
    }

    fn tints(&self) -> Vec<TintedTab> {
        self.forms().into_iter().filter_map(|form| form.downcast().ok()).collect()
    }

    /// Returns the whole content, as the full and the short form if there are two.
    fn forms(&self) -> Vec<gtk::Widget> {
        match self.form_pane.borrow().as_ref() {
            Some(form_pane) => form_pane.all_children(),
            None => self.button.child().into_iter().collect(),
        }
    }

    /// Tells the bars on the tab how much room they have beside a card. None makes them as high as the tab
    /// again.
    pub fn set_room(&self, room: Option<CardRoom>) {
        for form in self.forms() {
            nodes::find_all::<Bars>(&form).iter().for_each(|bars| bars.set_room(room));
        }
    }

    /// Sets whether the tab is rounded at its start and at its end. A tab in the middle of its box isn't.
    pub fn set_rounded_ends(&self, rounded_ends: (bool, bool)) {
        let (inset, radius) = (self.look.theme.tab_padding(), self.look.theme.sizes.radius as f32);
        self.tints().iter().for_each(|tint| tint.set_tab_shape(inset, radius, rounded_ends));
    }

    pub fn show_short_form(&self, is_short: bool) {
        if let Some(form_pane) = self.form_pane.borrow().as_ref() {
            form_pane.show_child(is_short);
        }
    }

    /// Makes the content as it would look on a bar at the top, for folding it out from a side bar.
    pub fn unfolded_content(&self) -> Option<gtk::Widget> {
        let look =
            TabLook { theme: self.look.theme.clone(), side: None, is_unfolded: true, text_color: None };
        match self.shown_content.borrow().as_ref()? {
            TabContent::View(Some(view), None) => Some(nodes::whole_tab(&view.root, &look, false)),
            _ => None,
        }
    }

    /// Shows ⋯, the button for the second row.
    pub fn show_more_button(&self, accessible_text: &str) {
        let icon = self.look.theme.icon("more").unwrap_or("…");
        self.set_content(&self.look.glyph(icon, None), accessible_text);
    }

    fn set_both_forms(&self, full: &gtk::Widget, short: &gtk::Widget) {
        self.button.set_child(gtk::Widget::NONE);
        let form_pane = Pane::new(PaneForm::OneOfTwo { shows_second: false }, gtk::AccessibleRole::Generic);
        for form in [full, short] {
            form.set_halign(self.cross_alignment(form));
            form.set_valign(if self.look.side.is_some() { gtk::Align::Center } else { gtk::Align::Fill });
            form.set_parent(&form_pane);
        }
        form_pane.show_child(false);
        self.button.set_child(Some(&form_pane));
        self.form_pane.replace(Some(form_pane));
    }

    /// Returns how the content is placed across the tab: in the middle, except on a side bar, where a
    /// background or bars fill the whole width.
    fn cross_alignment(&self, content: &gtk::Widget) -> gtk::Align {
        if self.look.side.is_some() && (content.is::<TintedTab>() || content.is::<Bars>()) {
            gtk::Align::Fill
        } else {
            gtk::Align::Center
        }
    }

    fn set_content(&self, content: &gtk::Widget, accessible_text: &str) {
        self.form_pane.take();
        content.set_halign(self.cross_alignment(content));
        content.set_valign(if self.look.side.is_some() { gtk::Align::Center } else { gtk::Align::Fill });
        self.button.set_child(Some(content));
        self.button.set_visible(true);
        self.accessible_name.replace(accessible_text.into());
        if self.button.is_mapped() {
            self.button.update_property(&[Property::Label(accessible_text)]);
        }
    }
}

/// Returns the action for the mouse wheel over the tab, if the view has one.
fn wheel_action(content: &Option<TabContent>) -> Option<String> {
    match content.as_ref()? {
        TabContent::View(Some(view), None) => view.root.wheel.clone(),
        _ => None,
    }
}

/// Returns the direction in which things follow each other on a bar.
fn bar_orientation(is_side: bool) -> gtk::Orientation {
    if is_side { gtk::Orientation::Vertical } else { gtk::Orientation::Horizontal }
}

/// Returns the view with all its bars at 0, and puts their real values in `bar_values`.
fn take_bar_values(view: &View, bar_values: &mut Vec<Vec<f32>>) -> View {
    fn zero_bars(node: &mut Node, bar_values: &mut Vec<Vec<f32>>) {
        if let Kind::Bars { values, .. } = &mut node.kind {
            let zeros = vec![0.0; values.len()];
            bar_values.push(std::mem::replace(values, zeros));
        }
        node.children_mut().iter_mut().for_each(|child| zero_bars(child, bar_values));
    }
    let mut view = view.clone();
    zero_bars(&mut view.root, bar_values);
    view
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_instance_is_shown_as_long_as_one_of_its_tabs_is() {
        let key = |id: &str| ("music".to_owned(), "music".to_owned(), Some(id.to_owned()));
        let tab_keys = [key("title"), key("buttons")];
        let is_shown_with_card = |hidden: &[TabKey], open: Option<&TabKey>, pill: &str| {
            has_shown_tab(tab_keys.iter().cloned(), &hidden.iter().cloned().collect(), open, pill, pill)
        };
        let is_shown = |hidden: &[TabKey], pill: &str| is_shown_with_card(hidden, None, pill);
        assert!(is_shown(&[], "music") && is_shown(&[key("buttons")], "music"));
        assert!(!is_shown(&tab_keys, "music") && !is_shown(&[], "clock"));
        assert!(is_shown_with_card(&tab_keys, Some(&tab_keys[0]), "music"), "its card is open");
    }
}
