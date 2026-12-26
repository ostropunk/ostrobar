//! The heart of the bar: it reads the user's setup, opens a window for each bar, and fills the windows with
//! what the pills show.

use crate::{
    apps,
    ask::ReceiverQuestion,
    captures::{BAR_LAYER, CaptureRules},
    commands::{self, BAR_COMMANDS, CommandResult, ResultHandler},
    elements::FormatSettings,
    hub::{PillEvent, PillOutput, PillRunner, PillState, STOP_TIME_LIMIT},
    idle::IdleWatcher,
    indicator::{self, Indicator},
    large::LargeText,
    lens::{self, Lens},
    modes::{KeyAction, Modes},
    nodes::{SideRoom, TabLook},
    own_cards,
    popups::{PopupPlace, Popups},
    screen_bar::{BarSettings, CardTimings, MORE_PILL, PROBLEMS_PILL, ScreenBar, SharedBars, TabBox},
    screen_power::{self, DarkScreens},
    screen_reader, style,
    tab::{Cards, Tab, TabEvent},
    timer::Timer,
    watch::FileWatcher,
    window::{self, BarWindow},
};
use gtk::{gdk, gio, glib, prelude::*};
use gtk4 as gtk;
use ostrobar_compositor::{self as compositor, Change as CompositorChange, Command, Compositor, LensAction};
use ostrobar_core::{
    Object,
    captures::{CaptureSettings, CaptureSummary},
    card::GrowDirection,
    clock, edit,
    entries::{self, Fix},
    files,
    folders::{self, Folders},
    formats, give_way,
    layout::{Bar, Edge, PillBox, settings_of_pill},
    loaded_settings::LoadedSettings,
    location::LocationKind,
    manage::{self, SettingChange},
    pill_settings::{self, ActiveEntry},
    pills::{self, Instances},
    problem::{Problem, TextValue},
    share::{Broker, OutgoingMessages, OutsideResult},
    theme::Theme,
};
use ostrobar_protocol::{
    message::{
        BarMode, ElementValue, FromPill, Location, Parcel, Place, Popup, PopupSpot, Receiver, Surroundings,
        ToPill,
    },
    node::Node,
    view::{Part, Style, View},
};
use serde_json::{Value as Json, json};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet, HashMap, VecDeque},
    io,
    path::Path,
    process::ExitStatus,
    rc::Rc,
    time::{Duration, Instant},
};

mod automations;
mod keyring_tasks;
mod keys;
mod mode_commands;
mod preview;
mod programs;
mod theming;
pub mod updated;
use automations::Automations;
use keyring_tasks::KeyringTask;
use theming::Theming;

/// How often, in seconds, every pill is asked whether it still answers. A pill is also asked each time it is
/// used.
const PING_INTERVAL_SECONDS: u32 = 60;
/// A pill that takes longer than `PING_TIME_LIMIT` to answer is shown as not answering. If it still hasn't answered
/// after `KILL_DELAY` on top of that, it is stopped and started again.
const PING_TIME_LIMIT: Duration = Duration::from_secs(5);
const KILL_DELAY: Duration = Duration::from_secs(10);
/// The pause between two redraws of what the pills show. However much the pills send, the bar draws no more
/// often than a screen can show.
const REDRAW_INTERVAL: Duration = Duration::from_millis(16);
/// How long a pill has to answer a command. After that, the command fails.
const ANSWER_TIME_LIMIT: Duration = Duration::from_secs(10);
/// How long the bars get to find their places on the screen before their copies are put in the same places.
const COPY_PLACE_DELAY: Duration = Duration::from_millis(300);
/// How many times to look for the bars' places before giving up. A screen that wakes up can take a while.
const COPY_PLACE_TRIES: usize = 20;

pub struct App {
    app: gtk::Application,
    display: gdk::Display,
    css: gtk::CssProvider,
    loaded_settings: RefCell<LoadedSettings>,
    hub: RefCell<PillRunner>,
    /// The bars' windows, by screen and edge.
    bar_windows: RefCell<HashMap<(String, Edge), BarWindow>>,
    /// The pills that should run, with the instances of each.
    wanted_pills: RefCell<BTreeMap<String, Instances>>,
    /// The pills in `wanted_pills` that aren't on a bar, and run only for their services.
    service_pills: RefCell<BTreeSet<String>>,
    /// What each pill shows, by unit. See [`PillOutput::unit`].
    views_by_unit: RefCell<HashMap<String, PillViews>>,
    problems: RefCell<Vec<Problem>>,
    /// What the pills report as wrong with their settings, by pill and instance.
    reported_problems: RefCell<BTreeMap<(String, String), Vec<String>>>,
    /// Watches the files that the bar is made from.
    setup_watch: RefCell<FileWatcher>,
    /// Watches the bar's own program, to notice an update.
    program_watch: RefCell<FileWatcher>,
    shared: Rc<SharedBars>,
    modes: RefCell<Modes>,
    shortcuts: keys::Shortcuts,
    automations: RefCell<Automations>,
    /// Whether the bar follows the compositor's windows, which some modes and automations need. Once on, it
    /// stays on.
    follows_windows: Cell<bool>,
    mode_change: mode_commands::ModeChange,
    compositor: Option<Box<dyn Compositor>>,
    broker: RefCell<Broker>,
    /// The timer for the next pill that takes too long to answer another pill.
    late_answer_timer: Timer,
    /// The broker's `last_receivers` as it is in the file, so the file is written only when that has changed. None
    /// until it is first compared.
    saved_last_receivers: RefCell<Option<BTreeMap<String, String>>>,
    receiver_question: ReceiverQuestion,
    /// The commands that each pill takes from outside, by unit.
    pill_commands: RefCell<BTreeMap<String, Vec<String>>>,
    /// The commands that wait for a pill's answer, by request number.
    pending_calls: RefCell<HashMap<u64, (String, ResultHandler)>>,
    /// The request number of the last command that was passed on to a pill.
    last_call_request: Cell<u64>,
    /// The pills that have said that they manage the bar.
    managers: RefCell<BTreeSet<String>>,
    /// The pills that need to know where the bar is, and what each was told last. The outer None means that
    /// the pill hasn't been told yet, the inner None that it was told that the place isn't known.
    told_locations: RefCell<BTreeMap<String, Option<Option<Location>>>>,
    /// The places from the keyring. The outer None means that the place is being read, the inner None that it
    /// couldn't be read or isn't there.
    known_locations: RefCell<BTreeMap<LocationKind, Option<Option<Location>>>>,
    /// The tasks for the user's places and the pills' secrets. They are done one at a time: the first in the
    /// queue is the one being done.
    keyring_tasks: RefCell<VecDeque<(KeyringTask, ResultHandler)>>,
    /// How many reads and tasks are waiting for the keyring now.
    keyring_wait_count: Cell<u32>,
    /// How many times a keyring has started since the bar did, and whether one is running now.
    keyring_start_count_and_running: Cell<(u32, bool)>,
    /// Whether the keyring was unlocked when the bar last looked.
    was_keyring_unlocked: Cell<bool>,
    /// Whether the bar is about to look at the keyring again.
    is_keyring_check_due: Cell<bool>,
    /// Whether the user's files are about to be read again.
    is_settings_read_due: Cell<bool>,
    /// Whether the bars are about to be drawn again in other colours.
    is_recolor_due: Cell<bool>,
    /// When something was last used in a pill's card, by unit. Right after that, the pill may move the bar to
    /// another place, once.
    card_used_at: RefCell<HashMap<String, Instant>>,
    idle: Option<IdleWatcher>,
    indicator: RefCell<Option<Indicator>>,
    /// The few large characters that a pill shows on the screen, and the name of that pill.
    large_text: RefCell<Option<(String, LargeText)>>,
    captures: CaptureRules,
    /// Waits until the bars are in their places before the copies are put there.
    copy_place_timer: Timer,
    /// The pills that the bars' copies for captures are drawn without. None if there are no copies.
    pills_left_out_of_copy: RefCell<Option<BTreeSet<String>>>,
    lens: Lens,
    /// The lens as it was when the pills that manage the bar were last told about it.
    last_told_lens: RefCell<Option<compositor::Lens>>,
    /// The pills' popups, by unit, instance and group.
    popups: RefCell<BTreeMap<(String, String, String), PopupGroup>>,
    /// Whether the user is away, which means that there has been no input for a while. The screen is usually
    /// still on, so what the bar shows must be right.
    is_away: Cell<bool>,
    /// The names of the screens that are off to save power. Nobody can see the bars on them.
    dark_screens: RefCell<DarkScreens>,
    /// Whether a screen reader is running.
    has_screen_reader: Cell<bool>,
    theming: Theming,
}

/// Returns how long there must be no input before the user counts as away. The setting `"awayAfterMinutes"`
/// is in minutes, and 0 means never.
fn away_after(loaded_settings: &LoadedSettings) -> Option<Duration> {
    let minutes = loaded_settings
        .config
        .all_settings()
        .get("awayAfterMinutes")
        .and_then(Json::as_f64)
        .unwrap_or_default();
    (minutes > 0.0).then(|| Duration::from_secs_f64(minutes.min(24.0 * 60.0) * 60.0))
}

/// A group of popups as the pill sent it, and the state the bar keeps for it.
struct PopupGroup {
    place: Place,
    spot: Option<PopupSpot>,
    is_above_fullscreen: bool,
    /// Whether screenshots and recordings show the popups. With None, the user's setting decides.
    is_captured: Option<bool>,
    popups: Vec<Popup>,
    more_node: Option<Node>,
    /// The screen that the user was on when the last new popup came.
    screen: String,
    /// What a screen reader has already said: the id of each popup, and the text.
    announced: Vec<(String, String)>,
    /// The window that shows the popups. It is hidden, or not made yet, while they wait for an open card to close.
    window: Option<Popups>,
}

/// What a pill shows.
#[derive(Default)]
struct PillViews {
    /// The run of the pill's program that this comes from. See [`PillOutput::run_number`].
    run_number: u64,
    by_place: HashMap<(Place, Part), View>,
    /// The ids of an entry's tabs, for an entry that has several. The key is the instance and the screen,
    /// where None means every screen.
    tab_ids: HashMap<(String, Option<String>), Vec<String>>,
    /// Why the last thing the pill sent couldn't be shown.
    refusal_reason: Option<String>,
}

impl App {
    pub fn start(app: &gtk::Application, folders: Folders) -> Option<Rc<Self>> {
        let display = gdk::Display::default()?;
        let css = gtk::CssProvider::new();
        gtk::style_context_add_provider_for_display(&display, &css, gtk::STYLE_PROVIDER_PRIORITY_USER);
        let (hub, messages, exits) = PillRunner::new(folders.clone());
        let (away_sender, away_receiver) = async_channel::unbounded();
        let this = Rc::new(Self {
            app: app.clone(),
            display,
            css,
            loaded_settings: RefCell::new(LoadedSettings::read(folders)),
            hub: RefCell::new(hub),
            bar_windows: RefCell::default(),
            wanted_pills: RefCell::default(),
            service_pills: RefCell::default(),
            views_by_unit: RefCell::default(),
            problems: RefCell::default(),
            reported_problems: RefCell::default(),
            setup_watch: RefCell::default(),
            shared: Rc::new(SharedBars::new()),
            shortcuts: keys::Shortcuts::default(),
            modes: RefCell::default(),
            mode_change: mode_commands::ModeChange::default(),
            automations: RefCell::default(),
            follows_windows: Cell::new(false),
            compositor: compositor::current(),
            broker: RefCell::default(),
            late_answer_timer: Timer::default(),
            saved_last_receivers: RefCell::default(),
            receiver_question: ReceiverQuestion::default(),
            program_watch: RefCell::default(),
            pill_commands: RefCell::default(),
            pending_calls: RefCell::default(),
            last_call_request: Cell::new(0),
            managers: RefCell::default(),
            told_locations: RefCell::default(),
            known_locations: RefCell::default(),
            keyring_tasks: RefCell::default(),
            keyring_wait_count: Cell::new(0),
            keyring_start_count_and_running: Cell::new((0, true)),
            was_keyring_unlocked: Cell::new(false),
            is_keyring_check_due: Cell::new(false),
            is_settings_read_due: Cell::new(false),
            is_recolor_due: Cell::default(),
            card_used_at: RefCell::default(),
            indicator: RefCell::default(),
            large_text: RefCell::default(),
            captures: CaptureRules::default(),
            copy_place_timer: Timer::default(),
            pills_left_out_of_copy: RefCell::default(),
            lens: Lens::default(),
            last_told_lens: RefCell::default(),
            popups: RefCell::default(),
            idle: IdleWatcher::new(away_sender),
            is_away: Cell::new(false),
            dark_screens: RefCell::default(),
            has_screen_reader: Cell::new(false),
            theming: Theming::default(),
        });
        // The application ends when its last window closes. This hold keeps it running while no screen is on.
        let hold = app.hold();
        app.connect_shutdown({
            let (this, hold) = (this.clone(), RefCell::new(Some(hold)));
            move |_| {
                this.hub.borrow_mut().stop_all();
                hold.take();
            }
        });
        if let Some(known_locations) = updated::read_handover() {
            this.take_over_locations(&known_locations);
        }
        this.watch_own_program();
        this.watch_keyring();
        this.receive_pill_messages(messages);
        this.receive_pill_exits(exits);
        this.watch_presence_and_screen_reader(away_receiver);
        this.watch_screen_power();
        this.connect_compositor();
        this.react_to_card_changes();
        this.start_regular_pings();
        this.watch_screens();
        this.broker.borrow_mut().last_receivers =
            read_json(&this.loaded_settings.borrow().folders.last_receivers_file()).unwrap_or_default();
        this.serve_commands();
        this.drop_outdated_choices();
        this.apply_loaded_settings();
        this.start_automations();
        Some(this)
    }

