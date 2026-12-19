//! A card's view as GTK widgets. A new version of it changes the widgets that are there, so what's in
//! use stays as it is: a slider on its way, what's typed, the keyboard's place, how far it's scrolled.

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
    style::{ROW, rgba},
    surface::{Frame, Surface},
};
use gtk::{
    AccessibleRole,
    accessible::{Property, State},
    gdk, glib, pango,
    prelude::*,
};
use gtk4 as gtk;
use ostrobar_core::{
    card::Rect,
    clock,
    steps::{Layout, Spot, Way},
    theme::Theme,
};
use ostrobar_protocol::{
    look::{Align, Color, TextSize},
    message::Value,
    node::{Item, Kind, Node, Run},
};
use std::{
    cell::{Cell, RefCell},
    mem::discriminant,
    rc::Rc,
    time::Duration,
};

/// A slider tells its value once it has rested this long.
pub const RESTED: Duration = Duration::from_millis(120);

/// What every element of a card needs.
pub struct Kit {
    pub theme: Rc<Theme>,
    /// The user's clock: 12 hours, not 24.
    pub twelve: bool,
    /// The names beside the fields: all as wide as the widest.
    pub names: gtk::SizeGroup,
    /// And what's said after the sliders.
    pub values: gtk::SizeGroup,
    /// An element was used: its action, and what it's set to.
    pub used: Used,
    /// A pill's own drawing has got its room: its action, and how much. (Nobody did anything: that's no use of the card.)
    pub laid: Laid,
}

pub type Used = Box<dyn Fn(&str, Option<Value>)>;
pub type Laid = Box<dyn Fn(&str, String)>;

/// A node on the screen.
pub struct Live {
    node: Node,
    /// What its container holds.
    pub widget: gtk::Widget,
    /// The part that's used, focused and named: a field without its label.
    target: gtk::Widget,
    /// What's shown beside a slider, and in front in a field.
    beside: Option<Centred>,
    actions: Rc<Actions>,
    children: Vec<Live>,
    /// A table's: what makes its parts as wide as each other.
    columns: Vec<gtk::SizeGroup>,
    kit: Rc<Kit>,
}

/// What a widget's signals do; an update may change it.
#[derive(Default)]
struct Actions {
    used: RefCell<String>,
    edited: RefCell<Option<String>>,
    wheel: RefCell<Option<String>>,
    aside: RefCell<Option<String>>,
    /// A time field's, as it was last said.
    minutes: Cell<u16>,
    /// It's the bar that changes the widget now, not the user.
    quiet: Cell<bool>,
    /// What follows a slider's number in its words (" px"), when they start with that: they follow it then.
    unit: RefCell<Option<String>>,
    /// A slider that tells its value as it moves.
    live: Cell<bool>,
    /// What a button says while it waits for a key; "": it doesn't.
    listens: RefCell<String>,
    /// A slider that hasn't told its value yet.
    resting: RefCell<Option<glib::SourceId>>,
}

impl Actions {
    fn new(node: &Node) -> Rc<Self> {
        let new = Self::default();
        new.set(node);
        Rc::new(new)
    }

    fn set(&self, node: &Node) {
        self.wheel.replace(node.wheel.clone());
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
            | Kind::Group { arrows: Some(action), .. }
            | Kind::Row { action: Some(action), .. } => action,
            _ => return,
        };
        self.used.replace(action.clone());
        if let Kind::Button { listens, .. } = &node.kind {
            self.listens.replace(listens.clone());
        }
        if let Kind::TimeField { minutes, .. } = &node.kind {
            self.minutes.set(*minutes);
        }
        if let Kind::Slider { value, text, live, .. } = &node.kind {
            self.live.set(*live);
            let number = shown(None, *value);
            self.unit.replace(match text {
                Some(text) => text.strip_prefix(&number).map(ToOwned::to_owned),
                None => Some(String::new()),
            });
        }
        if let Kind::Press { aside, .. } = &node.kind {
            self.aside.replace(aside.clone());
        }
        if let Kind::TextField { edited, .. }
        | Kind::TextArea { edited, .. }
        | Kind::Choices { at: edited, .. } = &node.kind
        {
            self.edited.replace(edited.clone());
        }
    }

    fn quietly(&self, change: impl FnOnce()) {
        self.quiet.set(true);
        change();
        self.quiet.set(false);
    }

    fn tell(&self, kit: &Kit, value: Option<Value>) {
        if !self.quiet.get() {
            let action = self.used.borrow().clone();
            (kit.used)(&action, value);
        }
    }
}

