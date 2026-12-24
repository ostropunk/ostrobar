//! Makes the widget for each type of element.

use super::{
    Actions, Kit, Live, SEARCHED, WHOLE, announce, aside, breathing, chosen, compose, held, line_up, link_at,
    measure, moved, name_list, number, place, stand_at, start_on_chosen,
};
use crate::{
    apps, area,
    bars::Bars,
    canvas::Canvas,
    centred::Centred,
    choices::Choices,
    cover::Cover,
    listening,
    pane::{Form, Pane},
    playhead::{Head, Seek},
    style::ROW,
    surface::{Frame, Surface},
};
use gtk::{AccessibleRole, accessible::Property, gdk, glib, prelude::*};
use gtk4 as gtk;
use ostrobar_core::clock;
use ostrobar_protocol::{
    look::{Color, TextSize},
    message::Value,
    node::{Choice, Kind, Node, Run},
};
use std::{cell::RefCell, rc::Rc};

/// The widget that was made for an element, and its parts.
pub struct Made {
    pub widget: gtk::Widget,
    /// The part of the widget that is used. None if that is the whole widget.
    pub target: Option<gtk::Widget>,
    /// The value beside a slider, or the icon in front in a text field.
    pub beside: Option<Centred>,
    pub children: Vec<Live>,
    pub columns: Vec<gtk::SizeGroup>,
}

impl Made {
    fn new(widget: impl IsA<gtk::Widget>) -> Self {
        Self { widget: widget.upcast(), target: None, beside: None, children: vec![], columns: vec![] }
    }

    fn with(widget: impl IsA<gtk::Widget>, target: impl IsA<gtk::Widget>) -> Self {
        Self { target: Some(target.upcast()), ..Self::new(widget) }
    }
}

/// Makes widgets for elements, with what they all share and the actions of this element.
pub struct Maker<'a> {
    pub kit: &'a Rc<Kit>,
    pub actions: &'a Rc<Actions>,
}

