//! An open card or panel: its content, and its frame while it opens or closes.

use crate::{
    choices::Choices,
    cover::Cover,
    elements::{self, CardContext, Element, FormatSettings},
    nodes,
    screen_bar::{CardTimings, TabPosition},
};
use gtk::{accessible::Property, prelude::*};
use gtk4 as gtk;
use ostrobar_core::{
    card::{CardKind, Rect, eased_progress},
    focus_moves::{self, Direction},
    spoken,
    theme::Theme,
};
use ostrobar_protocol::view::{Part, View};
use std::rc::Rc;

pub struct Sheet {
    pub tab_position: TabPosition,
    pub part: Part,
    pub kind: CardKind,
    /// Whether the card grows out of its pill alone, and not out of the whole box.
    pub grows_from_pill: bool,
    pub view: View,
    content: Element,
    /// The content, which scrolls when there isn't room for all of it.
    pub body: gtk::ScrolledWindow,
    pub heading: gtk::Widget,
    context: Rc<CardContext>,
    /// The place of the frame where its movement started, where it is now, and where it is going.
    start_frame: Rect,
    pub current_frame: Rect,
    pub target_frame: Rect,
    /// When the movement started, in microseconds. None until its first frame.
    moving_since: Option<i64>,
    is_moving: bool,
    /// How much of the content is visible, from 0 to 1.
    pub opacity: f32,
    /// The value of `opacity` when the fading started.
    start_opacity: f32,
    /// When the fading started, in microseconds. None until its first frame.
    fading_since: Option<i64>,
    pub is_closing: bool,
    /// The pictures that the tab has too, when the card grows out of its pill. Each one moves from its place
    /// on the tab to its place in the card.
    moving_covers: Vec<MovingCover>,
}

/// A picture that moves together with the frame. It is found by its id, and its places are like those of the
/// frame.
struct MovingCover {
    id: String,
    start_area: Rect,
    current_area: Rect,
    target_area: Rect,
    /// The radius of its corners at the start, now and at the end.
    corner_radii: (f32, f32, f32),
}

/// The space above and below the content of a card, in pixels. The ring that shows the keyboard focus goes
/// this far outside an element without padding, and would otherwise be cut off at the edge of the content.
pub const FOCUS_RING_SPACE: i32 = 5;

fn set_body_content(body: &gtk::ScrolledWindow, content: &Element) {
    content.widget.set_margin_top(FOCUS_RING_SPACE);
    content.widget.set_margin_bottom(FOCUS_RING_SPACE);
    body.set_child(Some(&content.widget));
}

impl Sheet {
    /// Builds the card and puts it in `parent`, but doesn't show it yet.
    pub fn new(
        parent: &impl IsA<gtk::Widget>,
        tab_position: TabPosition,
        part: Part,
        (kind, grows_from_pill): (CardKind, bool),
        view: View,
        context: Rc<CardContext>,
    ) -> Self {
        let content = Element::new(&view.root, &context);
        let body = gtk::ScrolledWindow::builder()
            .focusable(false)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .build();
        set_body_content(&body, &content);
        body.update_property(&[Property::Label(&view.title)]);
        let heading = context.heading(&view.title);
        body.set_parent(parent);
        heading.set_parent(parent);
        body.set_child_visible(false);
        heading.set_child_visible(false);
        Self {
            tab_position,
            part,
            kind,
            grows_from_pill,
            view,
            content,
            body,
            heading,
            context,
            start_frame: Rect::default(),
            current_frame: Rect::default(),
            target_frame: Rect::default(),
            moving_since: None,
            is_moving: false,
            opacity: 0.0,
            start_opacity: 0.0,
            fading_since: None,
            is_closing: false,
            moving_covers: Vec::new(),
        }
    }

    /// Whether the card is drawn with this theme.
    pub fn has_theme(&self, theme: &Theme) -> bool {
        *self.context.theme == *theme
    }

    /// Whether the user is dragging something in the card with the cursor. That would be lost if the card
    /// was built again.
    pub fn is_dragging(&self) -> bool {
        self.content.is_dragged()
    }

    pub fn formats(&self) -> &FormatSettings {
        &self.context.formats
    }