impl Live {
    #[expect(clippy::too_many_lines, reason = "older than the rule")]
    pub fn new(node: &Node, kit: &Rc<Kit>) -> Self {
        let actions = Actions::new(node);
        let mut children = Vec::new();
        let mut columns = Vec::new();
        let mut beside = None;
        let mut target = None;
        let look = kit.as_ref();
        let widget: gtk::Widget = match &node.kind {
            Kind::Text { text, size, color, bold, wrap } => {
                let line = look.text(text, *size, color.as_ref(), *bold, *wrap);
                if *wrap { held(&line, text, AccessibleRole::Label) } else { line }
            }
            Kind::Rolling { text, size, color, bold } => {
                look.rolling(text, *size, color.as_ref(), *bold).upcast()
            }
            Kind::Heading { text } => held(&look.heading(text), text, AccessibleRole::Heading),
            Kind::Glyph { icon, size, color, breathes } => {
                breathing(look.glyph(icon, *size, color.as_ref()), *breathes)
            }
            Kind::AppIcon { app, size, faint } => apps::faint(look.app_icon(app, "app", *size, None), *faint),
            Kind::Rich { runs, size, color, lines } => {
                let text: String = runs.iter().map(|run| run.text.as_str()).collect();
                let label = look.rich(runs, *size, color.as_ref(), *lines);
                let kit = kit.clone();
                label.connect_activate_link(move |_, action| {
                    (kit.used)(action, None);
                    glib::Propagation::Stop
                });
                held(&label.upcast(), &text, AccessibleRole::Label)
            }
            Kind::Avatar { picture, app, icon, faint } => {
                apps::faint(look.avatar(picture, app, icon), *faint)
            }
            Kind::Button { .. } | Kind::Chip { .. } => {
                let button = if matches!(node.kind, Kind::Chip { .. }) {
                    gtk::ToggleButton::new().upcast::<gtk::Button>()
                } else {
                    gtk::Button::new()
                };
                button.add_css_class("element");
                look.dress(&button, &node.kind);
                if let Some(line) = button.child().filter(|_| node.grow) {
                    line.set_halign(gtk::Align::Start);
                }
                let (kit, actions) = (kit.clone(), actions.clone());
                if matches!(&node.kind, Kind::Button { listens, .. } if !listens.is_empty()) {
                    button.connect_has_focus_notify(|b| {
                        if !b.has_focus() {
                            listening::stop(b);
                        }
                    });
                }
                button.connect_clicked(move |b| {
                    let says = actions.listens.borrow().clone();
                    if !says.is_empty() {
                        let (kit, actions) = (kit.clone(), actions.clone());
                        let label = kit.text(
                            &says,
                            TextSize::Body,
                            Some(&Color::theme("textOnAccent")),
                            false,
                            false,
                        );
                        listening::start(b, &label.upcast(), move |key| {
                            actions.tell(&kit, Some(Value::Text(key)))
                        });
                        announce(b.upcast_ref(), &says);
                        return;
                    }
                    // (a chip: what it is now)
                    let on = b.downcast_ref::<gtk::ToggleButton>().map(|chip| Value::Bool(chip.is_active()));
                    actions.tell(&kit, on);
                });
                button.upcast()
            }
            Kind::Row { action, .. } => {
                let line = look.row(&node.kind);
                if action.is_none() {
                    line
                } else {
                    let button = gtk::Button::builder().child(&line).build();
                    button.add_css_class("row");
                    let (kit, actions) = (kit.clone(), actions.clone());
                    button.connect_clicked(move |_| actions.tell(&kit, None));
                    button.upcast()
                }
            }
            Kind::Toggle { label, icon, on, .. } => {
                let switch = gtk::Switch::builder().active(*on).valign(gtk::Align::Center).build();
                let line = look.line();
                if !icon.is_empty() {
                    line.append(&look.glyph(icon, TextSize::Medium, Some(&Color::theme("textSoft"))));
                }
                let name = look.text(label, TextSize::Body, None, false, false);
                name.set_hexpand(true);
                line.append(&name);
                line.append(&switch);
                // (the whole row, as its name is what's read)
                let click = gtk::GestureClick::new();
                let over = switch.clone();
                click.connect_pressed(|click, _, _, _| _ = click.set_state(gtk::EventSequenceState::Claimed));
                click.connect_released(move |_, _, _, _| _ = over.activate());
                name.add_controller(click);
                let (kit, actions) = (kit.clone(), actions.clone());
                switch.connect_active_notify(move |s| actions.tell(&kit, Some(Value::Bool(s.is_active()))));
                target = Some(switch.upcast());
                line.upcast()
            }
            Kind::Slider { label, value, min, max, step, text, color, .. } => {
                let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, *min, *max, *step);
                scale.set_value(*value);
                if let Some(Color::Theme(name)) = color {
                    scale.add_css_class(name);
                }
                let said = look.value(text.as_deref(), *value);
                let line = look.field(label, &scale);
                look.values.add_widget(&said);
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
                beside = Some(said);
                target = Some(scale.upcast());
                line.upcast()
            }
            Kind::TextField { label, placeholder, text, icon, .. } => {
                let entry = gtk::Entry::builder().placeholder_text(placeholder).text(text).build();
                entry.connect_activate({
                    let (kit, actions) = (kit.clone(), actions.clone());
                    move |e| actions.tell(&kit, Some(Value::Text(e.text().into())))
                });
                let (kit, actions) = (kit.clone(), actions.clone());
                entry.connect_changed(move |e| {
                    let edited = actions.edited.borrow().clone();
                    if let Some(edited) = edited.filter(|_| !actions.quiet.get()) {
                        (kit.used)(&edited, Some(Value::Text(e.text().into())));
                    }
                });
                // (an input method has the keys while it makes a word)
                if let Some(text) = entry.delegate().and_downcast::<gtk::Text>() {
                    text.connect_preedit_changed(|text, word| {
                        if word.is_empty() {
                            text.remove_css_class(COMPOSING);
                        } else {
                            text.add_css_class(COMPOSING);
                        }
                    });
                }
                let line = if icon.is_empty() {
                    look.field(label, &entry)
                } else {
                    let color = look.color(Some(&Color::theme("accent")));
                    let icon = Centred::new(
                        look.icon(icon),
                        look.theme.text(TextSize::Title) as f32,
                        true,
                        Some(color),
                    );
                    icon.set_halign(gtk::Align::Start);
                    icon.set_margin_start(look.theme.px(12.0));
                    icon.set_can_target(false);
                    entry.add_css_class("marked");
                    let both = gtk::Overlay::builder().child(&entry).build();
                    both.add_overlay(&icon);
                    beside = Some(icon);
                    look.field(label, &both)
                };
                target = Some(entry.upcast());
                line.upcast()
            }
            Kind::TextArea { label, text, rows, .. } => {
                let (around, area) = area::new(text, i32::from(*rows) * look.theme.px(ROW));
                let told = {
                    let (kit, actions) = (kit.clone(), actions.clone());
                    move |text: String| {
                        if actions.quiet.get() {
                            return;
                        }
                        let edited = actions.edited.borrow().clone();
                        edited
                            .into_iter()
                            .for_each(|edited| (kit.used)(&edited, Some(Value::Text(text.clone()))));
                    }
                };
                area::listen(&area, told, {
                    let (kit, actions) = (kit.clone(), actions.clone());
                    move |text| actions.tell(&kit, Some(Value::Text(text)))
                });
                target = Some(area.upcast());
                look.field(label, &around).upcast()
            }
            Kind::Choices { items, current, at, tiles, rows, empty, alone, .. } => {
                let height = i32::from(*rows) * look.theme.px(ROW);
                let tile = if *tiles { look.theme.px(48.0) } else { 0 };
                let (show, tiles) = (kit.clone(), *tiles);
                let choices = Choices::new(
                    height,
                    tile,
                    move |item| if tiles { show.tile(item) } else { show.item(item) },
                    {
                        let (kit, actions) = (kit.clone(), actions.clone());
                        move |id| actions.tell(&kit, Some(Value::Text(id.into())))
                    },
                    {
                        let (kit, actions) = (kit.clone(), actions.clone());
                        move |id| {
                            let at = actions.edited.borrow().clone();
                            at.into_iter().for_each(|at| (kit.used)(&at, Some(Value::Text(id.into()))));
                        }
                    },
                );
                choices.set_alone(*alone, at.is_some());
                // (its name is all that's said of it by itself)
                choices.connect_has_focus_notify(|choices| {
                    if choices.has_focus() {
                        choices.said().iter().for_each(|said| announce(choices.upcast_ref(), said));
                    }
                });
                choices.set(items, current, look.nothing(empty));
                choices.upcast()
            }
            Kind::SecretField { label, placeholder, .. } => {
                // (GTK's own: no undo, no copying out, and memory that isn't swapped out)
                let entry = gtk::PasswordEntry::builder().placeholder_text(placeholder).build();
                let (kit, actions) = (kit.clone(), actions.clone());
                entry.connect_activate(move |e| {
                    actions.tell(&kit, Some(Value::Secret { secret: e.text().into() }));
                    e.set_text("");
                });
                let line = look.field(label, &entry);
                target = Some(entry.upcast());
                line.upcast()
            }
            Kind::TimeField { label, minutes, .. } => {
                let entry = gtk::Entry::builder().text(clock::said(*minutes, kit.twelve)).build();
                // (on Enter, and when it's left: the button that uses it is the next thing pressed)
                let tell = {
                    let (kit, actions) = (kit.clone(), actions.clone());
                    move |e: &gtk::Entry, again: bool| match clock::read(&e.text()) {
                        Some(minutes) if again || minutes != actions.minutes.get() => {
                            actions.minutes.set(minutes);
                            e.set_text(&clock::said(minutes, kit.twelve));
                            actions.tell(&kit, Some(Value::Number(minutes.into())));
                        }
                        Some(minutes) => e.set_text(&clock::said(minutes, kit.twelve)),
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
                let line = look.field(label, &entry);
                target = Some(entry.upcast());
                line.upcast()
            }
            Kind::DropDown { label, options, value, .. } => {
                let names: Vec<_> = options.iter().map(|o| o.label.as_str()).collect();
                let list = gtk::DropDown::from_strings(&names);
                list.set_selected(chosen(options, value));
                let (kit, actions, options) = (kit.clone(), actions.clone(), options.clone());
                name_list(&list, label);
                if options.len() > SEARCHED {
                    let name = gtk::PropertyExpression::new(
                        gtk::StringObject::static_type(),
                        None::<gtk::Expression>,
                        "string",
                    );
                    list.set_expression(Some(name));
                    list.set_search_match_mode(gtk::StringFilterMatchMode::Substring);
                    list.set_enable_search(true);
                }
                start_on_chosen(&list);
                let what = label.clone();
                list.connect_selected_notify(move |d| {
                    name_list(d, &what);
                    if let Some(option) = options.get(d.selected() as usize) {
                        actions.tell(&kit, Some(Value::Text(option.value.clone())));
                    }
                });
                let line = look.field(label, &list);
                target = Some(list.upcast());
                line.upcast()
            }
            Kind::Meter { label, value, text: None, color } if label.is_empty() => {
                let share = Pane::new(look.share(*value, color.as_ref()), AccessibleRole::Meter);
                share.set_valign(gtk::Align::Center);
                measure(&share, *value, None);
                share.upcast()
            }
            Kind::Meter { label, value, text, color } => {
                let names = look.line();
                let name = look.text(label, TextSize::Body, Some(&Color::theme("textSoft")), false, false);
                name.set_hexpand(true);
                names.append(&name);
                let said = text.clone().unwrap_or_else(|| format!("{:.0} %", value * 100.0));
                names.append(&look.text(&said, TextSize::Body, None, false, false));
                let share = Pane::new(look.share(*value, color.as_ref()), AccessibleRole::Meter);
                share.update_property(&[Property::Label(label)]);
                measure(&share, *value, Some(&said));
                let both = gtk::Box::new(gtk::Orientation::Vertical, look.theme.space(0.5));
                both.append(&names);
                both.append(&share);
                target = Some(share.upcast());
                both.upcast()
            }
            Kind::Badge { count } => {
                let said = if *count > 99 { "99+".into() } else { count.to_string() };
                let text = look.text(&said, TextSize::Tiny, Some(&Color::theme("textOnAccent")), true, false);
                let height = look.theme.text(TextSize::Tiny) + 4;
                let color = look.color(Some(&Color::theme("accent")));
                let form = Form::Frame { padding: 2, radius: height as f32 / 2.0, color };
                let badge = Pane::new(form, AccessibleRole::Group);
                text.set_parent(&badge);
                badge.set_halign(gtk::Align::End);
                badge.set_valign(gtk::Align::Start);
                badge.upcast()
            }
            Kind::Picture { path, ratio } => {
                let picture = gtk::Picture::for_filename(path);
                if let Some(ratio) = ratio {
                    picture.set_content_fit(gtk::ContentFit::Contain);
                    let room = Pane::new(Form::Ratio(*ratio), AccessibleRole::Generic);
                    picture.set_parent(&room);
                    room.upcast()
                } else {
                    picture.set_content_fit(gtk::ContentFit::ScaleDown);
                    picture.upcast()
                }
            }
            Kind::Cover { path, icon, rows } => {
                let side = i32::from(*rows) * look.theme.px(ROW);
                let color = look.color(Some(&Color::theme("textDim")));
                let icon = Centred::new(look.icon(icon), side as f32 * 0.4, true, Some(color));
                let ground = look.color(Some(&Color::theme("bgHigh")));
                let id = node.id.as_deref().unwrap_or_default();
                let cover = Cover::new(id, path, icon, side, look.theme.sizes.card_radius as f32, ground);
                // (square, however wide the card is)
                cover.set_halign(gtk::Align::Center);
                cover.set_valign(gtk::Align::Start);
                cover.upcast()
            }
            Kind::Bars { values, direction, colors } => {
                let colors = colors.iter().map(|color| look.color(Some(color))).collect();
                let bars = Bars::new(values, *direction, colors, &look.theme, false);
                bars.set_height_request(look.theme.px(ROW));
                bars.upcast()
            }
            Kind::Playhead { at, length, runs, step, .. } => {
                let said = || look.rolling("", TextSize::Small, Some(&Color::theme("textDim")), false);
                let seek = Seek::new(*step, [said(), said()], look.theme.px(44.0), look.theme.space(1.5));
                seek.connect_moved({
                    let (kit, actions) = (kit.clone(), actions.clone());
                    move |to| actions.tell(&kit, Some(Value::Number(to)))
                });
                seek.set(Head::new(*at, *length, *runs));
                target = Some(seek.scale().upcast());
                seek.upcast()
            }
            Kind::Separator => gtk::Separator::new(gtk::Orientation::Horizontal).upcast(),
            Kind::Drawing { width, height, shapes, areas } => {
                let kit = kit.clone();
                let used = move |action: &str| (kit.used)(action, None);
                Canvas::new(*width, *height, shapes, areas, &look.theme, used).upcast()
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
            | Kind::Group { .. } => {
                let whole = node.is_whole();
                let widget = look.container(&node.kind, whole);
                if whole {
                    widget.add_css_class(WHOLE);
                }
                if let Some(button) = widget.downcast_ref::<gtk::Button>() {
                    let (kit, actions) = (kit.clone(), actions.clone());
                    button.add_controller(aside(&kit, &actions));
                    // (a link in it is what's pressed, not all of it)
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
                    button.connect_clicked(move |_| match link.take() {
                        Some(link) => (kit.used)(&link, None),
                        None => actions.tell(&kit, None),
                    });
                }
                for (i, child) in node.children().iter().enumerate() {
                    let child = Self::new(child, kit);
                    place(&widget, &node.kind, i, &child, None);
                    children.push(child);
                }
                if let Kind::Group { current, .. } = &node.kind {
                    stand_at(&children, current);
                }
                if let Kind::Table { .. } = &node.kind {
                    line_up(&mut columns, &children);
                }
                widget
            }
            Kind::Pad { width, height, shapes, x, y, step, .. } => {
                let canvas = Canvas::new(*width, *height, shapes, &[], &kit.theme, |_| {});
                canvas.fix_size();
                let (kit, actions) = (kit.clone(), actions.clone());
                canvas.pointed((*x, *y), *step, move |at| actions.tell(&kit, Some(Value::Text(at))));
                canvas.upcast()
            }
            Kind::Surface { path, width, height, frame, rows, still, .. } => {
                let (kit, actions) = (kit.clone(), actions.clone());
                let tell = move |what: String, is_room| {
                    if is_room {
                        (kit.laid)(&actions.used.borrow(), what);
                    } else {
                        actions.tell(&kit, Some(Value::Text(what)));
                    }
                };
                let high = i32::from(*rows) * look.theme.px(ROW);
                let surface = Surface::new(high, look.theme.sizes.card_radius as f32, *still, tell);
                surface.show(Frame { path: path.clone(), size: (*width, *height), number: *frame });
                surface.upcast()
            }
            Kind::Unknown => {
                let nothing = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                nothing.set_visible(false);
                nothing.upcast()
            }
        };
        let target = target.unwrap_or_else(|| widget.clone());
        let for_show = node.spoken.as_deref() == Some("");
        if (only_read(&node.kind) || node.is_whole()) && !for_show {
            // (come to with the keyboard all the same: to be read aloud, and to scroll a list without buttons)
            target.set_focusable(true);
            target.add_css_class("stop");
        }
        if node.wheel.is_some() {
            let wheel = gtk::EventControllerScroll::new(
                gtk::EventControllerScrollFlags::VERTICAL | gtk::EventControllerScrollFlags::DISCRETE,
            );
            // (before GTK's own, which a slider has)
            wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
            let (kit, actions) = (kit.clone(), actions.clone());
            wheel.connect_scroll(move |_, _, down| {
                let action = actions.wheel.borrow().clone();
                if let Some(action) = action.filter(|_| down != 0.0) {
                    (kit.used)(&action, Some(Value::Number(-down)));
                }
                glib::Propagation::Stop
            });
            widget.add_controller(wheel);
        }
        let (node, kit) = (node.clone(), kit.clone());
        let live = Self { node, widget, target, beside, actions, children, columns, kit };
        live.name();
        live
    }

    /// What a screen reader calls it, where the widget doesn't say it itself.
    fn name(&self) {
        let own = match &self.node.kind {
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
            // (a drop-down has its own: name_list)
            _ => String::new(),
        };
        let said = self.node.spoken.as_ref().unwrap_or(&own);
        if !said.is_empty() {
            self.target.update_property(&[Property::Label(said)]);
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
    }

    /// The same part as it is now. `true`: its widget is another one.
    pub fn set(&mut self, node: &Node) -> bool {
        if *node == self.node {
            return false;
        }
        let same = discriminant(&node.kind) == discriminant(&self.node.kind)
            && (&node.id, node.grow, node.wheel.is_some(), node.is_whole())
                == (&self.node.id, self.node.grow, self.node.wheel.is_some(), self.node.is_whole());
        if same && self.changed(&node.kind) {
            let is_moved = matches!(node.kind, Kind::Pad { .. }) && node.spoken != self.node.spoken;
            self.actions.set(node);
            self.node = node.clone();
            self.name();
            if is_moved && self.has_keyboard() && !self.is_held() {
                node.spoken.iter().for_each(|said| announce(&self.target, said));
            }
            return false;
        }
        // (its holder, or that one's, has said so)
        let is_fixed = node.grow == self.node.grow && self.drawing().is_some_and(Canvas::is_fixed);
        *self = Self::new(node, &self.kit);
        if let Some(canvas) = self.drawing().filter(|_| is_fixed) {
            canvas.fix_size();
        }
        true
    }

    /// Changes its widget, if that can be done.
    #[expect(clippy::too_many_lines, reason = "older than the rule")]
    fn changed(&mut self, new: &Kind) -> bool {
        let actions = self.actions.clone();
        match (&self.node.kind, new) {
            (Kind::Button { .. }, _) | (Kind::Chip { .. }, _) => {
                if let Some(button) = self.target.downcast_ref::<gtk::Button>() {
                    actions.quietly(|| self.kit.dress(button, new));
                    if let Some(line) = button.child().filter(|_| self.node.grow) {
                        line.set_halign(gtk::Align::Start);
                    }
                }
                true
            }
            (Kind::Row { action: Some(_), .. }, Kind::Row { action: Some(_), .. }) => {
                if let Some(button) = self.target.downcast_ref::<gtk::Button>() {
                    button.set_child(Some(&self.kit.row(new)));
                }
                true
            }
            (Kind::Toggle { label, icon, .. }, Kind::Toggle { label: l, icon: i, on, .. })
                if (label, icon) == (l, i) =>
            {
                if let Some(switch) = self.target.downcast_ref::<gtk::Switch>() {
                    actions.quietly(|| switch.set_active(*on));
                }
                true
            }
            (
                Kind::Slider { label, min, max, step, color, text: before, .. },
                Kind::Slider { label: l, min: a, max: b, step: s, color: c, value, text, .. },
            ) if (label, min, max, step, before.is_some()) == (l, a, b, s, text.is_some()) => {
                let Some(scale) = self.target.downcast_ref::<gtk::Scale>() else { return false };
                if color != c {
                    // (the same widget: it may be on its way)
                    let class = |color: &Option<Color>| match color {
                        Some(Color::Theme(name)) => Some(name.clone()),
                        _ => None,
                    };
                    class(color).iter().for_each(|name| scale.remove_css_class(name));
                    class(c).iter().for_each(|name| scale.add_css_class(name));
                }
                // (the user's hand goes before the pill's word)
                let busy = actions.resting.borrow().is_some()
                    || scale.state_flags().contains(gtk::StateFlags::ACTIVE);
                if !busy {
                    actions.quietly(|| scale.set_value(*value));
                }
                if let Some(said) = self.beside.as_ref().filter(|_| !busy || text.is_some()) {
                    said.set_text(&shown(text.as_deref(), *value));
                }
                true
            }
            (
                Kind::TextField { label, icon, text, .. },
                Kind::TextField { label: l, icon: i, text: now, placeholder, .. },
            ) if (label, icon.is_empty()) == (l, i.is_empty()) => {
                let Some(entry) = self.target.downcast_ref::<gtk::Entry>() else { return false };
                entry.set_placeholder_text(Some(placeholder));
                if let Some(shown) = &self.beside {
                    shown.set_text(self.kit.icon(i));
                }
                if text != now && entry.text() != *now {
                    actions.quietly(|| entry.set_text(now));
                    entry.set_position(-1);
                }
                true
            }
            (
                Kind::TextArea { label, rows, text, .. },
                Kind::TextArea { label: l, rows: r, text: now, .. },
            ) if (label, rows) == (l, r) => {
                let Some(area) = self.target.downcast_ref::<gtk::TextView>() else { return false };
                if text != now && area::text(area) != *now {
                    actions.quietly(|| area::set_text(area, now));
                }
                true
            }
            (
                Kind::Choices { tiles, rows, .. },
                Kind::Choices { tiles: t, rows: r, items, current, empty, .. },
            ) if (tiles, rows) == (t, r) => {
                let Some(choices) = self.target.downcast_ref::<Choices>() else { return false };
                let had = choices.current().is_some();
                if choices.set(items, current, self.kit.nothing(empty)) {
                    // (what Enter takes now)
                    let said = choices.said().or_else(|| had.then(|| empty.clone()));
                    said.iter().for_each(|said| announce(choices.upcast_ref(), said));
                }
                true
            }
            (
                Kind::SecretField { label, placeholder, .. },
                Kind::SecretField { label: l, placeholder: p, .. },
            ) => (label, placeholder) == (l, p),
            (Kind::TimeField { label, .. }, Kind::TimeField { label: l, minutes, .. }) if label == l => {
                if let Some(entry) = self.target.downcast_ref::<gtk::Entry>() {
                    entry.set_text(&clock::said(*minutes, self.kit.twelve));
                }
                true
            }
            (Kind::DropDown { label, options, .. }, Kind::DropDown { label: l, options: o, value, .. })
                if (label, options) == (l, o) =>
            {
                if let Some(list) = self.target.downcast_ref::<gtk::DropDown>() {
                    actions.quietly(|| list.set_selected(chosen(options, value)));
                }
                true
            }
            (Kind::Meter { label, text: None, .. }, Kind::Meter { label: now, value, text: None, color })
                if label.is_empty() && now.is_empty() =>
            {
                let Some(share) = self.target.downcast_ref::<Pane>() else { return false };
                share.set_form(self.kit.share(*value, color.as_ref()));
                measure(share, *value, None);
                true
            }
            (Kind::Rolling { size, color, bold, .. }, Kind::Rolling { text, size: s, color: c, bold: b })
                if (size, color, bold) == (s, c, b) =>
            {
                let Some(line) = self.target.downcast_ref::<Centred>() else { return false };
                line.set_text(text);
                line.set_visible(!text.is_empty());
                true
            }
            (Kind::Cover { icon, rows, .. }, Kind::Cover { icon: i, rows: r, path })
                if (icon, rows) == (i, r) =>
            {
                let Some(cover) = self.target.downcast_ref::<Cover>() else { return false };
                cover.set_path(path);
                true
            }
            (Kind::Bars { values, direction, colors }, Kind::Bars { values: v, direction: d, colors: c })
                if (values.len(), direction, colors) == (v.len(), d, c) =>
            {
                let Some(bars) = self.target.downcast_ref::<Bars>() else { return false };
                bars.set_values(v);
                true
            }
            (
                Kind::Surface { rows, still, action, .. },
                Kind::Surface { rows: r, still: s, action: a, path, width, height, frame },
            ) if (rows, still, action) == (r, s, a) => {
                let Some(surface) = self.target.downcast_ref::<Surface>() else { return false };
                surface.show(Frame { path: path.clone(), size: (*width, *height), number: *frame });
                true
            }
            (Kind::Playhead { step, .. }, Kind::Playhead { step: s, at, length, runs, .. }) if step == s => {
                let Some(seek) = self.widget.downcast_ref::<Seek>() else { return false };
                actions.quietly(|| seek.set(Head::new(*at, *length, *runs)));
                true
            }
            (
                Kind::Pad { width, height, step, .. },
                Kind::Pad { width: w, height: h, step: s, shapes, x, y, .. },
            ) if (width, height, step) == (w, h, s) => {
                let Some(canvas) = self.target.downcast_ref::<Canvas>() else { return false };
                canvas.set_pad(shapes, (*x, *y));
                true
            }
            (Kind::Stack { .. }, _) => false,
            (old, _) if self.children.is_empty() || !same_container(old, new) => false,
            _ => {
                self.set_children(new);
                if let Kind::Group { current, arrows, .. } = new {
                    stand_at(&self.children, current);
                    // (the pill moved it there)
                    if arrows.is_some()
                        && self.has_keyboard()
                        && let Some(here) = self.children.iter().find_map(|c| c.find(current))
                    {
                        here.grab_focus();
                    }
                }
                if let Kind::Table { .. } = new {
                    line_up(&mut self.columns, &self.children);
                }
                true
            }
        }
    }

    fn set_children(&mut self, new: &Kind) {
        let holder = Node::from(new.clone());
        let nodes = holder.children();
        for gone in self.children.drain(nodes.len().min(self.children.len())..) {
            take_out(&self.widget, &gone.widget);
        }
        for (i, node) in nodes.iter().enumerate() {
            let Some(child) = self.children.get_mut(i) else {
                let child = Self::new(node, &self.kit);
                place(&self.widget, new, i, &child, None);
                self.children.push(child);
                continue;
            };
            let (old, focused) = (child.widget.clone(), child.has_keyboard());
            if child.set(node) {
                place(&self.widget, new, i, child, Some(&old));
                if focused {
                    child.target.grab_focus();
                    // (GTK chooses all of a field's text, and the next letter would take its place)
                    if let Some(field) = child.target.downcast_ref::<gtk::Entry>() {
                        field.set_position(-1);
                    }
                }
            }
        }
    }

    /// The keyboard is on it, or on what's inside it: a field's text, a drop-down's button.
    fn has_keyboard(&self) -> bool {
        let focus = self.target.root().and_then(|root| root.focus());
        focus.is_some_and(|focus| focus == self.target || focus.is_ancestor(&self.target))
    }

    /// What a group is made of: a button, or a part that's read as one.
    fn in_group(&self) -> bool {
        self.target.is::<gtk::Button>() || self.node.is_whole()
    }

    /// Of all the parts in a group, only this one is a stop. (All are, if it isn't there.)
    fn stand_alone(&self, here: Option<&gtk::Widget>) {
        if self.in_group() {
            return self.target.set_focusable(here.is_none_or(|h| *h == self.target));
        }
        self.children.iter().for_each(|c| c.stand_alone(here));
    }

    /// How it's built, for the arrows ([`steps`]). `grouped`: within a group every button is a stop.
    pub fn spot(&self, within: &gtk::Widget, grouped: bool) -> Spot {
        let shown = self.widget.is_visible();
        let group = matches!(self.node.kind, Kind::Group { .. });
        let part = self.in_group();
        let layout = match &self.node.kind {
            Kind::Column { .. } | Kind::Table { .. } => Layout::List,
            Kind::Line { wrap: true, .. } => Layout::Flow,
            // (a grid of one row is a line with equal parts)
            Kind::Line { children, .. } if panes(children) => Layout::Panes,
            Kind::Grid { columns, children, .. }
                if children.len() <= usize::from(*columns) && panes(children) =>
            {
                Layout::Panes
            }
            Kind::Line { .. } => Layout::Row,
            Kind::Grid { columns, .. } => Layout::Grid(usize::from(*columns).max(1)),
            _ => Layout::Plain,
        };
        let at = self
            .widget
            .compute_bounds(within)
            .map_or_else(Rect::default, |b| Rect::new(b.x(), b.y(), b.width(), b.height()));
        let stop = shown && self.target.is_sensitive() && !group && (self.can_stand() || grouped && part);
        let mut children = Vec::new();
        if shown && !stop {
            children.extend(self.children.iter().map(|c| c.spot(within, grouped || group)));
        }
        Spot { layout, stop, group, here: part && self.target.is_focusable(), at, children }
    }

    /// The keyboard can be on it. (An entry's own text, a drop-down's button and a drawing's areas are what
    /// has it there.)
    fn can_stand(&self) -> bool {
        let it = &self.target;
        let one = matches!(self.node.kind, Kind::Press { .. }) || self.node.is_whole();
        let holds = !one && !self.node.children().is_empty();
        // (a drawing without areas has nothing to stand on: an arrow would stop short of it)
        let areas = matches!(&self.node.kind, Kind::Drawing { areas, .. } if !areas.is_empty());
        let within = it.is::<gtk::Editable>() || it.is::<gtk::DropDown>() || areas;
        !holds && (it.is_focusable() || within)
    }

    /// The names of the parts on a way down, as far as it goes.
    pub fn names(&self, way: &[usize]) -> Vec<String> {
        let down = |at: &mut &Self, i: &usize| {
            *at = at.children.get(*i)?;
            Some(at.node.id.clone().unwrap_or_default())
        };
        way.iter().scan(self, down).collect()
    }

    /// On that way there's a group, which has its own say of where the keyboard is.
    pub fn grouped(&self, way: &[usize]) -> bool {
        matches!(self.node.kind, Kind::Group { .. })
            || way
                .split_first()
                .is_some_and(|(i, rest)| self.children.get(*i).is_some_and(|c| c.grouped(rest)))
    }

    /// The way down to the part a widget is in.
    pub fn way_to(&self, widget: &gtk::Widget) -> Option<Vec<usize>> {
        if *widget != self.widget && !widget.is_ancestor(&self.widget) {
            return None;
        }
        let further = self.children.iter().enumerate().find_map(|(i, c)| {
            let mut path = vec![i];
            path.extend(c.way_to(widget)?);
            Some(path)
        });
        Some(further.unwrap_or_default())
    }

    /// What's been typed in another that's like it, and not sent, and how far its sliders have come.
    pub fn take_typed(&self, other: &Self) {
        if let (Some(here), Some(there)) =
            (self.target.downcast_ref::<gtk::Scale>(), other.target.downcast_ref::<gtk::Scale>())
        {
            self.actions.quietly(|| here.set_value(there.value()));
        }
        if let (Some(here), Some(there)) = (
            self.target.dynamic_cast_ref::<gtk::Editable>(),
            other.target.dynamic_cast_ref::<gtk::Editable>(),
        ) {
            self.actions.quietly(|| here.set_text(&there.text()));
            here.set_position(there.position());
        }
        self.children.iter().zip(&other.children).for_each(|(here, there)| here.take_typed(there));
    }

    /// It's a drawing, or only one to press.
    fn drawing(&self) -> Option<&Canvas> {
        match self.node.kind {
            Kind::Press { .. } => self.children.first()?.drawing(),
            _ => self.widget.downcast_ref(),
        }
    }

    /// The pointer has hold of something in it, which is on its way.
    pub fn is_held(&self) -> bool {
        let it = &self.target;
        (it.is::<gtk::Scale>() || it.is::<Canvas>()) && it.state_flags().contains(gtk::StateFlags::ACTIVE)
            || self.children.iter().any(Self::is_held)
    }

    /// As far down as another that's like it is scrolled.
    pub fn take_scrolled(&self, other: &Self) {
        if let (Some(here), Some(there)) = (
            self.target.downcast_ref::<gtk::ScrolledWindow>(),
            other.target.downcast_ref::<gtk::ScrolledWindow>(),
        ) && self.node.id == other.node.id
        {
            as_far(here, there);
        }
        self.children.iter().zip(&other.children).for_each(|(here, there)| here.take_scrolled(there));
    }

    /// What's been typed in the fields another has too, by their ids.
    pub fn take_fields(&self, other: &Self) {
        if let (Kind::TextField { .. }, Some(id)) = (&self.node.kind, &self.node.id)
            && let Some(here) = self.target.downcast_ref::<gtk::Entry>()
            && let Some(there) = other.find(id).and_then(|field| field.downcast_ref::<gtk::Entry>())
        {
            self.actions.quietly(|| here.set_text(&there.text()));
        }
        self.children.iter().for_each(|child| child.take_fields(other));
    }

    /// What the field with the keyboard picks in.
    pub fn picks(&self, focus: &gtk::Widget) -> Option<&str> {
        self.around(focus, &|node| match &node.kind {
            Kind::TextField { picks, .. } => picks.as_deref(),
            _ => None,
        })
    }

    /// On the way there's a group whose pill wants the arrows: it's told.
    pub fn tell_arrow(&self, path: &[usize], way: Way) -> bool {
        if let Kind::Group { arrows: Some(_), .. } = self.node.kind {
            self.actions.tell(&self.kit, Some(Value::Text(way.name().into())));
            return true;
        }
        let Some((i, rest)) = path.split_first() else { return false };
        self.children.get(*i).is_some_and(|c| c.tell_arrow(rest, way))
    }

    /// Puts the keyboard there.
    pub fn stand_on(&self, path: &[usize]) -> bool {
        if let Kind::Group { .. } = self.node.kind
            && let Some(to) = path.iter().try_fold(self, |live, i| live.children.get(*i))
        {
            self.children.iter().for_each(|c| c.stand_alone(Some(&to.target)));
        }
        match path.split_first() {
            Some((i, rest)) => self.children.get(*i).is_some_and(|c| c.stand_on(rest)),
            None => self.target.grab_focus() || self.target.child_focus(gtk::DirectionType::TabForward),
        }
    }

    /// The first part that's used, not only read.
    pub fn first_used(&self) -> Option<&gtk::Widget> {
        let used =
            !only_read(&self.node.kind) && self.target.is_focusable() || self.target.is::<gtk::Entry>();
        if used { Some(&self.target) } else { self.children.iter().find_map(Self::first_used) }
    }

    /// What Esc sends with the keyboard on `focus`: the nearest `back` around it.
    pub fn back(&self, focus: &gtk::Widget) -> Option<&str> {
        self.around(focus, &|node| node.back.as_deref())
    }

    /// What ← and → send on a slider that has the keyboard, when the pill takes its steps itself.
    pub fn steps(&self, focus: &gtk::Widget) -> Option<&str> {
        self.around(focus, &|node| node.wheel.as_deref().filter(|_| matches!(node.kind, Kind::Slider { .. })))
    }

    /// The id of the part the keyboard is on: the nearest around it that has one.
    pub fn id_at(&self, focus: &gtk::Widget) -> Option<&str> {
        self.around(focus, &|node| node.id.as_deref())
    }

    /// From the part with the keyboard out, the first that has it.
    fn around<'a>(
        &'a self,
        focus: &gtk::Widget,
        has: &impl Fn(&'a Node) -> Option<&'a str>,
    ) -> Option<&'a str> {
        if !focus.is_ancestor(&self.widget) && focus != &self.widget {
            return None;
        }
        self.children.iter().find_map(|c| c.around(focus, has)).or_else(|| has(&self.node))
    }

    /// What the keyboard goes to for an id: of a group, the part it's on.
    pub fn find(&self, id: &str) -> Option<&gtk::Widget> {
        if self.node.id.as_deref() == Some(id) {
            let Kind::Group { current, .. } = &self.node.kind else { return Some(&self.target) };
            return self.children.iter().find_map(|c| c.find(current));
        }
        self.children.iter().find_map(|c| c.find(id))
    }
}

/// An open list has the keyboard on what's chosen. (GTK puts it on the first the first time, with the mark on the
/// chosen one.)
fn start_on_chosen(list: &gtk::DropDown) {
    let inside = |of: &gtk::Widget| {
        let mut all = vec![of.clone()];
        while let Some(widget) = all.pop() {
            if let Some(view) = widget.downcast_ref::<gtk::ListView>() {
                return Some(view.clone());
            }
            all.extend(std::iter::successors(widget.first_child(), gtk::Widget::next_sibling));
        }
        None
    };
    let Some(view) = inside(list.upcast_ref()) else { return };
    // (a long one: the keyboard's where one types)
    let flags = if list.enables_search() { gtk::ListScrollFlags::NONE } else { gtk::ListScrollFlags::FOCUS };
    let list = list.downgrade();
    view.connect_map(move |view| {
        // (after GTK has put it where it does, but before anything that waits: a key pressed meanwhile would be undone)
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
                    let chosen = list.upgrade().map(|list| list.selected());
                    if let Some(chosen) = chosen.filter(|at| *at != gtk::INVALID_LIST_POSITION) {
                        view.scroll_to(chosen, flags, None);
                    }
                    glib::ControlFlow::Break
                }
            ),
        );
    });
}

