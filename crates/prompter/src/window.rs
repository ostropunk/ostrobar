//! The box with the text, at the top of the screen.

use crate::{
    privacy::{self, Audience, Places, STRIPE_COUNT, Surroundings},
    reading::{Layout, Reader, State},
    settings::{Action, Settings},
    style::{self, MARK_WIDTH},
    text::Text,
    warning::MirrorWarning,
};
use gtk::{gdk, gio, glib, pango, prelude::*};
use gtk4 as gtk;
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use ostrobar_compositor::{self as compositor, Area, Change, Command, PRIVATE_LAYER_PREFIX};
use ostrobar_core::{
    keys::{Key, Modifiers},
    language::Language,
    loaded_settings::LoadedSettings,
    texts::format_duration,
    theme::Theme,
};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    thread,
    time::{Duration, Instant},
};

/// The layer of the strip that is meant to be seen in the picture. It is only there while the prompter checks.
const STRIP_LAYER: &str = "ostrobar-capture-check";
const STRIP_HEIGHT: i32 = 8;
/// How many frames the stripes are drawn before the first picture is taken.
const FRAMES_BEFORE_CHECK: u32 = 5;
/// How often the prompter looks for recordings past the compositor, because nothing tells when one starts. It also looks for
/// screens with the same picture, in case nothing told about one.
const SURROUNDINGS_CHECK_INTERVAL: Duration = Duration::from_millis(500);
/// Where the line to read is, as a share of the height of the text's part of the box.
const READING_LINE_FRACTION: f64 = 0.25;

const STRIPES_PAGE: &str = "stripes";
const TEXT_PAGE: &str = "text";