    /// Listens to what the pills send.
    fn receive_pill_messages(self: &Rc<Self>, receiver: async_channel::Receiver<PillOutput>) {
        glib::spawn_future_local({
            let this = self.clone();
            async move {
                while let Ok(first_message) = receiver.recv().await {
                    // Take everything that is waiting at once, so that only the newest version of each tab is
                    // drawn.
                    let mut messages = vec![first_message];
                    while let Ok(message) = receiver.try_recv() {
                        messages.push(message);
                    }
                    this.handle_messages(messages);
                    glib::timeout_future(REDRAW_INTERVAL).await;
                }
            }
        });
    }

    /// Listens for pills whose program has ended, and starts them again after a pause if they may be.
    fn receive_pill_exits(self: &Rc<Self>, exits: async_channel::Receiver<(u64, ExitStatus)>) {
        glib::spawn_future_local({
            let this = self.clone();
            async move {
                while let Ok((run_number, status)) = exits.recv().await {
                    let ended_pill = this.hub.borrow_mut().handle_end(run_number, status);
                    let Some(ended_pill) = ended_pill else { continue };
                    this.forget_pill(&ended_pill.unit);
                    this.update_pill_tabs(&ended_pill.unit);
                    if let Some(pause) = ended_pill.restart_delay {
                        let this = this.clone();
                        glib::timeout_add_local_once(pause, move || {
                            this.hub.borrow_mut().restart_after_crash(&ended_pill.unit);
                            this.update_pill_tabs(&ended_pill.unit);
                        });
                    }
                }
            }
        });
    }

    /// Follows whether the user is away, and whether a screen reader is running.
    fn watch_presence_and_screen_reader(self: &Rc<Self>, away_receiver: async_channel::Receiver<bool>) {
        glib::spawn_future_local({
            let this = self.clone();
            async move {
                while let Ok(is_away) = away_receiver.recv().await {
                    this.is_away.set(is_away);
                    this.tell_pills_if_visible();
                }
            }
        });
        screen_reader::watch({
            let this = Rc::downgrade(self);
            move |is_running| {
                if let Some(this) = this.upgrade() {
                    this.has_screen_reader.set(is_running);
                    this.tell_surroundings();
                }
            }
        });
    }

    /// Follows which screens are off, so that the pills rest while nobody can see them. When a screen comes on, the
    /// pills are told at once, long before it gives any light.
    fn watch_screen_power(self: &Rc<Self>) {
        let (sender, receiver) = async_channel::unbounded();
        screen_power::watch(sender);
        glib::spawn_future_local({
            let this = self.clone();
            async move {
                while let Ok(dark_screens) = receiver.recv().await {
                    this.dark_screens.borrow_mut().set_reported_off(dark_screens);
                    this.tell_pills_if_visible();
                }
            }
        });
    }

    /// If a screen that counts as off is used, it counts as on, and the pills are told a moment later. The function that
    /// calls this may be in the middle of something.
    fn note_screen_use(self: &Rc<Self>, screen: &str) {
        if self.dark_screens.borrow_mut().note_use(screen) {
            let this = self.clone();
            glib::idle_add_local_once(move || this.tell_pills_if_visible());
        }
    }

    /// Loads the bar's plugins for the compositor. Gives the compositor the bar's keys, what captures leave out
    /// and how the lens looks, again each time it has reloaded its config.
    fn connect_compositor(self: &Rc<Self>) {
        let (change_sender, change_receiver) = async_channel::unbounded();
        let on_plugins_loaded = {
            let change_sender = change_sender.clone();
            move || _ = change_sender.send_blocking(CompositorChange::CapturePlugin)
        };
        if window::is_secondary_bar() {
            on_plugins_loaded();
        } else {
            lens::load_plugins(self.loaded_settings.borrow().folders.plugin_script(), on_plugins_loaded);
        }
        self.lens.start({
            let change_sender = change_sender.clone();
            move || _ = change_sender.send_blocking(CompositorChange::Lens)
        });
        compositor::on_change_outside_state(move |change| _ = change_sender.send_blocking(change));
        glib::spawn_future_local({
            let this = self.clone();
            async move {
                while let Ok(change) = change_receiver.recv().await {
                    if change == CompositorChange::Reloaded {
                        this.schedule_shortcuts();
                        this.react_to_screens(true);
                    }
                    if change == CompositorChange::CapturePlugin {
                        this.react_to_capture_plugin();
                        continue;
                    }
                    if change == CompositorChange::SharedScreenFocused {
                        // Hyprland takes the user there when it is the only screen left.
                        this.react_to_screens(false);
                        continue;
                    }
                    if change == CompositorChange::Layers {
                        // Another program's panel may have pushed the bars aside.
                        if this.bar_windows.borrow().values().any(BarWindow::has_copy) {
                            this.place_bar_copies_soon(COPY_PLACE_TRIES);
                        }
                        continue;
                    }
                    this.lens.send_from_config(
                        &this.loaded_settings.borrow(),
                        change == CompositorChange::Reloaded,
                    );
                    let lens = this.current_lens();
                    if this.last_told_lens.replace(lens.clone()) != lens {
                        this.tell_managers_of_change();
                    }
                }
            }
        });
    }

    /// Updates the popups each time a card opens or closes, because the two can be in each other's way. The pills are
    /// told what is shown, because a card can be open while its tab has no room.
    fn react_to_card_changes(self: &Rc<Self>) {
        self.shared.connect_card_change({
            let this = Rc::downgrade(self);
            move || {
                if let Some(this) = this.upgrade() {
                    this.update_popups();
                    this.tell_pills_if_visible();
                }
            }
        });
    }

    fn start_regular_pings(self: &Rc<Self>) {
        glib::timeout_add_seconds_local(PING_INTERVAL_SECONDS, {
            let this = Rc::downgrade(self);
            move || {
                let Some(this) = this.upgrade() else { return glib::ControlFlow::Break };
                this.ping_pills(None);
                glib::ControlFlow::Continue
            }
        });
    }

    /// Builds the bars again when a screen is connected or removed, or when its name or size changes.
    fn watch_screens(self: &Rc<Self>) {
        let rebuild_soon: Rc<dyn Fn()> = Rc::new({
            let this = Rc::downgrade(self);
            move || {
                let this = this.clone();
                glib::idle_add_local_once(move || {
                    if let Some(this) = this.upgrade() {
                        this.rebuild_bars();
                        this.react_to_screens(false);
                        // ⚙ has a list of the screens.
                        this.tell_managers_of_change();
                    }
                });
            }
        });
        let monitors = self.display.monitors();
        // A new screen gets its name only after it has appeared in the list, so its name is followed too.
        let watch_monitors = {
            let rebuild_soon = rebuild_soon.clone();
            move |monitors: &gio::ListModel, first_index: u32, count: u32| {
                for monitor in (first_index..first_index + count)
                    .filter_map(|i| monitors.item(i).and_downcast::<gdk::Monitor>())
                {
                    let (on_name_change, on_size_change) = (rebuild_soon.clone(), rebuild_soon.clone());
                    monitor.connect_connector_notify(move |_| on_name_change());
                    monitor.connect_geometry_notify(move |_| on_size_change());
                }
            }
        };
        watch_monitors(&monitors, 0, monitors.n_items());
        monitors.connect_items_changed(move |monitors, first_index, _, added_count| {
            watch_monitors(monitors, first_index, added_count);
            rebuild_soon();
        });
    }

    /// Takes the commands that the user gives with `ostrobar <command>`.
    fn serve_commands(self: &Rc<Self>) {
        if let Some(bus) = self.app.dbus_connection() {
            let this = Rc::downgrade(self);
            let handle_command = move |words: Vec<String>, answer: ResultHandler| match this.upgrade() {
                Some(this) => this.run_command(&words, answer),
                None => answer(Err("the bar is closing".into())),
            };
            if let Err(e) = commands::serve_commands(&bus, handle_command) {
                log::warn!("no commands from outside: {e}");
            }
        }
    }

    /// Updates everything that depends on the user's files. It is called each time they have been read.
    fn apply_loaded_settings(self: &Rc<Self>) {
        {
            let loaded_settings = self.loaded_settings.borrow();
            if let Err(e) = save_last_good_config(&loaded_settings) {
                log::warn!("the config can't be kept for a start with a broken one: {e}");
            }
            self.css.load_from_string(&style::css(&loaded_settings.theme));
            self.modes.borrow_mut().read_config(loaded_settings.config.all_settings());
        }
        self.watch_windows();
        self.schedule_mode_commands();
        self.rebuild_bars();
        self.send_location();
        self.update_captures(false);
        self.lens.send_from_config(&self.loaded_settings.borrow(), false);
        if let Some(idle) = &self.idle {
            idle.set_delay(away_after(&self.loaded_settings.borrow()));
        }
        self.schedule_automations();
        self.tell_managers_of_change();
        self.schedule_app_theming();
        self.schedule_shortcuts();
    }

    /// Tells the pills that manage the bar that something they know about it has changed.
    fn tell_managers_of_change(&self) {
        for pill in self.managers.borrow().iter() {
            self.hub.borrow().send(pill, ToPill::BarChanged);
        }
    }

    /// Watches every file that the bar is made from: those of the user's setup and those of the pills.
    fn watch_settings_files(self: &Rc<Self>, loaded_settings: &LoadedSettings) {
        let on_change: Rc<dyn Fn()> = Rc::new({
            let this = Rc::downgrade(self);
            move || {
                if let Some(this) = this.upgrade() {
                    this.read_settings_again();
                    this.apply_loaded_settings();
                }
            }
        });
        let mut files = loaded_settings.watched_files();
        files.extend(
            self.wanted_pills
                .borrow()
                .keys()
                .flat_map(|p| pills::InstalledPill::possible_files(&loaded_settings.folders, p)),
        );
        self.setup_watch.borrow_mut().watch(files, &on_change);
    }

    // ── modes ──