/// A label as something the keyboard can be on: GTK lets no label have it.
fn held(label: &gtk::Widget, text: &str, role: AccessibleRole) -> gtk::Widget {
    let holder = Pane::new(Form::Frame { padding: 0, radius: 0.0, color: gdk::RGBA::TRANSPARENT }, role);
    holder.update_property(&[Property::Label(text)]);
    holder.set_visible(!text.is_empty());
    // (said once)
    label.update_state(&[State::Hidden(true)]);
    label.set_parent(&holder);
    holder.upcast()
}

/// Parts that say something, and do nothing.
fn only_read(kind: &Kind) -> bool {
    matches!(
        kind,
        Kind::Text { .. }
            | Kind::Rolling { .. }
            | Kind::Rich { .. }
            | Kind::Heading { .. }
            | Kind::Row { action: None, .. }
            | Kind::Meter { .. }
    )
}

/// A group is one stop: the part that's current.
fn stand_at(children: &[Live], current: &str) {
    let here = children.iter().find_map(|c| c.find(current)).cloned();
    children.iter().for_each(|c| c.stand_alone(here.as_ref()));
}

/// Within something that's one button, or read as one, nothing else is a stop.
fn inert(live: &Live) {
    live.target.set_focusable(false);
    live.children.iter().for_each(inert);
}

