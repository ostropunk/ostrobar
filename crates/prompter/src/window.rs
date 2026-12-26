//! The box with the text, at the top of the screen.

use crate::{
    reading::{Layout, Reader, State},
    settings::{Action, Settings},
    style::{self, MARK_WIDTH},
    text::Text,
};
use gtk::{gdk, glib, pango, prelude::*};
use gtk4 as gtk;
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use ostrobar_compositor::{self as compositor, Change, Command, PRIVATE_LAYER_PREFIX};
use ostrobar_core::{
    keys::{Key, Modifiers},
    language::Language,
    loaded_settings::LoadedSettings,
    texts::format_duration,
    theme::Theme,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Instant,
};

/// Where the line to read is, as a share of the height of the text's part of the box.
const READING_LINE_FRACTION: f64 = 0.25;

pub struct Prompter {
    app: gtk::Application,
    window: gtk::Window,
    scroller: gtk::ScrolledWindow,
    text_label: gtk::Label,
    /// Whether the text runs, how long is left and how fast it goes.
    state_label: gtk::Label,
    settings: Settings,
    language: Language,
    text: RefCell<Text>,
    reader: RefCell<Reader>,
    reduces_motion: bool,
    advanced_at: Cell<Instant>,
    step_timer: RefCell<Option<glib::SourceId>>,
}

impl Prompter {
    /// Opens the box on a screen, or on the one that the user is using.
    pub fn open(
        app: &gtk::Application,
        loaded_settings: LoadedSettings,
        screen: Option<&str>,
        text: Text,
    ) -> Result<Rc<Self>, String> {
        let display = gdk::Display::default().ok_or("no display")?;
        let monitor = find_monitor(&display, screen)?;
        let LoadedSettings { config, theme, language, .. } = loaded_settings;
        let settings = Settings::new(config.all_settings().get("prompter"), config.default_value("prompter"));
        // From the name of a hidden one, the capture pill knows that something is hidden.
        let (layer_name, captures_key) = if settings.is_hidden_in_captures {
            (format!("{PRIVATE_LAYER_PREFIX}-prompter"), "prompter_is_hidden")
        } else {
            ("ostrobar-prompter".into(), "prompter_is_shown")
        };
        let captures_text = language.t(captures_key, &[]);
        if settings.is_hidden_in_captures {
            // The rule has to be there before the window is, or the window would be shown for a moment.
            hide_in_captures(&layer_name)?;
        }
        let provider = gtk::CssProvider::new();
        provider.load_from_string(&style::css(&theme, &settings));
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
        let prompter = Self::new(app, &monitor, (&layer_name, &captures_text), &theme, settings, language);
        prompter.connect_window();
        prompter.set_text(text);
        prompter.window.present();
        prompter.announce(&captures_text);
        prompter.announce(&prompter.state_label.label());
        Ok(prompter)
    }