    /// Starts to follow the compositor's windows as soon as a mode or an automation needs them. It then goes
    /// on for as long as the bar runs.
    fn watch_windows(self: &Rc<Self>) {
        let is_needed = self.modes.borrow().needs_windows() || self.automations_need_windows();
        if self.follows_windows.get() || !is_needed {
            return;
        }
        let (change_sender, change_receiver) = async_channel::bounded(1);
        // If the channel is full, a change is already waiting to be looked at, so this one can be dropped.
        let Some(window_watch) = compositor::StateWatch::start(move || _ = change_sender.try_send(())) else {
            return;
        };
        self.follows_windows.set(true);
        let this = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            while change_receiver.recv().await.is_ok() {
                let (Some(this), Some(state)) = (this.upgrade(), window_watch.take_latest()) else {
                    continue;
                };
                let mut window_to_focus = None;
                this.update_modes(|modes| window_to_focus = modes.update_windows(state));
                if let Some(window) = window_to_focus {
                    this.focus_window(&window);
                }
                if this.automations_need_windows() {
                    this.schedule_automations();
                }
            }
        });
    }

    /// Runs `update` on the modes. If that turns another mode on or off, the bars are built again.
    fn update_modes<T>(self: &Rc<Self>, update: impl FnOnce(&mut Modes) -> T) -> T {
        let current_mode_name = || self.modes.borrow().current_name().map(str::to_owned);
        let mode_before = current_mode_name();
        let result = update(&mut self.modes.borrow_mut());
        let mode_after = current_mode_name();
        if mode_after != mode_before {
            log::info!("the mode: {}", mode_after.as_deref().unwrap_or("none"));
            self.rebuild_bars();
            self.schedule_mode_commands();
        }
        result
    }

    fn run_mode_command(self: &Rc<Self>, command: &str, name: Option<&str>) -> CommandResult {
        match command {
            "set" => self.update_modes(|modes| modes.set_by_hand(name.unwrap_or("auto")))?,
            "toggle" => match self.update_modes(|modes| modes.toggle(name))? {
                KeyAction::Nothing => {}
                KeyAction::FocusWindow(window) => self.focus_window(&window),
                KeyAction::StartCommand(line) => start_in_shell(&line),
            },
            _ => {}
        }
        Ok(self.modes.borrow().status_text())
    }

    fn focus_window(&self, window: &str) {
        let result = self.compositor.as_ref().map(|c| c.send(Command::FocusWindow(window)));
        if let Some(Err(e)) = result {
            log::warn!("a mode's window can't be gone to: {e}");
        }
    }

    /// Returns the bars of a screen, as the config or the current mode has them.
    fn configured_bars(&self, loaded_settings: &LoadedSettings, screen: &str) -> Vec<Bar> {
        let modes = self.modes.borrow();
        loaded_settings.config.mode_bars(screen, modes.current_settings().and_then(|mode| mode.get("bar")))
    }

    // ── commands from outside ──

    fn run_command(self: &Rc<Self>, words: &[String], answer: ResultHandler) {
        let words: Vec<_> = words.iter().map(String::as_str).collect();
        let result = match words[..] {
            ["bar", "toggleKeyboard"] => {
                self.toggle_keyboard();
                Ok(String::new())
            }
            ["bar", "focusPill", pill] => {
                let was_found = self.bars_with_focused_first().iter().any(|bar| bar.focus_pill(pill));
                if was_found { Ok(String::new()) } else { Err(format!("no pill \"{pill}\" on the bar")) }
            }
            ["bar", "pills"] => Ok(self.tabs_as_json()),
            ["bar", "restart"] => {
                self.quit_and_restart(false);
                Ok(String::new())
            }
            ["config", "problems"] => Ok(self.problems_text()),
            ["config", "open"] => {
                open_file(self.loaded_settings.borrow().config.user_path());
                Ok(String::new())
            }
            ["automations", "now"] => Ok(self.apply_and_describe_automations()),
            ["nightLight", command @ ("toggle" | "pauseState")] => {
                self.run_night_light_command(command, None)
            }
            ["nightLight", command @ "setPause", value @ ("true" | "false")] => {
                self.run_night_light_command(command, Some(value == "true"))
            }
            ["mode", command @ "get"] => self.run_mode_command(command, None),
            ["mode", command @ ("set" | "toggle"), name] => self.run_mode_command(command, Some(name)),
            ["mode", command @ "toggle"] => self.run_mode_command(command, None),
            ["lens", "get"] => {
                let state = self.current_lens().map_or("none", |lens| if lens.on { "on" } else { "off" });
                Ok(state.into())
            }
            ["lens", command @ ("on" | "off" | "toggle" | "zoomIn" | "zoomOut")] => {
                self.run_lens_command(command)
            }
            ["theme", command @ ("get" | "light" | "dark" | "toggle")] => self.change_loaded_settings(
                |loaded_settings| match command {
                    "get" => Ok(()),
                    "toggle" => loaded_settings.choose_variant_for_now(!loaded_settings.theme.is_light),
                    variant => loaded_settings.choose_variant_for_now(variant == "light"),
                },
                |loaded_settings| loaded_settings.theme.name.clone(),
            ),
            ["theme", "set", name] => self.change_loaded_settings(
                |loaded_settings| loaded_settings.choose_theme_for_now(name),
                |loaded_settings| loaded_settings.theme.name.clone(),
            ),
            ["lang", "get"] => Ok(self.loaded_settings.borrow().language.code.clone()),
            ["lang", "set", code] => self.change_loaded_settings(
                |loaded_settings| loaded_settings.choose_language_for_now(code),
                |loaded_settings| loaded_settings.language.code.clone(),
            ),
            ["location", ref task_words @ ..] if !task_words.is_empty() => {
                match KeyringTask::from_words(task_words) {
                    Some(task) => return self.add_task(task, answer),
                    None => Err(format!("that isn't one of:\n{}", self.list_commands(Some("location")))),
                }
            }
            ["share", "receivers"] => Ok(self.receivers_as_json()),
            ["share", "send", kind, data, ref label @ ..] if label.len() < 2 => {
                let label = label.first().copied().unwrap_or_default().into();
                self.share_from_outside(Parcel { kind: kind.into(), data: data.into(), label, key: None })
            }
            [pill, command, ref args @ ..] if self.takes_command(pill, command) => {
                return self.call_pill(pill, command, args, answer);
            }
            [] | ["commands"] => Ok(self.list_commands(None)),
            [target, ref rest @ ..] => match self.list_commands(Some(target)) {
                command_list if command_list.is_empty() => {
                    Err(format!("no \"{target}\" (ostrobar commands lists what there is)"))
                }
                command_list if rest.is_empty() => Ok(command_list),
                command_list => Err(format!("that isn't one of:\n{command_list}")),
            },
        };
        answer(result);
    }

    /// Changes something that holds until the config changes, such as the theme, and saves it for the next
    /// start. Returns what `describe` says after the change.
    fn change_loaded_settings(
        self: &Rc<Self>,
        change: impl FnOnce(&mut LoadedSettings) -> Result<(), String>,
        describe: impl FnOnce(&LoadedSettings) -> String,
    ) -> CommandResult {
        let before = self.loaded_settings.borrow().temporary_choices_json();
        change(&mut self.loaded_settings.borrow_mut())?;
        let after = self.loaded_settings.borrow().temporary_choices_json();
        if after != before {
            self.save_choices();
            self.apply_loaded_settings();
        }
        Ok(describe(&self.loaded_settings.borrow()))
    }

    fn takes_command(&self, pill: &str, command: &str) -> bool {
        self.pill_commands.borrow().get(pill).is_some_and(|commands| commands.iter().any(|c| c == command))
    }

    /// Passes a command on to the pill that it is for. The pill has [`ANSWER_TIME_LIMIT`] to answer it.
    fn call_pill(self: &Rc<Self>, pill: &str, command: &str, args: &[&str], answer: ResultHandler) {
        let request = self.last_call_request.get() + 1;
        self.last_call_request.set(request);
        self.pending_calls.borrow_mut().insert(request, (pill.into(), answer));
        let args = args.iter().map(|a| (*a).to_owned()).collect();
        self.hub.borrow().send(pill, ToPill::Call { request, command: command.into(), args });
        let this = Rc::downgrade(self);
        glib::timeout_add_local_once(ANSWER_TIME_LIMIT, move || {
            if let Some(this) = this.upgrade() {
                this.finish_call(request, Err("it didn't answer".into()));
            }
        });
    }

    fn finish_call(&self, request: u64, result: CommandResult) {
        let call = self.pending_calls.borrow_mut().remove(&request);
        if let Some((_, answer)) = call {
            answer(result);
        }
    }

    /// Lists the commands that can be given, one on each line. With `wanted_target`, only those of that pill or part of
    /// the bar.
    fn list_commands(&self, wanted_target: Option<&str>) -> String {
        let bar_commands = BAR_COMMANDS
            .iter()
            .map(|(target, function, args)| (*target, format!("{target} {function} {args}")));
        let commands = self.pill_commands.borrow();
        let pill_commands = commands
            .iter()
            .flat_map(|(pill, names)| names.iter().map(move |c| (pill.as_str(), format!("{pill} {c}"))));
        let command_lines = bar_commands
            .chain(pill_commands)
            .filter(|(target, _)| wanted_target.is_none_or(|wanted_name| wanted_name == *target));
        command_lines.map(|(_, line)| line.trim_end().to_owned()).collect::<Vec<_>>().join("\n")
    }

    /// Returns every tab on every screen as JSON.
    fn tabs_as_json(&self) -> String {
        let mut tabs = Vec::new();
        for ((screen, edge), window) in self.bar_windows.borrow().iter() {
            for (tab, area, is_open) in window.bar.visible_tabs() {
                let cards = tab.cards();
                tabs.push(json!({
                    "screen": screen, "edge": edge.name(), "pill": tab.pill, "instance": tab.instance, "tab": tab.id,
                    "x": area.x, "y": area.y, "width": area.w, "height": area.h,
                    "opens": cards.view(Part::Full).is_some(), "open": is_open,
                }));
            }
        }
        Json::Array(tabs).to_string()
    }

    fn problems_text(&self) -> String {
        let (problems, loaded_settings) = (self.problems.borrow(), self.loaded_settings.borrow());
        if problems.is_empty() {
            "none".into()
        } else {
            problems
                .iter()
                .map(|p| loaded_settings.language.describe_problem_with_place(p))
                .collect::<Vec<_>>()
                .join("\n")
        }
    }

    // ── what pills say to the bar and each other ──

    fn handle_message(self: &Rc<Self>, pill: &str, message: FromPill) {
        match message {
            FromPill::Hello { commands, receivers, manages, needs, .. } => {
                self.register_pill(pill, commands, receivers, manages, &needs);
            }
            FromPill::Reply { request, ok, text } => {
                // Only the pill that was asked may answer.
                if self.pending_calls.borrow().get(&request).is_some_and(|(asked_pill, _)| asked_pill == pill)
                {
                    self.finish_call(request, if ok { Ok(text) } else { Err(text) });
                }
            }
            FromPill::Open { place, part: part @ (Part::Peek | Part::Full) } => {
                let bars = self.bars_on_screen(place.screen.as_deref());
                if !bars.iter().any(|bar| bar.open_card_for(pill, &place, part)) {
                    log::info!("{pill}: has no card to open there");
                }
            }
            FromPill::Indicate { icon, level, text, off } => {
                self.show_indicator_if_bar_is_hidden(&indicator::indicator_node(icon, level, text, off));
            }
            FromPill::Large { text, spoken } => self.show_large_text(pill, &text, &spoken),
            FromPill::Popups { place, group, spot, over, captured, popups, more } => {
                let key = (pill.to_owned(), place.instance.clone(), group);
                let focused_screen =
                    self.compositor.as_ref().and_then(|c| c.focused_screen()).unwrap_or_default();
                let mut popup_groups = self.popups.borrow_mut();
                let old_group = popup_groups.remove(&key);
                if popups.is_empty() || !self.hub.borrow().has_instance(pill, &place.instance) {
                    return;
                }
                let was_known = |id: &String| {
                    old_group.iter().flat_map(|group| &group.popups).any(|popup| popup.id == *id)
                };
                let has_new = popups.iter().any(|popup| !was_known(&popup.id));
                let (screen, announced, window) =
                    old_group.map(|group| (group.screen, group.announced, group.window)).unwrap_or_default();
                let is_moving = has_new && screen != focused_screen;
                let (screen, window) = if is_moving { (focused_screen, None) } else { (screen, window) };
                let window = window.filter(|window| window.is_above_fullscreen() == over);
                popup_groups.insert(
                    key,
                    PopupGroup {
                        place,
                        spot,
                        is_above_fullscreen: over,
                        is_captured: captured,
                        popups,
                        more_node: more,
                        screen,
                        announced,
                        window,
                    },
                );
                drop(popup_groups);
                self.update_captures(false);
                self.update_popups();
            }
            FromPill::Announce { place, text } => {
                let bars = self.bars_on_screen(place.screen.as_deref());
                bars.iter().for_each(|bar| bar.announce_in_card(pill, &place, &text));
            }
            FromPill::Close { place, away } => {
                let bars = if place.screen.is_some() {
                    self.bars_on_screen(place.screen.as_deref())
                } else {
                    self.bars_with_focused_first()
                };
                bars.iter().for_each(|bar| bar.close_card_for(pill, &place, away));
            }
            FromPill::Tabs { place, tabs } => self.update_tab_ids(pill, place, tabs),
            FromPill::SettingsProblems { instance, problems: says } => {
                self.reported_problems.borrow_mut().insert((pill.into(), instance), says);
                if self.update_problems(&self.loaded_settings.borrow()) {
                    self.refill_bars();
                }
            }
            FromPill::Manage { request, command, data } => {
                self.handle_manage_request(pill, request, &command, &data)
            }
            FromPill::Set { instance, setting, value } => {
                if let Err(problem) = self.save_setting(pill, &instance, &setting, value) {
                    log::warn!("{pill}: \"{setting}\" can't be kept: {problem}");
                }
            }
            FromPill::Keep { request, instance, setting, value } => {
                let task = KeyringTask::SaveSecret { pill: pill.into(), instance, setting, value };
                self.run_task_for_pill(pill, request, task);
            }
            FromPill::SetBarLocation { request, location } => {
                self.set_bar_location_for_pill(pill, request, &location)
            }
            message => {
                let messages = self.broker.borrow_mut().handle_message(pill, message, Instant::now());
                self.send_broker_messages(messages);
            }
        }
    }

    /// Takes in what a pill says about itself when it starts.
    fn register_pill(
        self: &Rc<Self>,
        pill: &str,
        commands: Vec<String>,
        receivers: Vec<Receiver>,
        manages: bool,
        needs: &[String],
    ) {
        self.update_location_need(pill, needs);
        if manages {
            log::info!("{pill}: manages the bar");
            self.managers.borrow_mut().insert(pill.into());
        }
        // The list of problems is made again because the pill may have been started again, and because
        // the button that opens a pill's settings is there only while a pill manages the bar.
        if self.update_problems(&self.loaded_settings.borrow()) {
            self.refill_bars();
        }
        for problem in self.broker.borrow_mut().register_receivers(pill, receivers) {
            log::warn!("{pill}: {problem}");
        }
        let withdrawals = self.broker.borrow_mut().take_kept_withdrawals(pill);
        self.send_broker_messages(withdrawals);
        self.schedule_automations();
        let is_allowed = |command: &String| {
            !BAR_COMMANDS.iter().any(|(target, name, _)| *target == pill && name == command)
        };
        self.pill_commands
            .borrow_mut()
            .insert(pill.into(), commands.into_iter().filter(is_allowed).collect());
    }

    /// Takes the list of tabs that an entry has now, and forgets what was shown in the tabs that are gone.
    fn update_tab_ids(self: &Rc<Self>, pill: &str, place: Place, tabs: Vec<String>) {
        let changed = {
            let mut views_by_unit = self.views_by_unit.borrow_mut();
            let Some(views) = views_by_unit.get_mut(pill) else { return };
            let is_same_entry =
                |other: &Place| other.instance == place.instance && other.screen == place.screen;
            views.by_place.retain(|(view_place, _), _| {
                !is_same_entry(view_place) || view_place.tab.as_ref().is_none_or(|id| tabs.contains(id))
            });
            views.tab_ids.insert((place.instance, place.screen), tabs.clone()) != Some(tabs)
        };
        if changed {
            self.refill_bars();
        }
    }

    // ── the pills that manage the bar ──

    fn handle_manage_request(self: &Rc<Self>, pill: &str, request: u64, command: &str, data: &Json) {
        let (this, pill_name) = (Rc::downgrade(self), pill.to_owned());
        let answer = move |result| {
            if let Some(this) = this.upgrade() {
                this.hub.borrow().send(&pill_name, ToPill::Managed { request, result });
            }
        };
        let is_manager = self.managers.borrow().contains(pill);
        match KeyringTask::from_manager(command, data) {
            // The task may have to wait until the user has unlocked the keyring, so its answer comes later.
            Some(task) if is_manager => {
                self.add_task(task, Box::new(move |result| answer(result.map(Json::String))));
            }
            _ if command == "apps" && is_manager => self.send_themable_apps(answer),
            _ if command == "setUp" && is_manager => self.send_setup_status(answer),
            _ => answer(self.run_manage_command(pill, command, data)),
        }
    }

    /// Does what a pill that manages the bar asks for: returns something, or changes something.
    fn run_manage_command(self: &Rc<Self>, pill: &str, command: &str, data: &Json) -> Result<Json, String> {
        if !self.managers.borrow().contains(pill) {
            return Err("it hasn't said that it manages the bar (hello's \"manages\")".into());
        }
        match command {
            "get" => {
                let mut names: Vec<String> =
                    serde_json::from_value(data.clone()).map_err(|_| "a list of what to get")?;
                // The rest is known from the setup alone.
                let mut take_name = |name: &str| {
                    let count_before = names.len();
                    names.retain(|other| other != name);
                    names.len() < count_before
                };
                let [wants_keys, wants_lens, wants_automations, wants_captures] =
                    ["keys", "lens", automations::SENDER_NAME, "captures"].map(&mut take_name);
                let mut answer =
                    manage::requested_values(&self.loaded_settings.borrow(), &self.active_pills(), &names)?;
                if wants_keys {
                    answer["keys"] = self.keys_as_json();
                }
                if wants_lens {
                    answer["lens"] = json!(self.current_lens());
                }
                if wants_captures {
                    answer["captures"] = json!(self.capture_summary());
                }
                if wants_automations {
                    answer[automations::SENDER_NAME] = self.automations_as_json();
                }
                if let Some(wallpaper) = answer.get_mut("wallpaper") {
                    wallpaper["fromAutomation"] =
                        self.automations.borrow().wallpaper().unwrap_or_default().into();
                }
                Ok(answer)
            }
            "set" => {
                let SettingChange { key, member, value } =
                    manage::check_change(&self.loaded_settings.borrow(), &self.active_pills(), data)?;
                self.change_config(|text| match &member {
                    Some(member) => {
                        let new_members =
                            [(member.clone(), value.clone().unwrap_or_default())].into_iter().collect();
                        edit::change_object(text, &key, &new_members)
                    }
                    None => edit::set_value(text, &key, value.as_ref()),
                })?;
                if key == "keyboardVim" {
                    self.set_vim_keys(value == Some(Json::Bool(true)))?;
                }
                // A theme or a language that was chosen with a command gives way to the one that is chosen
                // here.
                self.loaded_settings.borrow_mut().drop_temporary_choice(&key);
                self.save_choices();
                self.schedule_settings_read();
                Ok(Json::Null)
            }
            "setKeys" => self.set_keys(data),
            "lens" => self.run_lens_command(data.as_str().unwrap_or_default()).map(|_| Json::Null),
            "preview" => self.preview_theme(data),
            "saveTheme" => self.save_and_use_theme(data),
            "setPill" => {
                let text_field = |key: &str| data.get(key).and_then(Json::as_str).unwrap_or_default();
                let on_bar = self.active_pills();
                let entry = on_bar
                    .iter()
                    .find(|p| p.pill == text_field("pill") && p.instance == text_field("instance"));
                let entry = entry.ok_or_else(|| format!("no \"{}\" on the bar", text_field("instance")))?;
                let value = data.get("value").filter(|v| !v.is_null());
                let change = pill_settings::setting_changes(
                    &self.loaded_settings.borrow().folders,
                    entry,
                    text_field("key"),
                    value,
                )?;
                self.change_entry_settings(&entry.pill, &entry.entry_settings, &change)?;
                self.remove_unused_secrets(entry, &change);
                Ok(Json::Null)
            }
            "changeEntry" => self.add_move_or_remove_entry(data).map(|()| Json::Null),
            "setService" => {
                let (services, extras) =
                    manage::change_service(&self.loaded_settings.borrow(), &self.active_pills(), data)?;
                self.change_config(|text| {
                    let text = edit::set_value(text, "services", services.as_ref())?;
                    if extras.is_empty() { Some(text) } else { edit::change_object(&text, "extras", &extras) }
                })?;
                Ok(Json::Null)
            }
            "open" if data == "config" || data == "privacy" => {
                let loaded_settings = self.loaded_settings.borrow();
                open_file(&if data == "config" {
                    loaded_settings.config.user_path().into()
                } else {
                    loaded_settings.folders.privacy_page()
                });
                Ok(Json::Null)
            }
            _ => Err(format!("there's no \"{command}\" like that")),
        }
    }

    /// Moves a pill's entry to another row, removes it from the config, or adds a new one.
    ///
    /// The settings that the pill sends as the entry's `identifyingSettings` must still match the config. An
    /// instance's name depends on the order of the entries, which may have changed since the pill read them.
    fn add_move_or_remove_entry(self: &Rc<Self>, data: &Json) -> Result<(), String> {
        let text_field = |key: &str| data.get(key).and_then(Json::as_str);
        let pill = text_field("pill").ok_or("which pill?")?;
        let entry_settings =
            data.get("identifyingSettings").and_then(Json::as_object).cloned().unwrap_or_default();
        let old_settings = match text_field("instance") {
            Some(instance) => {
                let on_bar = self.active_pills();
                let entry = on_bar.iter().find(|p| p.pill == pill && p.instance == instance);
                let entry = entry.filter(|entry| {
                    entry_settings.iter().all(|(key, value)| entry.entry_settings.get(key) == Some(value))
                });
                Some(settings_of_pill(
                    &entry.ok_or_else(|| format!("no \"{instance}\" like that on the bar"))?.entry_settings,
                ))
            }
            None => None,
        };
        let row: Option<Vec<_>> = text_field("row").map(|row| row.split('/').collect());
        let (defaults, config) = {
            let loaded_settings = self.loaded_settings.borrow();
            (
                folders::read_file(&loaded_settings.folders.default_config()).ok().flatten(),
                loaded_settings.config.all_settings().clone(),
            )
        };
        self.change_config(|text| {
            let (text, entry) = match &old_settings {
                Some(old_settings) => edit::remove_entry(text, pill, old_settings, text_field("from"))?,
                None if entry_settings.is_empty() => (text.to_owned(), json!(pill)),
                None => (text.to_owned(), json!({ pill: entry_settings })),
            };
            match &row {
                Some(row) => edit::add_entry(&text, &defaults.unwrap_or_default(), &config, row, &entry),
                None => Some(text),
            }
        })
    }

    /// Returns the pills on the bars, with each entry once, and the pills that run only for their services.
    fn active_pills(&self) -> Vec<ActiveEntry> {
        let (wanted_pills, views_by_unit, hub) =
            (self.wanted_pills.borrow(), self.views_by_unit.borrow(), self.hub.borrow());
        let (windows, told_locations, service_pills) =
            (self.bar_windows.borrow(), self.told_locations.borrow(), self.service_pills.borrow());
        let describe_pill = |pill: &String, instance: &String, settings: &Object| {
            let views = hub.find_unit(pill, instance).and_then(|(unit, _)| views_by_unit.get(unit));
            let is_card = |(place, part): &(Place, Part)| place.instance == *instance && *part != Part::Tab;
            let mut on_side = false;
            for (_, window) in windows.iter().filter(|((_, edge), _)| edge.is_side()) {
                window.bar.for_each_tab(|tab| on_side |= tab.pill == *pill && tab.instance == *instance);
            }
            ActiveEntry {
                pill: pill.clone(),
                instance: instance.clone(),
                entry_settings: settings.clone(),
                gets_location: told_locations.contains_key(pill),
                can_open: !service_pills.contains(pill)
                    && views.is_some_and(|v| v.by_place.keys().any(is_card)),
                is_only_service: service_pills.contains(pill),
                is_on_side_bar: on_side,
            }
        };
        wanted_pills
            .iter()
            .flat_map(|(pill, instances)| {
                instances.iter().map(move |(instance, settings)| describe_pill(pill, instance, settings))
            })
            .collect()
    }

    // ── the user's config ──

    /// Changes one of a pill's own settings, in the entry that the instance stands for. Null puts the setting
    /// back to the pill's default.
    fn save_setting(
        self: &Rc<Self>,
        pill: &str,
        instance: &str,
        setting: &str,
        value: Json,
    ) -> Result<(), String> {
        let on_bar = self.active_pills();
        let entry = on_bar.iter().find(|p| p.pill == pill && p.instance == instance);
        let entry = entry.ok_or_else(|| format!("no instance \"{instance}\""))?;
        let value = Some(&value).filter(|v| !v.is_null());
        let change =
            pill_settings::setting_changes(&self.loaded_settings.borrow().folders, entry, setting, value)?;
        self.change_entry_settings(pill, &entry.entry_settings, &change)?;
        self.remove_unused_secrets(entry, &change);
        Ok(())
    }

    /// Changes the settings of a pill's entry. The right entry is the one whose settings are exactly
    /// `entry_settings`.
    fn change_entry_settings(
        self: &Rc<Self>,
        pill: &str,
        entry_settings: &Object,
        change: &Object,
    ) -> Result<(), String> {
        let defaults = folders::read_file(&self.loaded_settings.borrow().folders.default_config());
        let defaults = defaults.ok().flatten().unwrap_or_default();
        self.change_config(|text| edit::change_pill(text, &defaults, pill, Some(entry_settings), change))
    }

    /// Changes the user's config. The file is read again first, so nothing that was written in the meantime
    /// is lost.
    fn change_config(self: &Rc<Self>, change: impl FnOnce(&str) -> Option<String>) -> Result<(), String> {
        let path = self.loaded_settings.borrow().config.user_path().to_path_buf();
        self.change_file(&path, edit::NEW_CONFIG_TEXT, change)
    }

    /// Changes one of the user's files in the same way. `initial_text` is the text to start from if the file is
    /// missing or empty.
    fn change_file(
        self: &Rc<Self>,
        path: &Path,
        initial_text: &str,
        change: impl FnOnce(&str) -> Option<String>,
    ) -> Result<(), String> {
        // In a dotfiles folder, the file is often a link. Writing to the file it leads to keeps the link.
        let path = path.canonicalize().unwrap_or_else(|_| path.into());
        let text =
            folders::read_file(&path).map_err(|e| format!("{}: {e}", path.display()))?.unwrap_or_default();
        let text = if text.trim().is_empty() { initial_text.to_owned() } else { text };
        let Some(new_text) = change(&text) else {
            return Err(format!("{} can't be changed as it is", path.display()));
        };
        if new_text != text {
            files::save(&path, &new_text).map_err(|e| format!("{}: {e}", path.display()))?;
            self.schedule_settings_read();
        }
        Ok(())
    }

    /// Reads the files again. Several calls in a row lead to a single read.
    fn schedule_settings_read(self: &Rc<Self>) {
        if self.is_settings_read_due.replace(true) {
            return;
        }
        let this = Rc::downgrade(self);
        glib::idle_add_local_once(move || {
            if let Some(this) = this.upgrade() {
                this.is_settings_read_due.set(false);
                this.read_settings_again();
                this.apply_loaded_settings();
            }
        });
    }

    fn read_settings_again(&self) {
        self.loaded_settings.borrow_mut().reload();
        self.drop_outdated_choices();
    }

    /// Saves the choices made with a command again if some of them no longer hold. Otherwise an old choice
    /// would come back as soon as the config got its old value back.
    fn drop_outdated_choices(&self) {
        let path = self.loaded_settings.borrow().folders.temporary_choices_file();
        let saved = folders::read_file(&path).ok().flatten();
        if saved.is_some_and(|saved| saved != self.loaded_settings.borrow().temporary_choices_json()) {
            self.save_choices();
        }
    }

    fn save_choices(&self) {
        let loaded_settings = self.loaded_settings.borrow();
        let path = loaded_settings.folders.temporary_choices_file();
        if let Err(e) = files::save(&path, loaded_settings.temporary_choices_json()) {
            log::warn!("{}: can't be written: {e}", path.display());
        }
    }

    /// Sends the pills what the broker has for them, and sets the timer for the next answer that is late.
    fn send_broker_messages(self: &Rc<Self>, messages: OutgoingMessages) {
        for (pill, mut message) in messages {
            if pill == automations::SENDER_NAME {
                self.handle_automations_message(message);
                continue;
            }
            self.hide_home(&mut message);
            self.hub.borrow().send(&pill, message);
        }
        self.save_last_receivers();
        let delay = self
            .broker
            .borrow()
            .next_deadline()
            .map(|deadline| deadline.saturating_duration_since(Instant::now()));
        let Some(delay) = delay else { return self.late_answer_timer.stop() };
        let this = Rc::downgrade(self);
        self.late_answer_timer.start(delay, move || {
            let Some(this) = this.upgrade() else { return };
            let messages = this.broker.borrow_mut().expire_requests(Instant::now());
            this.send_broker_messages(messages);
        });
    }

    /// Saves which receiver each pill last sent each type of thing to. What was sent isn't saved.
    fn save_last_receivers(&self) {
        let path = self.loaded_settings.borrow().folders.last_receivers_file();
        let last_receivers = self.broker.borrow().last_receivers.clone();
        if self.saved_last_receivers.borrow().as_ref() != Some(&last_receivers) {
            if self.saved_last_receivers.borrow().is_some()
                && let Err(e) = files::save(&path, json!(last_receivers).to_string())
            {
                log::warn!("{}: can't be written: {e}", path.display());
            }
            self.saved_last_receivers.replace(Some(last_receivers));
        }
    }

    /// Forgets what a pill has said, when it has ended or was started again. Whatever still waits for an
    /// answer from it gets an error.
    fn forget_pill(self: &Rc<Self>, pill: &str) {
        self.reported_problems.borrow_mut().retain(|(owner, _), _| owner != pill);
        self.pill_commands.borrow_mut().remove(pill);
        if self.managers.borrow_mut().remove(pill) {
            self.end_preview();
        }
        self.told_locations.borrow_mut().remove(pill);
        self.popups.borrow_mut().retain(|(unit, ..), _| unit != pill);
        self.large_text.borrow_mut().take_if(|(owner, _)| owner == pill);
        let unanswered_requests: Vec<_> =
            self.pending_calls.borrow().iter().filter(|(_, (p, _))| p == pill).map(|(n, _)| *n).collect();
        unanswered_requests
            .into_iter()
            .for_each(|request| self.finish_call(request, Err("it stopped".into())));
        let messages = self.broker.borrow_mut().remove_pill(pill, Instant::now());
        self.send_broker_messages(messages);
    }

    /// Takes something that a script or another app sends. If exactly one receiver only shows such things, it
    /// goes there. Otherwise the user is asked where it should go.
    fn share_from_outside(self: &Rc<Self>, parcel: Parcel) -> CommandResult {
        let outcome = self.broker.borrow_mut().handle_outside_parcel(&parcel, Instant::now());
        let loaded_settings = self.loaded_settings.borrow();
        match outcome {
            OutsideResult::SendNow(messages) => {
                drop(loaded_settings);
                self.send_broker_messages(messages);
                Ok(String::new())
            }
            OutsideResult::Choose(receivers) => {
                let (this, parcel_clone) = (Rc::downgrade(self), parcel.clone());
                self.receiver_question.ask(
                    &parcel,
                    &receivers,
                    &loaded_settings.language,
                    move |receiver_id| {
                        if let Some(this) = this.upgrade() {
                            let messages = this.broker.borrow_mut().send_outside_parcel(
                                parcel_clone,
                                &receiver_id,
                                Instant::now(),
                            );
                            this.send_broker_messages(messages);
                        }
                    },
                );
                Ok(String::new())
            }
            OutsideResult::NoReceiver => {
                Err(loaded_settings.language.t("nothing_on_the_bar_takes_this", &[]))
            }
            OutsideResult::Refused(reason) => Err(reason.into()),
        }
    }

    /// Lists all receivers for people who write pills: what each one takes and answers, and whether it is on.
    fn receivers_as_json(&self) -> String {
        let broker = self.broker.borrow();
        let describe_receiver = |(receiver, is_on): (&Receiver, bool)| {
            let mut description = json!(receiver);
            description["on"] = json!(is_on);
            description
        };
        let descriptions: Vec<_> = broker.receivers().map(describe_receiver).collect();
        serde_json::to_string_pretty(&descriptions).unwrap_or_default()
    }

    /// Shows a level, such as the volume, on the user's screen when no bar can be seen there. That is so when
    /// a fullscreen window covers the bar, or when the screen has none.
    fn show_indicator_if_bar_is_hidden(self: &Rc<Self>, node: &Node) {
        let Some(state) = self.compositor.as_ref().and_then(|c| c.state().ok()) else { return };
        let Some(screen) = state.screens.iter().find(|screen| screen.is_focused) else { return };
        let edges: Vec<Edge> = self
            .bar_windows
            .borrow()
            .keys()
            .filter(|(name, _)| *name == screen.name)
            .map(|(_, edge)| *edge)
            .collect();
        let Some(monitor) =
            self.monitors().into_iter().find(|monitor| monitor.connector().is_some_and(|c| c == screen.name))
        else {
            return;
        };
        if !edges.is_empty() && !state.is_covered(screen) {
            return;
        }
        let loaded_settings = self.loaded_settings.borrow();
        let duration = card_time(&loaded_settings, "indicator");
        let mut indicator = self.indicator.borrow_mut();
        if !indicator.as_mut().is_some_and(|indicator| indicator.update_level(&monitor, node)) {
            let is_at_bottom = edges.contains(&Edge::Bottom) && !edges.contains(&Edge::Top);
            let theme_and_formats =
                (Rc::new(loaded_settings.theme.clone()), text_formats(&loaded_settings, None));
            *indicator = Some(Indicator::new(&self.app, &monitor, is_at_bottom, theme_and_formats, node));
        }
        let this = Rc::downgrade(self);
        if let Some(indicator) = indicator.as_ref() {
            indicator.removal_timer.start(duration, move || {
                if let Some(this) = this.upgrade() {
                    this.indicator.take();
                }
            });
        }
    }

    /// Tells the compositor what screenshots and recordings leave out. `is_forgotten` means that the compositor has
    /// forgotten what it was told.
    fn update_captures(&self, is_forgotten: bool) {
        let Some(compositor) = &self.compositor else { return };
        let (popups, hub) = (self.popups.borrow(), self.hub.borrow());
        let groups = popups.iter().map(|((unit, _, group), popup_group)| {
            (group.as_str(), hub.pill_of_unit(unit).unwrap_or(unit), popup_group.is_captured)
        });
        let loaded_settings = self.loaded_settings.borrow();
        let settings = CaptureSettings::new(loaded_settings.config.all_settings());
        // The compositor loads the files of the desktop's own bar, and not those of a guest.
        let file = (!window::is_secondary_bar()).then(|| loaded_settings.folders.capture_rules_file());
        self.captures.update(compositor.as_ref(), &settings, groups, file.as_deref(), is_forgotten);
    }

    /// Has the virtual screen follow the real one that it shows. `is_forgotten` is as in [`Self::update_captures`].
    fn react_to_screens(&self, is_forgotten: bool) {
        let Some(compositor) = &self.compositor else { return };
        self.captures.read_screens(compositor.as_ref());
        self.update_captures(is_forgotten);
        if compositor.focused_screen().is_none() {
            self.leave_shared_screen();
        }
    }

    /// Brings the user back from the virtual screen that they share. They can't see what they do there.
    fn leave_shared_screen(&self) {
        if window::is_secondary_bar() {
            return;
        }
        let loaded_settings = self.loaded_settings.borrow();
        let settings = CaptureSettings::new(loaded_settings.config.all_settings());
        let (Some(compositor), Some(screen)) = (&self.compositor, settings.shared_screen()) else { return };
        if !self.captures.is_screen_connected(screen) {
            return;
        }
        if let Err(e) = compositor.send(Command::FocusScreen(screen)) {
            log::warn!("the user is left on the screen that they share: {e}");
        }
    }

    /// Finds out which pills the copies for captures are drawn without. Returns whether that has changed. The bars must then get
    /// their boxes again, because those are divided at these pills.
    fn update_pills_left_out_of_copy(&self) -> bool {
        let loaded_settings = self.loaded_settings.borrow();
        let settings = CaptureSettings::new(loaded_settings.config.all_settings());
        let has_plugin = self.captures.has_plugin();
        let pills = has_plugin.then(|| settings.pills_left_out_of_copy(&loaded_settings.folders)).flatten();
        self.pills_left_out_of_copy.replace(pills.clone()) != pills
    }

    /// Gives each bar a copy for captures if only some of the pills are hidden, or takes it away. The rule for the copy's layer is sent
    /// to the compositor before this.
    fn update_bar_copies(self: &Rc<Self>) {
        let left_out_pills = self.pills_left_out_of_copy.borrow();
        let bar_windows = self.bar_windows.borrow();
        // Where bars overlap, the newest is on top. That has to be so for the copies too.
        let mut windows: Vec<_> = bar_windows.values().collect();
        windows.sort_by_key(|window| window.created_at);
        for window in windows {
            window.set_pills_left_out_of_copy(&self.app, left_out_pills.as_ref());
        }
        if left_out_pills.is_none() {
            return self.copy_place_timer.stop();
        }
        self.place_bar_copies_soon(COPY_PLACE_TRIES);
    }

    /// Puts the copies where the bars are, when the compositor has had time to place the bars.
    fn place_bar_copies_soon(self: &Rc<Self>, tries_left: usize) {
        let this = Rc::downgrade(self);
        self.copy_place_timer.start(COPY_PLACE_DELAY, move || {
            let Some(this) = this.upgrade() else { return };
            match this.place_bar_copies() {
                Ok(true) => {}
                _ if tries_left > 1 => this.place_bar_copies_soon(tries_left - 1),
                Ok(false) => log::warn!("captures don't show a bar, because the compositor hasn't placed it"),
                Err(e) => log::warn!("captures don't show the bar, because its place isn't known: {e}"),
            }
        });
    }

    /// Returns whether every bar has a place.
    fn place_bar_copies(&self) -> io::Result<bool> {
        let Some(compositor) = &self.compositor else { return Ok(true) };
        let areas = compositor.own_layer_areas(BAR_LAYER)?;
        let mut are_all_placed = true;
        for window in self.bar_windows.borrow().values() {
            are_all_placed &= window.place_copy(&areas);
        }
        Ok(are_all_placed)
    }

    /// Finds out whether the capture plugin is there, now that the bar has tried to load it or it has come or gone.
    fn react_to_capture_plugin(self: &Rc<Self>) {
        let Some(compositor) = &self.compositor else { return };
        let plugin_abilities = || (self.captures.has_plugin(), self.captures.can_share_screen());
        let earlier_abilities = plugin_abilities();
        self.captures.check_plugin(compositor.as_ref());
        self.update_captures(false);
        let are_boxes_changed = self.update_pills_left_out_of_copy();
        if self.update_problems(&self.loaded_settings.borrow()) || are_boxes_changed {
            self.refill_bars();
        }
        self.update_bar_copies();
        if plugin_abilities() != earlier_abilities {
            self.tell_managers_of_change();
        }
    }

    /// Returns what captures show of the pills and of the apps.
    fn capture_summary(&self) -> CaptureSummary {
        let windows = self.compositor.as_ref().and_then(|c| c.state().ok()).map(|state| state.windows);
        let app_titles = apps::installed_titles();
        let loaded_settings = self.loaded_settings.borrow();
        let screens =
            self.monitors().iter().filter_map(|monitor| Some(monitor.connector()?.into())).collect();
        let summary = CaptureSummary::new(
            &CaptureSettings::new(loaded_settings.config.all_settings()),
            self.captures.has_plugin(),
            &loaded_settings.folders,
            &loaded_settings.language.code,
            &self.active_pills(),
            windows.into_iter().flatten().map(|window| window.app_id),
            |app| app_titles.get(&app.to_lowercase()).cloned(),
        );
        CaptureSummary { screens, can_share_screen: self.captures.can_share_screen(), ..summary }
    }

    /// Returns the lens as it is now, or None if there is none.
    fn current_lens(&self) -> Option<compositor::Lens> {
        self.compositor.as_ref()?.lens().ok()?
    }

    fn run_lens_command(&self, name: &str) -> CommandResult {
        let command = LensAction::from_name(name).ok_or("on, off, toggle, zoomIn or zoomOut")?;
        let missing_text = "the lens isn't installed (ostrobar setup --lens)";
        let compositor = self.compositor.as_ref().ok_or(missing_text)?;
        compositor.control_lens(command).map(|()| String::new()).map_err(|e| match e.kind() {
            io::ErrorKind::Unsupported => missing_text.into(),
            _ => e.to_string(),
        })
    }

    /// Shows a pill's large characters, on the screen that the user was on when the first of them came. An
    /// empty text removes them.
    fn show_large_text(&self, pill: &str, text: &str, spoken: &str) {
        let mut large_text = self.large_text.borrow_mut();
        if text.is_empty() {
            large_text.take_if(|(owner, _)| owner == pill);
        } else if let Some((owner, window)) = large_text.as_mut() {
            pill.clone_into(owner);
            window.set_text(text);
        } else {
            let focused_screen = self.compositor.as_ref().and_then(|c| c.focused_screen());
            let monitors = self.monitors();
            let focused_monitor =
                monitors.iter().find(|monitor| monitor.connector().map(String::from) == focused_screen);
            if let Some(monitor) = focused_monitor.or(monitors.first()) {
                let theme = &self.loaded_settings.borrow().theme;
                *large_text = Some((pill.into(), LargeText::new(&self.app, monitor, theme, text)));
            }
        }
        // A bar makes the announcement, because its window is always there. The window with the large
        // characters has nothing for a screen reader.
        if !spoken.is_empty()
            && let Some(bar) = self.bar_windows.borrow().values().next()
        {
            bar.window.announce(spoken, gtk::AccessibleAnnouncementPriority::High);
        }
    }

    /// Shows each group of popups in its place. The groups that belong at a tab wait while a card is open on
    /// that screen.
    fn update_popups(self: &Rc<Self>) {
        let loaded_settings = self.loaded_settings.borrow();
        for ((unit, _, group), popup_group) in self.popups.borrow_mut().iter_mut() {
            let monitors = self.monitors();
            let monitor_named =
                |name: &str| monitors.iter().find(|monitor| monitor.connector().is_some_and(|c| c == name));
            let chosen_monitor =
                popup_group.spot.as_ref().and_then(|spot| monitor_named(spot.screen.as_deref()?));
            let Some(monitor) =
                chosen_monitor.or_else(|| monitor_named(&popup_group.screen)).or(monitors.first())
            else {
                continue;
            };
            let bars = self.bars_on_screen(Some(&popup_group.screen));
            let bar = bars.iter().find(|bar| {
                popup_group.spot.is_none() && bar.popup_area(unit, &popup_group.place, (1, 1)).is_some()
            });
            if bar.is_some() && bars.iter().any(ScreenBar::has_open_card) {
                popup_group.window.iter().for_each(Popups::hide);
                continue;
            }
            let window = popup_group.window.get_or_insert_with(|| {
                let place = Place { screen: Some(popup_group.screen.clone()), ..popup_group.place.clone() };
                let (this, unit_clone, action_place) = (Rc::downgrade(self), unit.clone(), place.clone());
                let on_action = move |action: &str, value: Option<ElementValue>| {
                    if let Some(this) = this.upgrade() {
                        let message =
                            ToPill::Action { place: action_place.clone(), action: action.into(), value };
                        this.hub.borrow().send(&unit_clone, message);
                    }
                };
                let (this, unit_clone, group_name) = (Rc::downgrade(self), unit.clone(), group.clone());
                let on_popup_gone = move |id: &str| {
                    if let Some(this) = this.upgrade() {
                        let message = ToPill::PopupGone {
                            place: place.clone(),
                            group: group_name.clone(),
                            id: id.into(),
                        };
                        this.hub.borrow().send(&unit_clone, message);
                    }
                };
                let theme_and_formats =
                    (Rc::new(loaded_settings.theme.clone()), text_formats(&loaded_settings, None));
                Popups::new(
                    &self.app,
                    monitor,
                    group,
                    popup_group.is_above_fullscreen,
                    theme_and_formats,
                    Box::new(on_action),
                    on_popup_gone,
                )
            });
            window.set_popups(
                &popup_group.popups,
                popup_group.more_node.as_ref(),
                &mut popup_group.announced,
            );
            let position_at_tab = bar.and_then(|bar| {
                Some(PopupPlace::Under(bar.edge(), bar.popup_area(unit, &popup_group.place, window.size())?))
            });
            window.place_window(
                &position_at_tab
                    .unwrap_or_else(|| PopupPlace::Corner(popup_group.spot.clone().unwrap_or_default())),
            );
        }
    }

    // ── the bars ──

    /// Returns the screens that the user can see, and not the virtual one that they share.
    fn monitors(&self) -> Vec<gdk::Monitor> {
        let monitors = self.display.monitors();
        let is_real =
            |monitor: &gdk::Monitor| monitor.connector().is_none_or(|name| name != compositor::SHARED_SCREEN);
        (0..monitors.n_items()).filter_map(|i| monitors.item(i).and_downcast()).filter(is_real).collect()
    }

    /// Returns all the bars. A bar that has the keyboard comes first, then the bars on the user's screen.
    fn bars_with_focused_first(&self) -> Vec<ScreenBar> {
        let focused_screen = self.compositor.as_ref().and_then(|c| c.focused_screen());
        let windows = self.bar_windows.borrow();
        let mut bars: Vec<_> =
            windows.iter().map(|((screen, edge), window)| (screen, *edge, &window.bar)).collect();
        let edge_order = |edge| Edge::ALL.iter().position(|e| *e == edge);
        bars.sort_by_key(|(screen, edge, bar)| {
            (!bar.holds_keyboard(), Some(*screen) != focused_screen.as_ref(), *screen, edge_order(*edge))
        });
        bars.into_iter().map(|(_, _, bar)| bar.clone()).collect()
    }

    /// Returns the bars of a screen. If no screen is given, it returns all bars, with those on the user's
    /// screen first.
    fn bars_on_screen(&self, screen: Option<&str>) -> Vec<ScreenBar> {
        let Some(screen) = screen else { return self.bars_with_focused_first() };
        self.bar_windows
            .borrow()
            .iter()
            .filter(|((s, _), _)| s == screen)
            .map(|(_, window)| window.bar.clone())
            .collect()
    }

    /// Gives the keyboard to the first bar on the user's screen, or gives it back if that bar has it already.
    fn toggle_keyboard(&self) {
        if let Some(bar) = self.bars_with_focused_first().first() {
            bar.toggle_keyboard_control();
        }
    }

    /// Asks one pill or all of them whether they still answer, and deals with those that don't.
    fn ping_pills(self: &Rc<Self>, only_unit: Option<&str>) {
        let Some(request) = self.hub.borrow_mut().ping(only_unit) else { return };
        let this = self.clone();
        glib::timeout_add_local_once(PING_TIME_LIMIT, move || {
            let silent_units = this.hub.borrow_mut().mark_silent(request);
            if silent_units.is_empty() {
                return;
            }
            silent_units.iter().for_each(|unit| this.update_pill_tabs(unit));
            glib::timeout_add_local_once(KILL_DELAY, move || this.hub.borrow_mut().kill_unanswering(request));
        });
    }

    /// Collects what is wrong for the ⚠ box: mistakes in the user's files, pills that can't be run, and what
    /// the pills report themselves. Problems that are new are also written to the log.
    ///
    /// Returns whether the list has changed.
    fn update_problems(&self, loaded_settings: &LoadedSettings) -> bool {
        // A pill may have reported a problem with an entry that is gone by now.
        let has_instance = |(pill, instance): &(String, String)| {
            self.wanted_pills.borrow().get(pill).is_some_and(|instances| instances.contains_key(instance))
        };
        self.reported_problems.borrow_mut().retain(|pill_and_instance, _| has_instance(pill_and_instance));
        let mut problems = entries::problems(loaded_settings);
        problems.extend(self.key_problems(loaded_settings));
        let file = loaded_settings.config.user_path();
        let captures = CaptureSettings::new(loaded_settings.config.all_settings());
        let is_plugin_too_old = self.captures.has_plugin() && !self.captures.can_share_screen();
        let plugin_problems = [
            (
                "problem.no_capture_plugin",
                captures.has_only_chosen_apps() && self.captures.is_plugin_missing(),
            ),
            (
                "problem.nothing_to_share",
                captures.shared_screen().is_some()
                    && (self.captures.is_plugin_missing() || is_plugin_too_old),
            ),
        ];
        problems.extend(plugin_problems.into_iter().filter(|(_, is_there)| *is_there).map(|(key, _)| {
            Problem { key, values: Vec::new(), file: file.to_path_buf(), line: None, fixes: Vec::new() }
        }));
        let is_managed = !self.managers.borrow().is_empty();
        for ((pill, instance), texts) in &*self.reported_problems.borrow() {
            problems.extend(texts.iter().map(|text| {
                let fix = Fix::OpenSettings { pill: pill.clone(), instance: instance.clone() };
                Problem {
                    key: "problem.pill_says",
                    values: vec![("pill", pill.as_str().into()), ("says", text.as_str().into())],
                    file: file.to_path_buf(),
                    line: None,
                    fixes: if is_managed { vec![fix] } else { Vec::new() },
                }
            }));
        }
        problems.extend(self.hub.borrow().missing().iter().map(|(pill, reason)| {
            reason.to_problem(pill, pills::package_name(&loaded_settings.folders, pill), file.to_path_buf())
        }));
        let old_problems = self.problems.replace(problems);
        let new_problems = self.problems.borrow();
        for new_problem in new_problems.iter().filter(|new| !old_problems.iter().any(|old| old.is_same(new)))
        {
            log::warn!("{}", loaded_settings.language.describe_problem_with_place(new_problem));
        }
        *new_problems != old_problems
    }

    /// Deals with a click, a key or another use of a tab or its card. For a pill that has stopped, the only
    /// thing to use is the button on the bar's own card, which starts the pill again.
    fn handle_use(self: &Rc<Self>, pill: &str, place: &Place, event: TabEvent) {
        let unit =
            self.hub.borrow().find_unit(pill, &place.instance).map(|(unit, state)| (unit.to_owned(), state));
        match unit {
            Some((unit, PillState::WaitingToRestart | PillState::Stopped)) => {
                if matches!(event, TabEvent::Action(..)) {
                    self.hub.borrow_mut().restart(&unit);
                    self.update_pill_tabs(&unit);
                }
            }
            Some((unit, _)) => {
                let place = place.clone();
                if let TabEvent::Key(key, focused_id) = event {
                    let hub = self.hub.borrow();
                    if let Some(action) =
                        self.loaded_settings.borrow().keys.pill_action(pill, hub.default_keys(pill), &key)
                    {
                        hub.send(&unit, ToPill::Key { place, action, at: focused_id });
                    }
                    return;
                }
                if matches!(event, TabEvent::Action(..)) {
                    self.card_used_at.borrow_mut().insert(unit.clone(), Instant::now());
                }
                let needs_answer = !matches!(
                    event,
                    TabEvent::Prepare | TabEvent::SurfaceSized(..) | TabEvent::Closed { .. }
                );
                if matches!(event, TabEvent::Opened(Part::Full, _)) {
                    self.retry_location_for(&unit);
                }
                let message = match event {
                    TabEvent::Click(button) => ToPill::Click { place, button },
                    TabEvent::Prepare => ToPill::Prepare { place },
                    TabEvent::Opened(part, rows) => ToPill::Opened { place, part, rows },
                    TabEvent::Closed { is_by_tab: by_tab } => ToPill::Closed { place, by_tab },
                    TabEvent::Action(action, value) => ToPill::Action { place, action, value },
                    TabEvent::SurfaceSized(action, room) => {
                        ToPill::Action { place, action, value: Some(ElementValue::Text(room)) }
                    }
                    TabEvent::Key(..) => return,
                };
                self.hub.borrow().send(&unit, message);
                if needs_answer {
                    self.ping_pills(Some(&unit));
                }
            }
            None => {}
        }
    }

    fn current_surroundings(&self, loaded_settings: &LoadedSettings) -> Surroundings {
        let modes = self.modes.borrow();
        let current_mode = modes.current_name().zip(modes.current_settings());
        let mode =
            current_mode.map(|(name, settings)| BarMode { name: name.into(), settings: settings.clone() });
        let screen_reader = self.has_screen_reader.get() || loaded_settings.config.is_on("screenReader");
        Surroundings { mode, screen_reader, ..surroundings_from_settings(loaded_settings) }
    }

    /// Tells the pills about their surroundings when nothing else has changed, so the bars stay as they are.
    fn tell_surroundings(&self) {
        let loaded_settings = self.loaded_settings.borrow();
        let (wanted_pills, service_pills) = (self.wanted_pills.borrow(), self.service_pills.borrow());
        self.hub.borrow_mut().update_pills(
            &wanted_pills,
            &service_pills,
            &self.current_surroundings(&loaded_settings),
            &loaded_settings.keys,
        );
    }

    /// Closes the windows of bars that aren't among these any more.
    fn close_unneeded_windows(&self, screens: &[(Vec<Bar>, String, gdk::Monitor)]) {
        self.bar_windows.borrow_mut().retain(|(name, edge), window| {
            let is_needed = screens.iter().any(|(bars, screen_name, monitor)| {
                screen_name == name && *monitor == window.monitor && bars.iter().any(|bar| bar.edge == *edge)
            });
            if !is_needed {
                window.window.destroy();
            }
            is_needed
        });
    }

    /// Kills the pills that have been told to end, if they are still running after a while.
    fn kill_ending_runs_later(self: &Rc<Self>) {
        let ending_runs = self.hub.borrow().ending_run_numbers();
        if !ending_runs.is_empty() {
            let this = self.clone();
            glib::timeout_add_local_once(STOP_TIME_LIMIT, move || {
                this.hub.borrow_mut().kill_ending(&ending_runs)
            });
        }
    }

    /// Builds the bars of every screen again from the current config.
    fn rebuild_bars(self: &Rc<Self>) {
        self.update_pills_left_out_of_copy();
        let loaded_settings = self.loaded_settings.borrow();
        let screens: Vec<_> = self
            .monitors()
            .into_iter()
            .filter_map(|monitor| Some((monitor.connector()?.to_string(), monitor)))
            .map(|(name, monitor)| (self.configured_bars(&loaded_settings, &name), name, monitor))
            .collect();

        self.close_unneeded_windows(&screens);
        let mut wanted_pills = pills::instances_on_bars(screens.iter().flat_map(|(bars, ..)| bars));
        let service_pills = pills::add_service_pills(&mut wanted_pills, &loaded_settings.config.services());
        self.hub.borrow_mut().update_pills(
            &wanted_pills,
            &service_pills,
            &self.current_surroundings(&loaded_settings),
            &loaded_settings.keys,
        );
        self.kill_ending_runs_later();
        self.views_by_unit.borrow_mut().retain(|unit, views| {
            // The check goes by instance, because a unit is either a whole pill or one instance of it.
            let is_wanted =
                |instance: &str| wanted_pills.values().any(|instances| instances.contains_key(instance));
            views.by_place.retain(|(place, _), _| is_wanted(&place.instance));
            is_wanted(unit)
        });
        self.wanted_pills.replace(wanted_pills);
        self.service_pills.replace(service_pills);
        self.broker.borrow_mut().set_enabled_receivers(loaded_settings.config.all_settings().get("extras"));
        // Forget the pills that were taken off the bar.
        let known_pills: Vec<_> = self.pill_commands.borrow().keys().cloned().collect();
        known_pills
            .iter()
            .filter(|pill| !self.hub.borrow().has_unit(pill))
            .for_each(|pill| self.forget_pill(pill));
        self.update_problems(&loaded_settings);
        self.watch_settings_files(&loaded_settings);

        let theme = Rc::new(loaded_settings.theme.clone());
        let keys = Rc::new(loaded_settings.keys.clone());
        let modes = self.modes.borrow();
        // A mode that has a bar of its own also has its own `"giveWay"`.
        let settings = modes
            .current_settings()
            .filter(|mode| mode.contains_key("bar"))
            .unwrap_or(loaded_settings.config.all_settings());
        let give_way_steps = read_give_way_steps(settings);
        let timings = card_timings(&loaded_settings);
        for (bars, name, monitor) in &screens {
            for (i, bar) in bars.iter().enumerate() {
                let mut windows = self.bar_windows.borrow_mut();
                let window = windows.entry((name.clone(), bar.edge)).or_insert_with(|| {
                    let window = BarWindow::new(&self.app, monitor, bar.edge, self.shared.clone());
                    let this = Rc::downgrade(self);
                    window.bar.connect_hidden_tabs_change(move || {
                        if let Some(this) = this.upgrade() {
                            this.tell_pills_if_visible();
                        }
                    });
                    let (this, screen) = (Rc::downgrade(self), name.clone());
                    window.bar.connect_use(move || {
                        if let Some(this) = this.upgrade() {
                            this.note_screen_use(&screen);
                        }
                    });
                    window
                });
                let thickness = window.thickness(&theme, bar.is_wide);
                window.set_thickness(thickness);
                window.set_above_fullscreen(modes.is_above_fullscreen());
                let rows = self.bar_rows(name, i == 0, bar, &theme);
                let screen_area = monitor.geometry();
                let bar_settings = BarSettings {
                    theme: theme.clone(),
                    peeks_on_hover: loaded_settings.config.is_on("hoverPeek"),
                    timings,
                    screen_size: (screen_area.width(), screen_area.height()),
                    screen_name: name.clone(),
                    keys: keys.clone(),
                    peeks_on_focus: loaded_settings.config.is_on("keyboardPeek"),
                    start_tab: loaded_settings.config.text_setting("keyboardStart").into(),
                    space_saving_order: give_way_steps.clone(),
                    allows_second_row: loaded_settings.config.text_setting("overflow") != "scroll",
                };
                window.bar.set_boxes(rows, bar_settings, thickness);
                window.window.present();
            }
        }
        self.tell_pills_if_visible();
        self.update_bar_copies();
        // The popups' windows are made again, because the theme may have changed.
        self.popups
            .borrow_mut()
            .retain(|(unit, instance, _), _| self.hub.borrow().has_instance(unit, instance));
        self.popups.borrow_mut().values_mut().for_each(|popup_group| popup_group.window = None);
        self.update_popups_soon();
    }

    fn update_popups_soon(self: &Rc<Self>) {
        let this = Rc::downgrade(self);
        glib::idle_add_local_once(move || {
            if let Some(this) = this.upgrade() {
                this.update_popups();
            }
        });
    }

    /// Tells each pill whether it is shown on a screen that is on, and whether the user is away.
    fn tell_pills_if_visible(&self) {
        let (windows, dark_screens) = (self.bar_windows.borrow(), self.dark_screens.borrow());
        let is_shown = |pill: &str, instance: &str| {
            windows
                .iter()
                .filter(|((screen, _), _)| !dark_screens.contains(screen))
                .any(|(_, window)| window.bar.shows_instance(pill, instance))
        };
        self.hub.borrow_mut().update_visibility(self.is_away.get(), is_shown);
    }

    fn pill_rows(self: &Rc<Self>, screen: &str, bar: &Bar, theme: &Rc<Theme>) -> [Vec<TabBox>; 3] {
        let (hub, wanted_pills, setup, views_by_unit) = (
            self.hub.borrow(),
            self.wanted_pills.borrow(),
            self.loaded_settings.borrow(),
            self.views_by_unit.borrow(),
        );
        let make_box = |pill_box: &PillBox| {
            let tabs = pill_box.pills.iter().flat_map(|pill| {
                let look = tab_look(bar, theme, hub.shows_side_text(&pill.name, &pill.settings));
                let instance = wanted_pills
                    .get(&pill.name)
                    .and_then(|instances| pills::instance_name(instances, &pill.settings));
                let instance = instance.unwrap_or(&pill.name).to_owned();
                // An entry can have several tabs. Then each gets a tab on the bar, in the pill's order.
                let tab_ids = hub.find_unit(&pill.name, &instance).and_then(|(unit, _)| {
                    let listed_ids = &views_by_unit.get(unit)?.tab_ids;
                    let ids_on =
                        |screen: Option<&str>| listed_ids.get(&(instance.clone(), screen.map(Into::into)));
                    ids_on(Some(screen)).or_else(|| ids_on(None)).cloned()
                });
                let ids = tab_ids.map_or_else(|| vec![None], |ids| ids.into_iter().map(Some).collect());
                ids.into_iter()
                    .map(|id| {
                        let place = Place {
                            instance: instance.clone(),
                            screen: Some(screen.into()),
                            tab: id.clone(),
                        };
                        let mut tab = Tab::new(&pill.name, &instance, pill.is_anchor, look.clone(), {
                            let (this, pill_name) = (Rc::downgrade(self), pill.name.clone());
                            move |event| {
                                if let Some(this) = this.upgrade() {
                                    this.handle_use(&pill_name, &place, event);
                                }
                            }
                        });
                        tab.id = id;
                        tab.formats = text_formats(&setup, pill.settings.get("dateTime"));
                        tab.default_shortcuts = hub.default_keys(&pill.name).cloned();
                        tab.hides_for_pinned_card = pill.is_hidden_by_pinned_card;
                        tab.hides_first =
                            hub.setting(&pill.name, &tab.instance, "hideFirst") == Some(&Json::Bool(true));
                        tab
                    })
                    .collect::<Vec<_>>()
            });
            TabBox {
                name: pill_box.name.clone(),
                stays_on_bar: false,
                is_centered: pill_box.is_anchor,
                cards_open_towards: pill_box.cards_open_towards.as_deref().and_then(GrowDirection::from_name),
                is_left_out_of_captures: false,
                tabs: tabs.collect(),
            }
        };
        let left_out_pills = self.pills_left_out_of_copy.borrow().clone().unwrap_or_default();
        let make_boxes = |pill_box: &PillBox| make_box(pill_box).split_by_captures(&left_out_pills);
        let rows = [&bar.start, &bar.center, &bar.end]
            .map(|row| row.iter().flat_map(make_boxes).collect::<Vec<_>>());
        drop((hub, wanted_pills, setup, views_by_unit));
        rows.iter().flatten().flat_map(|bar_box| &bar_box.tabs).for_each(|tab| self.update_tab(tab, screen));
        rows
    }

    /// Returns the rows of a bar: the pills' boxes, the ⋯ tabs, and the ⚠ box if something is wrong. Only the
    /// first bar of each screen has the ⚠ box.
    fn bar_rows(
        self: &Rc<Self>,
        screen: &str,
        is_first_bar: bool,
        bar: &Bar,
        theme: &Rc<Theme>,
    ) -> [Vec<TabBox>; 3] {
        let mut rows = self.pill_rows(screen, bar, theme);
        // The ⚠ box is on every screen, first in the end row of its first bar.
        if is_first_bar && !self.problems.borrow().is_empty() {
            rows[2].insert(0, self.problems_box(bar, theme, &self.loaded_settings.borrow()));
        }
        // The start row and the end row each get a ⋯ tab, at the end nearest to the centre.
        let loaded_settings = self.loaded_settings.borrow();
        rows[0].push(more_box(bar, theme, &loaded_settings));
        rows[2].insert(0, more_box(bar, theme, &loaded_settings));
        rows
    }

    /// Fills the bars again with the current rows, for example because an entry's tabs or the problems have
    /// changed.
    fn refill_bars(self: &Rc<Self>) {
        let windows: Vec<_> =
            self.bar_windows.borrow().iter().map(|((s, e), w)| (s.clone(), *e, w.bar.clone())).collect();
        for (screen, edge, screen_bar) in windows {
            let bars = self.configured_bars(&self.loaded_settings.borrow(), &screen);
            let Some((i, bar)) = bars.iter().enumerate().find(|(_, b)| b.edge == edge) else { continue };
            let Some((bar_settings, thickness)) = screen_bar.settings_and_thickness() else { continue };
            let rows = self.bar_rows(&screen, i == 0, bar, &bar_settings.theme);
            screen_bar.set_boxes(rows, bar_settings, thickness);
        }
        self.tell_pills_if_visible();
        // A card may have gone with its tab, and popups may have waited for that.
        self.update_popups_soon();
    }

    /// Does what a button in the ⚠ box offers.
    fn apply_fix(self: &Rc<Self>, fix: &Fix) {
        if let Fix::OpenSettings { pill, instance } = fix {
            let message = ToPill::ShowSettings { pill: pill.clone(), instance: instance.clone() };
            for manager in &*self.managers.borrow() {
                self.hub.borrow().send(manager, message.clone());
            }
            return;
        }
        let config = self.loaded_settings.borrow().config.all_settings().clone();
        let defaults =
            folders::read_file(&self.loaded_settings.borrow().folders.default_config()).ok().flatten();
        let result = self.change_config(|text| fix.apply(text, &defaults.unwrap_or_default(), &config));
        if let Err(problem) = result {
            log::warn!("it can't be put right: {problem}");
        }
    }

    /// Makes the ⚠ box, with a card that lists the problems.
    fn problems_box(
        self: &Rc<Self>,
        bar: &Bar,
        theme: &Rc<Theme>,
        loaded_settings: &LoadedSettings,
    ) -> TabBox {
        let problems = self.problems.borrow();
        let file = loaded_settings.config.user_path().to_path_buf();
        let fixes: Vec<_> = problems.iter().flat_map(|problem| problem.fixes.clone()).collect();
        let this = Rc::downgrade(self);
        let tab = Tab::new(PROBLEMS_PILL, PROBLEMS_PILL, false, tab_look(bar, theme, true), move |event| {
            let TabEvent::Action(action, _) = event else { return };
            let fix = action
                .strip_prefix(own_cards::FIX_ACTION)
                .and_then(|index| fixes.get(index.parse::<usize>().ok()?));
            match (fix, this.upgrade()) {
                (Some(fix), Some(this)) => this.apply_fix(fix),
                _ => open_file(&file),
            }
        });
        tab.set_cards(Cards {
            peek: Some(own_cards::problems_card(&problems, loaded_settings)),
            ..Cards::default()
        });
        let problem_texts: Vec<_> =
            problems.iter().map(|p| loaded_settings.language.describe_problem(p)).collect();
        let spoken_text =
            format!("{}: {}", loaded_settings.language.t("config_problems", &[]), problem_texts.join(". "));
        tab.show_problems(problems.len(), &spoken_text);
        TabBox {
            name: PROBLEMS_PILL.into(),
            stays_on_bar: true,
            is_centered: false,
            cards_open_towards: None,
            is_left_out_of_captures: false,
            tabs: vec![tab],
        }
    }

    /// Updates a tab and its cards with what its pill shows. What the pill shows on this screen goes before
    /// what it shows on every screen.
    fn update_tab(&self, tab: &Tab, screen: &str) {
        let hub = self.hub.borrow();
        let Some((unit, state)) = hub.find_unit(&tab.pill, &tab.instance) else {
            // The pill can't be run. The ⚠ box says why.
            return tab.show_view(None, None);
        };
        let (views_by_unit, loaded_settings) = (self.views_by_unit.borrow(), self.loaded_settings.borrow());
        let views = views_by_unit.get(unit);
        let find_view = |part: Part| {
            let view_on = |screen: Option<&str>| {
                let place = Place {
                    instance: tab.instance.clone(),
                    screen: screen.map(Into::into),
                    tab: tab.id.clone(),
                };
                views?.by_place.get(&(place, part))
            };
            view_on(Some(screen)).or_else(|| view_on(None))
        };
        let view = find_view(Part::Tab);
        let opens_as = hub.setting(&tab.pill, &tab.instance, "opensAs").and_then(Json::as_str);
        let mut cards = Cards {
            peek: find_view(Part::Peek).cloned(),
            full: find_view(Part::Full).cloned(),
            opens_as: match opens_as {
                Some("card") => Some(Style::Card),
                Some("panel") => Some(Style::Panel),
                _ => None,
            },
        };
        let name = view.map(|v| v.title.as_str()).filter(|n| !n.is_empty()).unwrap_or(&tab.pill);
        let translate = |key: &str, placeholder: &'static str| {
            loaded_settings.language.t(key, &[(placeholder, TextValue::from(name))])
        };
        match state {
            PillState::WaitingToRestart | PillState::Stopped => {
                let stopped_text = translate("stopped", "type");
                tab.show_not_running(&stopped_text);
                cards = Cards {
                    peek: Some(own_cards::stopped_card(
                        &stopped_text,
                        &hub.error_lines(unit),
                        &loaded_settings,
                    )),
                    ..Cards::default()
                };
            }
            PillState::Silent if view.is_none() => tab.show_not_running(&translate("not_answering", "type")),
            PillState::Silent => tab.show_view(view, Some(&translate("not_answering", "type"))),
            PillState::Running | PillState::Finished => match views.and_then(|v| v.refusal_reason.as_deref())
            {
                Some(refusal_reason) if view.is_none() => {
                    let values =
                        [("pill", TextValue::from(name)), ("error", TextValue::from(refusal_reason))];
                    tab.show_not_running(&loaded_settings.language.t("problem.pill_not_made", &values));
                }
                _ => tab.show_view(view, None),
            },
        }
        tab.set_cards(cards);
    }

    /// Updates a pill's tabs on every bar.
    fn update_pill_tabs(&self, unit: &str) {
        for ((screen, _), window) in self.bar_windows.borrow().iter() {
            window.bar.for_each_tab(|tab| {
                let is_from_unit =
                    self.hub.borrow().find_unit(&tab.pill, &tab.instance).is_some_and(|(u, _)| u == unit);
                if is_from_unit {
                    self.update_tab(tab, screen);
                    window.bar.refresh_cards(tab);
                }
            });
        }
    }

    fn handle_messages(self: &Rc<Self>, messages: Vec<PillOutput>) {
        let mut changed_units = Vec::new();
        for received in messages {
            if !self.hub.borrow().is_current_run(&received) {
                continue;
            }
            if let PillEvent::PingAnswered(request) = received.event {
                if self.hub.borrow_mut().handle_answer(&received.unit, request)
                    && !changed_units.contains(&received.unit)
                {
                    changed_units.push(received.unit);
                }
                continue;
            }
            // The pill has never had this entry, or it was removed in the meantime.
            if let PillEvent::ViewShown(place, ..) | PillEvent::PlaceHidden(place) = &received.event
                && !self.hub.borrow().has_instance(&received.unit, &place.instance)
            {
                log::info!("{}: \"{}\" isn't one of its instances", received.unit, place.instance);
                continue;
            }
            let is_new_run = self
                .views_by_unit
                .borrow()
                .get(&received.unit)
                .is_none_or(|views| views.run_number != received.run_number);
            if is_new_run {
                // The pill was started again. What it showed before has stayed on the bar until now.
                self.forget_pill(&received.unit);
                let views = PillViews { run_number: received.run_number, ..PillViews::default() };
                self.views_by_unit.borrow_mut().insert(received.unit.clone(), views);
            }
            if let PillEvent::MessageSent(message) = received.event {
                // Draw what the pill sent before this message, so that the card opens with the newest
                // content, and so that the keyboard focus doesn't move after the announcement. A screen reader
                // would stop talking.
                if let FromPill::Open { .. } | FromPill::Announce { .. } = *message
                    && let Some(index) = changed_units.iter().position(|unit| *unit == received.unit)
                {
                    self.update_pill_tabs(&changed_units.remove(index));
                }
                self.handle_message(&received.unit, *message);
                continue;
            }
            let mut views_by_unit = self.views_by_unit.borrow_mut();
            let Some(views) = views_by_unit.get_mut(&received.unit) else { continue };
            match received.event {
                PillEvent::ViewShown(place, part, view) => {
                    if part == Part::Tab {
                        views.refusal_reason = None;
                    }
                    views.by_place.insert((place, part), *view);
                }
                PillEvent::PingAnswered(_) | PillEvent::MessageSent(_) => continue,
                PillEvent::PlaceHidden(place) => {
                    views.refusal_reason = None;
                    views.by_place.retain(|(view_place, _), _| *view_place != place);
                }
                PillEvent::Refused(reason) => views.refusal_reason = Some(reason),
            }
            if !changed_units.contains(&received.unit) {
                changed_units.push(received.unit);
            }
        }
        changed_units.iter().for_each(|unit| self.update_pill_tabs(unit));
    }
}

