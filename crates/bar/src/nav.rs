//! Using the bar with the keyboard. The keyboard focus is on a tab ([`ScreenBar::start_keyboard_control`]) or in the open
//! card, where it moves from element to element. It is GTK's own focus, so a screen reader follows it without
//! any help.

use crate::{
    canvas::Canvas,
    choices::{Choices, SelectionMove},
    elements,
    screen_bar::{MORE_PILL, ScreenBar, TabPosition},
    sheet::Sheet,
    surface::Surface,
    tab::TabEvent,
    text_area,
};
use gtk::{prelude::*, subclass::prelude::*};
use gtk4 as gtk;
use ostrobar_core::{
    card::Rect,
    focus_moves::Direction,
    keys::{BarAction, Key},
    layout::Edge,
};
use ostrobar_protocol::{
    message::{ElementValue, PointerButton},
    view::Part,
};

impl ScreenBar {
    /// Moves the keyboard focus to the bar, or back from it.
    pub fn toggle_keyboard_control(&self) {
        if self.imp().keyboard_tab.get().is_some() {
            self.close_and_release_keyboard()
        } else {
            self.start_keyboard_control()
        }
    }

    fn start_keyboard_control(&self) {
        let imp = self.imp();
        let tabs = self.usable_tabs();
        // If a card is pinned, the user is looking at that, so the focus goes into it. Otherwise it goes to
        // the tab where the user wants to start.
        let pinned_tab =
            imp.open_sheet.borrow().as_ref().filter(|s| s.part == Part::Full).map(|s| s.tab_position);
        let Some(position) = pinned_tab.or_else(|| self.starting_tab(&tabs)) else { return };
        if pinned_tab.is_none() {
            self.close_card();
        }
        imp.keyboard_tab.set(Some(position));
        self.update_keyboard_hold();
        self.show_focus_ring();
        if pinned_tab.is_some() {
            if let Some(sheet) = imp.open_sheet.borrow().as_ref() {
                sheet.take_focus(true);
            }
        } else {
            self.focus_tab(position);
        }
    }

    /// Moves the keyboard focus straight to a pill's tab. Returns false if the pill isn't on this bar.
    pub fn focus_pill(&self, pill: &str) -> bool {
        let position = self
            .usable_tabs()
            .into_iter()
            .find(|position| self.tab(*position).is_some_and(|t| t.pill == pill));
        let Some(position) = position else { return false };
        self.close_card();
        self.imp().keyboard_tab.set(Some(position));
        self.update_keyboard_hold();
        self.show_focus_ring();
        self.focus_tab(position);
        true
    }

    /// Gives up the keyboard focus, and closes what is open.
    pub fn close_and_release_keyboard(&self) {
        let imp = self.imp();
        imp.keyboard_tab.set(None);
        self.remove_unfolded_tab();
        self.queue_allocate();
        self.close_card();
        if let Some(root) = self.root() {
            root.set_focus(gtk::Widget::NONE);
        }
        self.update_keyboard_hold();
    }

    /// Returns the tabs that can be used, in their order along the bar.
    fn usable_tabs(&self) -> Vec<TabPosition> {
        let imp = self.imp();
        let mut tab_areas: Vec<_> = imp.tab_areas.borrow().clone();
        tab_areas.retain(|(position, _)| {
            self.tab(*position).is_some_and(|t| t.button.is_sensitive() && t.pill != MORE_PILL)
        });
        // The bar's own row comes first, and then the second row.
        let sort_key = |r: &Rect| (r.y, r.x);
        tab_areas.sort_by(|(_, a), (_, b)| {
            sort_key(a).partial_cmp(&sort_key(b)).unwrap_or(std::cmp::Ordering::Equal)
        });
        tab_areas.into_iter().map(|(position, _)| position).collect()
    }