    fn new(
        app: &gtk::Application,
        monitor: &gdk::Monitor,
        (layer_name, captures_text): (&str, &str),
        theme: &Theme,
        settings: Settings,
        language: Language,
    ) -> Rc<Self> {
        let geometry = monitor.geometry();
        let share_of = |length: i32, percent: f64| (f64::from(length) * percent / 100.0).round() as i32;
        let (width, height) =
            (share_of(geometry.width(), settings.width), share_of(geometry.height(), settings.height));
        let reading_line = (f64::from(height) * READING_LINE_FRACTION) as i32;

        let window = new_layer(app, monitor, layer_name);
        window.set_keyboard_mode(KeyboardMode::OnDemand);
        window.set_title(Some(&language.t("prompter_name", &[])));
        let mark_width = theme.scaled_px(MARK_WIDTH);
        let text_label = gtk::Label::builder()
            .css_classes(["speech"])
            .wrap(true)
            .wrap_mode(pango::WrapMode::WordChar)
            // Otherwise a long line makes the box wider than it should be. The label still fills the box.
            .max_width_chars(1)
            .xalign(0.0)
            .valign(gtk::Align::Start)
            .margin_start(mark_width)
            .margin_end(mark_width)
            .margin_top(reading_line)
            // The last line can go up to the marks and past them.
            .margin_bottom(height - reading_line)
            .build();
        let scroller = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vscrollbar_policy(gtk::PolicyType::External)
            .child(&text_label)
            .build();
        let text_page = gtk::Overlay::builder().child(&scroller).height_request(height).build();
        for (sign, side) in [("▶", gtk::Align::Start), ("◀", gtk::Align::End)] {
            let mark = gtk::Label::builder()
                .label(sign)
                .css_classes(["mark"])
                .halign(side)
                .valign(gtk::Align::Start)
                .margin_top(reading_line)
                .height_request(theme.scaled_px(settings.text_size * 1.3))
                .width_request(mark_width)
                .accessible_role(gtk::AccessibleRole::Presentation)
                .build();
            text_page.add_overlay(&mark);
        }
        if settings.is_mirrored {
            text_page.add_css_class("mirrored");
        }
        let new_line = || gtk::Label::builder().wrap(true).max_width_chars(1).css_classes(["state"]).build();
        let (captures_label, state_label) = (new_line(), new_line());
        captures_label.set_label(captures_text);
        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        content.append(&text_page);
        content.append(&state_label);
        content.append(&captures_label);
        window.set_child(Some(&content));
        window.set_size_request(width, -1);

        let reader = Reader::new(0.0, settings.words_per_minute, settings.countdown, theme.reduce_motion);
        Rc::new(Self {
            app: app.clone(),
            window,
            scroller,
            text_label,
            state_label,
            settings,
            language,
            text: RefCell::default(),
            reader: RefCell::new(reader),
            reduces_motion: theme.reduce_motion,
            advanced_at: Cell::new(Instant::now()),
            step_timer: RefCell::new(None),
        })
    }