fn more_box(bar: &Bar, theme: &Rc<Theme>, loaded_settings: &LoadedSettings) -> TabBox {
    let tab = Tab::new(MORE_PILL, MORE_PILL, false, tab_look(bar, theme, true), |_| {});
    tab.show_more_button(&loaded_settings.language.t("more", &[]));
    TabBox {
        name: MORE_PILL.into(),
        stays_on_bar: true,
        is_centered: false,
        cards_open_towards: None,
        is_left_out_of_captures: false,
        tabs: vec![tab],
    }
}

/// Reads in which order the tabs give way when there is too little room, and warns about steps that are wrong.
fn read_give_way_steps(settings: &Object) -> Vec<String> {
    let steps = settings.get("giveWay").and_then(Json::as_array).into_iter().flatten();
    let steps: Vec<String> = steps.filter_map(|step| step.as_str().map(Into::into)).collect();
    for wrong_step in give_way::read_steps(&[], &steps, true).1 {
        log::warn!("config: \"giveWay\": \"{wrong_step}\" isn't \"shrink <pill>\" or \"move <name>\"");
    }
    steps
}

fn card_timings(loaded_settings: &LoadedSettings) -> CardTimings {
    CardTimings {
        open_delay: card_time(loaded_settings, "opens"),
        close_delay: card_time(loaded_settings, "closes"),
        fade_in: card_time(loaded_settings, "fadeIn"),
        fade_out: card_time(loaded_settings, "fadeOut"),
    }
}