    /// Returns the tab to start on. The user's config decides if it is the one used last, the first, the
    /// last, the one in the middle of the bar, or a pill with a certain name. If that tab isn't there, it is
    /// the one in the middle.
    fn starting_tab(&self, usable_tabs: &[TabPosition]) -> Option<TabPosition> {
        let imp = self.imp();
        let start_tab =
            imp.settings.borrow().as_ref().map(|settings| settings.start_tab.clone()).unwrap_or_default();
        let middle_tab = || {
            let tab_areas = imp.tab_areas.borrow();
            let bar_middle = self.bar_length() as f32 / 2.0;
            let distance_from_middle = |position: &TabPosition| {
                tab_areas
                    .iter()
                    .find(|(other, _)| other == position)
                    .map_or(f32::MAX, |(_, area)| (area.x + area.w / 2.0 - bar_middle).abs())
            };
            usable_tabs
                .iter()
                .copied()
                .min_by(|a, b| distance_from_middle(a).total_cmp(&distance_from_middle(b)))
        };
        match start_tab.as_str() {
            "left" => usable_tabs.first().copied(),
            "right" => usable_tabs.last().copied(),
            "center" | "centre" => middle_tab(),
            "last" => imp
                .last_keyboard_tab
                .get()
                .filter(|position| usable_tabs.contains(position))
                .or_else(middle_tab),
            pill => usable_tabs
                .iter()
                .copied()
                .find(|position| self.tab(*position).is_some_and(|t| t.pill == pill))
                .or_else(middle_tab),
        }
    }

    /// Moves the keyboard focus to a tab. Its peek opens too, if the user's config says so.
    fn focus_tab(&self, position: TabPosition) {
        let imp = self.imp();
        let Some(tab) = self.tab(position) else { return };
        imp.keyboard_tab.set(Some(position));
        imp.last_keyboard_tab.set(Some(position));
        // The second row is open while the keyboard focus is on the bar, so the tabs must be placed again.
        self.queue_allocate();
        self.scroll_to_tab(position);
        // On a side bar, the pill folds out instead of opening its peek, if it has more to show that way.
        self.remove_unfolded_tab();
        self.unfold_tab(position);
        let opens_peek = imp.settings.borrow().as_ref().is_some_and(|settings| settings.peeks_on_focus)
            && imp.unfolded_tab.borrow().is_none();
        if opens_peek && tab.cards().peek.is_some() {
            self.open_card(position, Part::Peek);
        } else {
            self.close_card();
        }
        tab.button.grab_focus();
    }

    fn focus_tab_after(&self, step: isize) {
        let tabs = self.usable_tabs();
        let Some(index) =
            self.imp().keyboard_tab.get().and_then(|position| tabs.iter().position(|tab| *tab == position))
        else {
            return self.close_and_release_keyboard();
        };
        self.focus_tab(tabs[(index as isize + step).rem_euclid(tabs.len() as isize) as usize]);
    }

    /// Opens the full card of the tab with the focus, and moves the focus into it. If the tab has no card and
    /// `clicks_without_card` is true, it is clicked instead.
    fn enter_card(&self, clicks_without_card: bool) {
        let Some((position, tab)) =
            self.imp().keyboard_tab.get().and_then(|position| Some((position, self.tab(position)?)))
        else {
            return;
        };
        if tab.cards().view(Part::Full).is_some() {
            self.open_card(position, Part::Full);
        } else if clicks_without_card {
            // The bar gives up the keyboard first, so that what the click opens can have it.
            self.close_and_release_keyboard();
            tab.send_event(match tab.click_action() {
                Some(action) => TabEvent::Action(action, None),
                None => TabEvent::Click(PointerButton::Left),
            });
        }
    }

    /// Closes the card and moves the keyboard focus back to its tab.
    fn return_to_tab(&self) {
        let imp = self.imp();
        let position = imp.open_sheet.borrow().as_ref().map(|s| s.tab_position);
        if position.is_some() {
            imp.keyboard_tab.set(position);
            imp.last_keyboard_tab.set(position);
        }
        self.show_focus_ring();
        self.close_card();
    }