/// A container that's read as one.
/// A drop-down with more to choose from than this has a field to narrow it.
const SEARCHED: usize = 20;
const WHOLE: &str = "whole";

fn in_whole(holder: &gtk::Widget) -> bool {
    std::iter::successors(Some(holder.clone()), gtk::Widget::parent).any(|w| w.has_css_class(WHOLE))
}

/// The lines' parts under each other: each column is as wide as its widest.
fn line_up(columns: &mut Vec<gtk::SizeGroup>, lines: &[Live]) {
    for line in lines {
        for (i, part) in line.children.iter().enumerate() {
            if columns.len() <= i {
                columns.push(gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal));
            }
            // (one that's in it already stays there, once)
            columns[i].add_widget(&part.widget);
        }
    }
}

fn moved(scale: &gtk::Scale, kit: &Rc<Kit>, actions: &Rc<Actions>, said: &Centred) {
    // (dragged, GTK lets it stop between its steps)
    let range = scale.adjustment();
    let (value, least, step) = (scale.value(), range.lower(), range.step_increment());
    let whole = (least + ((value - least) / step).round() * step).min(range.upper());
    if !actions.quiet.get() && (whole - value).abs() > step * 1e-6 {
        return scale.set_value(whole);
    }
    if let Some(unit) = actions.unit.borrow().as_ref() {
        said.set_text(&format!("{}{unit}", shown(None, scale.value())));
    }
    if actions.quiet.get() {
        return;
    }
    if actions.live.get() {
        return actions.tell(kit, Some(Value::Number(scale.value())));
    }
    rest(scale, kit, actions);
}