/// Returns one of the `"cardTimes"` in the config, which are in milliseconds.
fn card_time(loaded_settings: &LoadedSettings, key: &str) -> Duration {
    let ms = loaded_settings.config.get("cardTimes", key).and_then(Json::as_f64).unwrap_or_default();
    Duration::from_millis(ms.clamp(0.0, 10_000.0) as u64)
}

fn tab_look(bar: &Bar, theme: &Rc<Theme>, text: bool) -> TabLook {
    let side = bar
        .edge
        .is_side()
        .then_some(SideRoom { characters: if bar.is_wide { 4 } else { 2 }, shows_text: text });
    TabLook { theme: theme.clone(), side, is_unfolded: false, text_color: None }
}

/// Runs a command line in a shell. It gets a scope of its own in systemd, so it goes on when the bar stops.
fn start_in_shell(line: &str) {
    start_program(&shell_command(line));
}

/// Returns the command that runs a line in a shell. By default, systemd would replace a `${…}` or `$$` in the
/// line, but those are for the shell.
fn shell_command(line: &str) -> [&str; 10] {
    let [scope, no_expansion] = ["--scope", "--expand-environment=no"];
    ["systemd-run", "--user", scope, no_expansion, "--quiet", "--collect", "--", "sh", "-c", line]
}