    /// Moves the keyboard focus to another bar on the same screen.
    fn focus_bar_after(&self, step: isize) {
        let bars = self.bars_on_screen();
        let Some(index) = bars.iter().position(|bar| bar == self).filter(|_| bars.len() > 1) else { return };
        let next_bar = &bars[(index as isize + step).rem_euclid(bars.len() as isize) as usize];
        self.close_and_release_keyboard();
        next_bar.start_keyboard_control();
    }

    fn show_focus_ring(&self) {
        if let Some(window) = self.root().and_downcast::<gtk::Window>() {
            window.set_focus_visible(true);
        }
    }

    /// Tells what an arrow key means on this bar: the step along the bar, which is 1 for forward, -1 for back
    /// or None, and whether the arrow points into the screen.
    fn direction_on_bar(&self, direction: Direction) -> (Option<isize>, bool) {
        let (back, forward, inward) = match self.edge() {
            Edge::Top => (Direction::Left, Direction::Right, Direction::Down),
            Edge::Bottom => (Direction::Left, Direction::Right, Direction::Up),
            Edge::Left => (Direction::Up, Direction::Down, Direction::Right),
            Edge::Right => (Direction::Up, Direction::Down, Direction::Left),
        };
        let step = if direction == back { Some(-1) } else { (direction == forward).then_some(1) };
        (step, direction == inward)
    }

    /// Handles a key before anything in the card gets it. Returns true if the key was for the bar.
    pub fn handle_key(&self, key: &Key) -> bool {
        let focus = self.root().and_then(|r| r.focus());
        if !self.holds_keyboard() {
            return self.is_ready_for_typing() && self.handle_key_in_peek(key, focus.as_ref());
        }
        // The open list of a drop-down has keys of its own.
        if focus.as_ref().and_then(gtk::prelude::WidgetExt::native).is_some_and(|n| n.is::<gtk::Popover>()) {
            return false;
        }
        let bar_action =
            self.imp().settings.borrow().as_ref().and_then(|settings| settings.keys.bar_action(key));
        match bar_action {
            Some(BarAction::NextBar) => self.focus_bar_after(1),
            Some(BarAction::PreviousBar) => self.focus_bar_after(-1),
            _ if self.has_pinned_card() => return self.handle_key_in_card(bar_action, key, focus),
            None => self.open_card_and_type(key),
            _ => self.handle_key_on_bar(bar_action),
        }
        true
    }

    /// Handles a key in the text field of a peek. A key that leads further, such as Down or Tab, opens the
    /// full card.
    fn handle_key_in_peek(&self, key: &Key, focus: Option<&gtk::Widget>) -> bool {
        let bar_action =
            self.imp().settings.borrow().as_ref().and_then(|settings| settings.keys.bar_action(key));
        let opens_card = matches!(bar_action, Some(BarAction::Down | BarAction::Next | BarAction::Previous))
            || key.name() == "pagedown";
        if key.types_character()
            || focus.is_some_and(elements::is_composing)
            || !opens_card && bar_action != Some(BarAction::Back)
        {
            return false;
        }
        let position = self.imp().open_sheet.borrow().as_ref().map(|s| s.tab_position);
        match position.filter(|_| opens_card) {
            Some(position) => self.open_card(position, Part::Full),
            None => {
                // The peek must not open again just because the pointer is still on the tab.
                self.imp().is_peek_blocked.set(true);
                self.close_card();
            }
        }
        true
    }

    /// Handles typing while the focus is on a tab. If its open peek has a field that is ready, the full card
    /// opens and the text goes into the field.
    fn open_card_and_type(&self, key: &Key) {
        let position = self
            .imp()
            .open_sheet
            .borrow()
            .as_ref()
            .filter(|s| s.has_autofocus_field())
            .map(|s| s.tab_position);
        if let Some((position, text)) = position.zip(key.typed_text()) {
            self.open_card(position, Part::Full);
            if let Some(sheet) = self.imp().open_sheet.borrow().as_ref() {
                sheet.type_text(&text);
            }
        }
    }