    fn connect_window(self: &Rc<Self>) {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let prompter = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, modifiers| {
            let pressed_key = to_key(key, modifiers);
            let Some(prompter) = prompter.upgrade() else { return glib::Propagation::Proceed };
            let Some(action) = prompter.settings.action_for(&pressed_key) else {
                return glib::Propagation::Proceed;
            };
            prompter.run_action(action);
            glib::Propagation::Stop
        });
        self.window.add_controller(keys);
        // The wheel moves the text by lines, as the keys do. Otherwise the text would be somewhere else than the reader
        // thinks.
        let wheel = gtk::EventControllerScroll::new(
            gtk::EventControllerScrollFlags::VERTICAL | gtk::EventControllerScrollFlags::DISCRETE,
        );
        wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
        let prompter = Rc::downgrade(self);
        wheel.connect_scroll(move |_, _, direction| {
            if let Some(prompter) = prompter.upgrade() {
                prompter.run_action(if direction > 0.0 { Action::NextLine } else { Action::PreviousLine });
            }
            glib::Propagation::Stop
        });
        self.window.add_controller(wheel);
        let app = self.app.clone();
        self.window.connect_close_request(move |_| {
            app.quit();
            glib::Propagation::Proceed
        });
    }

    pub fn set_text(self: &Rc<Self>, text: Text) {
        let words_per_minute = self.reader.borrow().words_per_minute;
        *self.reader.borrow_mut() =
            Reader::new(text.word_count, words_per_minute, self.settings.countdown, self.reduces_motion);
        *self.text.borrow_mut() = text;
        self.text_label.set_label(&self.text.borrow().shown_text);
        self.update();
        // The places of the lines are known when the text has been laid out. That happens after the first frame begins, and
        // before the second.
        let (prompter, is_laid_out) = (Rc::downgrade(self), Cell::new(false));
        self.text_label.add_tick_callback(move |_, _| {
            if !is_laid_out.replace(true) {
                return glib::ControlFlow::Continue;
            }
            if let Some(prompter) = prompter.upgrade() {
                prompter.measure_text();
                prompter.update();
            }
            glib::ControlFlow::Break
        });
    }

    pub fn run_action(self: &Rc<Self>, action: Action) {
        self.advance();
        let mut reader = self.reader.borrow_mut();
        match action {
            Action::Toggle => {
                if self.text.borrow().shown_text.is_empty() {
                    return;
                }
                reader.toggle();
            }
            Action::Forward => reader.move_by_part(true),
            Action::Back => reader.move_by_part(false),
            Action::NextLine => reader.move_by_line(true),
            Action::PreviousLine => reader.move_by_line(false),
            Action::Faster => reader.change_speed(self.settings.speed_step),
            Action::Slower => reader.change_speed(-self.settings.speed_step),
            Action::Restart => reader.restart(),
            Action::Paste => self.paste(),
            Action::Close => self.window.close(),
        }
        let is_moving = reader.is_moving();
        drop(reader);
        self.update();
        // A voice would be heard in the recording, so nothing is said while the text runs.
        if !is_moving {
            self.announce(&self.state_label.label());
        }
    }

    fn paste(self: &Rc<Self>) {
        let (clipboard, prompter) = (self.window.clipboard(), Rc::downgrade(self));
        glib::spawn_future_local(async move {
            let pasted_text = clipboard.read_text_future().await;
            let (Ok(Some(pasted_text)), Some(prompter)) = (pasted_text, prompter.upgrade()) else { return };
            match Text::read(pasted_text.as_bytes()) {
                Ok(text) => prompter.set_text(text),
                Err(problem) => eprintln!("ostrobar prompter: the clipboard: {problem}"),
            }
        });
    }

    fn announce(&self, text: &str) {
        self.window.announce(text, gtk::AccessibleAnnouncementPriority::Medium);
    }

    /// Lets the time that has passed since the last call move the text.
    fn advance(&self) {
        let now = Instant::now();
        self.reader.borrow_mut().advance(now - self.advanced_at.replace(now));
    }

    /// Shows how far the text has come, and waits for the next change.
    fn update(self: &Rc<Self>) {
        self.scroller.vadjustment().set_value(self.reader.borrow().shown_place());
        self.show_state();
        if let Some(old_timer) = self.step_timer.take() {
            old_timer.remove();
        }
        let Some(step_time) = self.reader.borrow().time_to_next_step() else { return };
        let prompter = Rc::downgrade(self);
        let timer = glib::timeout_add_local_once(step_time, move || {
            if let Some(prompter) = prompter.upgrade() {
                prompter.step_timer.take();
                prompter.advance();
                prompter.update();
            }
        });
        *self.step_timer.borrow_mut() = Some(timer);
    }

    /// Finds where the lines and the parts are.
    fn measure_text(&self) {
        let pango_layout = self.text_label.layout();
        let to_pixels = |length: i32| f64::from(length) / f64::from(pango::SCALE);
        let mut line_starts = Vec::new();
        let mut lines = pango_layout.iter();
        loop {
            line_starts.push(to_pixels(lines.line_extents().1.y()));
            if !lines.next_line() {
                break;
            }
        }
        let place_of = |byte: &usize| to_pixels(pango_layout.index_to_pos(*byte as i32).y());
        self.reader.borrow_mut().set_layout(Layout {
            height: to_pixels(pango_layout.size().1),
            line_starts,
            part_starts: self.text.borrow().part_starts.iter().map(place_of).collect(),
        });
    }

    /// Shows whether the text runs, how long is left and how fast it goes. Without a text, there is only that to say.
    fn show_state(&self) {
        let t = |key: &str| self.language.t(key, &[]);
        if self.text.borrow().shown_text.is_empty() {
            let paste_key = self.settings.key_for(Action::Paste).unwrap_or_default();
            let empty_text = self.language.t("prompter_empty", &[("key", paste_key.into())]);
            return set_text(&self.state_label, &empty_text);
        }
        let reader = self.reader.borrow();
        let state_text = match reader.state {
            State::Paused => t("prompter_paused"),
            State::CountingDown(seconds_left) => {
                self.language.t("prompter_starts_in", &[("count", seconds_left.ceil().into())])
            }
            State::Running => t("prompter_running"),
            State::Finished => t("prompter_finished"),
        };
        let time_left = format_duration(reader.seconds_left().ceil() as i64);
        let parts = [
            state_text,
            self.language.t("prompter_time_left", &[("time", time_left.into())]),
            self.language.t("prompter_speed", &[("count", reader.words_per_minute.into())]),
        ];
        set_text(&self.state_label, &parts.join("  ·  "));
    }
}

