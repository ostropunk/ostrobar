//! The view of a card as GTK widgets. A new version of the view changes the widgets that are already there,
//! so that what is in use stays as it is: a slider that is being dragged, text that has been typed, the
//! keyboard focus, and how far a list is scrolled.

mod make;

use crate::{
    apps,
    bars::Bars,
    canvas::Canvas,
    centred::CenteredText,
    choices::Choices,
    cover::Cover,
    pane::{Pane, PaneForm},
    playhead::{PlayPosition, SeekBar},
    style::{ROW_HEIGHT, rgba},
    surface::{Frame, Surface},
    text_area,
    timer::Timer,
};
use gtk::{
    AccessibleRole,
    accessible::{Property, Relation, State},
    gdk, glib, pango,
    prelude::*,
};
use gtk4 as gtk;
use make::{ElementParts, WidgetMaker};
use ostrobar_core::{
    card::Rect,
    clock,
    element_diff::{self, DiffStep},
    focus_moves::{Arrangement, CardPart, Direction},
    theme::Theme,
};
use ostrobar_protocol::{
    look::{Align, Color, TextSize},
    message::ElementValue,
    node::{ChoiceItem, Kind, Node, TextRun},
};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    mem::discriminant,
    rc::Rc,
    time::Duration,
};

/// How long a slider must rest before its value is sent to the pill.
pub const SLIDER_REST_TIME: Duration = Duration::from_millis(120);
/// How long a pill has to take what the user chose, before its own value is shown again.
const ANSWER_TIME: Duration = Duration::from_secs(3);

/// How the user wants the times and percentages that the bar itself writes in a card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatSettings {
    /// Whether the clock has 12 hours instead of 24.
    pub is_12_hour: bool,
    /// How the user's language writes a percentage, such as "{n} %".
    pub percent_pattern: Rc<str>,
}

impl Default for FormatSettings {
    fn default() -> Self {
        Self { is_12_hour: false, percent_pattern: "{n}%".into() }
    }
}

impl FormatSettings {
    /// Writes a share from 0 to 1 as a percentage.
    pub fn percent_text(&self, fraction: f64) -> String {
        self.percent_pattern.replace("{n}", &format!("{:.0}", fraction * 100.0))
    }
}

/// What all the elements of a card share.
pub struct CardContext {
    pub theme: Rc<Theme>,
    pub formats: FormatSettings,
    /// Makes the names beside the fields as wide as the widest of them.
    pub label_widths: gtk::SizeGroup,
    /// Makes the values after the sliders as wide as the widest of them.
    pub value_widths: gtk::SizeGroup,
    /// Called when an element is used, with its action and the value it was set to.
    pub on_used: UsedHandler,
    /// Called when a drawing that the pill makes itself has got its space, with its action and the size. This
    /// is separate from `on_used`, because the user hasn't done anything.
    pub on_resized: ResizedHandler,
    /// The keys for a button's action, shown when the cursor rests on the button. They come from
    /// `Keys::tips`.
    pub key_tips: BTreeMap<String, Vec<String>>,
}

pub type UsedHandler = Box<dyn Fn(&str, Option<ElementValue>)>;
pub type ResizedHandler = Box<dyn Fn(&str, String)>;

/// A node of the view and its widget on the screen.
pub struct Element {
    node: Node,
    /// The whole element, which is what its container holds.
    pub widget: gtk::Widget,
    /// The part of the element that is used, gets the keyboard focus and has the name for screen readers. For
    /// a field, this is the field without its label.
    control: gtk::Widget,
    /// The value beside a slider, or the icon in front in a text field.
    value_or_icon: Option<CenteredText>,
    actions: Rc<Actions>,
    children: Vec<Element>,
    /// Its place in a list and how long the list is, for screen readers.
    list_position: Option<(i32, i32)>,
    /// For a table: what makes the parts of each column equally wide.
    column_widths: Vec<gtk::SizeGroup>,
    context: Rc<CardContext>,
}

/// What the signals of a widget do. It is kept apart from the widget, because an update of the view may
/// change it.
#[derive(Default)]
struct Actions {
    used_action: RefCell<String>,
    edited_action: RefCell<Option<String>>,
    wheel_action: RefCell<Option<String>>,
    other_button_action: RefCell<Option<String>>,
    /// The value of a time field that the pill knows, in minutes after midnight. It is only sent again if it
    /// changes, or on Enter.
    known_minutes: Cell<u16>,
    /// Whether the bar itself is changing the widget now, so that the pill isn't told that the user did it.
    is_changed_by_bar: Cell<bool>,
    /// What follows the number in a slider's text, such as " px", when the text starts with the number. The
    /// bar can then write the text itself while the slider moves. None if the pill's text doesn't start with
    /// the number.
    value_suffix: RefCell<Option<String>>,
    /// Whether a slider sends its value while it moves.
    sends_while_moving: Cell<bool>,
    /// What a button shows while it waits for a key. If it is empty, the button doesn't wait for one.
    key_prompt: RefCell<String>,
    /// The timer of a slider that has moved but hasn't sent its value yet.
    rest_timer: Timer,
    /// Whether times are shown with AM and PM.
    is_12_hour: bool,
    /// What the pill last said that the control shows. It is None if the control has no value, or one that the
    /// user writes as text.
    pill_value: Cell<Option<PillValue>>,
    /// The widget that shows `pill_value`.
    control: glib::WeakRef<gtk::Widget>,
    /// Runs when the pill has had time to take what the user chose.
    answer_timer: Timer,
}

/// The value of a control, as the pill has it.
#[derive(Clone, Copy)]
enum PillValue {
    Switch(bool),
    Chip(bool),
    Option(u32),
    Slider(f64),
    /// Minutes after midnight.
    Time(u16),
    Pad(Option<f32>, Option<f32>),
}

impl Actions {
    fn new(node: &Node, formats: &FormatSettings) -> Rc<Self> {
        let actions = Self { is_12_hour: formats.is_12_hour, ..Self::default() };
        actions.update_from(node);
        Rc::new(actions)
    }

    fn update_from(&self, node: &Node) {
        self.wheel_action.replace(node.wheel.clone());
        self.pill_value.set(match &node.kind {
            Kind::Toggle { on, .. } => Some(PillValue::Switch(*on)),
            Kind::Chip { on, .. } => Some(PillValue::Chip(*on)),
            Kind::DropDown { options, value, .. } => Some(PillValue::Option(option_index(options, value))),
            Kind::Slider { value, .. } => Some(PillValue::Slider(*value)),
            Kind::TimeField { minutes, .. } => Some(PillValue::Time(*minutes)),
            Kind::Pad { x, y, .. } => Some(PillValue::Pad(*x, *y)),
            _ => None,
        });
        let action = match &node.kind {
            Kind::Button { action, .. }
            | Kind::Chip { action, .. }
            | Kind::Toggle { action, .. }
            | Kind::Slider { action, .. }
            | Kind::TextField { action, .. }
            | Kind::TextArea { action, .. }
            | Kind::SecretField { action, .. }
            | Kind::TimeField { action, .. }
            | Kind::DropDown { action, .. }
            | Kind::Choices { action, .. }
            | Kind::Playhead { action, .. }
            | Kind::Press { action, .. }
            | Kind::Surface { action, .. }
            | Kind::Pad { action, .. }
            | Kind::Group { arrow_action: Some(action), .. }
            | Kind::Row { action: Some(action), .. } => action,
            _ => return,
        };
        self.used_action.replace(action.clone());
        if let Kind::Button { key_prompt, .. } = &node.kind {
            self.key_prompt.replace(key_prompt.clone());
        }
        if let Kind::TimeField { minutes, .. } = &node.kind {
            self.known_minutes.set(*minutes);
        }
        if let Kind::Slider { value, text, live, .. } = &node.kind {
            self.sends_while_moving.set(*live);
            let number_text = slider_text(None, *value);
            self.value_suffix.replace(match text {
                Some(text) => text.strip_prefix(&number_text).map(ToOwned::to_owned),
                None => Some(String::new()),
            });
        }
        if let Kind::Press { aside, .. } = &node.kind {
            self.other_button_action.replace(aside.clone());
        }
        if let Kind::TextField { edited, .. }
        | Kind::TextArea { edited, .. }
        | Kind::Choices { mark_moved: edited, .. } = &node.kind
        {
            self.edited_action.replace(edited.clone());
        }
    }

    fn without_sending(&self, change: impl FnOnce()) {
        self.is_changed_by_bar.set(true);
        change();
        self.is_changed_by_bar.set(false);
    }

    fn send(self: &Rc<Self>, context: &CardContext, value: Option<ElementValue>) {
        if !self.is_changed_by_bar.get() {
            let action = self.used_action.borrow().clone();
            (context.on_used)(&action, value);
            if self.pill_value.get().is_some() {
                self.wait_for_answer();
            }
        }
    }

    /// Shows the pill's value again after a while. If the pill has taken what the user chose, that is the same. A pill
    /// that refuses sends nothing, since nothing has changed for it.
    fn wait_for_answer(self: &Rc<Self>) {
        let weak_actions = Rc::downgrade(self);
        self.answer_timer.start(ANSWER_TIME, move || {
            if let Some(actions) = weak_actions.upgrade() {
                actions.show_pill_value();
            }
        });
    }

    fn show_pill_value(self: &Rc<Self>) {
        let (Some(control), Some(value)) = (self.control.upgrade(), self.pill_value.get()) else { return };
        self.without_sending(|| match value {
            PillValue::Switch(is_on) => {
                control.downcast_ref().iter().for_each(|switch: &&gtk::Switch| switch.set_active(is_on))
            }
            PillValue::Chip(is_on) => {
                control.downcast_ref().iter().for_each(|chip: &&gtk::ToggleButton| chip.set_active(is_on))
            }
            PillValue::Option(index) => {
                control.downcast_ref().iter().for_each(|list: &&gtk::DropDown| list.set_selected(index))
            }
            PillValue::Slider(_) if self.is_slider_moving(&control) => self.wait_for_answer(),
            PillValue::Slider(value) => {
                control.downcast_ref().iter().for_each(|scale: &&gtk::Scale| scale.set_value(value))
            }
            PillValue::Time(minutes) => {
                control.downcast_ref().iter().for_each(|entry| self.show_pill_time(entry, minutes))
            }
            PillValue::Pad(..) if is_held(&control) => self.wait_for_answer(),
            PillValue::Pad(x, y) => {
                control.downcast_ref().iter().for_each(|canvas: &&Canvas| canvas.set_point((x, y)))
            }
        });
    }

    /// Shows the pill's time in a time field. If the user has begun to write another time, that is left.
    fn show_pill_time(&self, entry: &gtk::Entry, minutes: u16) {
        let sent_minutes = self.known_minutes.replace(minutes);
        if sent_minutes != minutes && clock::read_time(&entry.text()) == Some(sent_minutes) {
            entry.set_text(&clock::format_time(minutes, self.is_12_hour));
        }
    }