fn start_program(command: &[&str]) {
    let arguments: Vec<_> = command.iter().map(std::ffi::OsStr::new).collect();
    if let Err(e) = gio::Subprocess::newv(&arguments, gio::SubprocessFlags::STDOUT_SILENCE) {
        log::warn!("{} can't be started: {}", command.join(" "), e.message());
    }
}

/// Opens a file in the program that the user has chosen for it.
fn open_file(file: &Path) {
    let uri = gio::File::for_path(file).uri();
    if let Err(e) = gio::AppInfo::launch_default_for_uri(&uri, gio::AppLaunchContext::NONE) {
        log::warn!("{}: can't be opened: {e}", file.display());
    }
}

/// Returns how a pill's cards write times and percentages. `date_time` is the pill's `"dateTime"` setting.
fn text_formats(loaded_settings: &LoadedSettings, date_time: Option<&Json>) -> FormatSettings {
    let percent = loaded_settings.language.t("percent", &[("n", "{n}".into())]);
    FormatSettings {
        is_12_hour: shows_12_hour_clock(loaded_settings, date_time),
        percent_pattern: percent.into(),
    }
}

/// Whether a pill shows times with a 12-hour clock. The pill's own `"dateTime"` goes first, then the one in
/// the config, then what is usual in the language.
fn shows_12_hour_clock(loaded_settings: &LoadedSettings, pill_date_time: Option<&Json>) -> bool {
    let date_time_settings = [pill_date_time, loaded_settings.config.all_settings().get("dateTime")];
    let settings: Vec<_> = date_time_settings.into_iter().flatten().filter_map(Json::as_object).collect();
    clock::is_twelve_hour(&settings, &loaded_settings.language.locale)
}