/// A field an input method makes a word in.
pub const COMPOSING: &str = "composing";

/// It's typed in.
pub fn is_text(focus: &gtk::Widget) -> bool {
    focus.is::<gtk::Editable>() || focus.is::<gtk::TextView>()
}

pub fn composing(focus: &gtk::Widget) -> bool {
    focus.has_css_class(COMPOSING)
}

/// It goes fainter and back, if it's to (and motion isn't reduced: style.rs).
pub fn breathing(widget: gtk::Widget, breathes: bool) -> gtk::Widget {
    if breathes {
        widget.add_css_class("breathes");
    }
    widget
}

/// A screen reader says it.
pub fn announce(widget: &gtk::Widget, text: &str) {
    // (by the card: a screen reader hears nothing from a field's text, or a part it hasn't come to)
    let card = widget.ancestor(gtk::ScrolledWindow::static_type()).filter(|_| widget.is_mapped());
    if let Some(card) = card {
        card.announce(text, gtk::AccessibleAnnouncementPriority::Medium);
    }
}

/// What a meter tells a screen reader.
fn measure(share: &Pane, value: f64, said: Option<&str>) {
    share.update_property(&[
        Property::ValueMin(0.0),
        Property::ValueMax(1.0),
        Property::ValueNow(value),
        Property::ValueText(said.unwrap_or(&format!("{:.0} %", value * 100.0))),
    ]);
}