impl Maker<'_> {
    pub fn make(&self, node: &Node) -> Made {
        let look = self.kit.as_ref();
        match &node.kind {
            Kind::Text { text, size, color, bold, wrap } => {
                let line = look.text(text, *size, color.as_ref(), *bold, *wrap);
                Made::new(if *wrap { held(&line, text, AccessibleRole::Label) } else { line })
            }
            Kind::Rolling { text, size, color, bold } => {
                Made::new(look.rolling(text, *size, color.as_ref(), *bold))
            }
            Kind::Heading { text } => Made::new(held(&look.heading(text), text, AccessibleRole::Heading)),
            Kind::Glyph { icon, size, color, breathes } => {
                Made::new(breathing(look.glyph(icon, *size, color.as_ref()), *breathes))
            }
            Kind::AppIcon { app, size, faint } => {
                Made::new(apps::faint(look.app_icon(app, "app", *size, None), *faint))
            }
            Kind::Rich { runs, size, color, lines } => self.rich(runs, *size, color.as_ref(), *lines),
            Kind::Avatar { picture, app, icon, faint } => {
                Made::new(apps::faint(look.avatar(picture, app, icon), *faint))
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
            Kind::Choices { items, current, at, tiles, rows, empty, alone, .. } => {
                let choices = self.choices(*tiles, *rows);
                choices.set_alone(*alone, at.is_some());
                choices.set(items, current, look.nothing(empty));
                Made::new(choices)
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
                let colors = colors.iter().map(|color| look.color(Some(color))).collect();
                let bars = Bars::new(values, *direction, colors, &look.theme, false);
                bars.set_height_request(look.theme.px(ROW));
                Made::new(bars)
            }
            Kind::Playhead { at, length, runs, step, .. } => {
                self.playhead(Head::new(*at, *length, *runs), *step)
            }
            Kind::Separator => Made::new(gtk::Separator::new(gtk::Orientation::Horizontal)),
            Kind::Drawing { width, height, shapes, areas } => {
                let kit = self.kit.clone();
                let used = move |action: &str| (kit.used)(action, None);
                Made::new(Canvas::new(*width, *height, shapes, areas, &look.theme, used))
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
                let canvas = Canvas::new(*width, *height, shapes, &[], &look.theme, |_| {});
                canvas.fix_size();
                let tell = self.teller();
                canvas.pointed((*x, *y), *step, move |at| tell(Some(Value::Text(at))));
                Made::new(canvas)
            }
            Kind::Surface { path, width, height, frame, rows, still, .. } => {
                let frame = Frame { path: path.clone(), size: (*width, *height), number: *frame };
                self.surface(frame, *rows, *still)
            }
            Kind::Unknown => {
                let nothing = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                nothing.set_visible(false);
                Made::new(nothing)
            }
        }
    }

    /// Returns a function that tells the pill that the element was used. It does nothing while the bar itself
    /// changes the element.
    fn teller(&self) -> impl Fn(Option<Value>) + Clone + use<> {
        let (kit, actions) = (self.kit.clone(), self.actions.clone());
        move |value| actions.tell(&kit, value)
    }

    /// Returns a function that tells the pill what has been typed in a field, or which item the user has
    /// moved to in a list, if the pill asked for that.
    fn edits(&self) -> impl Fn(String) + use<> {
        let (kit, actions) = (self.kit.clone(), self.actions.clone());
        move |text| {
            let edited = actions.edited.borrow().clone();
            if let Some(edited) = edited.filter(|_| !actions.quiet.get()) {
                (kit.used)(&edited, Some(Value::Text(text)));
            }
        }
    }

    fn rich(&self, runs: &[Run], size: TextSize, color: Option<&Color>, lines: Option<u16>) -> Made {
        let text: String = runs.iter().map(|run| run.text.as_str()).collect();
        let label = self.kit.rich(runs, size, color, lines);
        let kit = self.kit.clone();
        label.connect_activate_link(move |_, action| {
            (kit.used)(action, None);
            glib::Propagation::Stop
        });
        Made::new(held(&label.upcast(), &text, AccessibleRole::Label))
    }

    /// Makes a button or a chip.
    fn button(&self, node: &Node) -> Made {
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
        self.kit.dress(&button, &node.kind, node.grow);
        if let Kind::Button { action, .. } | Kind::Chip { action, .. } = &node.kind
            && let Some(keys) = self.kit.tips.get(action)
        {
            button.set_tooltip_text(Some(&keys.join("  ·  ")));
        }
        if matches!(&node.kind, Kind::Button { listens, .. } if !listens.is_empty()) {
            button.connect_has_focus_notify(|b| {
                if !b.has_focus() {
                    listening::stop(b);
                }
            });
        }
        let (kit, actions, tell) = (self.kit.clone(), self.actions.clone(), self.teller());
        button.connect_clicked(move |b| {
            let says = actions.listens.borrow().clone();
            if !says.is_empty() {
                let ink = Color::theme("textOnAccent");
                let label = kit.text(&says, TextSize::Body, Some(&ink), false, false);
                let tell = tell.clone();
                listening::start(b, &label.upcast(), move |key| tell(Some(Value::Text(key))));
                announce(b.upcast_ref(), &says);
                return;
            }
            // A chip also sends whether it is on now.
            tell(b.downcast_ref::<gtk::ToggleButton>().map(|chip| Value::Bool(chip.is_active())));
        });
        Made::new(button)
    }

    fn row(&self, kind: &Kind, is_used: bool) -> Made {
        let line = self.kit.row(kind);
        if !is_used {
            return Made::new(line);
        }
        let button = gtk::Button::builder().child(&line).build();
        button.add_css_class("row");
        let tell = self.teller();
        button.connect_clicked(move |_| tell(None));
        Made::new(button)
    }

    fn toggle(&self, label: &str, icon: &str, on: bool) -> Made {
        let look = self.kit;
        let switch = gtk::Switch::builder().active(on).valign(gtk::Align::Center).build();
        let line = look.line();
        if !icon.is_empty() {
            line.append(&look.glyph(icon, TextSize::Medium, Some(&Color::theme("textSoft"))));
        }
        let name = look.text(label, TextSize::Body, None, false, false);
        name.set_hexpand(true);
        line.append(&name);
        line.append(&switch);
        // A click on the name works too, since the name is the part that the user reads.
        let click = gtk::GestureClick::new();
        let over = switch.clone();
        click.connect_pressed(|click, _, _, _| _ = click.set_state(gtk::EventSequenceState::Claimed));
        click.connect_released(move |_, _, _, _| _ = over.activate());
        name.add_controller(click);
        let tell = self.teller();
        switch.connect_active_notify(move |s| tell(Some(Value::Bool(s.is_active()))));
        Made::with(line, switch)
    }

    fn slider(
        &self,
        label: &str,
        value: f64,
        [min, max, step]: [f64; 3],
        text: Option<&str>,
        color: Option<&Color>,
    ) -> Made {
        let (kit, actions) = (self.kit, self.actions);
        let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, min, max, step);
        scale.set_value(value);
        if let Some(Color::Theme(name)) = color {
            scale.add_css_class(name);
        }
        let said = kit.value(text, value);
        let line = kit.field(label, &scale);
        kit.values.add_widget(&said);
        line.append(&said);
        scale.connect_value_changed(glib::clone!(
            #[strong]
            kit,
            #[strong]
            actions,
            #[weak]
            said,
            move |scale| moved(scale, &kit, &actions, &said)
        ));
        Made { beside: Some(said), ..Made::with(line, scale) }
    }

    fn text_field(&self, label: &str, placeholder: &str, text: &str, icon: &str) -> Made {
        let entry = gtk::Entry::builder().placeholder_text(placeholder).text(text).build();
        let tell = self.teller();
        entry.connect_activate(move |e| tell(Some(Value::Text(e.text().into()))));
        let edits = self.edits();
        entry.connect_changed(move |e| edits(e.text().into()));
        // While an input method is composing a character, it gets the keys.
        if let Some(text) = entry.delegate().and_downcast::<gtk::Text>() {
            text.connect_preedit_changed(compose);
        }
        if icon.is_empty() {
            return Made::with(self.kit.field(label, &entry), entry);
        }
        let (both, icon) = self.marked(&entry, icon);
        Made { beside: Some(icon), ..Made::with(self.kit.field(label, &both), entry) }
    }

    /// Puts an icon in front in a text field. Returns the two together, and the icon.
    fn marked(&self, entry: &gtk::Entry, icon: &str) -> (gtk::Overlay, Centred) {
        let look = self.kit;
        let color = look.color(Some(&Color::theme("accent")));
        let icon = Centred::new(look.icon(icon), look.theme.text(TextSize::Title) as f32, true, Some(color));
        icon.set_halign(gtk::Align::Start);
        icon.set_margin_start(look.theme.px(12.0));
        icon.set_can_target(false);
        entry.add_css_class("marked");
        let both = gtk::Overlay::builder().child(entry).build();
        both.add_overlay(&icon);
        (both, icon)
    }

    fn text_area(&self, label: &str, text: &str, rows: u16) -> Made {
        let (around, area) = area::new(text, self.kit.rows(rows));
        let tell = self.teller();
        area::listen(&area, self.edits(), move |text| tell(Some(Value::Text(text))));
        Made::with(self.kit.field(label, &around), area)
    }

    /// Makes a list or tiles to choose from, with nothing in it yet.
    fn choices(&self, tiles: bool, rows: u16) -> Choices {
        let height = self.kit.rows(rows);
        let tile = if tiles { self.kit.theme.px(48.0) } else { 0 };
        let (show, tell, edits) = (self.kit.clone(), self.teller(), self.edits());
        let choices = Choices::new(
            height,
            tile,
            move |item| if tiles { show.tile(item) } else { show.item(item) },
            move |id| tell(Some(Value::Text(id.into()))),
            move |id| edits(id.into()),
        );
        // When the list gets the keyboard focus, a screen reader only says its name by itself. So the bar
        // tells it the selected item.
        choices.connect_has_focus_notify(|choices| {
            if choices.has_focus() {
                choices.said().iter().for_each(|said| announce(choices.upcast_ref(), said));
            }
        });
        choices
    }

    /// Makes a field for a secret. It uses GTK's own password field, which has no undo, doesn't let the text
    /// be copied, and keeps it in memory that is never swapped to disk.
    fn secret_field(&self, label: &str, placeholder: &str) -> Made {
        let entry = gtk::PasswordEntry::builder().placeholder_text(placeholder).build();
        let tell = self.teller();
        entry.connect_activate(move |e| {
            tell(Some(Value::Secret { secret: e.text().into() }));
            e.set_text("");
        });
        Made::with(self.kit.field(label, &entry), entry)
    }

    fn time_field(&self, label: &str, minutes: u16) -> Made {
        let entry = gtk::Entry::builder().text(clock::said(minutes, self.kit.says.twelve)).build();
        // The time is sent on Enter, and also when the field loses the keyboard focus, since the user may go
        // straight on to the button that uses the time. `again` means that the time is sent even if it hasn't
        // changed.
        let tell = {
            let (kit, actions) = (self.kit.clone(), self.actions.clone());
            move |e: &gtk::Entry, again: bool| match clock::read(&e.text()) {
                Some(minutes) if again || minutes != actions.minutes.get() => {
                    actions.minutes.set(minutes);
                    e.set_text(&clock::said(minutes, kit.says.twelve));
                    actions.tell(&kit, Some(Value::Number(minutes.into())));
                }
                Some(minutes) => e.set_text(&clock::said(minutes, kit.says.twelve)),
                None => e.add_css_class("wrong"),
            }
        };
        let left = gtk::EventControllerFocus::new();
        left.connect_leave(glib::clone!(
            #[weak]
            entry,
            #[strong]
            tell,
            move |_| tell(&entry, false)
        ));
        entry.add_controller(left);
        entry.connect_activate(move |e| tell(e, true));
        entry.connect_changed(|e| e.remove_css_class("wrong"));
        Made::with(self.kit.field(label, &entry), entry)
    }

    fn drop_down(&self, label: &str, options: &[Choice], value: &str) -> Made {
        let names: Vec<_> = options.iter().map(|o| o.label.as_str()).collect();
        let list = gtk::DropDown::from_strings(&names);
        list.set_selected(chosen(options, value));
        name_list(&list, label);
        if options.len() > SEARCHED {
            let text = gtk::StringObject::static_type();
            let name = gtk::PropertyExpression::new(text, None::<gtk::Expression>, "string");
            list.set_expression(Some(name));
            list.set_search_match_mode(gtk::StringFilterMatchMode::Substring);
            list.set_enable_search(true);
        }
        start_on_chosen(&list);
        let (tell, options, what) = (self.teller(), options.to_vec(), label.to_owned());
        list.connect_selected_notify(move |d| {
            name_list(d, &what);
            if let Some(option) = options.get(d.selected() as usize) {
                tell(Some(Value::Text(option.value.clone())));
            }
        });
        Made::with(self.kit.field(label, &list), list)
    }

    /// Makes a meter. Without a label and a text, it is only the bar.
    fn meter(&self, label: &str, value: f64, text: Option<&str>, color: Option<&Color>) -> Made {
        let look = self.kit;
        let share = Pane::new(look.share(value, color), AccessibleRole::Meter);
        if label.is_empty() && text.is_none() {
            share.set_valign(gtk::Align::Center);
            measure(&share, value, &look.says.percent(value));
            return Made::new(share);
        }
        let names = look.line();
        let name = look.text(label, TextSize::Body, Some(&Color::theme("textSoft")), false, false);
        name.set_hexpand(true);
        names.append(&name);
        let said = text.map_or_else(|| look.says.percent(value), ToOwned::to_owned);
        names.append(&look.text(&said, TextSize::Body, None, false, false));
        share.update_property(&[Property::Label(label)]);
        measure(&share, value, &said);
        let both = gtk::Box::new(gtk::Orientation::Vertical, look.theme.space(0.5));
        both.append(&names);
        both.append(&share);
        Made::with(both, share)
    }

    fn badge(&self, count: u32) -> Made {
        let look = self.kit;
        let said = if count > 99 { "99+".into() } else { count.to_string() };
        let text = look.text(&said, TextSize::Tiny, Some(&Color::theme("textOnAccent")), true, false);
        let height = look.theme.text(TextSize::Tiny) + 4;
        let color = look.color(Some(&Color::theme("accent")));
        let form = Form::Frame { padding: 2, radius: height as f32 / 2.0, color };
        let badge = Pane::new(form, AccessibleRole::Group);
        text.set_parent(&badge);
        badge.set_halign(gtk::Align::End);
        badge.set_valign(gtk::Align::Start);
        Made::new(badge)
    }

    fn cover(&self, id: Option<&str>, path: &str, icon: &str, rows: u16) -> Made {
        let look = self.kit;
        let side = look.rows(rows);
        let color = look.color(Some(&Color::theme("textDim")));
        let icon = Centred::new(look.icon(icon), side as f32 * 0.4, true, Some(color));
        let ground = look.color(Some(&Color::theme("bgHigh")));
        let radius = look.theme.sizes.card_radius as f32;
        let cover = Cover::new(id.unwrap_or_default(), path, icon, side, radius, ground);
        // The picture stays square, however wide the card is.
        cover.set_halign(gtk::Align::Center);
        cover.set_valign(gtk::Align::Start);
        Made::new(cover)
    }

    fn playhead(&self, head: Head, step: f64) -> Made {
        let look = self.kit;
        let said = || look.rolling("", TextSize::Small, Some(&Color::theme("textDim")), false);
        let seek = Seek::new(step, [said(), said()], look.theme.px(44.0), look.theme.space(1.5));
        let tell = self.teller();
        seek.connect_moved(move |to| tell(Some(Value::Number(to))));
        seek.set(head);
        let scale = seek.scale().clone();
        Made::with(seek, scale)
    }

    fn surface(&self, frame: Frame, rows: u16, still: bool) -> Made {
        let (kit, actions, theme) = (self.kit.clone(), self.actions.clone(), &self.kit.theme);
        let tell = move |what: String, is_room| {
            if is_room {
                (kit.laid)(&actions.used.borrow(), what);
            } else {
                actions.tell(&kit, Some(Value::Text(what)));
            }
        };
        let high = self.kit.rows(rows);
        let surface = Surface::new(high, theme.sizes.card_radius as f32, still, tell);
        surface.show(frame);
        Made::new(surface)
    }

    fn container(&self, node: &Node) -> Made {
        let whole = node.is_whole();
        let mut made = Made::new(self.kit.container(&node.kind, whole));
        if whole {
            made.widget.add_css_class(WHOLE);
        }
        if let Some(button) = made.widget.downcast_ref::<gtk::Button>() {
            self.press(button);
        }
        for (i, child) in node.children().iter().enumerate() {
            let child = Live::new(child, self.kit);
            place(&made.widget, &node.kind, i, &child, None);
            made.children.push(child);
        }
        number(&node.kind, &mut made.children);
        if let Kind::Group { current, .. } = &node.kind {
            stand_at(&made.children, current);
        }
        if let Kind::Table { .. } = &node.kind {
            line_up(&mut made.columns, &made.children);
        }
        made
    }

    /// Makes a container that is pressed as a whole. If the user clicks a link in it, only the link is used.
    fn press(&self, button: &gtk::Button) {
        button.add_controller(aside(self.kit, self.actions));
        let link: Rc<RefCell<Option<String>>> = Rc::default();
        let at = gtk::GestureClick::builder()
            .button(gdk::BUTTON_PRIMARY)
            .propagation_phase(gtk::PropagationPhase::Capture)
            .build();
        let its = link.clone();
        at.connect_pressed(move |click, _, x, y| {
            its.replace(click.widget().and_then(|w| link_at(&w, x, y)));
        });
        button.add_controller(at);
        let (kit, tell) = (self.kit.clone(), self.teller());
        button.connect_clicked(move |_| match link.take() {
            Some(link) => (kit.used)(&link, None),
            None => tell(None),
        });
    }
}

fn picture(path: &str, ratio: Option<f32>) -> Made {
    let picture = gtk::Picture::for_filename(path);
    let Some(ratio) = ratio else {
        picture.set_content_fit(gtk::ContentFit::ScaleDown);
        return Made::new(picture);
    };
    picture.set_content_fit(gtk::ContentFit::Contain);
    let room = Pane::new(Form::Ratio(ratio), AccessibleRole::Generic);
    picture.set_parent(&room);
    Made::new(room)
}