    /// Takes the place of another card as that one is now, with the same frame and the keyboard focus at the
    /// same element.
    pub fn take_over_from(&mut self, other: &Self, focus: Option<&gtk::Widget>) {
        (self.start_frame, self.current_frame, self.target_frame) =
            (other.current_frame, other.current_frame, other.current_frame);
        (self.opacity, self.start_opacity) = (other.opacity, other.opacity);
        self.body.set_child_visible(true);
        self.heading.set_child_visible(true);
        // It is the same view with another look, so each element has one that matches it.
        if self.view.root == other.view.root {
            self.content.copy_unsent_values(&other.content);
        }
        elements::copy_scroll_adjustment(&self.body, &other.body);
        self.content.copy_scroll_position(&other.content);
        if let Some(focus_path) = focus.and_then(|f| other.content.path_to(f)) {
            self.content.focus_path(&focus_path);
        }
    }

    /// Continues from the pill's other view, when a peek becomes a full card. The text that has been typed is
    /// taken over. Returns the id of the field with the keyboard focus and the cursor's position in its text.
    pub fn take_typed_text_from(&self, other: &Self) -> Option<(String, i32)> {
        self.content.copy_text_fields(&other.content);
        let field = other.focused_text_field()?;
        Some((other.element_id(field.upcast_ref())?, field.position()))
    }

    /// Moves the keyboard focus to that field, with the cursor at the same position as before.
    pub fn continue_in_field(&self, field_id: &str, cursor: i32) {
        if let Some(field) = self.content.find_focus_target(field_id) {
            field.grab_focus();
        }
        self.set_cursor(cursor);
    }

    /// Returns the text field in this card that has the keyboard focus.
    fn focused_text_field(&self) -> Option<gtk::Entry> {
        let focus = self.body.root().and_then(|root| root.focus())?;
        focus.ancestor(gtk::Entry::static_type()).and_downcast().filter(|_| self.has_keyboard())
    }

    /// Puts the cursor at `cursor` in the text, with nothing selected, so that what is typed next is added. -1 is
    /// the end of the text.
    pub fn set_cursor(&self, cursor: i32) {
        if let Some(field) = self.focused_text_field() {
            field.set_position(cursor);
        }
    }

    /// Adds this text at the cursor, in the text field that has the keyboard focus.
    pub fn type_text(&self, text: &str) {
        if let Some(field) = self.focused_text_field() {
            let mut cursor = field.position();
            field.insert_text(text, &mut cursor);
            field.set_position(cursor);
        }
    }

    /// Whether the card has a field that wants the keyboard focus as soon as the card opens.
    pub fn has_autofocus_field(&self) -> bool {
        self.view.root.has_field_focused_in_peek()
    }

    /// Returns the choices that the text field with the keyboard focus controls.
    pub fn controlled_choices(&self, focus: &gtk::Widget) -> Option<Choices> {
        self.content.find_focus_target(self.content.controlled_choices(focus)?)?.downcast_ref().cloned()
    }

    /// Shows a new version of the pill's view. The frame changes when the card is laid out next.
    pub fn set_view(&mut self, view: &View) {
        if *view == self.view {
            return;
        }
        let old_messages = spoken::announced_texts(&self.view.root);
        self.update_content(view);
        // This comes last, because a screen reader stops talking when the keyboard focus moves.
        let new_messages =
            spoken::announced_texts(&view.root).into_iter().filter(|message| !old_messages.contains(message));
        new_messages
            .for_each(|message| self.body.announce(&message, gtk::AccessibleAnnouncementPriority::Medium));
    }

