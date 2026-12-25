//! Makes the widget for each type of element.

use super::{
    Actions, CardContext, Element, MAX_OPTIONS_WITHOUT_SEARCH, READ_AS_ONE_CLASS, align_columns, announce,
    focus_chosen_when_opened, focusable_label, handle_slider_moved, link_at, mark_composing, name_drop_down,
    option_index, other_button_gesture, place_in_container, set_current_tab_stop, set_meter_value,
    update_list_positions, with_breathing, wrap_chosen_option,
};
use crate::{
    apps,
    bars::Bars,
    canvas::Canvas,
    centred::CenteredText,
    choices::Choices,
    cover::Cover,
    listening,
    pane::{Pane, PaneForm},
    playhead::{PlayPosition, SeekBar},
    style::ROW_HEIGHT,
    surface::{Frame, Surface},
    text_area,
};
use gtk::{AccessibleRole, accessible::Property, gdk, glib, prelude::*};
use gtk4 as gtk;
use ostrobar_core::clock;
use ostrobar_protocol::{
    look::{Color, TextSize},
    message::ElementValue,
    node::{DropDownOption, Kind, Node, TextRun},
};
use std::{cell::RefCell, rc::Rc};

/// The widget that was made for an element, and its parts.
pub struct ElementParts {
    pub widget: gtk::Widget,
    /// The part of the widget that is used. None if that is the whole widget.
    pub control: Option<gtk::Widget>,
    /// The value beside a slider, or the icon in front in a text field.
    pub value_or_icon: Option<CenteredText>,
    pub children: Vec<Element>,
    pub column_widths: Vec<gtk::SizeGroup>,
}

impl ElementParts {
    fn new(widget: impl IsA<gtk::Widget>) -> Self {
        Self {
            widget: widget.upcast(),
            control: None,
            value_or_icon: None,
            children: vec![],
            column_widths: vec![],
        }
    }

    fn with_control(widget: impl IsA<gtk::Widget>, control: impl IsA<gtk::Widget>) -> Self {
        Self { control: Some(control.upcast()), ..Self::new(widget) }
    }
}

/// Makes widgets for elements, with what they all share and the actions of this element.
pub struct WidgetMaker<'a> {
    pub context: &'a Rc<CardContext>,
    pub actions: &'a Rc<Actions>,
}