    /// Whether this is one of the shortcuts of the pill whose card is pinned.
    fn is_pill_shortcut(&self, key: &Key) -> bool {
        let tab = self.pinned_tab().and_then(|position| self.tab(position));
        tab.as_ref().is_some_and(|tab| {
            let settings = self.imp().settings.borrow();
            settings.as_ref().is_some_and(|settings| {
                settings.keys.pill_action(&tab.pill, tab.default_shortcuts.as_ref(), key).is_some()
            })
        })
    }

    /// Handles a key in a list that has the keyboard focus itself. Returns None if the key isn't for the
    /// list.
    fn handle_key_in_list(
        &self,
        bar_action: Option<BarAction>,
        key: &Key,
        focus: &gtk::Widget,
    ) -> Option<bool> {
        let choices = focus.downcast_ref::<Choices>()?;
        let selection_move = match (bar_action, key.name()) {
            // Up from the first item leaves the list.
            (Some(BarAction::Up), _) if choices.is_at_start() => return None,
            (Some(BarAction::Up), _) => SelectionMove::Up,
            (Some(BarAction::Down), _) => SelectionMove::Down,
            (_, "pageup") => SelectionMove::PageUp,
            (_, "pagedown") => SelectionMove::PageDown,
            // Space may be one of the pill's own shortcuts.
            (Some(BarAction::Use), name) if name != "space" || !self.is_pill_shortcut(key) => {
                return Some(choices.choose_current());
            }
            _ => return None,
        };
        self.imp().card_keys_come_first.set(true);
        self.show_focus_ring();
        let id_before = choices.current_id();
        let is_handled = choices.handle_move(selection_move);
        if choices.current_id() != id_before {
            choices
                .spoken_text()
                .iter()
                .for_each(|item_text| elements::announce(choices.upcast_ref(), item_text));
        }
        Some(is_handled)
    }

    /// Handles a key in a text field that controls a list or tiles. The keys that don't type anything go to
    /// the list. Returns None if the field doesn't control one, or if the key isn't for it.
    fn handle_key_in_search_field(
        &self,
        bar_action: Option<BarAction>,
        key: &Key,
        focus: &gtk::Widget,
    ) -> Option<bool> {
        let choices = self.read_pinned_sheet(|sheet| sheet.controlled_choices(focus))?;
        if key.types_character() {
            choices.handle_typing();
            return Some(false);
        }
        // The pill's own shortcuts come first here. Otherwise the bar would take a key such as Tab, and the
        // field a key such as Shift+Delete.
        if self.is_pill_shortcut(key) {
            self.send_key_to_pill(key.clone());
            return Some(true);
        }
        let selection_move = match (bar_action, key.name()) {
            (Some(BarAction::Up), _) => SelectionMove::Up,
            (Some(BarAction::Down), _) => SelectionMove::Down,
            (Some(BarAction::Left), _) => SelectionMove::Left,
            (Some(BarAction::Right), _) => SelectionMove::Right,
            (_, "pageup") => SelectionMove::PageUp,
            (_, "pagedown") => SelectionMove::PageDown,
            (Some(BarAction::Use), _) => return Some(choices.choose_current()),
            _ => return None,
        };
        let id_before = choices.current_id();
        let is_handled = choices.handle_move(selection_move);
        if choices.current_id() != id_before {
            choices
                .spoken_text()
                .iter()
                .for_each(|item_text| elements::announce(choices.upcast_ref(), item_text));
        }
        Some(is_handled)
    }

    fn handle_key_on_bar(&self, bar_action: Option<BarAction>) {
        let Some(bar_action) = bar_action else { return };
        if let Some(direction) = arrow_direction(bar_action) {
            return match self.direction_on_bar(direction) {
                (Some(step), _) => self.focus_tab_after(step),
                (None, true) => self.enter_card(false),
                _ => {}
            };
        }
        match bar_action {
            BarAction::Next => self.focus_tab_after(1),
            BarAction::Previous => self.focus_tab_after(-1),
            BarAction::Use => self.enter_card(true),
            BarAction::Back => self.close_and_release_keyboard(),
            _ => {}
        }
    }