/// Tells the compositor not to show the layer in captures, now and each time it has read its config again.
fn hide_in_captures(layer_name: &str) -> Result<(), String> {
    let layer_name = layer_name.to_owned();
    let hide = move || {
        let compositor = compositor::current().ok_or_else(|| "Hyprland wasn't found".to_owned())?;
        compositor.send(Command::SetLayerCaptured(&layer_name, false)).map_err(|e| e.to_string())
    };
    hide().map_err(|problem| {
        format!(
            "it can't be hidden in captures: {problem}. To open it anyway, set \"hiddenInCaptures\" to false"
        )
    })?;
    compositor::on_change_outside_state(move |change| {
        if change == Change::Reloaded
            && let Err(problem) = hide()
        {
            eprintln!("ostrobar prompter: it can't be hidden in captures: {problem}");
        }
    });
    Ok(())
}

/// Sets a label's text if it is another one, because GTK lays out the label again even if it's the same.
fn set_text(label: &gtk::Label, text: &str) {
    if label.label() != text {
        label.set_label(text);
    }
}

/// Returns the screen with this name, or the one that the user is using.
fn find_monitor(display: &gdk::Display, screen: Option<&str>) -> Result<gdk::Monitor, String> {
    let name_of = |monitor: &gdk::Monitor| monitor.connector().map(String::from).unwrap_or_default();
    // Nobody can see what is on the virtual screen for sharing.
    let is_real = |monitor: &gdk::Monitor| name_of(monitor) != compositor::SHARED_SCREEN;
    let monitors = display.monitors().iter::<gdk::Monitor>().flatten().filter(is_real).collect::<Vec<_>>();
    let names = monitors.iter().map(name_of).collect::<Vec<_>>().join(", ");
    let focused_screen = compositor::current().and_then(|compositor| compositor.focused_screen());
    let monitor = match screen {
        Some(screen) => monitors.iter().find(|monitor| name_of(monitor) == screen),
        None => {
            let focused_monitor = monitors.iter().find(|monitor| Some(name_of(monitor)) == focused_screen);
            focused_monitor.or(monitors.first())
        }
    };
    let monitor = monitor.ok_or_else(|| match screen {
        Some(screen) => format!("no screen is called {screen}. There are: {names}"),
        None => "there is no screen".into(),
    })?;
    Ok(monitor.clone())
}

/// Makes a window on top of everything, at the top of the screen.
fn new_layer(app: &gtk::Application, monitor: &gdk::Monitor, name: &str) -> gtk::Window {
    let window = gtk::Window::builder().application(app).css_classes(["prompter"]).build();
    window.init_layer_shell();
    window.set_namespace(Some(name));
    window.set_layer(Layer::Overlay);
    window.set_monitor(Some(monitor));
    // The bar's place isn't left free, so that the text is as near the camera as it can be.
    window.set_exclusive_zone(-1);
    window.set_anchor(Edge::Top, true);
    window
}

fn to_key(key: gdk::Key, modifiers: gdk::ModifierType) -> Key {
    let held_modifiers = Modifiers {
        logo: modifiers.contains(gdk::ModifierType::SUPER_MASK),
        control: modifiers.contains(gdk::ModifierType::CONTROL_MASK),
        alt: modifiers.contains(gdk::ModifierType::ALT_MASK),
        shift: modifiers.contains(gdk::ModifierType::SHIFT_MASK),
    };
    Key::from_press(&key.name().unwrap_or_default(), key.to_unicode(), held_modifiers)
}