    fn update_content(&mut self, view: &View) {
        if view.title != self.view.title {
            if let (Some(parent), old_heading) = (self.heading.parent(), self.heading.clone()) {
                self.heading = self.context.heading(&view.title);
                self.heading.set_parent(&parent);
                old_heading.unparent();
            }
            self.body.update_property(&[Property::Label(&view.title)]);
        }
        let focus = self.body.root().and_then(|root| root.focus());
        let old_path = focus
            .clone()
            .filter(|_| self.has_keyboard())
            .map(|focus| self.content.path_to(&focus).unwrap_or_default());
        let old_path_ids = old_path.as_ref().map(|path| self.content.ids_along(path));
        let is_focus_chosen = view.focus != self.view.focus;
        if self.content.update(&view.root) {
            set_body_content(&self.body, &self.content);
        }
        self.view = view.clone();
        let focused_widget = self.body.root().and_then(|root| root.focus());
        // The element that had the keyboard focus is now at another place, for example because a list was
        // sorted again. The focus goes along with it.
        if let (Some(path), Some(old_path_ids)) = (&old_path, &old_path_ids)
            && !is_focus_chosen
            && self.content.ids_along(path) != *old_path_ids
            && let Some(id) = old_path_ids.last().filter(|id| !id.is_empty())
            && !self.content.passes_group(path)
            && let Some(moved_element) = self.content.find_focus_target(id)
        {
            // A field that already has the focus would get all its text selected.
            if !focused_widget
                .is_some_and(|focus| focus == *moved_element || focus.is_ancestor(moved_element))
            {
                moved_element.grab_focus();
            }
            return;
        }
        // The element that had the keyboard focus was removed, and the container has already given the focus to
        // what took its place. What the pill has chosen for this view comes before that.
        if let (Some(path), Some(old_path_ids)) = (&old_path, &old_path_ids)
            && is_focus_chosen
            && self.has_keyboard()
            && focused_widget != focus
            && self.content.ids_along(path) != *old_path_ids
        {
            return self.take_focus(false);
        }
        // The element that had the keyboard focus is gone. The focus goes to the nearest one, or else to
        // where it starts in the card. Without this, GTK would choose a place by itself.
        if let (Some(path), Some(old_path_ids)) = (old_path, old_path_ids)
            && !self.has_keyboard()
        {
            let matching_depth = self
                .content
                .ids_along(&path)
                .iter()
                .zip(&old_path_ids)
                .take_while(|(new_id, old_id)| new_id == old_id)
                .count();
            let layout_tree = self.content.layout_tree(self.body.upcast_ref(), false);
            let nearest_path = focus_moves::nearest_remaining_stop(&layout_tree, &path, matching_depth)
                .filter(|_| !is_focus_chosen);
            if !nearest_path.is_some_and(|nearest_path| self.content.focus_path(&nearest_path)) {
                self.take_focus(false);
            }
        }
    }

    fn has_keyboard(&self) -> bool {
        let focus = self.body.root().and_then(|root| root.focus());
        focus.is_some_and(|focus| focus.is_ancestor(&self.body))
    }

    /// Gives the keyboard focus to the element that the pill has chosen, or else to the first one that can be
    /// used. If `from_top` is true, because the card was opened with the keyboard, it goes to the first element of
    /// all, so that a screen reader starts at the top.
    pub fn take_focus(&self, from_top: bool) {
        let chosen_element = self.view.focus.as_ref().and_then(|id| self.content.find_focus_target(id));
        if chosen_element.is_some_and(gtk::prelude::WidgetExt::grab_focus) {
            return;
        }
        let first_usable = self.content.first_usable().filter(|_| !from_top);
        if !first_usable.is_some_and(gtk::prelude::WidgetExt::grab_focus) {
            self.body.child_focus(gtk::DirectionType::TabForward);
        }
    }

    /// Returns the id of the element with the keyboard focus, or of the nearest one around it that has an id.
    pub fn element_id(&self, focus: &gtk::Widget) -> Option<String> {
        self.content.nearest_id(focus).map(Into::into)
    }

    /// Returns the action that Esc sends instead of closing the card, when the keyboard focus is on `focus`.
    pub fn back_action(&self, focus: &gtk::Widget) -> Option<String> {
        self.content.back_action(focus).map(Into::into)
    }

    /// Returns the action that ← and → send there, instead of moving the slider.
    pub fn step_action(&self, focus: &gtk::Widget) -> Option<String> {
        self.content.step_action(focus).map(Into::into)
    }

    /// Moves the keyboard focus with an arrow key. Returns false if there is nothing more in that direction.
    pub fn move_focus(&self, focus: &gtk::Widget, direction: Direction) -> bool {
        let Some(path) = self.content.path_to(focus) else { return false };
        if self.content.send_arrow_key(&path, direction) {
            return true;
        }
        let target_path = focus_moves::next_stop(
            &self.content.layout_tree(self.body.upcast_ref(), false),
            &path,
            direction,
        );
        target_path.is_some_and(|target_path| self.content.focus_path(&target_path))
    }

    /// Sets where the frame starts, without any movement.
    pub fn set_frame(&mut self, frame: Rect) {
        (self.current_frame, self.target_frame, self.start_frame) = (frame, frame, frame);
    }