    /// Whether the user is moving this slider, or has just moved it.
    fn is_slider_moving(&self, slider: &gtk::Widget) -> bool {
        self.rest_timer.is_running() || is_held(slider)
    }
}

/// Whether the user holds down a mouse button on this widget.
fn is_held(widget: &gtk::Widget) -> bool {
    widget.state_flags().contains(gtk::StateFlags::ACTIVE)
}

impl Element {
    pub fn new(node: &Node, context: &Rc<CardContext>) -> Self {
        let actions = Actions::new(node, &context.formats);
        let ElementParts { widget, control, value_or_icon, children, column_widths } =
            WidgetMaker { context, actions: &actions }.make(node);
        let target = control.unwrap_or_else(|| widget.clone());
        actions.control.set(Some(&target));
        let is_decoration = node.spoken.as_deref() == Some("");
        if (is_read_only(&node.kind) || node.is_read_as_one()) && !is_decoration {
            // The keyboard can still stop here, so that a screen reader reads it, and so that a list without
            // buttons can be scrolled.
            target.set_focusable(true);
            target.add_css_class("stop");
        }
        if node.wheel.is_some() {
            widget.add_controller(wheel_controller(context, &actions));
        }
        let (node, context) = (node.clone(), context.clone());
        let element = Self {
            node,
            widget,
            control: target,
            value_or_icon,
            actions,
            children,
            list_position: None,
            column_widths,
            context,
        };
        element.set_accessible_name();
        element
    }

    /// Gives a screen reader the element's name, when the widget doesn't have one itself.
    fn set_accessible_name(&self) {
        let own_name = match &self.node.kind {
            Kind::Button { label, .. } | Kind::Chip { label, .. } => label.clone(),
            Kind::Row { label, value, .. } => {
                [label.as_str(), value].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ")
            }
            Kind::Toggle { label, .. }
            | Kind::Slider { label, .. }
            | Kind::TextField { label, .. }
            | Kind::TextArea { label, .. }
            | Kind::SecretField { label, .. }
            | Kind::TimeField { label, .. } => label.clone(),
            // A drop-down gets its name in `name_drop_down`.
            _ => String::new(),
        };
        let name = self.node.spoken.as_ref().unwrap_or(&own_name);
        if !name.is_empty() {
            self.control.update_property(&[Property::Label(name)]);
            // The element may have had nothing to say before.
            if !self.widget.parent().is_some_and(|container| is_in_container_read_as_one(&container)) {
                self.widget.reset_state(gtk::AccessibleState::Hidden);
            }
        } else if self.node.spoken.is_some()
            || matches!(
                self.node.kind,
                Kind::Glyph { .. }
                    | Kind::AppIcon { .. }
                    | Kind::Avatar { .. }
                    | Kind::Picture { .. }
                    | Kind::Cover { .. }
                    | Kind::Bars { .. }
                    | Kind::Drawing { .. }
            )
        {
            self.widget.update_state(&[State::Hidden(true)]);
        }
        match &self.node.spoken_details {
            Some(details) => self.control.update_property(&[Property::Description(details)]),
            None => self.control.reset_property(gtk::AccessibleProperty::Description),
        }
    }

    /// Shows the new version of the same element. Returns true if it got another widget.
    pub fn update(&mut self, node: &Node) -> bool {
        if *node == self.node {
            return false;
        }
        let is_same_kind = discriminant(&node.kind) == discriminant(&self.node.kind)
            && (&node.id, node.grow, node.wheel.is_some(), node.is_read_as_one())
                == (&self.node.id, self.node.grow, self.node.wheel.is_some(), self.node.is_read_as_one());
        if is_same_kind && self.change_control(&node.kind) {
            let is_pad_moved = matches!(node.kind, Kind::Pad { .. }) && node.spoken != self.node.spoken;
            self.actions.update_from(node);
            self.node = node.clone();
            self.set_accessible_name();
            if is_pad_moved && self.has_keyboard_focus() && !self.is_dragged() {
                node.spoken.iter().for_each(|text| announce(&self.control, text));
            }
            return false;
        }
        // The container asked for a fixed size when the old drawing was placed in it, so the new one must be
        // told too.
        let is_fixed = node.grow == self.node.grow && self.canvas().is_some_and(Canvas::is_fixed);
        let new_element = Self::new(node, &self.context);
        new_element.keep_typed_text(self);
        *self = new_element;
        if let Some(canvas) = self.canvas().filter(|_| is_fixed) {
            canvas.fix_size();
        }
        true
    }

    /// Changes the widget to match the new version. Returns false if that can't be done, and a new widget is
    /// needed.
    fn change_control(&mut self, new_kind: &Kind) -> bool {
        let actions = self.actions.clone();
        match (&self.node.kind, new_kind) {
            (Kind::Button { .. } | Kind::Chip { .. }, _) => self.with_control(|button: &gtk::Button| {
                actions.without_sending(|| self.context.update_button(button, new_kind, self.node.grow));
            }),
            (Kind::Row { action: Some(_), .. }, Kind::Row { action: Some(_), .. }) => {
                self.with_control(|button: &gtk::Button| {
                    button.set_child(Some(&self.context.row_content(new_kind)))
                })
            }
            (Kind::Toggle { label, icon, .. }, Kind::Toggle { label: new_label, icon: new_icon, on, .. })
                if (label, icon) == (new_label, new_icon) =>
            {
                self.with_control(|switch: &gtk::Switch| actions.without_sending(|| switch.set_active(*on)))
            }
            (
                Kind::Slider { label, min, max, step, color, text: old_text, .. },
                Kind::Slider {
                    label: new_label,
                    min: new_min,
                    max: new_max,
                    step: new_step,
                    color: new_color,
                    value,
                    text,
                    ..
                },
            ) if (label, min, max, step, old_text.is_some())
                == (new_label, new_min, new_max, new_step, text.is_some()) =>
            {
                self.with_control(|scale: &gtk::Scale| {
                    recolor(scale, color.as_ref(), new_color.as_ref());
                    self.move_slider(scale, *value, text.as_deref());
                })
            }
            (
                Kind::TextField { label, icon, text, .. },
                Kind::TextField { label: new_label, icon: new_icon, text: new_text, placeholder, .. },
            ) if (label, icon.is_empty()) == (new_label, new_icon.is_empty()) => {
                self.with_control(|entry: &gtk::Entry| {
                    entry.set_placeholder_text(Some(placeholder));
                    if let Some(front_icon) = &self.value_or_icon {
                        front_icon.set_text(self.context.icon_character(new_icon));
                    }
                    if text != new_text && entry.text() != *new_text {
                        actions.without_sending(|| entry.set_text(new_text));
                        entry.set_position(-1);
                    }
                })
            }
            (
                Kind::TextArea { label, rows, text, .. },
                Kind::TextArea { label: new_label, rows: new_rows, text: new_text, .. },
            ) if (label, rows) == (new_label, new_rows) => self.with_control(|area: &gtk::TextView| {
                if text != new_text && text_area::text_of(area) != *new_text {
                    actions.without_sending(|| text_area::set_text(area, new_text));
                }
            }),
            (
                Kind::SecretField { label, placeholder, .. },
                Kind::SecretField { label: new_label, placeholder: new_placeholder, .. },
            ) => (label, placeholder) == (new_label, new_placeholder),
            (Kind::TimeField { label, .. }, Kind::TimeField { label: new_label, minutes, .. })
                if label == new_label =>
            {
                self.with_control(|entry: &gtk::Entry| {
                    entry.set_text(&clock::format_time(*minutes, self.context.formats.is_12_hour))
                })
            }
            (
                Kind::DropDown { label, options, .. },
                Kind::DropDown { label: new_label, options: new_options, value, .. },
            ) if (label, options) == (new_label, new_options) => self.with_control(|list: &gtk::DropDown| {
                actions.without_sending(|| list.set_selected(option_index(options, value)))
            }),
            (Kind::Stack { .. }, _) => false,
            (old, _) if !self.children.is_empty() && is_same_container(old, new_kind) => {
                self.update_container(new_kind);
                true
            }
            _ => self.change_custom_control(new_kind),
        }
    }

    /// Does the same as `change_control` for the bar's own types of widgets.
    fn change_custom_control(&self, new_kind: &Kind) -> bool {
        match (&self.node.kind, new_kind) {
            (
                Kind::Choices { tiles, rows, .. },
                Kind::Choices { tiles: new_tiles, rows: new_rows, items, marked, empty, .. },
            ) if (tiles, rows) == (new_tiles, new_rows) => {
                self.with_control(|choices: &Choices| self.update_choices(choices, items, marked, empty))
            }
            (
                Kind::Meter { label, text: None, .. },
                Kind::Meter { label: new_label, value, text: None, color },
            ) if label.is_empty() && new_label.is_empty() => self.with_control(|meter: &Pane| {
                meter.set_form(self.context.meter_form(*value, color.as_ref()));
                set_meter_value(meter, *value, &self.context.formats.percent_text(*value));
            }),
            (
                Kind::Marquee { size, color, bold, .. },
                Kind::Marquee { text, size: new_size, color: new_color, bold: new_bold },
            ) if (size, color, bold) == (new_size, new_color, new_bold) => {
                self.with_control(|text_line: &CenteredText| {
                    text_line.set_text(text);
                    text_line.set_visible(!text.is_empty());
                })
            }
            (Kind::Cover { icon, rows, .. }, Kind::Cover { icon: new_icon, rows: new_rows, path })
                if (icon, rows) == (new_icon, new_rows) =>
            {
                self.with_control(|cover: &Cover| cover.set_path(path))
            }
            (
                Kind::Bars { values, direction, colors },
                Kind::Bars { values: new_values, direction: new_direction, colors: new_colors },
            ) if (values.len(), direction, colors) == (new_values.len(), new_direction, new_colors) => {
                self.with_control(|bars: &Bars| bars.set_values(new_values))
            }
            (
                Kind::Surface { rows, view_only, action, .. },
                Kind::Surface {
                    rows: new_rows,
                    view_only: new_view_only,
                    action: new_action,
                    path,
                    width,
                    height,
                    frame,
                },
            ) if (rows, view_only, action) == (new_rows, new_view_only, new_action) => {
                self.with_control(|surface: &Surface| {
                    surface.load_frame(Frame { path: path.clone(), size: (*width, *height), number: *frame });
                })
            }
            (Kind::Playhead { step, .. }, Kind::Playhead { step: new_step, at, length, runs, .. })
                if step == new_step =>
            {
                // The element's control is the scale inside this widget, so `with_control` can't be used.
                let Some(seek_bar) = self.widget.downcast_ref::<SeekBar>() else { return false };
                self.actions
                    .without_sending(|| seek_bar.set_position(PlayPosition::new(*at, *length, *runs)));
                true
            }
            (
                Kind::Pad { width, height, step, .. },
                Kind::Pad { width: new_width, height: new_height, step: new_step, shapes, x, y, .. },
            ) if (width, height, step) == (new_width, new_height, new_step) => {
                self.with_control(|canvas: &Canvas| canvas.update_pad(shapes, (*x, *y)))
            }
            _ => false,
        }
    }