    fn handle_key_in_card(
        &self,
        bar_action: Option<BarAction>,
        key: &Key,
        focus: Option<gtk::Widget>,
    ) -> bool {
        if let Some(focus) = focus.as_ref() {
            if elements::is_composing(focus) {
                return false;
            }
            if let Some(is_handled) = self.handle_key_in_list(bar_action, key, focus) {
                return is_handled;
            }
            if let Some(is_handled) = self.handle_key_in_search_field(bar_action, key, focus) {
                return is_handled;
            }
        }
        if let Some(surface) = focus.and_downcast_ref::<Surface>()
            && let Some(key_name) = surface_key_name(bar_action, key)
        {
            self.imp().card_keys_come_first.set(true);
            self.show_focus_ring();
            surface.send(format!("key {key_name}"));
            return true;
        }
        if let Some(canvas) = focus.and_downcast_ref::<Canvas>()
            && let Some(direction) = bar_action.and_then(arrow_direction)
            && canvas.step_mark(direction)
        {
            self.imp().card_keys_come_first.set(true);
            self.show_focus_ring();
            return true;
        }
        // When the card was opened with the mouse, the pill's own shortcuts come first, until the user starts
        // to move around in the card with the keyboard.
        if !self.imp().card_keys_come_first.get()
            && !focus.as_ref().is_some_and(elements::accepts_text)
            && self.is_pill_shortcut(key)
        {
            self.send_key_to_pill(key.clone());
            return true;
        }
        let Some(bar_action) = bar_action else { return false };
        // What the user types belongs to the text field, and so do the keys that move in its text.
        let is_text_field = focus.as_ref().is_some_and(elements::accepts_text);
        // A field with several lines gets all keys except those that leave it.
        let is_multiline = focus.as_ref().is_some_and(|f| f.is::<gtk::TextView>());
        if is_multiline && !matches!(bar_action, BarAction::Next | BarAction::Previous | BarAction::Back) {
            return false;
        }
        if is_text_field
            && (key.types_character()
                || matches!(bar_action, BarAction::Left | BarAction::Right | BarAction::Use))
        {
            return false;
        }
        if let (Some(scale), BarAction::Left | BarAction::Right) =
            (focus.and_downcast_ref::<gtk::Scale>(), bar_action)
        {
            let sign = if bar_action == BarAction::Left { -1.0 } else { 1.0 };
            let step_action = self.read_pinned_sheet(|sheet| sheet.step_action(scale.upcast_ref()));
            match step_action.zip(self.pinned_tab().and_then(|position| self.tab(position))) {
                Some((action, tab)) => {
                    tab.send_event(TabEvent::Action(action, Some(ElementValue::Number(sign))))
                }
                None => scale.set_value(scale.value() + sign * scale.adjustment().step_increment()),
            }
            return true;
        }
        if arrow_direction(bar_action).is_some()
            || matches!(bar_action, BarAction::Next | BarAction::Previous)
        {
            self.imp().card_keys_come_first.set(true);
        }
        if let Some(direction) = arrow_direction(bar_action) {
            self.show_focus_ring();
            self.move_focus_in_card(direction);
            return true;
        }
        match bar_action {
            // If the pill has a step back inside the card, Esc does that.
            BarAction::Back if let Some(back_action) = focus.as_ref().and_then(|f| self.back_action(f)) => {
                if let Some(tab) = self.pinned_tab().and_then(|position| self.tab(position)) {
                    // The pill may close the field, so it needs the last of what was typed before that.
                    focus.iter().for_each(text_area::send_text_now);
                    tab.send_event(TabEvent::Action(back_action, None));
                }
            }
            // If the user came from the bar with the keyboard, the focus goes back there. If the card was
            // opened with the mouse, it closes.
            BarAction::Back if self.imp().keyboard_tab.get().is_some() => self.return_to_tab(),
            BarAction::Back => self.close_and_release_keyboard(),
            BarAction::Next => {
                self.show_focus_ring();
                self.child_focus(gtk::DirectionType::TabForward);
            }
            BarAction::Previous => {
                self.show_focus_ring();
                let body = self.card_body();
                let has_moved = body.is_some_and(|body| body.child_focus(gtk::DirectionType::TabBackward));
                if !has_moved && self.imp().keyboard_tab.get().is_some() {
                    self.return_to_tab();
                } else if !has_moved {
                    self.child_focus(gtk::DirectionType::TabBackward);
                }
            }
            // GTK waits a quarter of a second when it activates a button, and keys that are pressed quickly
            // would come before that. So the button is clicked directly.
            BarAction::Use => match focus.and_downcast_ref::<gtk::Button>() {
                Some(button) => button.emit_clicked(),
                None => _ = focus.is_some_and(|f| f.activate()),
            },
            _ => {}
        }
        true
    }