pub struct Prompter {
    app: gtk::Application,
    window: gtk::Window,
    /// Shows either the stripes or the text.
    pages: gtk::Stack,
    scroller: gtk::ScrolledWindow,
    text_label: gtk::Label,
    state_label: gtk::Label,
    details_label: gtk::Label,
    settings: Settings,
    language: Language,
    text: RefCell<Text>,
    reader: RefCell<Reader>,
    reduces_motion: bool,
    screen: String,
    /// Where the text is on the screen.
    text_box: Area,
    screen_size: (i64, i64),
    /// The number of the latest check, so that the answer of an earlier one isn't used.
    check_number: Cell<u32>,
    /// What the last check of the captures said. None while a check is going on, and then the text isn't shown.
    checked_audience: Cell<Option<Audience>>,
    surroundings: Cell<Surroundings>,
    mirror_warning: MirrorWarning,
    /// The prompter no longer hears from the compositor, so it wouldn't notice if the text weren't hidden any more.
    has_lost_compositor: Cell<bool>,
    /// The user has been told that others may see the text, and has started it anyway.
    is_risk_accepted: Cell<bool>,
    /// The user has tried to start the text although others may see it, and is asked to press the key again.
    is_asking: Cell<bool>,
    /// The text was running when a new check began.
    starts_after_check: Cell<bool>,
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
        let (monitor, screen) = find_monitor(&display, screen)?;
        let LoadedSettings { config, theme, language, folders, .. } = loaded_settings;
        let settings = Settings::new(config.all_settings().get("prompter"), config.default_value("prompter"));
        let provider = gtk::CssProvider::new();
        provider.load_from_string(&style::css(&theme, &settings));
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
        let prompter =
            Self::new(app, &monitor, screen, &theme, settings, language, folders.prompter_warning_file());
        prompter.connect_window();
        prompter.watch_compositor();
        prompter.watch_screens(&display);
        prompter.watch_surroundings();
        prompter.set_text(text);
        // The rule has to be there before the window is, or the window would be shown for a moment.
        prompter.check_audience();
        prompter.window.present();
        Ok(prompter)
    }

    fn new(
        app: &gtk::Application,
        monitor: &gdk::Monitor,
        screen: String,
        theme: &Theme,
        settings: Settings,
        language: Language,
        warning_file: PathBuf,
    ) -> Rc<Self> {
        let surroundings = Surroundings::of_screen(&screen);
        let geometry = monitor.geometry();
        let share_of = |length: i32, percent: f64| (f64::from(length) * percent / 100.0).round() as i32;
        let (width, height) =
            (share_of(geometry.width(), settings.width), share_of(geometry.height(), settings.height));
        let (left, reading_line) =
            ((geometry.width() - width) / 2, (f64::from(height) * READING_LINE_FRACTION) as i32);
        let text_box = Area { x: left.into(), y: 0, width: width.into(), height: height.into() };

        let window = new_layer(app, monitor, &format!("{PRIVATE_LAYER_PREFIX}-prompter"), 0);
        window.set_keyboard_mode(KeyboardMode::OnDemand);
        window.set_title(Some(&language.t("prompter_name", &[])));
        let mark_width = theme.scaled_px(MARK_WIDTH);
        let text_label = gtk::Label::builder()
            .css_classes(["speech"])
            .wrap(true)
            .wrap_mode(pango::WrapMode::WordChar)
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
        let text_page = gtk::Overlay::builder().child(&scroller).build();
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
        let pages =
            gtk::Stack::builder().height_request(height).hhomogeneous(true).vhomogeneous(true).build();
        if settings.is_mirrored {
            pages.add_css_class("mirrored");
        }
        pages.add_named(&new_stripes(), Some(STRIPES_PAGE));
        pages.add_named(&text_page, Some(TEXT_PAGE));
        let new_line = |wraps| gtk::Label::builder().wrap(wraps).css_classes(["state"]).build();
        let (state_label, details_label) = (new_line(true), new_line(false));
        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        content.append(&pages);
        content.append(&state_label);
        content.append(&details_label);
        window.set_child(Some(&content));
        window.set_size_request(width, -1);

        let reader = Reader::new(0.0, settings.words_per_minute, settings.countdown, theme.reduce_motion);
        Rc::new(Self {
            app: app.clone(),
            window,
            pages,
            scroller,
            text_label,
            state_label,
            details_label,
            settings,
            language,
            text: RefCell::default(),
            reader: RefCell::new(reader),
            reduces_motion: theme.reduce_motion,
            screen,
            text_box,
            screen_size: (geometry.width().into(), geometry.height().into()),
            check_number: Cell::new(0),
            checked_audience: Cell::new(None),
            surroundings: Cell::new(surroundings),
            mirror_warning: MirrorWarning::new(warning_file),
            has_lost_compositor: Cell::new(false),
            is_risk_accepted: Cell::new(false),
            is_asking: Cell::new(false),
            starts_after_check: Cell::new(false),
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

    /// Hides the box in captures again when the compositor has read its config, and checks that it worked. A screen that is
    /// added can show the same picture, so then it is checked too.
    fn watch_compositor(self: &Rc<Self>) {
        let Some(compositor) = compositor::current() else { return };
        let (sender, receiver) = async_channel::unbounded();
        thread::spawn(move || match compositor.changes() {
            Ok(changes) => {
                for change in changes {
                    if matches!(change, Change::Reloaded | Change::Screens)
                        && sender.send_blocking(()).is_err()
                    {
                        return;
                    }
                }
            }
            Err(e) => eprintln!("ostrobar prompter: the compositor's changes can't be read: {e}"),
        });
        let prompter = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            while receiver.recv().await.is_ok() {
                let Some(prompter) = prompter.upgrade() else { return };
                prompter.check_audience();
            }
            // Without the changes, nobody notices if the rule is lost.
            if let Some(prompter) = prompter.upgrade() {
                prompter.has_lost_compositor.set(true);
                prompter.follow_audience();
            }
        });
    }

    /// Checks again when a screen comes or goes. Hyprland's events don't tell when a screen that is there already becomes a
    /// copy of another, but to programs it is then gone.
    fn watch_screens(self: &Rc<Self>, display: &gdk::Display) {
        let prompter = Rc::downgrade(self);
        display.monitors().connect_items_changed(move |_, _, _, _| {
            if let Some(prompter) = prompter.upgrade() {
                prompter.check_audience();
            }
        });
    }

    fn watch_surroundings(self: &Rc<Self>) {
        let prompter = Rc::downgrade(self);
        glib::timeout_add_local(SURROUNDINGS_CHECK_INTERVAL, move || {
            let Some(prompter) = prompter.upgrade() else { return glib::ControlFlow::Break };
            let surroundings = Surroundings::of_screen(&prompter.screen);
            if prompter.surroundings.replace(surroundings) != surroundings {
                prompter.follow_audience();
            }
            glib::ControlFlow::Continue
        });
    }

    /// Who sees the text. None while that is being checked.
    fn audience(&self) -> Option<Audience> {
        let checked_audience = self.checked_audience.get()?;
        let checked_audience =
            if self.has_lost_compositor.get() { Audience::Unknown } else { checked_audience };
        Some(checked_audience.in_surroundings(self.surroundings.get()))
    }

    /// Hides the box in captures, and finds out whether it worked. Meanwhile there are stripes instead of the text.
    fn check_audience(self: &Rc<Self>) {
        self.checked_audience.set(None);
        self.starts_after_check.set(self.starts_after_check.get() || self.reader.borrow().is_moving());
        self.reader.borrow_mut().pause();
        self.pages.set_visible_child_name(STRIPES_PAGE);
        self.text_label.set_label("");
        if let Some(compositor) = compositor::current() {
            let pattern = compositor::private_layers_pattern();
            if let Err(e) = compositor.send(Command::SetLayerCaptured(&pattern, false)) {
                eprintln!("ostrobar prompter: the compositor doesn't hide the text: {e}");
            }
        }
        self.show_state();
        let number = self.check_number.get() + 1;
        self.check_number.set(number);
        let prompter = Rc::downgrade(self);
        // The strip goes below the box, so the box has to have its height first.
        self.window.add_tick_callback(move |window, _| {
            if window.height() == 0 {
                return glib::ControlFlow::Continue;
            }
            if let Some(prompter) = prompter.upgrade() {
                prompter.open_strip(number);
            }
            glib::ControlFlow::Break
        });
    }

    /// Opens the strip that should be in the pictures, and takes them when it has been drawn.
    fn open_strip(self: &Rc<Self>, number: u32) {
        let Some(monitor) = self.window.monitor() else {
            return self.set_audience(number, Audience::Unknown);
        };
        let y = self.window.height();
        let strip_area = Area { y: y.into(), height: STRIP_HEIGHT.into(), ..self.text_box };
        let strip = new_layer(&self.app, &monitor, STRIP_LAYER, y);
        strip.set_keyboard_mode(KeyboardMode::None);
        strip.set_size_request(strip_area.width as i32, STRIP_HEIGHT);
        strip.set_child(Some(&new_stripes()));
        let places = Places { text_box: self.text_box, strip: strip_area, screen_size: self.screen_size };
        let (prompter, frame_count) = (Rc::downgrade(self), Cell::new(0));
        strip.add_tick_callback(move |strip, _| {
            strip.queue_draw();
            frame_count.set(frame_count.get() + 1);
            if frame_count.get() < FRAMES_BEFORE_CHECK {
                return glib::ControlFlow::Continue;
            }
            if let Some(prompter) = prompter.upgrade() {
                prompter.take_pictures(number, places, strip.clone());
            }
            glib::ControlFlow::Break
        });
        strip.present();
    }

    fn take_pictures(self: &Rc<Self>, number: u32, places: Places, strip: gtk::Window) {
        let (prompter, screen) = (Rc::downgrade(self), self.screen.clone());
        glib::spawn_future_local(async move {
            let audience = gio::spawn_blocking(move || privacy::check_captures(&screen, places)).await;
            strip.destroy();
            if let Some(prompter) = prompter.upgrade() {
                prompter.set_audience(number, audience.unwrap_or(Audience::Unknown));
            }
        });
    }

    /// A check is done. If the text was running before, it goes on.
    fn set_audience(self: &Rc<Self>, number: u32, audience: Audience) {
        if number != self.check_number.get() {
            return;
        }
        self.checked_audience.set(Some(audience));
        // A screen may have become a copy of this one since the check began.
        self.surroundings.set(Surroundings::of_screen(&self.screen));
        let starts_again = self.starts_after_check.take();
        self.follow_audience();
        // The user hasn't pressed anything, so this doesn't mean that the warning has been read.
        if starts_again && self.may_show_text() {
            self.advance();
            self.reader.borrow_mut().toggle();
            self.update();
        }
    }

    /// Other people may see the text now than before. If they can, the text is taken away, and the user has to start it
    /// again.
    fn follow_audience(self: &Rc<Self>) {
        self.is_risk_accepted.set(false);
        self.is_asking.set(false);
        if !self.may_show_text() {
            self.reader.borrow_mut().pause();
        }
        self.show_text();
        if !self.reader.borrow().is_moving() {
            self.announce_state();
        }
    }

    /// Whether only the user sees the text, or the user has accepted that others do.
    fn may_show_text(&self) -> bool {
        self.audience().is_some_and(|audience| !audience.may_see_text() || self.is_risk_accepted.get())
    }

    /// Puts the text in the box, or takes it away if others would see it.
    fn show_text(self: &Rc<Self>) {
        if self.audience().is_some() {
            self.pages.set_visible_child_name(TEXT_PAGE);
        }
        let may_show_text = self.may_show_text();
        let text = self.text.borrow();
        set_text(&self.text_label, if may_show_text { &text.shown_text } else { "" });
        drop(text);
        self.update();
        if !may_show_text {
            return;
        }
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

    pub fn set_text(self: &Rc<Self>, text: Text) {
        let words_per_minute = self.reader.borrow().words_per_minute;
        *self.reader.borrow_mut() =
            Reader::new(text.word_count, words_per_minute, self.settings.countdown, self.reduces_motion);
        *self.text.borrow_mut() = text;
        self.show_text();
    }

    pub fn run_action(self: &Rc<Self>, action: Action) {
        self.advance();
        let mut reader = self.reader.borrow_mut();
        match action {
            Action::Toggle => {
                if self.audience().is_none() || self.text.borrow().shown_text.is_empty() {
                    return;
                }
                if !self.may_show_text() {
                    // The first press asks, and the second one accepts.
                    self.is_risk_accepted.set(self.is_asking.get());
                    self.is_asking.set(!self.is_asking.get());
                }
                if self.may_show_text() {
                    reader.toggle();
                    if let Err(e) = self.mirror_warning.remember(self.audience()) {
                        eprintln!("ostrobar prompter: the warning about other screens will come again: {e}");
                    }
                }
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
        if action == Action::Toggle && self.text_label.label().is_empty() {
            self.show_text();
        } else {
            self.update();
        }
        // A voice would be heard in the recording, so nothing is said while the text runs.
        if !is_moving {
            if self.may_show_text() {
                self.announce(&self.details_label.label())
            } else {
                self.announce_state()
            }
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

    fn announce_state(&self) {
        self.state_sentences().iter().for_each(|sentence| self.announce(sentence));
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
        // The text may have been taken away again meanwhile.
        if self.text_label.label().is_empty() {
            return;
        }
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

    /// Says in words who sees the text, and what the user can do about it. Without a text there is only that to say.
    fn state_sentences(&self) -> Vec<String> {
        let t = |key: &str| self.language.t(key, &[]);
        if self.text.borrow().shown_text.is_empty() {
            let paste_key = self.settings.key_for(Action::Paste).unwrap_or_default();
            return vec![self.language.t("prompter_empty", &[("key", paste_key.into())])];
        }
        let audience = self.audience();
        state_keys(audience, self.is_risk_accepted.get(), self.is_asking.get(), &self.mirror_warning)
            .into_iter()
            .map(t)
            .collect()
    }

    /// Shows who sees the text, whether it runs, how long is left and how fast it goes.
    fn show_state(&self) {
        let t = |key: &str| self.language.t(key, &[]);
        let reader = self.reader.borrow();
        set_text(&self.state_label, &self.state_sentences().join(" "));
        let has_text = !self.text.borrow().shown_text.is_empty();
        if has_text && self.audience().is_some_and(Audience::may_see_text) {
            self.state_label.add_css_class("warning");
        } else {
            self.state_label.remove_css_class("warning");
        }
        if !has_text {
            return set_text(&self.details_label, "");
        }
        let state_text = match reader.state {
            State::Paused => t("prompter_paused"),
            State::CountingDown(seconds_left) => {
                self.language.t("prompter_starts_in", &[("count", seconds_left.ceil().into())])
            }
            State::Running => t("prompter_running"),
            State::Finished => t("prompter_finished"),
        };
        let time_left = format_duration(reader.seconds_left().ceil() as i64);
        let details = [
            state_text,
            self.language.t("prompter_time_left", &[("time", time_left.into())]),
            self.language.t("prompter_speed", &[("count", reader.words_per_minute.into())]),
        ];
        set_text(&self.details_label, &details.join("  ·  "));
    }
}

/// Returns the keys of the sentences that say who sees the text.
fn state_keys(
    audience: Option<Audience>,
    is_risk_accepted: bool,
    is_asking: bool,
    mirror_warning: &MirrorWarning,
) -> Vec<&'static str> {
    let audience_key = match audience {
        None => "prompter_checking",
        Some(Audience::Nobody) => "prompter_nobody_sees",
        Some(Audience::NobodyButBlackBox) => "prompter_black_box",
        Some(_) if is_risk_accepted => "prompter_others_may_see",
        Some(Audience::RunningRecording) => "prompter_is_recorded",
        Some(Audience::OtherScreen) => "prompter_is_mirrored",
        Some(Audience::Everybody) => "prompter_others_would_see",
        Some(Audience::Unknown) => "prompter_unknown",
    };
    let more_keys =
        [(is_asking, "prompter_press_again"), (mirror_warning.is_shown(audience), "prompter_mirror_warning")];
    let more_keys = more_keys.into_iter().filter(|(is_said, _)| *is_said).map(|(_, key)| key);
    [audience_key].into_iter().chain(more_keys).collect()
}

/// Sets a label's text if it is another one, because GTK lays out the label again even if it's the same.
fn set_text(label: &gtk::Label, text: &str) {
    if label.label() != text {
        label.set_label(text);
    }
}

/// Returns the screen with this name, or the one that the user is using, and its name.
fn find_monitor(display: &gdk::Display, screen: Option<&str>) -> Result<(gdk::Monitor, String), String> {
    let monitors = display.monitors().iter::<gdk::Monitor>().flatten().collect::<Vec<_>>();
    let name_of = |monitor: &gdk::Monitor| monitor.connector().map(String::from).unwrap_or_default();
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
    Ok((monitor.clone(), name_of(monitor)))
}

/// Makes a window on top of everything, at the top of the screen. `margin` is how far down it is.
fn new_layer(app: &gtk::Application, monitor: &gdk::Monitor, name: &str, margin: i32) -> gtk::Window {
    let window = gtk::Window::builder().application(app).css_classes(["prompter"]).build();
    window.init_layer_shell();
    window.set_namespace(Some(name));
    window.set_layer(Layer::Overlay);
    window.set_monitor(Some(monitor));
    // The bar's place isn't left free, so that the text is as near the camera as it can be.
    window.set_exclusive_zone(-1);
    window.set_anchor(Edge::Top, true);
    window.set_margin(Edge::Top, margin);
    window
}

/// Returns the stripes that [`privacy`] looks for in the pictures.
fn new_stripes() -> gtk::Box {
    let stripes = gtk::Box::builder().homogeneous(true).hexpand(true).vexpand(true).build();
    for stripe in 0..STRIPE_COUNT {
        let class = if stripe % 2 == 0 { "light" } else { "dark" };
        stripes.append(&gtk::Box::builder().css_classes([class]).hexpand(true).build());
    }
    stripes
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_warning_only_follows_the_promise_that_captures_dont_show_the_text() {
        let warning = MirrorWarning::new("/made-up/folder/seen".into());
        let keys = |audience, is_risk_accepted, is_asking| {
            state_keys(audience, is_risk_accepted, is_asking, &warning)
        };
        assert_eq!(
            keys(Some(Audience::Nobody), false, false),
            ["prompter_nobody_sees", "prompter_mirror_warning"]
        );
        assert_eq!(
            keys(Some(Audience::NobodyButBlackBox), false, false),
            ["prompter_black_box", "prompter_mirror_warning"]
        );
        assert_eq!(keys(None, false, false), ["prompter_checking"]);
        assert_eq!(keys(Some(Audience::Everybody), false, false), ["prompter_others_would_see"]);
        assert_eq!(keys(Some(Audience::Unknown), false, false), ["prompter_unknown"]);
        assert_eq!(keys(Some(Audience::RunningRecording), false, false), ["prompter_is_recorded"]);
        assert_eq!(
            keys(Some(Audience::OtherScreen), false, true),
            ["prompter_is_mirrored", "prompter_press_again"]
        );
        assert_eq!(keys(Some(Audience::OtherScreen), true, false), ["prompter_others_may_see"]);
    }
}