    /// Calls `change` with the part that is used, if it is a widget of this type. Returns whether it was.
    fn with_control<W: IsA<gtk::Widget>>(&self, change: impl FnOnce(&W)) -> bool {
        self.control.downcast_ref().map(change).is_some()
    }

    /// Moves a slider to the pill's value, unless the user is moving it.
    fn move_slider(&self, scale: &gtk::Scale, value: f64, text: Option<&str>) {
        let is_user_moving = self.actions.is_slider_moving(scale.upcast_ref());
        if !is_user_moving {
            self.actions.without_sending(|| scale.set_value(value));
        }
        if let Some(value_label) = self.value_or_icon.as_ref().filter(|_| !is_user_moving || text.is_some()) {
            value_label.set_text(&slider_text(text, value));
        }
    }

    fn update_choices(&self, choices: &Choices, items: &[ChoiceItem], current: &str, empty: &str) {
        let had_current = choices.current_id().is_some();
        if choices.set_items(items, current, self.context.empty_choices_text(empty)) {
            // Tells which item Enter would choose now.
            let current_text = choices.spoken_text().or_else(|| had_current.then(|| empty.to_owned()));
            current_text.iter().for_each(|text| announce(choices.upcast_ref(), text));
        } else if let Kind::Choices { items: old_items, empty: old_empty, .. } = &self.node.kind
            && old_items.is_empty()
            && items.is_empty()
            && old_empty != empty
        {
            // It is still empty, but for another reason, such as "No matches" after "Searching…".
            announce(choices.upcast_ref(), empty);
        }
    }

    /// Updates a container with the elements that are in it now.
    fn update_container(&mut self, new_kind: &Kind) {
        self.update_children(new_kind);
        if let Kind::Group { current, arrow_action, .. } = new_kind {
            // Without `arrow_action`, the bar moves the keyboard focus in the group by itself, and the pill
            // isn't told where it is. So the focus stays on the element that the user pressed.
            let focused_widget = self.focused_widget().filter(|_| arrow_action.is_none());
            match focused_widget {
                Some(focused_widget) => {
                    self.children.iter().for_each(|c| c.set_only_tab_stop(Some(&focused_widget)))
                }
                None => set_current_tab_stop(&self.children, current),
            }
            // The pill has moved the current element, so the keyboard focus follows.
            if arrow_action.is_some()
                && self.has_keyboard_focus()
                && let Some(current_widget) = self.children.iter().find_map(|c| c.find_focus_target(current))
            {
                current_widget.grab_focus();
            }
        }
        if let Kind::Table { .. } = new_kind {
            align_columns(&mut self.column_widths, &self.children);
        }
    }

    fn update_children(&mut self, new_kind: &Kind) {
        let new_container = Node::from(new_kind.clone());
        let new_nodes = new_container.children();
        // In a grid, the place of an element is given by its number, so there they are all matched by it.
        let matches_by_position = self.widget.is::<gtk::Grid>();
        let id_to_match = |node: &'_ Node| node.id.clone().filter(|_| !matches_by_position);
        let old_ids: Vec<_> = self.children.iter().map(|c| id_to_match(&c.node)).collect();
        let new_ids: Vec<_> = new_nodes.iter().map(id_to_match).collect();
        let old_id_texts: Vec<_> = old_ids.iter().map(Option::as_deref).collect();
        let new_id_texts: Vec<_> = new_ids.iter().map(Option::as_deref).collect();
        let steps = element_diff::steps_between(&old_id_texts, &new_id_texts);
        let mut old_children = std::mem::take(&mut self.children).into_iter();
        let mut lost_focus_index = None;
        for step in steps {
            let i = self.children.len();
            match step {
                DiffStep::Remove => {
                    let Some(removed_child) = old_children.next() else { continue };
                    if removed_child.has_keyboard_focus() {
                        lost_focus_index = Some(i);
                    }
                    remove_from_container(&self.widget, &removed_child.widget);
                }
                DiffStep::Insert => {
                    let child = Self::new(&new_nodes[i], &self.context);
                    place_in_container(&self.widget, new_kind, i, &child, None);
                    // It is now last, but some of the old ones come after it.
                    if old_children.len() > 0 {
                        child.widget.insert_after(&self.widget, self.children.last().map(|c| &c.widget));
                    }
                    self.children.push(child);
                }
                DiffStep::Keep => {
                    let Some(mut child) = old_children.next() else { continue };
                    let (old_widget, had_focus) = (child.widget.clone(), child.has_keyboard_focus());
                    if child.update(&new_nodes[i]) {
                        place_in_container(&self.widget, new_kind, i, &child, Some(&old_widget));
                        if had_focus {
                            child.take_keyboard_focus();
                        }
                    }
                    self.children.push(child);
                }
            }
        }
        // The element that had the keyboard focus is gone, so the focus goes to the one that took its place.
        if let Some(replacement) = lost_focus_index.and_then(|i| self.children.get(i)) {
            replacement.take_keyboard_focus();
        }
        update_list_positions(new_kind, &mut self.children);
    }

    fn take_keyboard_focus(&self) {
        self.control.grab_focus();
        // GTK selects all the text of a field that gets the focus, and the next letter would then replace it.
        if let Some(field) = self.control.downcast_ref::<gtk::Entry>() {
            field.set_position(-1);
        }
    }

    /// Whether the keyboard focus is on the element or inside it, such as on a field's text or a drop-down's
    /// button.
    fn has_keyboard_focus(&self) -> bool {
        self.focused_widget().is_some()
    }

    /// Returns the widget with the keyboard focus, if it is this element or inside it.
    fn focused_widget(&self) -> Option<gtk::Widget> {
        let focus = self.control.root().and_then(|root| root.focus());
        focus.filter(|focus| *focus == self.control || focus.is_ancestor(&self.control))
    }

    /// Whether this is one of the parts that a group consists of: a button, or a container that is read as
    /// one thing.
    fn is_group_part(&self) -> bool {
        self.control.is::<gtk::Button>() || self.node.is_read_as_one()
    }

    /// Makes this the only part in the group that the Tab key stops at. If `tab_stop` is None, it can stop at all
    /// of them.
    fn set_only_tab_stop(&self, tab_stop: Option<&gtk::Widget>) {
        if self.is_group_part() {
            return self.control.set_focusable(tab_stop.is_none_or(|widget| *widget == self.control));
        }
        self.children.iter().for_each(|c| c.set_only_tab_stop(tab_stop));
    }

    /// Describes how the element is built, so that `ostrobar_core::steps` can find where an arrow key goes.
    /// `is_in_group` means that it is inside a group, where the arrow keys can go to every button.
    pub fn layout_tree(&self, relative_to: &gtk::Widget, is_in_group: bool) -> CardPart {
        let is_visible = self.widget.is_visible();
        let is_group = matches!(self.node.kind, Kind::Group { .. });
        let is_part = self.is_group_part();
        let layout = match &self.node.kind {
            Kind::Column { .. } | Kind::Table { .. } => Arrangement::List,
            Kind::Line { wrap: true, .. } => Arrangement::Flow,
            // A grid with only one row is a line with equal parts.
            Kind::Line { children, .. } if has_panes(children) => Arrangement::Panes,
            Kind::Grid { columns, children, .. }
                if children.len() <= usize::from(*columns) && has_panes(children) =>
            {
                Arrangement::Panes
            }
            Kind::Line { .. } => Arrangement::Row,
            Kind::Grid { columns, .. } => Arrangement::Grid(usize::from(*columns).max(1)),
            _ => Arrangement::Plain,
        };
        let bounds = self
            .widget
            .compute_bounds(relative_to)
            .map_or_else(Rect::default, |b| Rect::new(b.x(), b.y(), b.width(), b.height()));
        let is_stop = is_visible
            && self.control.is_sensitive()
            && !is_group
            && (self.can_have_focus() || is_in_group && is_part);
        let mut children = Vec::new();
        if is_visible && !is_stop {
            children
                .extend(self.children.iter().map(|c| c.layout_tree(relative_to, is_in_group || is_group)));
        }
        CardPart {
            layout,
            can_focus: is_stop,
            is_group,
            is_current: is_part && self.control.is_focusable(),
            rect: bounds,
            children,
        }
    }

    /// Whether the keyboard focus can be on this element. In a text field, a drop-down and a drawing, it is
    /// really on something inside: the text, the button and the areas that can be clicked.
    fn can_have_focus(&self) -> bool {
        let control = &self.control;
        let is_one_thing = matches!(self.node.kind, Kind::Press { .. }) || self.node.is_read_as_one();
        let has_elements = !is_one_thing && !self.node.children().is_empty();
        // A drawing without areas has nothing that can get the focus, so an arrow key would get stuck in
        // front of it.
        let has_areas = matches!(&self.node.kind, Kind::Drawing { areas, .. } if !areas.is_empty());
        let can_focus_inside = control.is::<gtk::Editable>() || control.is::<gtk::DropDown>() || has_areas;
        !has_elements && (control.is_focusable() || can_focus_inside)
    }

    /// Returns the ids of the elements along a path down from this one, as far as the path exists. An element
    /// without an id gives an empty text.
    pub fn ids_along(&self, path: &[usize]) -> Vec<String> {
        let next_id = |element: &mut &Self, i: &usize| {
            *element = element.children.get(*i)?;
            Some(element.node.id.clone().unwrap_or_default())
        };
        path.iter().scan(self, next_id).collect()
    }

    /// Whether there is a group along this path. A group decides by itself where the keyboard focus is.
    pub fn passes_group(&self, path: &[usize]) -> bool {
        matches!(self.node.kind, Kind::Group { .. })
            || path
                .split_first()
                .is_some_and(|(i, rest)| self.children.get(*i).is_some_and(|c| c.passes_group(rest)))
    }

    /// Returns the path down to the element that a widget is in.
    pub fn path_to(&self, widget: &gtk::Widget) -> Option<Vec<usize>> {
        if *widget != self.widget && !widget.is_ancestor(&self.widget) {
            return None;
        }
        let path_in_child = self.children.iter().enumerate().find_map(|(i, c)| {
            let mut path = vec![i];
            path.extend(c.path_to(widget)?);
            Some(path)
        });
        Some(path_in_child.unwrap_or_default())
    }

    /// Takes over the text that has been typed but not sent, and the positions of the sliders, from another
    /// card with the same elements.
    pub fn copy_unsent_values(&self, other: &Self) {
        if let (Some(own_scale), Some(other_scale)) =
            (self.control.downcast_ref::<gtk::Scale>(), other.control.downcast_ref::<gtk::Scale>())
        {
            self.actions.without_sending(|| own_scale.set_value(other_scale.value()));
        }
        self.copy_typed_text(other);
        self.children
            .iter()
            .zip(&other.children)
            .for_each(|(child, other_child)| child.copy_unsent_values(other_child));
    }