/// Tells its value once it has rested, and the pointer has let it go: what it changes may be the bar itself, and the
/// card with it.
fn rest(scale: &gtk::Scale, kit: &Rc<Kit>, actions: &Rc<Actions>) {
    let rested = glib::timeout_add_local_once(
        RESTED,
        glib::clone!(
            #[strong]
            kit,
            #[strong]
            actions,
            #[strong]
            scale,
            move || {
                actions.resting.take();
                if scale.state_flags().contains(gtk::StateFlags::ACTIVE) {
                    rest(&scale, &kit, &actions);
                } else {
                    actions.tell(&kit, Some(Value::Number(scale.value())));
                }
            }
        ),
    );
    if let Some(before) = actions.resting.replace(Some(rested)) {
        before.remove();
    }
}

/// What has the keyboard in a drop-down is a button in it. GTK names both by what's chosen alone: they say what
/// for too.
fn name_list(list: &gtk::DropDown, label: &str) {
    let chosen = list.selected_item().and_downcast::<gtk::StringObject>().map(|s| s.string());
    let name = format!("{label}: {}", chosen.unwrap_or_default());
    list.reset_relation(gtk::AccessibleRelation::LabelledBy);
    // (Orca says what's chosen once more after this; without it here the button in it would say nothing of it)
    list.update_property(&[Property::Label(&name)]);
    if let Some(button) = list.first_child() {
        button.update_property(&[Property::Label(&name)]);
    }
}

fn chosen(options: &[ostrobar_protocol::node::Choice], value: &str) -> u32 {
    options.iter().position(|o| o.value == value).map_or(gtk::INVALID_LIST_POSITION, |i| i as u32)
}

/// A slider's value: the pill's words for it, else the number without more decimals than it has.
fn shown(text: Option<&str>, value: f64) -> String {
    text.map_or_else(|| format!("{}", (value * 100.0).round() / 100.0), Into::into)
}

/// The same container, whatever's in it.
fn same_container(old: &Kind, new: &Kind) -> bool {
    match (old, new) {
        (Kind::Column { gap, align, .. }, Kind::Column { gap: g, align: a, .. }) => (gap, align) == (g, a),
        (Kind::Line { gap, align, wrap, .. }, Kind::Line { gap: g, align: a, wrap: w, .. }) => {
            (gap, align, wrap) == (g, a, w)
        }
        (Kind::Grid { columns, gap, .. }, Kind::Grid { columns: c, gap: g, .. }) => (columns, gap) == (c, g),
        (Kind::Table { gap, .. }, Kind::Table { gap: g, .. }) => gap == g,
        (Kind::Scroll { rows, end, .. }, Kind::Scroll { rows: r, end: e, .. }) => (rows, end) == (r, e),
        (Kind::Frame { color, padding, .. }, Kind::Frame { color: c, padding: p, .. }) => {
            (color, padding) == (c, p)
        }
        (Kind::Press { .. }, Kind::Press { .. }) | (Kind::Group { .. }, Kind::Group { .. }) => true,
        _ => false,
    }
}

/// Before it's laid out: it stays there then, if there's that much of it.
pub fn as_far(here: &gtk::ScrolledWindow, there: &gtk::ScrolledWindow) {
    let (here, there) = (here.vadjustment(), there.vadjustment());
    here.configure(
        there.value(),
        there.lower(),
        there.upper(),
        there.step_increment(),
        there.page_increment(),
        there.page_size(),
    );
}

/// From its end, and there as more comes, until the user goes elsewhere in it.
fn stay_at_end(at: &gtk::Adjustment) {
    let there = Rc::new(Cell::new(true));
    at.connect_value_changed({
        let there = there.clone();
        move |at| there.set(at.value() + at.page_size() >= at.upper() - 1.0)
    });
    at.connect_changed(move |at| {
        if there.get() {
            // (it's being laid out: moved meanwhile, it would be drawn where it was)
            let at = at.clone();
            glib::idle_add_local_full(glib::Priority::HIGH, move || {
                at.set_value(at.upper() - at.page_size());
                glib::ControlFlow::Break
            });
        }
    });
}

/// The link's action that's under the pointer.
fn link_at(within: &gtk::Widget, x: f64, y: f64) -> Option<String> {
    let label = within.pick(x, y, gtk::PickFlags::DEFAULT)?.downcast::<gtk::Label>().ok()?;
    label.current_uri().map(Into::into)
}

/// The other buttons' click, on a part that says what it's for.
fn aside(kit: &Rc<Kit>, actions: &Rc<Actions>) -> gtk::GestureClick {
    let click = gtk::GestureClick::builder().button(0).build();
    let (kit, actions) = (kit.clone(), actions.clone());
    click.connect_released(move |click, _, x, y| {
        let other = [gdk::BUTTON_MIDDLE, gdk::BUTTON_SECONDARY].contains(&click.current_button());
        if other
            && click.widget().is_some_and(|w| w.contains(x, y))
            && let Some(action) = actions.aside.borrow().clone()
        {
            (kit.used)(&action, None);
        }
    });
    click
}

/// Whether they have parts of their own, beside each other.
fn panes(children: &[Node]) -> bool {
    children.iter().any(|c| !c.children().is_empty())
}