impl WidgetMaker<'_> {
    pub fn make(&self, node: &Node) -> ElementParts {
        let context = self.context.as_ref();
        match &node.kind {
            Kind::Text { text, size, color, bold, wrap } => {
                let line = context.text_widget(text, *size, color.as_ref(), *bold, *wrap);
                ElementParts::new(if *wrap {
                    focusable_label(&line, text, AccessibleRole::Label)
                } else {
                    line
                })
            }
            Kind::Marquee { text, size, color, bold } => {
                ElementParts::new(context.rolling_text(text, *size, color.as_ref(), *bold))
            }
            Kind::Heading { text } => {
                ElementParts::new(focusable_label(&context.heading(text), text, AccessibleRole::Heading))
            }
            Kind::Glyph { icon, size, color, breathes } => {
                ElementParts::new(with_breathing(context.glyph(icon, *size, color.as_ref()), *breathes))
            }
            Kind::AppIcon { app, size, faint } => {
                ElementParts::new(apps::dim_if(context.app_icon(app, "app", *size, None), *faint))
            }
            Kind::Rich { runs, size, color, lines } => self.rich(runs, *size, color.as_ref(), *lines),
            Kind::Avatar { picture, app, icon, faint } => {
                ElementParts::new(apps::dim_if(context.avatar(picture, app, icon), *faint))
            }
            Kind::Button { .. } | Kind::Chip { .. } => self.button(node),
            Kind::Row { action, .. } => self.row(&node.kind, action.is_some()),
            Kind::Toggle { label, icon, on, .. } => self.toggle(label, icon, *on),
            Kind::Slider { label, value, min, max, step, text, color, .. } => {
                self.slider(label, *value, [*min, *max, *step], text.as_deref(), color.as_ref())
            }
            Kind::TextField { label, placeholder, text, icon, .. } => {
                self.text_field(label, placeholder, text, icon)
            }
            Kind::TextArea { label, text, rows, .. } => self.text_area(label, text, *rows),
            Kind::Choices { items, marked, mark_moved, tiles, rows, empty, takes_focus, .. } => {
                let choices = self.choices(*tiles, *rows);
                choices.set_own_focus(*takes_focus, mark_moved.is_some());
                choices.set_items(items, marked, context.empty_choices_text(empty));
                ElementParts::new(choices)
            }
            Kind::SecretField { label, placeholder, .. } => self.secret_field(label, placeholder),
            Kind::TimeField { label, minutes, .. } => self.time_field(label, *minutes),
            Kind::DropDown { label, options, value, .. } => self.drop_down(label, options, value),
            Kind::Meter { label, value, text, color } => {
                self.meter(label, *value, text.as_deref(), color.as_ref())
            }
            Kind::Badge { count } => self.badge(*count),
            Kind::Picture { path, ratio } => picture(path, *ratio),
            Kind::Cover { path, icon, rows } => self.cover(node.id.as_deref(), path, icon, *rows),
            Kind::Bars { values, direction, colors } => {
                let colors = colors.iter().map(|color| context.color(Some(color))).collect();
                let bars = Bars::new(values, *direction, colors, &context.theme, false);
                bars.set_height_request(context.theme.scaled_px(ROW_HEIGHT));
                ElementParts::new(bars)
            }
            Kind::Playhead { at, length, runs, step, .. } => {
                self.playhead(PlayPosition::new(*at, *length, *runs), *step)
            }
            Kind::Separator => ElementParts::new(gtk::Separator::new(gtk::Orientation::Horizontal)),
            Kind::Drawing { width, height, shapes, areas } => {
                let context_clone = self.context.clone();
                let send_action = move |action: &str| (context_clone.on_used)(action, None);
                ElementParts::new(Canvas::new(*width, *height, shapes, areas, &context.theme, send_action))
            }
            Kind::Column { .. }
            | Kind::Line { .. }
            | Kind::Grid { .. }
            | Kind::Table { .. }
            | Kind::Stack { .. }
            | Kind::Scroll { .. }
            | Kind::Frame { .. }
            | Kind::Tinted { .. }
            | Kind::Press { .. }
            | Kind::Group { .. } => self.container(node),
            Kind::Pad { width, height, shapes, x, y, step, .. } => {
                let canvas = Canvas::new(*width, *height, shapes, &[], &context.theme, |_| {});
                canvas.fix_size();
                let send_value = self.value_sender();
                canvas.make_pointable((*x, *y), *step, move |point| {
                    send_value(Some(ElementValue::Text(point)))
                });
                ElementParts::new(canvas)
            }
            Kind::Surface { path, width, height, frame, rows, view_only, .. } => {
                let frame = Frame { path: path.clone(), size: (*width, *height), number: *frame };
                self.surface(frame, *rows, *view_only)
            }
            Kind::Unknown => {
                let hidden_box = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                hidden_box.set_visible(false);
                ElementParts::new(hidden_box)
            }
        }
    }

    /// Returns a function that tells the pill that the element was used. It does nothing while the bar itself
    /// changes the element.
    fn value_sender(&self) -> impl Fn(Option<ElementValue>) + Clone + use<> {
        let (context, actions) = (self.context.clone(), self.actions.clone());
        move |value| actions.send(&context, value)
    }

    /// Returns a function that tells the pill what has been typed in a field, or which item the user has
    /// moved to in a list, if the pill asked for that.
    fn edit_sender(&self) -> impl Fn(String) + use<> {
        let (context, actions) = (self.context.clone(), self.actions.clone());
        move |text| {
            let edited_action = actions.edited_action.borrow().clone();
            if let Some(edited_action) = edited_action.filter(|_| !actions.is_changed_by_bar.get()) {
                (context.on_used)(&edited_action, Some(ElementValue::Text(text)));
            }
        }
    }

    fn rich(
        &self,
        runs: &[TextRun],
        size: TextSize,
        color: Option<&Color>,
        lines: Option<u16>,
    ) -> ElementParts {
        let text: String = runs.iter().map(|run| run.text.as_str()).collect();
        let label = self.context.rich_label(runs, size, color, lines);
        let context = self.context.clone();
        label.connect_activate_link(move |_, action| {
            (context.on_used)(action, None);
            glib::Propagation::Stop
        });
        ElementParts::new(focusable_label(&label.upcast(), &text, AccessibleRole::Label))
    }

    /// Makes a button or a chip.
    fn button(&self, node: &Node) -> ElementParts {
        let button = if matches!(node.kind, Kind::Chip { .. }) {
            gtk::ToggleButton::new().upcast::<gtk::Button>()
        } else {
            gtk::Button::new()
        };
        button.add_css_class(if matches!(node.kind, Kind::Chip { plain: true, .. }) {
            "word"
        } else {
            "element"
        });
        self.context.update_button(&button, &node.kind, node.grow);
        if let Kind::Button { action, .. } | Kind::Chip { action, .. } = &node.kind
            && let Some(keys) = self.context.key_tips.get(action)
        {
            button.set_tooltip_text(Some(&keys.join("  ·  ")));
        }
        if matches!(&node.kind, Kind::Button { key_prompt, .. } if !key_prompt.is_empty()) {
            button.connect_has_focus_notify(|button| {
                if !button.has_focus() {
                    listening::stop(button);
                }
            });
        }
        let (context, actions, send_value) =
            (self.context.clone(), self.actions.clone(), self.value_sender());
        button.connect_clicked(move |clicked| {
            let prompt = actions.key_prompt.borrow().clone();
            if !prompt.is_empty() {
                let text_color = Color::theme("textOnAccent");
                let label = context.text_widget(&prompt, TextSize::Body, Some(&text_color), false, false);
                let send_key = send_value.clone();
                listening::start(clicked, &label.upcast(), move |key| {
                    send_key(Some(ElementValue::Text(key)))
                });
                announce(clicked.upcast_ref(), &prompt);
                return;
            }
            // A chip also sends whether it is on now.
            send_value(
                clicked.downcast_ref::<gtk::ToggleButton>().map(|chip| ElementValue::Bool(chip.is_active())),
            );
        });
        ElementParts::new(button)
    }

    fn row(&self, kind: &Kind, is_pressable: bool) -> ElementParts {
        let line = self.context.row_content(kind);
        if !is_pressable {
            return ElementParts::new(line);
        }
        let button = gtk::Button::builder().child(&line).build();
        button.add_css_class("row");
        let send_value = self.value_sender();
        button.connect_clicked(move |_| send_value(None));
        ElementParts::new(button)
    }

    fn toggle(&self, label: &str, icon: &str, is_on: bool) -> ElementParts {
        let context = self.context;
        let switch = gtk::Switch::builder().active(is_on).valign(gtk::Align::Center).build();
        let line = context.new_line_box();
        if !icon.is_empty() {
            line.append(&context.glyph(icon, TextSize::Medium, Some(&Color::theme("textSoft"))));
        }
        let name = context.text_widget(label, TextSize::Body, None, false, false);
        name.set_hexpand(true);
        line.append(&name);
        line.append(&switch);
        // A click on the name works too, since the name is the part that the user reads.
        let click = gtk::GestureClick::new();
        let switch_clone = switch.clone();
        click.connect_pressed(|click, _, _, _| _ = click.set_state(gtk::EventSequenceState::Claimed));
        click.connect_released(move |_, _, _, _| _ = switch_clone.activate());
        name.add_controller(click);
        let send_value = self.value_sender();
        switch.connect_active_notify(move |s| send_value(Some(ElementValue::Bool(s.is_active()))));
        ElementParts::with_control(line, switch)
    }

    fn slider(
        &self,
        label: &str,
        value: f64,
        [min, max, step]: [f64; 3],
        text: Option<&str>,
        color: Option<&Color>,
    ) -> ElementParts {
        let (context, actions) = (self.context, self.actions);
        let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, min, max, step);
        scale.set_value(value);
        if let Some(Color::Theme(name)) = color {
            scale.add_css_class(name);
        }
        let value_label = context.slider_value(text, value);
        let line = context.labeled_field(label, &scale);
        context.value_widths.add_widget(&value_label);
        line.append(&value_label);
        scale.connect_value_changed(glib::clone!(
            #[strong]
            context,
            #[strong]
            actions,
            #[weak]
            value_label,
            move |scale| handle_slider_moved(scale, &context, &actions, &value_label)
        ));
        ElementParts { value_or_icon: Some(value_label), ..ElementParts::with_control(line, scale) }
    }

    fn text_field(&self, label: &str, placeholder: &str, text: &str, icon: &str) -> ElementParts {
        let entry = gtk::Entry::builder().placeholder_text(placeholder).text(text).build();
        let send_value = self.value_sender();
        entry.connect_activate(move |e| send_value(Some(ElementValue::Text(e.text().into()))));
        let send_edit = self.edit_sender();
        entry.connect_changed(move |e| send_edit(e.text().into()));
        // While an input method is composing a character, it gets the keys.
        if let Some(text) = entry.delegate().and_downcast::<gtk::Text>() {
            text.connect_preedit_changed(mark_composing);
        }
        if icon.is_empty() {
            return ElementParts::with_control(self.context.labeled_field(label, &entry), entry);
        }
        let (overlay, icon) = self.add_front_icon(&entry, icon);
        ElementParts {
            value_or_icon: Some(icon),
            ..ElementParts::with_control(self.context.labeled_field(label, &overlay), entry)
        }
    }

    /// Puts an icon in front in a text field. Returns the two together, and the icon.
    fn add_front_icon(&self, entry: &gtk::Entry, icon: &str) -> (gtk::Overlay, CenteredText) {
        let context = self.context;
        let color = context.color(Some(&Color::theme("accent")));
        let icon = CenteredText::new(
            context.icon_character(icon),
            context.theme.text_size(TextSize::Title) as f32,
            true,
            Some(color),
        );
        icon.set_halign(gtk::Align::Start);
        icon.set_margin_start(context.theme.scaled_px(12.0));
        icon.set_can_target(false);
        entry.add_css_class("marked");
        let overlay = gtk::Overlay::builder().child(entry).build();
        overlay.add_overlay(&icon);
        (overlay, icon)
    }

    fn text_area(&self, label: &str, text: &str, rows: u16) -> ElementParts {
        let (scroller, area) = text_area::new(text, self.context.rows_height(rows));
        let send_value = self.value_sender();
        text_area::connect_edits(&area, self.edit_sender(), move |text| {
            send_value(Some(ElementValue::Text(text)))
        });
        ElementParts::with_control(self.context.labeled_field(label, &scroller), area)
    }

    /// Makes a list or tiles to choose from, with nothing in it yet.
    fn choices(&self, tiles: bool, rows: u16) -> Choices {
        let height = self.context.rows_height(rows);
        let tile_width = if tiles { self.context.theme.scaled_px(48.0) } else { 0 };
        let (context, send_value, send_edit) =
            (self.context.clone(), self.value_sender(), self.edit_sender());
        let choices = Choices::new(
            height,
            tile_width,
            move |item| if tiles { context.choice_tile(item) } else { context.choice_row(item) },
            move |id| send_value(Some(ElementValue::Text(id.into()))),
            move |id| send_edit(id.into()),
        );
        // When the list gets the keyboard focus, a screen reader only says its name by itself. So the bar
        // tells it the selected item.
        choices.connect_has_focus_notify(|choices| {
            if choices.has_focus() {
                choices.spoken_text().iter().for_each(|text| announce(choices.upcast_ref(), text));
            }
        });
        choices
    }

    /// Makes a field for a secret. It uses GTK's own password field, which has no undo, doesn't let the text
    /// be copied, and keeps it in memory that is never swapped to disk.
    fn secret_field(&self, label: &str, placeholder: &str) -> ElementParts {
        let entry = gtk::PasswordEntry::builder().placeholder_text(placeholder).build();
        let send_value = self.value_sender();
        entry.connect_activate(move |e| {
            send_value(Some(ElementValue::Secret { secret: e.text().into() }));
            e.set_text("");
        });
        ElementParts::with_control(self.context.labeled_field(label, &entry), entry)
    }

    fn time_field(&self, label: &str, minutes: u16) -> ElementParts {
        let entry =
            gtk::Entry::builder().text(clock::format_time(minutes, self.context.formats.is_12_hour)).build();
        // The time is sent on Enter, and also when the field loses the keyboard focus, since the user may go
        // straight on to the button that uses the time. `sends_unchanged` means that the time is sent even if it hasn't
        // changed.
        let send_time = {
            let (context, actions) = (self.context.clone(), self.actions.clone());
            move |e: &gtk::Entry, sends_unchanged: bool| match clock::read_time(&e.text()) {
                Some(minutes) if sends_unchanged || minutes != actions.known_minutes.get() => {
                    actions.known_minutes.set(minutes);
                    e.set_text(&clock::format_time(minutes, context.formats.is_12_hour));
                    actions.send(&context, Some(ElementValue::Number(minutes.into())));
                }
                Some(minutes) => e.set_text(&clock::format_time(minutes, context.formats.is_12_hour)),
                None => e.add_css_class("wrong"),
            }
        };
        let focus_controller = gtk::EventControllerFocus::new();
        focus_controller.connect_leave(glib::clone!(
            #[weak]
            entry,
            #[strong]
            send_time,
            move |_| send_time(&entry, false)
        ));
        entry.add_controller(focus_controller);
        entry.connect_activate(move |e| send_time(e, true));
        entry.connect_changed(|e| e.remove_css_class("wrong"));
        ElementParts::with_control(self.context.labeled_field(label, &entry), entry)
    }

    fn drop_down(&self, label: &str, options: &[DropDownOption], value: &str) -> ElementParts {
        let labels: Vec<_> = options.iter().map(|o| o.label.as_str()).collect();
        let list = gtk::DropDown::from_strings(&labels);
        list.set_selected(option_index(options, value));
        name_drop_down(&list, label);
        if options.len() > MAX_OPTIONS_WITHOUT_SEARCH {
            let string_type = gtk::StringObject::static_type();
            let string_property =
                gtk::PropertyExpression::new(string_type, None::<gtk::Expression>, "string");
            list.set_expression(Some(string_property));
            list.set_search_match_mode(gtk::StringFilterMatchMode::Substring);
            list.set_enable_search(true);
        }
        wrap_chosen_option(&list);
        focus_chosen_when_opened(&list);
        let (send_value, options, label_clone) = (self.value_sender(), options.to_vec(), label.to_owned());
        list.connect_selected_notify(move |drop_down| {
            name_drop_down(drop_down, &label_clone);
            if let Some(option) = options.get(drop_down.selected() as usize) {
                send_value(Some(ElementValue::Text(option.value.clone())));
            }
        });
        ElementParts::with_control(self.context.labeled_field(label, &list), list)
    }

    /// Makes a meter. Without a label and a text, it is only the bar.
    fn meter(&self, label: &str, value: f64, text: Option<&str>, color: Option<&Color>) -> ElementParts {
        let context = self.context;
        let meter_bar = Pane::new(context.meter_form(value, color), AccessibleRole::Meter);
        if label.is_empty() && text.is_none() {
            meter_bar.set_valign(gtk::Align::Center);
            set_meter_value(&meter_bar, value, &context.formats.percent_text(value));
            return ElementParts::new(meter_bar);
        }
        let label_line = context.new_line_box();
        let label_widget =
            context.text_widget(label, TextSize::Body, Some(&Color::theme("textSoft")), false, false);
        label_widget.set_hexpand(true);
        label_line.append(&label_widget);
        let value_text = text.map_or_else(|| context.formats.percent_text(value), ToOwned::to_owned);
        label_line.append(&context.text_widget(&value_text, TextSize::Body, None, false, false));
        meter_bar.update_property(&[Property::Label(label)]);
        set_meter_value(&meter_bar, value, &value_text);
        let column = gtk::Box::new(gtk::Orientation::Vertical, context.theme.spacing(0.5));
        column.append(&label_line);
        column.append(&meter_bar);
        ElementParts::with_control(column, meter_bar)
    }

    fn badge(&self, count: u32) -> ElementParts {
        let context = self.context;
        let count_text = if count > 99 { "99+".into() } else { count.to_string() };
        let label = context.text_widget(
            &count_text,
            TextSize::Tiny,
            Some(&Color::theme("textOnAccent")),
            true,
            false,
        );
        let height = context.theme.text_size(TextSize::Tiny) + 4;
        let color = context.color(Some(&Color::theme("accent")));
        let form = PaneForm::Frame { padding: 2, radius: height as f32 / 2.0, color };
        let badge = Pane::new(form, AccessibleRole::Group);
        label.set_parent(&badge);
        badge.set_halign(gtk::Align::End);
        badge.set_valign(gtk::Align::Start);
        ElementParts::new(badge)
    }

    fn cover(&self, id: Option<&str>, path: &str, icon: &str, rows: u16) -> ElementParts {
        let context = self.context;
        let side = context.rows_height(rows);
        let color = context.color(Some(&Color::theme("textDim")));
        let icon = CenteredText::new(context.icon_character(icon), side as f32 * 0.4, true, Some(color));
        let background_color = context.color(Some(&Color::theme("bgHigh")));
        let radius = context.theme.sizes.card_radius as f32;
        let cover = Cover::new(id.unwrap_or_default(), path, icon, side, radius, background_color);
        // The picture stays square, however wide the card is.
        cover.set_halign(gtk::Align::Center);
        cover.set_valign(gtk::Align::Start);
        ElementParts::new(cover)
    }

    fn playhead(&self, head: PlayPosition, step: f64) -> ElementParts {
        let context = self.context;
        let time_text = || context.rolling_text("", TextSize::Small, Some(&Color::theme("textDim")), false);
        let seek_bar = SeekBar::new(
            step,
            [time_text(), time_text()],
            context.theme.scaled_px(44.0),
            context.theme.spacing(1.5),
        );
        let send_value = self.value_sender();
        seek_bar.connect_moved(move |seconds| send_value(Some(ElementValue::Number(seconds))));
        seek_bar.set_position(head);
        let scale = seek_bar.scale().clone();
        ElementParts::with_control(seek_bar, scale)
    }

    fn surface(&self, frame: Frame, rows: u16, ignores_input: bool) -> ElementParts {
        let (context, actions, theme) = (self.context.clone(), self.actions.clone(), &self.context.theme);
        let send_text = move |text: String, is_size| {
            if is_size {
                (context.on_resized)(&actions.used_action.borrow(), text);
            } else {
                actions.send(&context, Some(ElementValue::Text(text)));
            }
        };
        let height = self.context.rows_height(rows);
        let surface = Surface::new(height, theme.sizes.card_radius as f32, ignores_input, send_text);
        surface.load_frame(frame);
        ElementParts::new(surface)
    }

    fn container(&self, node: &Node) -> ElementParts {
        let is_whole = node.is_read_as_one();
        let mut parts = ElementParts::new(self.context.empty_container(&node.kind, is_whole));
        if is_whole {
            parts.widget.add_css_class(READ_AS_ONE_CLASS);
        }
        if let Some(button) = parts.widget.downcast_ref::<gtk::Button>() {
            self.add_press_handlers(button);
        }
        for (i, child) in node.children().iter().enumerate() {
            let child = Element::new(child, self.context);
            place_in_container(&parts.widget, &node.kind, i, &child, None);
            parts.children.push(child);
        }
        update_list_positions(&node.kind, &mut parts.children);
        if let Kind::Group { current, .. } = &node.kind {
            set_current_tab_stop(&parts.children, current);
        }
        if let Kind::Table { .. } = &node.kind {
            align_columns(&mut parts.column_widths, &parts.children);
        }
        parts
    }

    /// Makes a container that is pressed as a whole. If the user clicks a link in it, only the link is used.
    fn add_press_handlers(&self, button: &gtk::Button) {
        button.add_controller(other_button_gesture(self.context, self.actions));
        let link: Rc<RefCell<Option<String>>> = Rc::default();
        let press_gesture = gtk::GestureClick::builder()
            .button(gdk::BUTTON_PRIMARY)
            .propagation_phase(gtk::PropagationPhase::Capture)
            .build();
        let link_clone = link.clone();
        press_gesture.connect_pressed(move |click, _, x, y| {
            link_clone.replace(click.widget().and_then(|w| link_at(&w, x, y)));
        });
        button.add_controller(press_gesture);
        let (context, send_value) = (self.context.clone(), self.value_sender());
        button.connect_clicked(move |_| match link.take() {
            Some(link) => (context.on_used)(&link, None),
            None => send_value(None),
        });
    }
}

fn picture(path: &str, ratio: Option<f32>) -> ElementParts {
    let picture = gtk::Picture::for_filename(path);
    let Some(ratio) = ratio else {
        picture.set_content_fit(gtk::ContentFit::ScaleDown);
        return ElementParts::new(picture);
    };
    picture.set_content_fit(gtk::ContentFit::Contain);
    let ratio_pane = Pane::new(PaneForm::AspectRatio(ratio), AccessibleRole::Generic);
    picture.set_parent(&ratio_pane);
    ElementParts::new(ratio_pane)
}