    /// Continues from where another card of the same pill or box is now.
    pub fn continue_movement_of(&mut self, other: &Self) {
        self.set_frame(other.current_frame);
        self.moving_covers = other.moving_covers.iter().map(MovingCover::stopped).collect();
    }

    /// Sets where the pictures are going: to their places in the card when it opens, and to their places on
    /// the tab when it closes. `tab_covers` are the pictures on the tab, and `area_of` returns the place of a picture.
    pub fn place_covers(&mut self, tab_covers: &[Cover], area_of: impl Fn(&Cover) -> Option<Rect>) {
        for card_cover in self.card_covers() {
            let id = card_cover.widget_name();
            let Some(tab_cover) = tab_covers.iter().find(|cover| cover.widget_name() == id) else { continue };
            let (Some(tab_area), Some(card_area)) = (area_of(tab_cover), area_of(&card_cover)) else {
                continue;
            };
            card_cover.set_drawn_by_bar(true);
            let index =
                self.moving_covers.iter().position(|moving_cover| moving_cover.id == id).unwrap_or_else(
                    || {
                        let corner_radii = (tab_cover.radius(), tab_cover.radius(), tab_cover.radius());
                        self.moving_covers.push(MovingCover {
                            id: id.into(),
                            start_area: tab_area,
                            current_area: tab_area,
                            target_area: tab_area,
                            corner_radii,
                        });
                        self.moving_covers.len() - 1
                    },
                );
            let moving_cover = &mut self.moving_covers[index];
            let (target_area, target_radius) = if self.is_closing {
                (tab_area, tab_cover.radius())
            } else {
                (card_area, card_cover.radius())
            };
            // If the card is laid out again while it isn't moving, the picture goes to its new place at once.
            if moving_cover.target_area != target_area {
                (moving_cover.start_area, moving_cover.target_area) =
                    (moving_cover.current_area, target_area);
                moving_cover.corner_radii =
                    (moving_cover.corner_radii.1, moving_cover.corner_radii.1, target_radius);
                if !self.is_moving {
                    moving_cover.advance(1.0);
                }
            }
        }
    }

    fn card_covers(&self) -> Vec<Cover> {
        if self.grows_from_pill { nodes::find_all(&self.content.widget) } else { Vec::new() }
    }

    /// Draws the pictures where they are at this moment.
    pub fn draw_covers(&self, snapshot: &gtk::Snapshot) {
        for card_cover in self.card_covers() {
            if let Some(moving_cover) =
                self.moving_covers.iter().find(|moving_cover| moving_cover.id == card_cover.widget_name())
            {
                card_cover.draw(snapshot, moving_cover.current_area, moving_cover.corner_radii.1);
            }
        }
    }

    pub fn move_frame_to(&mut self, target_frame: Rect) {
        if target_frame != self.target_frame {
            (self.start_frame, self.target_frame, self.moving_since, self.is_moving) =
                (self.current_frame, target_frame, None, true);
        }
    }

    pub fn start_closing(&mut self) {
        self.is_closing = true;
        self.start_fading();
    }

    pub fn start_fading(&mut self) {
        (self.start_opacity, self.fading_since) = (self.opacity, None);
    }

    /// Moves the frame, the pictures and the fading one step forward. `frame_time` is the time of the screen's
    /// frame in microseconds, and `duration_ms` is how long the movement lasts in milliseconds. Returns false when
    /// everything has arrived.
    pub fn advance_animation(&mut self, frame_time: i64, duration_ms: f32, timings: CardTimings) -> bool {
        let elapsed_ms = |start_time: &mut Option<i64>| {
            (frame_time - *start_time.get_or_insert(frame_time)) as f32 / 1000.0
        };
        if self.is_moving {
            let progress = eased_progress(elapsed_ms(&mut self.moving_since), duration_ms);
            self.current_frame = self.start_frame.toward(self.target_frame, progress);
            self.moving_covers.iter_mut().for_each(|moving_cover| moving_cover.advance(progress));
            self.is_moving = progress < 1.0;
        }
        let target_opacity = if self.is_closing { 0.0 } else { 1.0 };
        if self.opacity != target_opacity {
            let fade_ms = if self.is_closing { timings.fade_out } else { timings.fade_in }.as_millis() as f32;
            let progress = if duration_ms == 0.0 || fade_ms == 0.0 {
                1.0
            } else {
                (elapsed_ms(&mut self.fading_since) / fade_ms).min(1.0)
            };
            self.opacity = self.start_opacity + (target_opacity - self.start_opacity) * progress;
        }
        self.is_moving || self.opacity != target_opacity
    }