    /// Handles a key that nothing in the card used. It may be one of the pill's own shortcuts.
    pub fn send_key_to_pill(&self, key: Key) {
        let focus = self.root().and_then(|r| r.focus());
        let element_id =
            self.imp().open_sheet.borrow().as_ref().zip(focus).and_then(|(s, f)| s.element_id(&f));
        if let Some(tab) = self.pinned_tab().and_then(|position| self.tab(position)) {
            tab.send_event(TabEvent::Key(key, element_id));
        }
    }

    /// Returns the tab whose card is pinned.
    fn pinned_tab(&self) -> Option<TabPosition> {
        self.imp().open_sheet.borrow().as_ref().filter(|s| s.part == Part::Full).map(|s| s.tab_position)
    }

    /// Returns the action that Esc sends in the pinned card when the keyboard focus is on `focus`.
    fn back_action(&self, focus: &gtk::Widget) -> Option<String> {
        self.read_pinned_sheet(|sheet| sheet.back_action(focus))
    }

    fn read_pinned_sheet<T>(&self, read: impl FnOnce(&Sheet) -> Option<T>) -> Option<T> {
        self.imp().open_sheet.borrow().as_ref().filter(|s| s.part == Part::Full).and_then(read)
    }

    fn card_body(&self) -> Option<gtk::Widget> {
        self.imp().open_sheet.borrow().as_ref().map(|s| s.body.clone().upcast())
    }

    fn move_focus_in_card(&self, direction: Direction) {
        let imp = self.imp();
        let focus = self.root().and_then(|r| r.focus());
        let has_moved = match (imp.open_sheet.borrow().as_ref(), focus) {
            (Some(sheet), Some(focus)) => sheet.move_focus(&focus, direction),
            _ => false,
        };
        if has_moved {
            return;
        }
        // There is nothing more in that direction. Towards the bar, the focus leaves the card. Left and
        // right, it goes on in reading order.
        let towards_bar = match self.edge() {
            Edge::Top => Direction::Up,
            Edge::Bottom => Direction::Down,
            Edge::Left => Direction::Left,
            Edge::Right => Direction::Right,
        };
        let move_focus =
            |focus_direction| _ = self.card_body().is_some_and(|body| body.child_focus(focus_direction));
        match direction {
            _ if direction == towards_bar => self.return_to_tab(),
            Direction::Left => move_focus(gtk::DirectionType::TabBackward),
            Direction::Right => move_focus(gtk::DirectionType::TabForward),
            _ => {}
        }
    }
}

/// Returns the name of a key as a pill's own drawing is told it, or None if the key doesn't move or zoom
/// anything in the drawing.
fn surface_key_name(bar_action: Option<BarAction>, key: &Key) -> Option<&str> {
    let key_name = match bar_action {
        Some(BarAction::Left) => "left",
        Some(BarAction::Right) => "right",
        Some(BarAction::Up) => "up",
        Some(BarAction::Down) => "down",
        _ => key.name(),
    };
    let surface_keys =
        ["left", "right", "up", "down", "pageup", "pagedown", "home", "end", "plus", "minus", "equal"];
    surface_keys.contains(&key_name).then_some(key_name)
}

fn arrow_direction(bar_action: BarAction) -> Option<Direction> {
    Some(match bar_action {
        BarAction::Left => Direction::Left,
        BarAction::Right => Direction::Right,
        BarAction::Up => Direction::Up,
        BarAction::Down => Direction::Down,
        _ => return None,
    })
}