    /// Takes over the text and the position of the cursor from another field, with one or several lines. Does nothing if
    /// one of them isn't a field.
    fn copy_typed_text(&self, other: &Self) {
        if let (Some(own_field), Some(other_field)) = (
            self.control.dynamic_cast_ref::<gtk::Editable>(),
            other.control.dynamic_cast_ref::<gtk::Editable>(),
        ) {
            self.actions.without_sending(|| own_field.set_text(&other_field.text()));
            own_field.set_position(other_field.position());
        }
        // A field with several lines isn't a `gtk::Editable`.
        if let (Some(own_area), Some(other_area)) =
            (self.control.downcast_ref::<gtk::TextView>(), other.control.downcast_ref::<gtk::TextView>())
        {
            self.actions.without_sending(|| text_area::set_text(own_area, &text_area::text_of(other_area)));
            let buffer = own_area.buffer();
            buffer.place_cursor(&buffer.iter_at_offset(other_area.buffer().cursor_position()));
        }
    }

    /// Takes over what the user has typed from the old version of the element, when it is replaced by this one. This
    /// happens when something else in it has changed, such as its size.
    fn keep_typed_text(&self, old: &Self) {
        let old_version = if self.node.id == old.node.id {
            Some(old)
        } else {
            self.node.id.as_deref().and_then(|id| old.find_element(id))
        };
        if let Some(old_version) =
            old_version.filter(|old_version| keeps_typed_text(&old_version.node.kind, &self.node.kind))
        {
            self.copy_typed_text(old_version);
        }
        self.children.iter().for_each(|child| child.keep_typed_text(old));
    }

    /// Returns the drawing, if this is a drawing or a `Press` around one.
    fn canvas(&self) -> Option<&Canvas> {
        match self.node.kind {
            Kind::Press { .. } => self.children.first()?.canvas(),
            _ => self.widget.downcast_ref(),
        }
    }

    /// Whether the user is dragging something in it with the cursor.
    pub fn is_dragged(&self) -> bool {
        let control = &self.control;
        (control.is::<gtk::Scale>() || control.is::<Canvas>())
            && control.state_flags().contains(gtk::StateFlags::ACTIVE)
            || self.children.iter().any(Self::is_dragged)
    }

    /// Scrolls as far down as another card with the same elements.
    pub fn copy_scroll_position(&self, other: &Self) {
        if let (Some(own_scroller), Some(other_scroller)) = (
            self.control.downcast_ref::<gtk::ScrolledWindow>(),
            other.control.downcast_ref::<gtk::ScrolledWindow>(),
        ) && self.node.id == other.node.id
        {
            copy_scroll_adjustment(own_scroller, other_scroller);
        }
        self.children
            .iter()
            .zip(&other.children)
            .for_each(|(child, other_child)| child.copy_scroll_position(other_child));
    }

    /// Takes over what has been typed in the text fields that the other card has too. They are matched by
    /// their ids.
    pub fn copy_text_fields(&self, other: &Self) {
        if let (Kind::TextField { .. } | Kind::TextArea { .. }, Some(id)) = (&self.node.kind, &self.node.id)
            && let Some(other_field) = other.find_element(id)
        {
            self.copy_typed_text(other_field);
        }
        self.children.iter().for_each(|child| child.copy_text_fields(other));
    }

    /// Returns the id of the choices that the text field with the keyboard focus controls.
    pub fn controlled_choices(&self, focus: &gtk::Widget) -> Option<&str> {
        self.find_outward(focus, &|node| match &node.kind {
            Kind::TextField { picks, .. } => picks.as_deref(),
            _ => None,
        })
    }

    /// Tells the pill about an arrow key, if there is a group along the path whose pill wants the arrow keys.
    /// Returns whether there was one.
    pub fn send_arrow_key(&self, path: &[usize], direction: Direction) -> bool {
        if let Kind::Group { arrow_action: Some(_), .. } = self.node.kind {
            self.actions.send(&self.context, Some(ElementValue::Text(direction.name().into())));
            return true;
        }
        let Some((i, rest)) = path.split_first() else { return false };
        self.children.get(*i).is_some_and(|c| c.send_arrow_key(rest, direction))
    }

    /// Moves the keyboard focus to the element at this path. Returns false if that isn't possible.
    pub fn focus_path(&self, path: &[usize]) -> bool {
        if let Kind::Group { .. } = self.node.kind
            && let Some(destination) = path.iter().try_fold(self, |element, i| element.children.get(*i))
        {
            self.children.iter().for_each(|c| c.set_only_tab_stop(Some(&destination.control)));
        }
        match path.split_first() {
            Some((i, rest)) => self.children.get(*i).is_some_and(|c| c.focus_path(rest)),
            None => self.control.grab_focus() || self.control.child_focus(gtk::DirectionType::TabForward),
        }
    }

    /// Returns the first element that can be used, and not only read.
    pub fn first_usable(&self) -> Option<&gtk::Widget> {
        let is_usable =
            !is_read_only(&self.node.kind) && self.control.is_focusable() || self.control.is::<gtk::Entry>();
        if is_usable { Some(&self.control) } else { self.children.iter().find_map(Self::first_usable) }
    }

    /// Returns the action that Esc sends when the keyboard focus is on `focus`: the nearest `on_escape`
    /// around it.
    pub fn back_action(&self, focus: &gtk::Widget) -> Option<&str> {
        self.find_outward(focus, &|node| node.on_escape.as_deref())
    }

    /// Returns the action that ← and → send on the slider with the keyboard focus, when the pill moves the
    /// slider itself.
    pub fn step_action(&self, focus: &gtk::Widget) -> Option<&str> {
        self.find_outward(focus, &|node| {
            node.wheel.as_deref().filter(|_| matches!(node.kind, Kind::Slider { .. }))
        })
    }

    /// Returns the id of the element with the keyboard focus, or of the nearest one around it that has an id.
    pub fn nearest_id(&self, focus: &gtk::Widget) -> Option<&str> {
        self.find_outward(focus, &|node| node.id.as_deref())
    }

    /// Looks from the element with the keyboard focus and outwards, and returns the first value that `value_of`
    /// finds.
    fn find_outward<'a>(
        &'a self,
        focus: &gtk::Widget,
        value_of: &impl Fn(&'a Node) -> Option<&'a str>,
    ) -> Option<&'a str> {
        if !focus.is_ancestor(&self.widget) && focus != &self.widget {
            return None;
        }
        self.children.iter().find_map(|c| c.find_outward(focus, value_of)).or_else(|| value_of(&self.node))
    }

    fn find_element(&self, id: &str) -> Option<&Self> {
        if self.node.id.as_deref() == Some(id) {
            return Some(self);
        }
        self.children.iter().find_map(|child| child.find_element(id))
    }

    /// Returns the widget that gets the keyboard focus for an id. For a group, that is its current element.
    pub fn find_focus_target(&self, id: &str) -> Option<&gtk::Widget> {
        if self.node.id.as_deref() == Some(id) {
            let Kind::Group { current, .. } = &self.node.kind else { return Some(&self.control) };
            return self.children.iter().find_map(|c| c.find_focus_target(current));
        }
        self.children.iter().find_map(|c| c.find_focus_target(id))
    }
}

/// Whether what the user has typed in a field stays when the pill sends a new version of it. It doesn't if the pill
/// has changed the text itself.
fn keeps_typed_text(old: &Kind, new: &Kind) -> bool {
    match (old, new) {
        (Kind::TextField { text: old_text, .. }, Kind::TextField { text, .. })
        | (Kind::TextArea { text: old_text, .. }, Kind::TextArea { text, .. }) => old_text == text,
        (Kind::SecretField { .. }, Kind::SecretField { .. }) => true,
        _ => false,
    }
}

/// Lets the chosen option have more lines when there isn't room for it. Otherwise the drop-down would take the room from
/// its label, or be wider than the card.
fn wrap_chosen_option(list: &gtk::DropDown) {
    fn wrap_labels(widget: &gtk::Widget) {
        if let Some(label) = widget.downcast_ref::<gtk::Label>() {
            label.set_wrap(true);
            label.set_wrap_mode(pango::WrapMode::Word);
        }
        std::iter::successors(widget.first_child(), gtk::prelude::WidgetExt::next_sibling)
            .for_each(|child| wrap_labels(&child));
    }
    // GTK makes the label when the drop-down is put in a window. The first child is the button, and the list that it
    // opens comes after it.
    list.connect_root_notify(|list| list.first_child().iter().for_each(wrap_labels));
}

/// Puts the keyboard focus on the chosen option when the list of a drop-down opens. The first time, GTK would
/// put it on the first option, even though another one is marked.
fn focus_chosen_when_opened(list: &gtk::DropDown) {
    let find_list_view = |root: &gtk::Widget| {
        let mut remaining = vec![root.clone()];
        while let Some(widget) = remaining.pop() {
            if let Some(view) = widget.downcast_ref::<gtk::ListView>() {
                return Some(view.clone());
            }
            remaining.extend(std::iter::successors(widget.first_child(), gtk::Widget::next_sibling));
        }
        None
    };
    let Some(view) = find_list_view(list.upcast_ref()) else { return };
    // A long list has a text field for searching, and the keyboard focus must stay in it.
    let flags = if list.enables_search() { gtk::ListScrollFlags::NONE } else { gtk::ListScrollFlags::FOCUS };
    let list = list.downgrade();
    view.connect_map(move |view| {
        // This runs after GTK has put the focus where it wants, but before anything that waits. Otherwise a
        // key that is pressed in between would be undone.
        glib::idle_add_local_full(
            glib::Priority::HIGH,
            glib::clone!(
                #[weak]
                view,
                #[strong]
                list,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    let chosen_index = list.upgrade().map(|list| list.selected());
                    if let Some(chosen_index) =
                        chosen_index.filter(|index| *index != gtk::INVALID_LIST_POSITION)
                    {
                        view.scroll_to(chosen_index, flags, None);
                    }
                    glib::ControlFlow::Break
                }
            ),
        );
    });
}

/// Wraps a label in a widget that can get the keyboard focus, because GTK doesn't let a label have it.
fn focusable_label(label: &gtk::Widget, text: &str, role: AccessibleRole) -> gtk::Widget {
    let wrapper = Pane::new(PaneForm::Frame { padding: 0, radius: 0.0, color: gdk::RGBA::TRANSPARENT }, role);
    wrapper.update_property(&[Property::Label(text)]);
    wrapper.set_visible(!text.is_empty());
    // The label is hidden from screen readers, so that the text is only read once.
    label.update_state(&[State::Hidden(true)]);
    label.set_parent(&wrapper);
    wrapper.upcast()
}