    pub fn has_closed(&self) -> bool {
        self.is_closing && !self.is_moving && self.opacity == 0.0
    }

    pub fn remove_from_parent(&self) {
        self.body.unparent();
        self.heading.unparent();
    }
}

impl MovingCover {
    fn advance(&mut self, progress: f32) {
        self.current_area = self.start_area.toward(self.target_area, progress);
        self.corner_radii.1 = self.corner_radii.0 + (self.corner_radii.2 - self.corner_radii.0) * progress;
    }

    /// Returns the picture standing still where it is now, so that a new movement can start from there.
    fn stopped(&self) -> Self {
        let corner_radii = (self.corner_radii.1, self.corner_radii.1, self.corner_radii.1);
        Self {
            id: self.id.clone(),
            start_area: self.current_area,
            current_area: self.current_area,
            target_area: self.current_area,
            corner_radii,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ostrobar_protocol::{
        look::{Align, CardWidth, TextSize},
        node::{Kind, Node},
        view::Style,
    };
    use std::collections::BTreeMap;

    fn context() -> Rc<CardContext> {
        Rc::new(CardContext {
            theme: Rc::new(Theme::new("test", &ostrobar_core::Object::new(), &Default::default())),
            formats: FormatSettings::default(),
            label_widths: gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal),
            value_widths: gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal),
            on_used: Box::new(|_, _| {}),
            on_resized: Box::new(|_, _| {}),
            key_tips: BTreeMap::new(),
        })
    }

    fn text(text: &str) -> Node {
        let (size, color) = (TextSize::Body, None);
        Kind::Text { text: text.into(), size, color, bold: false, wrap: false }.into()
    }

    fn button(id: &str) -> Node {
        let button = Kind::Button {
            label: id.into(),
            icon: String::new(),
            action: id.into(),
            accent: false,
            key_prompt: String::new(),
        };
        Node::from(button).id(id)
    }

    fn card(rows: Vec<Node>, focus: &str) -> View {
        View {
            root: Kind::Column { gap: 1.0, align: Align::Fill, children: rows }.into(),
            title: "Example".into(),
            width: CardWidth::M,
            style: Style::default(),
            focus: Some(focus.into()),
        }
    }

    /// Runs in `tests/fields.sh`, because GTK needs a display.
    #[test]
    #[ignore = "it needs a display: run tests/fields.sh"]
    fn the_keyboard_stays_on_a_button_when_a_message_comes_before_it() {
        gtk::init().expect("a display");
        let buttons = || -> Node {
            let children = vec![button("save"), button("back")];
            Kind::Line { gap: 1.0, align: Align::Center, wrap: false, children }.into()
        };
        let form = card(vec![button("search"), text("Found"), buttons()], "search");
        let saving = card(vec![text("Saving").id("saving"), buttons()], "save");
        let failed_rows =
            vec![button("search"), text("Found"), text("Not saved").id("said").announce(), buttons()];
        let failed = card(failed_rows, "save");
        let focused_id = |steps: &[&View]| {
            let window = gtk::Window::new();
            let parent = gtk::Box::new(gtk::Orientation::Vertical, 0);
            window.set_child(Some(&parent));
            let mut sheet =
                Sheet::new(&parent, (0, 0, 0), Part::Full, (CardKind::Card, false), form.clone(), context());
            sheet.body.set_child_visible(true);
            window.present();
            sheet.content.find_focus_target("save").expect("a button").grab_focus();
            for view in steps {
                sheet.set_view(view);
            }
            let focus = sheet.body.root().and_then(|root| root.focus()).expect("the keyboard is somewhere");
            let id = sheet.element_id(&focus);
            sheet.remove_from_parent();
            window.destroy();
            id
        };
        assert_eq!(focused_id(&[&saving, &failed]).as_deref(), Some("save"), "after a while");
        assert_eq!(focused_id(&[&failed]).as_deref(), Some("save"), "at once");
        // The pill's choice counts when the button is gone.
        let done = card(vec![button("search"), text("Saved").id("said"), button("back")], "back");
        assert_eq!(focused_id(&[&done]).as_deref(), Some("back"), "without the button");
    }
}