/// Puts a child in its container, in another's place if there is one.
fn place(holder: &gtk::Widget, kind: &Kind, i: usize, child: &Live, instead_of: Option<&gtk::Widget>) {
    let widget = &child.widget;
    if holder.is::<gtk::Button>() || holder.ancestor(gtk::Button::static_type()).is_some() {
        inert(child);
    } else if in_whole(holder) {
        inert(child);
        // (said by the whole)
        widget.update_state(&[State::Hidden(true)]);
    }
    let to_gtk = |align: Align| match align {
        Align::Start => gtk::Align::Start,
        Align::Center => gtk::Align::Center,
        Align::End => gtk::Align::End,
        Align::Fill => gtk::Align::Fill,
    };
    match kind {
        Kind::Column { align, .. } => {
            let fills = matches!(child.node.kind, Kind::Separator | Kind::Drawing { .. });
            // (a button is as wide as what it says)
            let own = matches!(child.node.kind, Kind::Button { .. } | Kind::Chip { .. });
            widget.set_halign(match align {
                _ if fills => gtk::Align::Fill,
                Align::Fill if own => gtk::Align::Start,
                align => to_gtk(*align),
            });
            widget.set_vexpand(child.node.grow);
        }
        Kind::Line { align, .. } => {
            // (beside others it's as wide as what's in it)
            if let Some(scrolled) = widget.downcast_ref::<gtk::ScrolledWindow>() {
                scrolled.set_propagate_natural_width(!child.node.grow);
            }
            // (text centres itself in all the height there is)
            widget.set_valign(if widget.is::<Centred>() { gtk::Align::Fill } else { to_gtk(*align) });
            widget.set_hexpand(child.node.grow);
            // (beside others a drawing is as big as it says, also one to press; alone it fills the width)
            if let Some(canvas) = child.drawing().filter(|_| !child.node.grow) {
                canvas.fix_size();
            }
        }
        Kind::Group { .. } | Kind::Table { .. } => widget.set_hexpand(true),
        _ => {}
    }
    if let Some(grid) = holder.downcast_ref::<gtk::Grid>() {
        if let Some(old) = instead_of {
            grid.remove(old);
        }
        let columns = if let Kind::Grid { columns, .. } = kind { usize::from(*columns).max(1) } else { 1 };
        let at = i % columns;
        let wide = if child.node.grow && matches!(kind, Kind::Grid { .. }) { columns - at } else { 1 };
        grid.attach(widget, at as i32, (i / columns) as i32, wide as i32, 1);
    } else if let Some(overlay) = holder.downcast_ref::<gtk::Overlay>() {
        if i == 0 { overlay.set_child(Some(widget)) } else { overlay.add_overlay(widget) }
    } else if let Some(scrolled) = holder.downcast_ref::<gtk::ScrolledWindow>() {
        scrolled.set_child(Some(widget));
    } else if let Some(button) = holder.downcast_ref::<gtk::Button>() {
        button.set_child(Some(widget));
    } else {
        let before = instead_of.cloned().or_else(|| holder.last_child());
        widget.insert_after(holder, before.as_ref());
        if let Some(old) = instead_of {
            take_out(holder, old);
        }
    }
}

fn take_out(holder: &gtk::Widget, child: &gtk::Widget) {
    if let Some(line) = holder.downcast_ref::<gtk::Box>() {
        line.remove(child);
    } else if let Some(grid) = holder.downcast_ref::<gtk::Grid>() {
        grid.remove(child);
    } else {
        child.unparent();
    }
}

impl Kit {
    pub fn color(&self, color: Option<&Color>) -> gdk::RGBA {
        let color = color.map_or(Some(self.theme.role("text")), |c| self.theme.color(c));
        color.map_or(gdk::RGBA::TRANSPARENT, |c| rgba(c, 1.0))
    }

    pub fn text(
        &self,
        text: &str,
        size: TextSize,
        color: Option<&Color>,
        bold: bool,
        wrap: bool,
    ) -> gtk::Widget {
        let (px, color) = (self.theme.text(size), self.color(color));
        let widget: gtk::Widget = if wrap {
            let attributes = pango::AttrList::new();
            attributes.insert(pango::AttrSize::new_size_absolute(px * pango::SCALE));
            if bold {
                attributes.insert(pango::AttrInt::new_weight(pango::Weight::Bold));
            }
            let part = |v: f32| (v * 65535.0) as u16;
            let (r, g, b) = (part(color.red()), part(color.green()), part(color.blue()));
            attributes.insert(pango::AttrColor::new_foreground(r, g, b));
            let label = gtk::Label::builder().label(text).attributes(&attributes).xalign(0.0).wrap(true);
            label.wrap_mode(pango::WrapMode::WordChar).build().upcast()
        } else {
            Centred::line(text, px as f32, bold, color).upcast()
        };
        // (nothing to show takes no gap either)
        widget.set_visible(!text.is_empty());
        widget
    }