/// Whether an element only says something, and can't be used.
fn is_read_only(kind: &Kind) -> bool {
    matches!(
        kind,
        Kind::Text { .. }
            | Kind::Marquee { .. }
            | Kind::Rich { .. }
            | Kind::Heading { .. }
            | Kind::Row { action: None, .. }
            | Kind::Meter { .. }
    )
}

/// Tells a screen reader the place of each element in a list, so that it can say "3 of 12". A list is what a
/// column or a line has of rows to press, of chips, or of other things to press.
fn update_list_positions(container: &Kind, children: &mut [Element]) {
    if !matches!(container, Kind::Column { .. } | Kind::Line { .. }) {
        return;
    }
    let list_kind = |element: &Element| match element.node.kind {
        Kind::Row { action: Some(_), .. } => Some(0),
        Kind::Chip { .. } => Some(1),
        Kind::Press { .. } => Some(2),
        _ => None,
    };
    let kinds: Vec<_> = children.iter().map(list_kind).collect();
    for (i, child) in children.iter_mut().enumerate() {
        let count_same =
            |kinds_among: &[Option<u8>]| kinds_among.iter().filter(|kind| **kind == kinds[i]).count() as i32;
        let list_position =
            kinds[i].map(|_| (count_same(&kinds[..=i]), count_same(&kinds))).filter(|(_, size)| *size > 1);
        if child.list_position == list_position {
            continue;
        }
        child.list_position = list_position;
        match list_position {
            Some((place, size)) => {
                child.control.update_relation(&[Relation::PosInSet(place), Relation::SetSize(size)])
            }
            None => {
                child.control.reset_relation(gtk::AccessibleRelation::PosInSet);
                child.control.reset_relation(gtk::AccessibleRelation::SetSize);
            }
        }
    }
}

/// Makes a group a single stop for the Tab key: its current element.
fn set_current_tab_stop(children: &[Element], current: &str) {
    let tab_stop = children.iter().find_map(|c| c.find_focus_target(current)).cloned();
    children.iter().for_each(|c| c.set_only_tab_stop(tab_stop.as_ref()));
}

/// Stops the keyboard focus from going to anything inside something that is one button, or that is read as
/// one thing.
fn make_unfocusable(element: &Element) {
    element.control.set_focusable(false);
    element.children.iter().for_each(make_unfocusable);
}

/// A drop-down with more options than this gets a text field for searching.
const MAX_OPTIONS_WITHOUT_SEARCH: usize = 20;
/// The CSS class of a container that is read as one thing.
const READ_AS_ONE_CLASS: &str = "whole";

fn is_in_container_read_as_one(container: &gtk::Widget) -> bool {
    std::iter::successors(Some(container.clone()), gtk::Widget::parent)
        .any(|w| w.has_css_class(READ_AS_ONE_CLASS))
}

/// Lines up the elements of several lines in columns, each as wide as its widest element.
fn align_columns(column_widths: &mut Vec<gtk::SizeGroup>, lines: &[Element]) {
    for line in lines {
        for (i, cell) in line.children.iter().enumerate() {
            if column_widths.len() <= i {
                column_widths.push(gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal));
            }
            // If the element is already in the size group, GTK doesn't add it again.
            column_widths[i].add_widget(&cell.widget);
        }
    }
}

fn handle_slider_moved(
    scale: &gtk::Scale,
    context: &Rc<CardContext>,
    actions: &Rc<Actions>,
    value_label: &CenteredText,
) {
    // While a slider is dragged, GTK lets it stop between its steps, so it is moved to the nearest step here.
    let adjustment = scale.adjustment();
    let (value, min, step) = (scale.value(), adjustment.lower(), adjustment.step_increment());
    let nearest_step = (min + ((value - min) / step).round() * step).min(adjustment.upper());
    if !actions.is_changed_by_bar.get() && (nearest_step - value).abs() > step * 1e-6 {
        return scale.set_value(nearest_step);
    }
    if let Some(suffix) = actions.value_suffix.borrow().as_ref() {
        value_label.set_text(&format!("{}{suffix}", slider_text(None, scale.value())));
    }
    if actions.is_changed_by_bar.get() {
        return;
    }
    if actions.sends_while_moving.get() {
        return actions.send(context, Some(ElementValue::Number(scale.value())));
    }
    send_when_rested(scale, context, actions);
}

/// The CSS class of a field where an input method is composing a character.
const COMPOSING_CLASS: &str = "composing";

/// Whether the user can type in this widget.
pub fn accepts_text(focus: &gtk::Widget) -> bool {
    focus.is::<gtk::Editable>() || focus.is::<gtk::TextView>()
}

/// Marks whether an input method is composing in this field. `composed_text` is what it has so far, and is empty when
/// it is done.
pub fn mark_composing(field: &impl IsA<gtk::Widget>, composed_text: &str) {
    if composed_text.is_empty() {
        field.remove_css_class(COMPOSING_CLASS)
    } else {
        field.add_css_class(COMPOSING_CLASS)
    }
}

pub fn is_composing(focus: &gtk::Widget) -> bool {
    focus.has_css_class(COMPOSING_CLASS)
}

/// Makes the widget fade out and in again and again, if `breathes` is true. It doesn't move if the user wants
/// less motion, which `style.rs` takes care of.
pub fn with_breathing(widget: gtk::Widget, breathes: bool) -> gtk::Widget {
    if breathes {
        widget.add_css_class("breathes");
    }
    widget
}

/// Makes a screen reader say this text.
pub fn announce(widget: &gtk::Widget, text: &str) {
    // The card says it, because a screen reader doesn't hear anything from the text of a field, or from an
    // element it hasn't been to.
    let card = widget.ancestor(gtk::ScrolledWindow::static_type()).filter(|_| widget.is_mapped());
    if let Some(card) = card {
        card.announce(text, gtk::AccessibleAnnouncementPriority::Medium);
    }
}

/// Tells a screen reader the value of a meter.
fn set_meter_value(meter: &Pane, value: f64, value_text: &str) {
    meter.update_property(&[
        Property::ValueMin(0.0),
        Property::ValueMax(1.0),
        Property::ValueNow(value),
        Property::ValueText(value_text),
    ]);
}

/// Sends the slider's value when it has rested and the cursor has let go of it. It waits, because the value
/// may change the bar itself, and the card with it.
fn send_when_rested(scale: &gtk::Scale, context: &Rc<CardContext>, actions: &Rc<Actions>) {
    actions.rest_timer.start(
        SLIDER_REST_TIME,
        glib::clone!(
            #[strong]
            context,
            #[strong]
            actions,
            #[strong]
            scale,
            move || {
                if scale.state_flags().contains(gtk::StateFlags::ACTIVE) {
                    send_when_rested(&scale, &context, &actions);
                } else {
                    actions.send(&context, Some(ElementValue::Number(scale.value())));
                }
            }
        ),
    );
}

/// Gives a drop-down its name for screen readers. The keyboard focus is really on a button inside it, and GTK
/// names both only by the chosen option. Here they also say what the option is for.
fn name_drop_down(list: &gtk::DropDown, label: &str) {
    let chosen_text = list.selected_item().and_downcast::<gtk::StringObject>().map(|s| s.string());
    let name = format!("{label}: {}", chosen_text.unwrap_or_default());
    list.reset_relation(gtk::AccessibleRelation::LabelledBy);
    // Orca reads the chosen option once more after this name. The option must be in the name all the same,
    // because otherwise nothing would be said about it for the button inside the list.
    list.update_property(&[Property::Label(&name)]);
    if let Some(button) = list.first_child() {
        button.update_property(&[Property::Label(&name)]);
    }
}

fn option_index(options: &[ostrobar_protocol::node::DropDownOption], value: &str) -> u32 {
    options.iter().position(|o| o.value == value).map_or(gtk::INVALID_LIST_POSITION, |i| i as u32)
}

/// Returns the text for a slider's value: the pill's own text, or else the number with at most two decimals.
fn slider_text(text: Option<&str>, value: f64) -> String {
    text.map_or_else(|| format!("{}", (value * 100.0).round() / 100.0), Into::into)
}

/// Whether two containers are the same, whatever is in them.
fn is_same_container(old: &Kind, new: &Kind) -> bool {
    match (old, new) {
        (Kind::Column { gap, align, .. }, Kind::Column { gap: new_gap, align: new_align, .. }) => {
            (gap, align) == (new_gap, new_align)
        }
        (
            Kind::Line { gap, align, wrap, .. },
            Kind::Line { gap: new_gap, align: new_align, wrap: new_wrap, .. },
        ) => (gap, align, wrap) == (new_gap, new_align, new_wrap),
        (Kind::Grid { columns, gap, .. }, Kind::Grid { columns: new_columns, gap: new_gap, .. }) => {
            (columns, gap) == (new_columns, new_gap)
        }
        (Kind::Table { gap, .. }, Kind::Table { gap: new_gap, .. }) => gap == new_gap,
        (Kind::Scroll { rows, end, .. }, Kind::Scroll { rows: new_rows, end: new_end, .. }) => {
            (rows, end) == (new_rows, new_end)
        }
        (Kind::Frame { color, padding, .. }, Kind::Frame { color: new_color, padding: new_padding, .. }) => {
            (color, padding) == (new_color, new_padding)
        }
        (Kind::Press { .. }, Kind::Press { .. }) | (Kind::Group { .. }, Kind::Group { .. }) => true,
        _ => false,
    }
}

/// Scrolls `target` as far down as `source`. This is done before it is laid out, and it stays there if it is
/// long enough.
pub fn copy_scroll_adjustment(target: &gtk::ScrolledWindow, source: &gtk::ScrolledWindow) {
    let (target_adjustment, source_adjustment) = (target.vadjustment(), source.vadjustment());
    target_adjustment.configure(
        source_adjustment.value(),
        source_adjustment.lower(),
        source_adjustment.upper(),
        source_adjustment.step_increment(),
        source_adjustment.page_increment(),
        source_adjustment.page_size(),
    );
}

/// Starts at the end, and stays there when more is added, until the user scrolls to another place.
fn stay_at_end(adjustment: &gtk::Adjustment) {
    let is_at_end = Rc::new(Cell::new(true));
    adjustment.connect_value_changed({
        let is_at_end_clone = is_at_end.clone();
        move |adjustment| {
            is_at_end_clone.set(adjustment.value() + adjustment.page_size() >= adjustment.upper() - 1.0)
        }
    });
    adjustment.connect_changed(move |adjustment| {
        if is_at_end.get() {
            // This is done afterwards, because the list is being laid out now. If it moved now, it would be
            // drawn at its old place.
            let adjustment = adjustment.clone();
            glib::idle_add_local_full(glib::Priority::HIGH, move || {
                adjustment.set_value(adjustment.upper() - adjustment.page_size());
                glib::ControlFlow::Break
            });
        }
    });
}