/// Returns what every pill is told about the setup.
fn surroundings_from_settings(loaded_settings: &LoadedSettings) -> Surroundings {
    let config_object = |key: &str| -> Vec<_> {
        loaded_settings.config.all_settings().get(key).and_then(Json::as_object).into_iter().collect()
    };
    Surroundings {
        language: loaded_settings.language.code.clone(),
        locale: loaded_settings.language.locale.clone(),
        date_time: formats::complete_date_time(&config_object("dateTime"), &loaded_settings.language.locale),
        units: formats::complete_units(&config_object("units"), &loaded_settings.language.locale),
        theme: loaded_settings.theme.name.clone(),
        light: loaded_settings.theme.is_light,
        reduce_motion: loaded_settings.theme.reduce_motion,
        colors: loaded_settings.theme.colors_as_hex(),
        // Each pill gets its own keys later.
        keys: BTreeMap::new(),
        runs_in_background: false,
        screen_reader: false,
        mode: None,
    }
}

/// Saves a copy of the user's config if it works, for a start when the config is broken.
fn save_last_good_config(loaded_settings: &LoadedSettings) -> io::Result<()> {
    let Some(text) = loaded_settings.config_to_save() else { return Ok(()) };
    files::save(&loaded_settings.folders.last_good_config(), text)
}

/// Reads one of the bar's own files. Returns None if it is missing or can't be read as JSON.
fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}