    fn rich(&self, runs: &[Run], size: TextSize, color: Option<&Color>, lines: Option<u16>) -> gtk::Label {
        let hex = |color: gdk::RGBA| {
            let part = |v: f32| (v * 255.0).round() as u8;
            format!("#{:02x}{:02x}{:02x}", part(color.red()), part(color.green()), part(color.blue()))
        };
        let (plain, link) = (hex(self.color(color)), hex(self.color(Some(&Color::theme("accent")))));
        let one = |run: &Run| {
            let color = if run.action.is_some() { &link } else { &plain };
            let mut text =
                format!("<span foreground=\"{color}\">{}</span>", glib::markup_escape_text(&run.text));
            for (is, tag) in [(run.bold, "b"), (run.italic, "i"), (run.underlined, "u")] {
                if is {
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
        attributes.insert(pango::AttrSize::new_size_absolute(self.theme.text(size) * pango::SCALE));
        let label = gtk::Label::builder().attributes(&attributes).xalign(0.0).wrap(true);
        let label = label.wrap_mode(pango::WrapMode::WordChar).build();
        label.set_markup(&runs.iter().map(one).collect::<String>());
        if let Some(lines) = lines {
            label.set_lines(lines.into());
            label.set_ellipsize(pango::EllipsizeMode::End);
        }
        label
    }

    /// As high as three lines of text, with the app's icon on its corner.
    fn avatar(&self, picture: &str, app: &str, icon: &str) -> gtk::Widget {
        let room = self.theme.px(36.0);
        let face =
            if picture.starts_with('/') { apps::round(picture, room) } else { apps::icon(picture, room) };
        let Some(face) = face else {
            return apps::icon(app, room).map_or_else(
                || {
                    let glyph = self.glyph(icon, TextSize::Title, Some(&Color::theme("textDim")));
                    glyph.set_size_request(room, room);
                    glyph
                },
                Cast::upcast,
            );
        };
        let all = gtk::Overlay::builder().child(&face).build();
        if let Some(icon) = apps::icon(app, self.theme.px(16.0)).filter(|_| app != picture) {
            icon.set_halign(gtk::Align::End);
            icon.set_valign(gtk::Align::End);
            all.add_overlay(&icon);
        }
        all.upcast()
    }

    pub fn heading(&self, text: &str) -> gtk::Widget {
        let attributes = pango::AttrList::new();
        attributes
            .insert(pango::AttrSize::new_size_absolute(self.theme.text(TextSize::Small) * pango::SCALE));
        attributes.insert(pango::AttrInt::new_weight(pango::Weight::Bold));
        attributes.insert(pango::AttrInt::new_letter_spacing(pango::SCALE));
        let part = |v: u8| u16::from(v) * 257;
        let dim = self.theme.role("textDim");
        attributes.insert(pango::AttrColor::new_foreground(part(dim.0), part(dim.1), part(dim.2)));
        let label = gtk::Label::builder()
            .label(text.to_uppercase())
            .attributes(&attributes)
            .xalign(0.0)
            .ellipsize(pango::EllipsizeMode::End)
            .accessible_role(AccessibleRole::Heading)
            .build();
        // (said as it's written, not letter by letter)
        label.update_property(&[Property::Label(text)]);
        label.upcast()
    }

    /// A meter's line.
    fn share(&self, value: f64, color: Option<&Color>) -> Form {
        Form::Share {
            share: value as f32,
            track: self.color(Some(&Color::theme("bgHigh"))),
            color: self.color(Some(color.unwrap_or(&Color::theme("accent")))),
        }
    }

    /// The icon font's character for a name.
    fn icon<'a>(&'a self, icon: &'a str) -> &'a str {
        self.theme.icon(icon).unwrap_or(if icon.chars().count() <= 2 { icon } else { "?" })
    }

    /// Said where there's nothing to choose.
    fn nothing(&self, text: &str) -> Option<gtk::Widget> {
        let color = Color::theme("textFaint");
        (!text.is_empty()).then(|| self.text(text, TextSize::Body, Some(&color), false, false))
    }

    /// One of many, in a list: with an icon, two lines of text high.
    fn item(&self, item: &Item) -> gtk::Widget {
        let role = AccessibleRole::Presentation;
        let line = gtk::Box::builder().spacing(self.theme.space(3.0)).accessible_role(role).build();
        let marked = !item.app.is_empty() || !item.icon.is_empty();
        let height = if item.picture.is_some() {
            64.0
        } else if marked {
            44.0
        } else {
            34.0
        };
        line.set_height_request(self.theme.px(height));
        if let Some(path) = &item.picture {
            let picture =
                gtk::Picture::builder().content_fit(gtk::ContentFit::Contain).can_shrink(true).build();
            if !path.is_empty() {
                picture.set_filename(Some(path));
            }
            // (over the room, which is as big whatever the picture is)
            let room = gtk::Box::builder().accessible_role(role).build();
            room.set_size_request(self.theme.px(92.0), self.theme.px(52.0));
            let room = gtk::Overlay::builder().child(&room).valign(gtk::Align::Center).build();
            room.add_overlay(&picture);
            line.append(&room);
        } else if let Some(icon) = apps::icon(&item.app, self.theme.px(28.0)) {
            line.append(&icon);
        } else if marked {
            let icon = if item.icon.is_empty() { "app" } else { &item.icon };
            let color = item.color.clone().unwrap_or_else(|| Color::theme("textDim"));
            let glyph = self.glyph(icon, TextSize::Title, Some(&color));
            let (form, side) = (self.color(Some(&Color::theme("bgHigh"))), self.theme.px(28.0));
            let form = Form::Frame { padding: 0, radius: self.theme.sizes.radius as f32, color: form };
            let ground = Pane::new(form, role);
            glyph.set_size_request(side, side);
            glyph.set_parent(&ground);
            ground.set_valign(gtk::Align::Center);
            line.append(&ground);
        }
        if !item.lead.is_empty() {
            let color = Color::theme(if item.on { "highlight" } else { "textFaint" });
            let lead = Centred::new(
                self.icon(&item.lead),
                self.theme.text(TextSize::Small) as f32,
                false,
                Some(self.color(Some(&color))),
            );
            lead.set_width_request(self.theme.px(26.0));
            line.append(&lead);
        }
        let (dim, on) = (Color::theme("textDim"), Color::theme("highlight"));
        let color = if item.on { Some(&on) } else { item.picture.as_ref().map(|_| &dim) };
        let label = self.text(&item.label, TextSize::Body, color, marked || item.on, false);
        let texts = gtk::Box::builder().orientation(gtk::Orientation::Vertical).accessible_role(role).build();
        texts.set_hexpand(true);
        if item.detail.is_empty() {
            label.set_vexpand(true);
            texts.append(&label);
        } else {
            texts.set_valign(gtk::Align::Center);
            texts.set_spacing(self.theme.space(0.5));
            texts.append(&label);
            texts.append(&self.text(&item.detail, TextSize::Tiny, Some(&dim), false, false));
        }
        line.append(&texts);
        if !item.value.is_empty() {
            let color = if item.on && item.lead.is_empty() { &on } else { &dim };
            line.append(&self.text(&item.value, TextSize::Small, Some(color), false, false));
        }
        if item.faint {
            line.set_opacity(0.5);
        }
        line.upcast()
    }

    /// One of many, among tiles.
    fn tile(&self, item: &Item) -> gtk::Widget {
        let text = Centred::new(&item.label, self.theme.px(22.0) as f32, true, Some(self.color(None)));
        text.set_height_request(self.theme.px(44.0));
        text.upcast()
    }

    fn rolling(&self, text: &str, size: TextSize, color: Option<&Color>, bold: bool) -> Centred {
        let (px, scale) = (self.theme.text(size) as f32, self.theme.px(100.0) as f32 / 100.0);
        let line = Centred::rolling(text, px, bold, self.color(color), (scale, 0, self.theme.reduce_motion));
        line.set_visible(!text.is_empty());
        line
    }

    fn glyph(&self, icon: &str, size: TextSize, color: Option<&Color>) -> gtk::Widget {
        Centred::new(self.icon(icon), self.theme.text(size) as f32, true, Some(self.color(color))).upcast()
    }

    /// An app's own icon, half again as big as text of that size; with none, a glyph in the same room.
    fn app_icon(&self, app: &str, otherwise: &str, size: TextSize, color: Option<&Color>) -> gtk::Widget {
        let room = self.theme.text(size) * 3 / 2;
        apps::icon(app, room).map_or_else(
            || {
                let glyph = self.glyph(otherwise, size, color);
                glyph.set_size_request(room, room);
                glyph
            },
            Cast::upcast,
        )
    }

    fn line(&self) -> gtk::Box {
        gtk::Box::new(gtk::Orientation::Horizontal, self.theme.space(2.0))
    }

    /// What a button or a chip shows.
    fn dress(&self, button: &gtk::Button, kind: &Kind) {
        let (label, icon, accent) = match kind {
            Kind::Button { label, icon, accent, .. } => (label, icon, *accent),
            Kind::Chip { label, icon, on, .. } => (label, icon, *on),
            _ => return,
        };
        let color = if accent { Color::theme("textOnAccent") } else { Color::theme("buttonText") };
        let line = gtk::Box::new(gtk::Orientation::Horizontal, self.theme.space(1.5));
        line.set_halign(gtk::Align::Center);
        if !icon.is_empty() {
            line.append(&self.glyph(icon, TextSize::Medium, Some(&color)));
        }
        line.append(&self.text(label, TextSize::Body, Some(&color), false, false));
        button.set_child(Some(&line));
        if accent {
            button.add_css_class("accent");
        } else {
            button.remove_css_class("accent");
        }
        if let Some(chip) = button.downcast_ref::<gtk::ToggleButton>() {
            chip.set_active(accent);
        }
    }

    fn row(&self, kind: &Kind) -> gtk::Widget {
        // (a row that does nothing is read as one text)
        let role = if matches!(kind, Kind::Row { action: None, .. }) {
            AccessibleRole::Label
        } else {
            AccessibleRole::Generic
        };
        let line = gtk::Box::builder().spacing(self.theme.space(2.0)).accessible_role(role).build();
        line.set_height_request(self.theme.px(ROW));
        let Kind::Row { label, value, icon, app, color, .. } = kind else { return line.upcast() };
        let soft = Color::theme("textSoft");
        let tint = Some(color.as_ref().unwrap_or(&soft));
        if !app.is_empty() {
            line.append(&self.app_icon(
                app,
                if icon.is_empty() { "app" } else { icon },
                TextSize::Body,
                tint,
            ));
        } else if !icon.is_empty() {
            line.append(&self.glyph(icon, TextSize::Medium, tint));
        }
        let name = self.text(label, TextSize::Body, Some(&soft), false, false);
        name.set_hexpand(true);
        name.set_visible(true);
        line.append(&name);
        line.append(&self.text(value, TextSize::Body, color.as_ref(), false, false));
        line.upcast()
    }

    fn value(&self, text: Option<&str>, value: f64) -> Centred {
        let (px, color) = (self.theme.text(TextSize::Body) as f32, self.color(None));
        Centred::line(&shown(text, value), px, false, color)
    }

    /// A field beside its name.
    /// Its label before it; without one (named by `spoken`), the field alone.
    fn field(&self, name: &str, what: &impl IsA<gtk::Widget>) -> gtk::Box {
        let line = self.line();
        if !name.is_empty() {
            let label = self.text(name, TextSize::Body, Some(&Color::theme("textSoft")), false, false);
            label.set_width_request(self.theme.px(110.0));
            self.names.add_widget(&label);
            line.append(&label);
        }
        what.set_hexpand(true);
        line.append(what);
        line
    }

    /// `whole`: it's read as one.
    fn container(&self, kind: &Kind, whole: bool) -> gtk::Widget {
        let space = |gap: f32| self.theme.space(gap);
        let role = if whole { AccessibleRole::Label } else { AccessibleRole::Generic };
        let pane = if whole { AccessibleRole::Label } else { AccessibleRole::Group };
        let boxed = |way, gap| {
            gtk::Box::builder().orientation(way).spacing(gap).accessible_role(role).build().upcast()
        };
        match kind {
            Kind::Line { gap, wrap: true, .. } => Pane::new(Form::Flow { gap: space(*gap) }, pane).upcast(),
            Kind::Line { gap, .. } => boxed(gtk::Orientation::Horizontal, space(*gap)),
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
                    .max_content_height(i32::from(*rows) * self.theme.px(ROW))
                    .build();
                if *end {
                    stay_at_end(&scrolled.vadjustment());
                }
                scrolled.upcast()
            }
            Kind::Frame { color, padding, .. } => {
                let color = self.color(Some(color.as_ref().unwrap_or(&Color::theme("bgRaised"))));
                let radius = self.theme.sizes.radius as f32;
                let form = Form::Frame { padding: space(*padding), radius, color };
                Pane::new(form, pane).upcast()
            }
            Kind::Press { .. } => {
                let button = gtk::Button::new();
                button.add_css_class("press");
                button.upcast()
            }
            Kind::Column { gap, .. } | Kind::Table { gap, .. } => {
                boxed(gtk::Orientation::Vertical, space(*gap))
            }
            _ => boxed(gtk::Orientation::Vertical, 0),
        }
    }
}