/// Returns the action of the link that is under the cursor.
fn link_at(container: &gtk::Widget, x: f64, y: f64) -> Option<String> {
    let label = container.pick(x, y, gtk::PickFlags::DEFAULT)?.downcast::<gtk::Label>().ok()?;
    label.current_uri().map(Into::into)
}

/// Gives the same slider another colour. It isn't replaced with a new one, since the user may be dragging it.
fn recolor(scale: &gtk::Scale, old: Option<&Color>, new: Option<&Color>) {
    if old != new {
        if let Some(Color::Theme(name)) = old {
            scale.remove_css_class(name);
        }
        if let Some(Color::Theme(name)) = new {
            scale.add_css_class(name);
        }
    }
}

/// Sends the element's `wheel` action when the mouse wheel is turned on it.
fn wheel_controller(context: &Rc<CardContext>, actions: &Rc<Actions>) -> gtk::EventControllerScroll {
    let flags = gtk::EventControllerScrollFlags::VERTICAL | gtk::EventControllerScrollFlags::DISCRETE;
    let controller = gtk::EventControllerScroll::new(flags);
    // This comes before what GTK itself does with the wheel, such as on a slider.
    controller.set_propagation_phase(gtk::PropagationPhase::Capture);
    let (context_clone, actions_clone) = (context.clone(), actions.clone());
    controller.connect_scroll(move |_, _, steps_down| {
        let action = actions_clone.wheel_action.borrow().clone();
        if let Some(action) = action.filter(|_| steps_down != 0.0) {
            (context_clone.on_used)(&action, Some(ElementValue::Number(-steps_down)));
        }
        glib::Propagation::Stop
    });
    controller
}

/// Sends the `aside` action for a click with the middle or right button.
fn other_button_gesture(context: &Rc<CardContext>, actions: &Rc<Actions>) -> gtk::GestureClick {
    let click = gtk::GestureClick::builder().button(0).build();
    let (context_clone, actions_clone) = (context.clone(), actions.clone());
    click.connect_released(move |click, _, x, y| {
        let is_other_button = [gdk::BUTTON_MIDDLE, gdk::BUTTON_SECONDARY].contains(&click.current_button());
        if is_other_button
            && click.widget().is_some_and(|w| w.contains(x, y))
            && let Some(action) = actions_clone.other_button_action.borrow().clone()
        {
            (context_clone.on_used)(&action, None);
        }
    });
    click
}

/// Whether any of these elements has elements of its own. They are then treated as panes beside each other.
fn has_panes(children: &[Node]) -> bool {
    children.iter().any(|c| !c.children().is_empty())
}

/// Puts an element in its container, and replaces `replaced` if there is one.
fn place_in_container(
    container: &gtk::Widget,
    kind: &Kind,
    i: usize,
    child: &Element,
    replaced: Option<&gtk::Widget>,
) {
    let widget = &child.widget;
    if container.is::<gtk::Button>() || container.ancestor(gtk::Button::static_type()).is_some() {
        make_unfocusable(child);
    } else if is_in_container_read_as_one(container) {
        make_unfocusable(child);
        // The whole container says it instead.
        widget.update_state(&[State::Hidden(true)]);
    }
    let gtk_align = |align: Align| match align {
        Align::Start => gtk::Align::Start,
        Align::Center => gtk::Align::Center,
        Align::End => gtk::Align::End,
        Align::Fill => gtk::Align::Fill,
    };
    match kind {
        Kind::Column { align, .. } => {
            let fills_width = matches!(child.node.kind, Kind::Separator | Kind::Drawing { .. });
            // A button is only as wide as its content.
            let fits_content = matches!(child.node.kind, Kind::Button { .. } | Kind::Chip { .. });
            widget.set_halign(match align {
                _ if fills_width => gtk::Align::Fill,
                Align::Fill if fits_content => gtk::Align::Start,
                align => gtk_align(*align),
            });
            widget.set_vexpand(child.node.grow);
        }
        Kind::Line { align, .. } => {
            // Beside other elements, the scrolling area is as wide as its content.
            if let Some(scrolled) = widget.downcast_ref::<gtk::ScrolledWindow>() {
                scrolled.set_propagate_natural_width(!child.node.grow);
            }
            // This text centres itself in all the height it gets.
            widget.set_valign(if widget.is::<CenteredText>() { gtk::Align::Fill } else { gtk_align(*align) });
            widget.set_hexpand(child.node.grow);
            // Beside other elements, a drawing keeps the size it says, also when it is inside a `Press`. On
            // its own, it fills the width.
            if let Some(canvas) = child.canvas().filter(|_| !child.node.grow) {
                canvas.fix_size();
            }
        }
        Kind::Group { .. } | Kind::Table { .. } => widget.set_hexpand(true),
        _ => {}
    }
    if let Some(grid) = container.downcast_ref::<gtk::Grid>() {
        if let Some(old) = replaced {
            grid.remove(old);
        }
        let columns = if let Kind::Grid { columns, .. } = kind { usize::from(*columns).max(1) } else { 1 };
        let column = i % columns;
        let span = if child.node.grow && matches!(kind, Kind::Grid { .. }) { columns - column } else { 1 };
        grid.attach(widget, column as i32, (i / columns) as i32, span as i32, 1);
    } else if let Some(overlay) = container.downcast_ref::<gtk::Overlay>() {
        if i == 0 { overlay.set_child(Some(widget)) } else { overlay.add_overlay(widget) }
    } else if let Some(scrolled) = container.downcast_ref::<gtk::ScrolledWindow>() {
        scrolled.set_child(Some(widget));
    } else if let Some(button) = container.downcast_ref::<gtk::Button>() {
        button.set_child(Some(widget));
    } else {
        let previous = replaced.cloned().or_else(|| container.last_child());
        widget.insert_after(container, previous.as_ref());
        if let Some(old) = replaced {
            remove_from_container(container, old);
        }
    }
}

fn remove_from_container(container: &gtk::Widget, child: &gtk::Widget) {
    if let Some(line) = container.downcast_ref::<gtk::Box>() {
        line.remove(child);
    } else if let Some(grid) = container.downcast_ref::<gtk::Grid>() {
        grid.remove(child);
    } else {
        child.unparent();
    }
}

impl CardContext {
    pub fn color(&self, color: Option<&Color>) -> gdk::RGBA {
        let color = color.map_or(Some(self.theme.color_named("text")), |c| self.theme.color(c));
        color.map_or(gdk::RGBA::TRANSPARENT, |c| rgba(c, 1.0))
    }

    pub fn text_widget(
        &self,
        text: &str,
        size: TextSize,
        color: Option<&Color>,
        bold: bool,
        wrap: bool,
    ) -> gtk::Widget {
        let (px, color) = (self.theme.text_size(size), self.color(color));
        let widget: gtk::Widget = if wrap {
            let attributes = pango::AttrList::new();
            attributes.insert(pango::AttrSize::new_size_absolute(px * pango::SCALE));
            if bold {
                attributes.insert(pango::AttrInt::new_weight(pango::Weight::Bold));
            }
            let channel = |v: f32| (v * 65535.0) as u16;
            let (r, g, b) = (channel(color.red()), channel(color.green()), channel(color.blue()));
            attributes.insert(pango::AttrColor::new_foreground(r, g, b));
            let label = gtk::Label::builder().label(text).attributes(&attributes).xalign(0.0).wrap(true);
            label.wrap_mode(pango::WrapMode::WordChar).build().upcast()
        } else {
            CenteredText::card_line(text, px as f32, bold, color).upcast()
        };
        // An empty text is hidden, so that it doesn't leave a gap either.
        widget.set_visible(!text.is_empty());
        widget
    }

    fn rich_label(
        &self,
        runs: &[TextRun],
        size: TextSize,
        color: Option<&Color>,
        lines: Option<u16>,
    ) -> gtk::Label {
        let hex_code = |color: gdk::RGBA| {
            let channel = |v: f32| (v * 255.0).round() as u8;
            format!(
                "#{:02x}{:02x}{:02x}",
                channel(color.red()),
                channel(color.green()),
                channel(color.blue())
            )
        };
        let (plain_color, link_color) =
            (hex_code(self.color(color)), hex_code(self.color(Some(&Color::theme("accent")))));
        let run_markup = |run: &TextRun| {
            let color = if run.action.is_some() { &link_color } else { &plain_color };
            let mut text =
                format!("<span foreground=\"{color}\">{}</span>", glib::markup_escape_text(&run.text));
            for (is_set, tag) in [(run.bold, "b"), (run.italic, "i"), (run.underlined, "u")] {
                if is_set {
                    text = format!("<{tag}>{text}</{tag}>");
                }
            }
            match &run.action {
                Some(action) => {
                    let hint = Some(&run.hint).filter(|hint| !hint.is_empty());
                    let hint = hint.map(|hint| format!(" title=\"{}\"", glib::markup_escape_text(hint)));
                    let (action, hint) = (glib::markup_escape_text(action), hint.unwrap_or_default());
                    format!("<a href=\"{action}\"{hint}>{text}</a>")
                }
                None => text,
            }
        };
        let attributes = pango::AttrList::new();
        attributes.insert(pango::AttrSize::new_size_absolute(self.theme.text_size(size) * pango::SCALE));
        let label = gtk::Label::builder().attributes(&attributes).xalign(0.0).wrap(true);
        let label = label.wrap_mode(pango::WrapMode::WordChar).build();
        label.set_markup(&runs.iter().map(run_markup).collect::<String>());
        // GTK 4.24 crashes if a screen reader is running and the parts for the links are created while the label is
        // being registered, because the label is then registered twice. Asking for the first one creates them all.
        // This is done as soon as the label is in a window, because GTK sets the label's role just before that, and
        // can't once the label is registered. See docs/explanation/decisions.md.
        label.connect_root_notify(|label| {
            if label.root().is_some() {
                let _ = label.first_accessible_child();
            }
        });
        if let Some(lines) = lines {
            label.set_lines(lines.into());
            label.set_ellipsize(pango::EllipsizeMode::End);
        }
        label
    }

    /// Makes a round picture as high as three lines of text, with the app's icon in its corner.
    fn avatar(&self, picture: &str, app: &str, icon: &str) -> gtk::Widget {
        let side = self.theme.scaled_px(36.0);
        let round_picture = if picture.starts_with('/') {
            apps::round_picture(picture, side)
        } else {
            apps::icon(picture, side)
        };
        let Some(round_picture) = round_picture else {
            return apps::icon(app, side).map_or_else(
                || {
                    let glyph = self.glyph(icon, TextSize::Title, Some(&Color::theme("textDim")));
                    glyph.set_size_request(side, side);
                    glyph
                },
                Cast::upcast,
            );
        };
        let overlay = gtk::Overlay::builder().child(&round_picture).build();
        if let Some(icon) = apps::icon(app, self.theme.scaled_px(16.0)).filter(|_| app != picture) {
            icon.set_halign(gtk::Align::End);
            icon.set_valign(gtk::Align::End);
            overlay.add_overlay(&icon);
        }
        overlay.upcast()
    }

    pub fn heading(&self, text: &str) -> gtk::Widget {
        let attributes = pango::AttrList::new();
        attributes
            .insert(pango::AttrSize::new_size_absolute(self.theme.text_size(TextSize::Small) * pango::SCALE));
        attributes.insert(pango::AttrInt::new_weight(pango::Weight::Bold));
        attributes.insert(pango::AttrInt::new_letter_spacing(pango::SCALE));
        let channel = |v: u8| u16::from(v) * 257;
        let dim_color = self.theme.color_named("textDim");
        attributes.insert(pango::AttrColor::new_foreground(
            channel(dim_color.0),
            channel(dim_color.1),
            channel(dim_color.2),
        ));
        let label = gtk::Label::builder()
            .label(text.to_uppercase())
            .attributes(&attributes)
            .xalign(0.0)
            .ellipsize(pango::EllipsizeMode::End)
            .accessible_role(AccessibleRole::Heading)
            .build();
        // The label's text is in capitals, so a screen reader gets it as it was written. Otherwise it might
        // read it letter by letter.
        label.update_property(&[Property::Label(text)]);
        label.upcast()
    }

    /// Returns the bar of a meter, filled to this share.
    fn meter_form(&self, fraction: f64, color: Option<&Color>) -> PaneForm {
        PaneForm::MeterBar {
            fraction: fraction as f32,
            track: self.color(Some(&Color::theme("bgHigh"))),
            color: self.color(Some(color.unwrap_or(&Color::theme("accent")))),
        }
    }

    /// Returns the icon font's character for an icon's name.
    fn icon_character<'a>(&'a self, name: &'a str) -> &'a str {
        self.theme.icon(name).unwrap_or(if name.chars().count() <= 2 { name } else { "?" })
    }

    /// Makes the text that is shown when there is nothing to choose from, or None if it is empty.
    fn empty_choices_text(&self, text: &str) -> Option<gtk::Widget> {
        let color = Color::theme("textFaint");
        (!text.is_empty()).then(|| self.text_widget(text, TextSize::Body, Some(&color), false, false))
    }

    /// Makes one row in a list of choices. A row with an icon is as high as two lines of text.
    fn choice_row(&self, item: &ChoiceItem) -> gtk::Widget {
        let role = AccessibleRole::Presentation;
        let line = gtk::Box::builder().spacing(self.theme.spacing(3.0)).accessible_role(role).build();
        let has_icon = !item.app.is_empty() || !item.icon.is_empty();
        let height = if item.picture.is_some() {
            64.0
        } else if has_icon {
            44.0
        } else {
            34.0
        };
        line.set_height_request(self.theme.scaled_px(height));
        if let Some(path) = &item.picture {
            let picture =
                gtk::Picture::builder().content_fit(gtk::ContentFit::Contain).can_shrink(true).build();
            if !path.is_empty() {
                picture.set_filename(Some(path));
            }
            // The picture lies on top of an empty box, which keeps the same size whatever size the picture
            // has.
            let placeholder = gtk::Box::builder().accessible_role(role).build();
            placeholder.set_size_request(self.theme.scaled_px(92.0), self.theme.scaled_px(52.0));
            let picture_area = gtk::Overlay::builder().child(&placeholder).valign(gtk::Align::Center).build();
            picture_area.add_overlay(&picture);
            line.append(&picture_area);
        } else if let Some(icon) = apps::icon(&item.app, self.theme.scaled_px(28.0)) {
            line.append(&icon);
        } else if has_icon {
            let icon = if item.icon.is_empty() { "app" } else { &item.icon };
            let color = item.color.clone().unwrap_or_else(|| Color::theme("textDim"));
            let glyph = self.glyph(icon, TextSize::Title, Some(&color));
            let (background_color, side) =
                (self.color(Some(&Color::theme("bgHigh"))), self.theme.scaled_px(28.0));
            let form = PaneForm::Frame {
                padding: 0,
                radius: self.theme.sizes.radius as f32,
                color: background_color,
            };
            let background = Pane::new(form, role);
            glyph.set_size_request(side, side);
            glyph.set_parent(&background);
            background.set_valign(gtk::Align::Center);
            line.append(&background);
        }
        if !item.lead.is_empty() {
            let color = Color::theme(if item.on { "highlight" } else { "textFaint" });
            let lead = CenteredText::new(
                self.icon_character(&item.lead),
                self.theme.text_size(TextSize::Small) as f32,
                false,
                Some(self.color(Some(&color))),
            );
            lead.set_width_request(self.theme.scaled_px(26.0));
            line.append(&lead);
        }
        let (dim_color, on_color) = (Color::theme("textDim"), Color::theme("highlight"));
        let color = if item.on { Some(&on_color) } else { item.picture.as_ref().map(|_| &dim_color) };
        let label = self.text_widget(&item.label, TextSize::Body, color, has_icon || item.on, false);
        let texts = gtk::Box::builder().orientation(gtk::Orientation::Vertical).accessible_role(role).build();
        texts.set_hexpand(true);
        if item.detail.is_empty() {
            label.set_vexpand(true);
            texts.append(&label);
        } else {
            texts.set_valign(gtk::Align::Center);
            texts.set_spacing(self.theme.spacing(0.5));
            texts.append(&label);
            texts.append(&self.text_widget(&item.detail, TextSize::Tiny, Some(&dim_color), false, false));
        }
        line.append(&texts);
        if !item.value.is_empty() {
            let color = if item.on && item.lead.is_empty() { &on_color } else { &dim_color };
            line.append(&self.text_widget(&item.value, TextSize::Small, Some(color), false, false));
        }
        if item.faint {
            line.set_opacity(0.5);
        }
        line.upcast()
    }

    /// Makes one tile among choices that are shown as tiles.
    fn choice_tile(&self, item: &ChoiceItem) -> gtk::Widget {
        let text =
            CenteredText::new(&item.label, self.theme.scaled_px(22.0) as f32, true, Some(self.color(None)));
        text.set_height_request(self.theme.scaled_px(44.0));
        text.upcast()
    }

    fn rolling_text(&self, text: &str, size: TextSize, color: Option<&Color>, bold: bool) -> CenteredText {
        let (px, scale) = (self.theme.text_size(size) as f32, self.theme.scaled_px(100.0) as f32 / 100.0);
        let line =
            CenteredText::rolling(text, px, bold, self.color(color), (scale, 0, self.theme.reduce_motion));
        line.set_visible(!text.is_empty());
        line
    }

    fn glyph(&self, icon: &str, size: TextSize, color: Option<&Color>) -> gtk::Widget {
        CenteredText::new(
            self.icon_character(icon),
            self.theme.text_size(size) as f32,
            true,
            Some(self.color(color)),
        )
        .upcast()
    }

    /// Makes an app's icon, one and a half times as big as text of that size. If the app has no icon, a
    /// character from the icon font takes the same space.
    fn app_icon(&self, app: &str, fallback_icon: &str, size: TextSize, color: Option<&Color>) -> gtk::Widget {
        let side = self.theme.text_size(size) * 3 / 2;
        apps::icon(app, side).map_or_else(
            || {
                let glyph = self.glyph(fallback_icon, size, color);
                glyph.set_size_request(side, side);
                glyph
            },
            Cast::upcast,
        )
    }

    fn new_line_box(&self) -> gtk::Box {
        gtk::Box::new(gtk::Orientation::Horizontal, self.theme.spacing(2.0))
    }

    /// Returns the height of this many rows, in pixels.
    fn rows_height(&self, rows: u16) -> i32 {
        i32::from(rows) * self.theme.scaled_px(ROW_HEIGHT)
    }

    /// Fills a button or a chip with its icon and label, and sets how it looks.
    fn update_button(&self, button: &gtk::Button, kind: &Kind, fills_width: bool) {
        let (label, icon, is_accent) = match kind {
            Kind::Button { label, icon, accent, .. } => (label, icon, *accent),
            Kind::Chip { label, icon, on, .. } => (label, icon, *on),
            _ => return,
        };
        let is_plain = matches!(kind, Kind::Chip { plain: true, .. });
        let (size, color) = match (is_plain, is_accent) {
            (true, true) => (TextSize::Small, "text"),
            (true, false) => (TextSize::Small, "textSoft"),
            (false, true) => (TextSize::Body, "textOnAccent"),
            (false, false) => (TextSize::Body, "buttonText"),
        };
        let color = Color::theme(color);
        let line = gtk::Box::new(gtk::Orientation::Horizontal, self.theme.spacing(1.5));
        line.set_halign(if fills_width || is_plain { gtk::Align::Start } else { gtk::Align::Center });
        if !icon.is_empty() && !is_plain {
            line.append(&self.glyph(icon, TextSize::Medium, Some(&color)));
        }
        line.append(&self.text_widget(label, size, Some(&color), false, false));
        button.set_child(Some(&line));
        if is_accent {
            button.add_css_class("accent");
        } else {
            button.remove_css_class("accent");
        }
        if let Some(chip) = button.downcast_ref::<gtk::ToggleButton>() {
            chip.set_active(is_accent);
        }
    }

    fn row_content(&self, kind: &Kind) -> gtk::Widget {
        // A row that can't be pressed is read as one text.
        let role = if matches!(kind, Kind::Row { action: None, .. }) {
            AccessibleRole::Label
        } else {
            AccessibleRole::Generic
        };
        let line = gtk::Box::builder().spacing(self.theme.spacing(2.0)).accessible_role(role).build();
        line.set_height_request(self.theme.scaled_px(ROW_HEIGHT));
        let Kind::Row { label, value, icon, app, color, .. } = kind else { return line.upcast() };
        let soft_color = Color::theme("textSoft");
        let icon_color = Some(color.as_ref().unwrap_or(&soft_color));
        if !app.is_empty() {
            line.append(&self.app_icon(
                app,
                if icon.is_empty() { "app" } else { icon },
                TextSize::Body,
                icon_color,
            ));
        } else if !icon.is_empty() {
            line.append(&self.glyph(icon, TextSize::Medium, icon_color));
        }
        let name = self.text_widget(label, TextSize::Body, Some(&soft_color), false, false);
        name.set_hexpand(true);
        name.set_visible(true);
        line.append(&name);
        line.append(&self.text_widget(value, TextSize::Body, color.as_ref(), false, false));
        line.upcast()
    }

    fn slider_value(&self, text: Option<&str>, value: f64) -> CenteredText {
        let (px, color) = (self.theme.text_size(TextSize::Body) as f32, self.color(None));
        CenteredText::card_line(&slider_text(text, value), px, false, color)
    }

    /// Puts a field on a line after its label. If the label is empty, the line has only the field, which is
    /// then named by `spoken`.
    /// Puts a label in front of a field. If there is no room for the whole label, it gets more lines.
    fn labeled_field(&self, label_text: &str, field: &impl IsA<gtk::Widget>) -> gtk::Box {
        let line = self.new_line_box();
        if !label_text.is_empty() {
            let label =
                self.text_widget(label_text, TextSize::Body, Some(&Color::theme("textSoft")), false, true);
            if let Some(label) = label.downcast_ref::<gtk::Label>() {
                // Its narrowest width is then the longest word.
                label.set_wrap_mode(pango::WrapMode::Word);
            }
            label.set_width_request(self.theme.scaled_px(110.0));
            self.label_widths.add_widget(&label);
            line.append(&label);
        }
        field.set_hexpand(true);
        line.append(field);
        line
    }

    /// Makes the empty widget for a container. `is_whole` means that a screen reader reads the container as one
    /// thing.
    fn empty_container(&self, kind: &Kind, is_whole: bool) -> gtk::Widget {
        let space = |gap: f32| self.theme.spacing(gap);
        let role = if is_whole { AccessibleRole::Label } else { AccessibleRole::Generic };
        let pane_role = if is_whole { AccessibleRole::Label } else { AccessibleRole::Group };
        let new_box = |orientation, gap| {
            gtk::Box::builder().orientation(orientation).spacing(gap).accessible_role(role).build().upcast()
        };
        match kind {
            Kind::Line { gap, wrap: true, .. } => {
                Pane::new(PaneForm::Flow { gap: space(*gap) }, pane_role).upcast()
            }
            Kind::Line { gap, .. } => new_box(gtk::Orientation::Horizontal, space(*gap)),
            Kind::Grid { gap, .. } => gtk::Grid::builder()
                .row_spacing(space(*gap))
                .column_spacing(space(*gap))
                .column_homogeneous(true)
                .accessible_role(role)
                .build()
                .upcast(),
            Kind::Stack { .. } => gtk::Overlay::builder().accessible_role(role).build().upcast(),
            Kind::Scroll { rows, end, .. } => {
                let scrolled = gtk::ScrolledWindow::builder()
                    .focusable(false)
                    .hscrollbar_policy(gtk::PolicyType::Never)
                    .propagate_natural_height(true)
                    .max_content_height(self.rows_height(*rows))
                    .build();
                if *end {
                    stay_at_end(&scrolled.vadjustment());
                }
                scrolled.upcast()
            }
            Kind::Frame { color, padding, .. } => {
                let color = self.color(Some(color.as_ref().unwrap_or(&Color::theme("bgRaised"))));
                let radius = self.theme.sizes.radius as f32;
                let form = PaneForm::Frame { padding: space(*padding), radius, color };
                Pane::new(form, pane_role).upcast()
            }
            Kind::Press { .. } => {
                let button = gtk::Button::new();
                button.add_css_class("press");
                button.upcast()
            }
            Kind::Column { gap, .. } | Kind::Table { gap, .. } => {
                new_box(gtk::Orientation::Vertical, space(*gap))
            }
            _ => new_box(gtk::Orientation::Vertical, 0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ostrobar_protocol::{look::CardWidth, node::DropDownOption};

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

    #[test]
    fn what_is_typed_stays_unless_the_pill_changes_the_text() {
        let area = |text: &str, rows| Kind::TextArea {
            label: String::new(),
            text: text.into(),
            rows,
            action: "send".into(),
            edited: None,
        };
        assert!(keeps_typed_text(&area("Dear", 8), &area("Dear", 20)), "only the size has changed");
        assert!(!keeps_typed_text(&area("Dear", 8), &area("", 8)), "the pill has emptied it");
        let secret =
            Kind::SecretField { label: String::new(), placeholder: String::new(), action: "key".into() };
        assert!(!keeps_typed_text(&area("", 8), &secret));
    }

    /// Runs in `tests/fields.sh`, because GTK needs a display.
    #[test]
    #[ignore = "it needs a display: run tests/fields.sh"]
    fn a_label_is_never_cut_and_never_makes_the_card_wider() {
        gtk::init().expect("a display");
        let context = context();
        // The first one fits only on two lines, because the option takes so much room.
        for (label, option) in [
            ("Servicio meteorológico", "Example (suggested, as it covers the whole world)"),
            ("Weather service", "Example (suggested, as it covers the whole world and all of the moon)"),
            ("Weather service", "Example"),
        ] {
            let options = vec![DropDownOption { value: "a".into(), label: option.into() }];
            let drop_down =
                Kind::DropDown { label: label.into(), options, value: "a".into(), action: "choose".into() };
            let row = Element::new(&drop_down.into(), &context);
            let window = gtk::Window::new();
            window.set_child(Some(&row.widget));
            window.present();
            let card_width = context.theme.card_width(CardWidth::M) - 2 * context.theme.spacing(4.0);
            assert!(
                row.widget.measure(gtk::Orientation::Horizontal, -1).0 <= card_width,
                "{label}, {option}"
            );

            let height = row.widget.measure(gtk::Orientation::Vertical, card_width).1;
            row.widget.allocate(card_width, height, -1, None);
            let label_widget = row.widget.first_child().expect("a label");
            // A text that has more lines when it is narrow isn't cut.
            let (_, wanted_width, ..) = label_widget.measure(gtk::Orientation::Horizontal, -1);
            let wraps = label_widget.downcast_ref::<gtk::Label>().is_some_and(|label| {
                let (width, height) = label.layout().pixel_size();
                label.wraps() && width <= label.width() && height <= label.height()
            });
            let room = label_widget.width();
            assert!(wraps || wanted_width <= room, "{label} needs {wanted_width}, not {room}");
            window.destroy();
        }
    }

    /// Runs in `tests/fields.sh`, because GTK needs a display.
    #[test]
    #[ignore = "it needs a display: run tests/fields.sh"]
    fn typed_text_and_its_cursor_go_to_the_new_field() {
        gtk::init().expect("a display");
        let context = context();
        let card = |rows, pill_text: &str| {
            let area = Kind::TextArea {
                label: String::new(),
                text: pill_text.into(),
                rows,
                action: "send".into(),
                edited: Some("body".into()),
            };
            let children = vec![Node::from(area).id("body")];
            Node::from(Kind::Column { gap: 0.0, align: Align::Center, children })
        };
        let text_view = |card: &Element| {
            card.children[0].control.downcast_ref::<gtk::TextView>().expect("a field").clone()
        };
        let text_and_cursor = |card: &Element| {
            let text_view = text_view(card);
            (text_area::text_of(&text_view), text_view.buffer().cursor_position())
        };
        let mut old_card = Element::new(&card(8, "Dear"), &context);
        let old_view = text_view(&old_card);
        text_area::set_text(&old_view, "Dear\nfriend");
        old_view.buffer().place_cursor(&old_view.buffer().iter_at_offset(5));

        // A change of the theme makes the whole card again.
        let new_card = Element::new(&card(8, "Dear"), &context);
        new_card.copy_unsent_values(&old_card);
        assert_eq!(text_and_cursor(&new_card), ("Dear\nfriend".into(), 5), "in a new card");
        // A change of the size makes only the field again.
        old_card.update(&card(20, "Dear"));
        assert_eq!(text_and_cursor(&old_card), ("Dear\nfriend".into(), 5), "at another size");
        old_card.update(&card(20, "Hello"));
        assert_eq!(text_and_cursor(&old_card).0, "Hello", "the pill has changed the text");
    }

    /// Runs in `tests/fields.sh`, because GTK needs a display.
    #[test]
    #[ignore = "it needs a display: run tests/fields.sh"]
    fn what_a_pill_refuses_is_put_back() {
        gtk::init().expect("a display");
        let context = context();
        let label = || "Example".to_owned();
        let toggle =
            |on| Node::from(Kind::Toggle { label: label(), icon: String::new(), on, action: "a".into() });
        let chip =
            Kind::Chip { plain: false, label: label(), icon: String::new(), on: true, action: "b".into() };
        let options = ["x", "y"].map(|value| DropDownOption { value: value.into(), label: value.into() });
        let drop_down =
            Kind::DropDown { label: label(), options: options.into(), value: "x".into(), action: "c".into() };
        let [refused, mut taken] = [(); 2].map(|()| Element::new(&toggle(false), &context));
        let [chip, drop_down] = [chip, drop_down].map(|kind| Element::new(&kind.into(), &context));
        let is_on =
            |element: &Element| element.control.downcast_ref::<gtk::Switch>().expect("a switch").is_active();
        let chip_button = chip.control.downcast_ref::<gtk::ToggleButton>().expect("a chip");
        let list = drop_down.control.downcast_ref::<gtk::DropDown>().expect("a drop-down");

        for switch in [&refused, &taken] {
            switch.control.downcast_ref::<gtk::Switch>().expect("a switch").set_active(true);
        }
        chip_button.emit_clicked();
        list.set_selected(1);
        taken.update(&toggle(true));
        let shown = || (is_on(&refused), chip_button.is_active(), list.selected());
        assert_eq!(shown(), (true, false, 1), "the pill gets time to answer");
        let deadline = std::time::Instant::now() + ANSWER_TIME + Duration::from_millis(500);
        while std::time::Instant::now() < deadline {
            glib::MainContext::default().iteration(false);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(shown(), (false, true, 0));
        assert!(is_on(&taken), "the pill took this one");
    }

    /// Runs in `tests/fields.sh`, because GTK needs a display.
    #[test]
    #[ignore = "it needs a display: run tests/fields.sh"]
    fn a_time_and_a_point_that_a_pill_refuses_are_put_back() {
        gtk::init().expect("a display");
        let context = context();
        let time = || Kind::TimeField { label: String::new(), minutes: 8 * 60, action: "a".into() };
        let pad = Kind::Pad {
            width: 100.0,
            height: 100.0,
            shapes: Vec::new(),
            x: Some(0.5),
            y: Some(0.5),
            step: 0.1,
            action: "b".into(),
        };
        let [refused, rewritten] = [(); 2].map(|()| Element::new(&time().into(), &context));
        let pad = Element::new(&pad.into(), &context);
        let entry =
            |element: &Element| element.control.downcast_ref::<gtk::Entry>().expect("a field").clone();
        let canvas = pad.control.downcast_ref::<Canvas>().expect("a pad");

        for element in [&refused, &rewritten] {
            entry(element).set_text("9:30");
            entry(element).emit_activate();
        }
        entry(&rewritten).set_text("10:4");
        assert!(canvas.step_mark(Direction::Right));
        let shown = || (entry(&refused).text(), entry(&rewritten).text(), canvas.point());
        assert_eq!(shown(), ("09:30".into(), "10:4".into(), (Some(0.6), Some(0.5))));
        let deadline = std::time::Instant::now() + ANSWER_TIME + Duration::from_millis(500);
        while std::time::Instant::now() < deadline {
            glib::MainContext::default().iteration(false);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(shown(), ("08:00".into(), "10:4".into(), (Some(0.5), Some(0.5))));
        // The pill still has 8:00, so the time from before is sent if the user writes it once more.
        assert_eq!(refused.actions.known_minutes.get(), 8 * 60);
    }
}
