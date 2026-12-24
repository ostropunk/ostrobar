//! The heart of the bar: it reads the user's setup, opens a window for each bar, and fills the windows with
//! what the pills show.

use crate::{
    ask::{Asking, plain},
    captures::Captures,
    commands::{self, Answer, Given, OWN},
    elements::Says,
    hub::{Hub, LEAVES, Said, State, What},
    idle::Idle,
    indicator::{self, Indicator},
    large::Large,
    lens::{self, Lens},
    modes::{Go, Modes},
    nodes::{Look, Side},
    own,
    popups::{At, Popups},
    reader,
    screen_bar::{MORE, Manner, ScreenBar, Shared, TabBox, Times},
    style,
    tab::{Cards, Tab, Use},
    watch::Watch,
    window::{self, BarWindow},
};
use gtk::{gdk, gio, glib, prelude::*};
use gtk4 as gtk;
use ostrobar_compositor::{self as compositor, Change as Changed, Command, Compositor, LensDoes};
use ostrobar_core::{
    Object,
    about::{self, OnBar},
    card::Grow,
    clock, edit,
    entries::{self, Fix},
    folders::{self, Folders},
    formats, give,
    layout::{Bar, Edge, PillBox, own_settings},
    location::Which,
    manage::{self, Change},
    pills::{self, Instances},
    problem::{Problem, Say},
    setup::Setup,
    share::{Broker, Out, Outside},
    theme::Theme,
};
use ostrobar_protocol::{
    message::{
        BarMode, FromPill, Location, Parcel, Place, Popup, Receiver, Spot, Surroundings, ToPill, Value,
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
mod keys;
mod mode_commands;
mod places;
mod preview;
mod programs;
mod theming;
pub mod updated;
use automations::Automations;
use places::Task;
use theming::Theming;

/// How often, in seconds, every pill is asked whether it still answers. A pill is also asked each time it is
/// used.
const ASKED_EVERY: u32 = 60;
/// A pill that takes longer than `PATIENCE` to answer is shown as not answering. If it still hasn't answered
/// after `MORE_PATIENCE` on top of that, it is stopped and started again.
const PATIENCE: Duration = Duration::from_secs(5);
const MORE_PATIENCE: Duration = Duration::from_secs(10);
/// The pause between two redraws of what the pills show. However much the pills send, the bar draws no more
/// often than a screen can show.
const FRAME: Duration = Duration::from_millis(16);
/// How long a pill has to answer a command. After that, the command fails.
const ANSWERS: Duration = Duration::from_secs(10);
/// The name of the ⚠ box and its tab. It stays the same for compatibility: commands such as `ostrobar bar
/// navTo configCheck` use it.
const CHECK: &str = "configCheck";

pub struct App {
    app: gtk::Application,
    display: gdk::Display,
    css: gtk::CssProvider,
    setup: RefCell<Setup>,
    hub: RefCell<Hub>,
    /// The bars' windows, by screen and edge.
    windows: RefCell<HashMap<(String, Edge), BarWindow>>,
    /// The pills that should run, with the instances of each.
    wanted: RefCell<BTreeMap<String, Instances>>,
    /// The pills in `wanted` that aren't on a bar, and run only for their services.
    services: RefCell<BTreeSet<String>>,
    /// What each pill shows, by unit. See [`Said::unit`].
    tabs: RefCell<HashMap<String, Views>>,
    problems: RefCell<Vec<Problem>>,
    /// What the pills report as wrong with their settings, by pill and instance.
    wrong: RefCell<BTreeMap<(String, String), Vec<String>>>,
    /// Watches the files that the bar is made from.
    watch: RefCell<Watch>,
    /// Watches the bar's own program, to notice an update.
    own_program: RefCell<Watch>,
    shared: Rc<Shared>,
    modes: RefCell<Modes>,
    shortcuts: keys::Shortcuts,
    automations: RefCell<Automations>,
    /// Whether the bar follows the compositor's windows, which some modes and automations need. Once on, it
    /// stays on.
    follows: Cell<bool>,
    mode_changes: mode_commands::Changes,
    compositor: Option<Box<dyn Compositor>>,
    share: RefCell<Broker>,
    /// The timer for the next pill that takes too long to answer another pill.
    share_timer: RefCell<Option<glib::SourceId>>,
    /// The broker's `last` as it is in the file, so the file is written only when that has changed. None
    /// until it is first compared.
    share_written: RefCell<Option<BTreeMap<String, String>>>,
    asking: Asking,
    /// The commands that each pill takes from outside, by unit.
    commands: RefCell<BTreeMap<String, Vec<String>>>,
    /// The commands that wait for a pill's answer, by request number.
    calls: RefCell<HashMap<u64, (String, Answer)>>,
    /// The request number of the last command that was passed on to a pill.
    called: Cell<u64>,
    /// The pills that have said that they manage the bar.
    managers: RefCell<BTreeSet<String>>,
    /// The pills that need to know where the bar is, and what each was told last. The outer None means that
    /// the pill hasn't been told yet, the inner None that it was told that the place isn't known.
    told: RefCell<BTreeMap<String, Option<Option<Location>>>>,
    /// The places from the keyring. The outer None means that the place is being read, the inner None that it
    /// couldn't be read or isn't there.
    kept: RefCell<BTreeMap<Which, Option<Option<Location>>>>,
    /// The tasks for the user's places and the pills' secrets. They are done one at a time: the first in the
    /// queue is the one being done.
    tasks: RefCell<VecDeque<(Task, Answer)>>,
    /// How many reads and tasks are waiting for the keyring now.
    waiting: Cell<u32>,
    /// How many times a keyring has started since the bar did, and whether one is running now.
    keyring: Cell<(u32, bool)>,
    /// Whether the keyring was unlocked when the bar last looked.
    was_open: Cell<bool>,
    /// Whether the bar is about to look at the keyring again.
    looks_at_keyring: Cell<bool>,
    /// Whether the user's files are about to be read again.
    reading: Cell<bool>,
    /// Whether the bars are about to be drawn again in other colours.
    looking: Cell<bool>,
    /// When something was last used in a pill's card, by unit. Right after that, the pill may move the bar to
    /// another place, once.
    pressed: RefCell<HashMap<String, Instant>>,
    idle: Option<Idle>,
    indicator: RefCell<Option<Indicator>>,
    /// The few large characters that a pill shows on the screen, and the name of that pill.
    large: RefCell<Option<(String, Large)>>,
    captures: Captures,
    lens: Lens,
    /// The lens as it was when the pills that manage the bar were last told about it.
    lens_told: RefCell<Option<compositor::Lens>>,
    /// The pills' popups, by unit, instance and group.
    popups: RefCell<BTreeMap<(String, String, String), Held>>,
    /// Whether the user is away, which means that there has been no input for a while. Then nobody sees the
    /// bar.
    away: Cell<bool>,
    /// Whether a screen reader is running.
    reader: Cell<bool>,
    theming: Theming,
}

/// Returns how long there must be no input before the user counts as away. The setting `"awayAfter"` is in
/// minutes, and 0 means never.
fn away_after(setup: &Setup) -> Option<Duration> {
    let minutes = setup.config.data().get("awayAfter").and_then(Json::as_f64).unwrap_or_default();
    (minutes > 0.0).then(|| Duration::from_secs_f64(minutes.min(24.0 * 60.0) * 60.0))
}

/// A group of popups as the pill sent it, and the state the bar keeps for it.
struct Held {
    place: Place,
    spot: Option<Spot>,
    over: bool,
    /// Whether screenshots and recordings show the popups. With None, the user's setting decides.
    captured: Option<bool>,
    popups: Vec<Popup>,
    more: Option<Node>,
    /// The screen that the user was on when the last new popup came.
    screen: String,
    /// What a screen reader has already said: the id of each popup, and the text.
    told: Vec<(String, String)>,
    /// The window that shows the popups. It is None while they wait for an open card to close.
    window: Option<Popups>,
}

/// What a pill shows.
#[derive(Default)]
struct Views {
    /// The run of the pill's program that this comes from. See [`Said::run`].
    run: u64,
    at: HashMap<(Place, Part), View>,
    /// The ids of an entry's tabs, for an entry that has several. The key is the instance and the screen,
    /// where None means every screen.
    tabs: HashMap<(String, Option<String>), Vec<String>>,
    /// Why the last thing the pill sent couldn't be shown.
    refused: Option<String>,
}

impl App {
    pub fn start(app: &gtk::Application, folders: Folders) -> Option<Rc<Self>> {
        let display = gdk::Display::default()?;
        let css = gtk::CssProvider::new();
        gtk::style_context_add_provider_for_display(&display, &css, gtk::STYLE_PROVIDER_PRIORITY_USER);
        let (hub, said, ends) = Hub::new(folders.clone());
        let (leaves, left) = async_channel::unbounded();
        let this = Rc::new(Self {
            app: app.clone(),
            display,
            css,
            setup: RefCell::new(Setup::read(folders)),
            hub: RefCell::new(hub),
            windows: RefCell::default(),
            wanted: RefCell::default(),
            services: RefCell::default(),
            tabs: RefCell::default(),
            problems: RefCell::default(),
            wrong: RefCell::default(),
            watch: RefCell::default(),
            shared: Rc::new(Shared::new()),
            shortcuts: keys::Shortcuts::default(),
            modes: RefCell::default(),
            mode_changes: mode_commands::Changes::default(),
            automations: RefCell::default(),
            follows: Cell::new(false),
            compositor: compositor::current(),
            share: RefCell::default(),
            share_timer: RefCell::default(),
            share_written: RefCell::default(),
            asking: Asking::default(),
            own_program: RefCell::default(),
            commands: RefCell::default(),
            calls: RefCell::default(),
            called: Cell::new(0),
            managers: RefCell::default(),
            told: RefCell::default(),
            kept: RefCell::default(),
            tasks: RefCell::default(),
            waiting: Cell::new(0),
            keyring: Cell::new((0, true)),
            was_open: Cell::new(false),
            looks_at_keyring: Cell::new(false),
            reading: Cell::new(false),
            looking: Cell::default(),
            pressed: RefCell::default(),
            indicator: RefCell::default(),
            large: RefCell::default(),
            captures: Captures::default(),
            lens: Lens::default(),
            lens_told: RefCell::default(),
            popups: RefCell::default(),
            idle: Idle::new(leaves),
            away: Cell::new(false),
            reader: Cell::new(false),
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
        if let Some(known) = updated::handed_over() {
            this.take_over(&known);
        }
        this.follow_its_own_program();
        this.follow_the_keyring();
        this.hear_the_pills(said);
        this.hear_of_ends(ends);
        this.follow_the_user(left);
        this.follow_the_compositor();
        this.popups_follow_cards();
        this.ask_now_and_then();
        this.follow_screens();
        this.share.borrow_mut().last =
            read_json(&this.setup.borrow().folders.share_last()).unwrap_or_default();
        this.serve_commands();
        this.drop_old_choices();
        this.setup_read();
        this.start_automations();
        Some(this)
    }

    /// Listens to what the pills send.
    fn hear_the_pills(self: &Rc<Self>, said: async_channel::Receiver<Said>) {
        glib::spawn_future_local({
            let this = self.clone();
            async move {
                while let Ok(first) = said.recv().await {
                    // Take everything that is waiting at once, so that only the newest version of each tab is
                    // drawn.
                    let mut all = vec![first];
                    while let Ok(next) = said.try_recv() {
                        all.push(next);
                    }
                    this.heard(all);
                    glib::timeout_future(FRAME).await;
                }
            }
        });
    }

    /// Listens for pills whose program has ended, and starts them again after a pause if they may be.
    fn hear_of_ends(self: &Rc<Self>, ends: async_channel::Receiver<(u64, ExitStatus)>) {
        glib::spawn_future_local({
            let this = self.clone();
            async move {
                while let Ok((run, status)) = ends.recv().await {
                    let ended = this.hub.borrow_mut().ended(run, status);
                    let Some(ended) = ended else { continue };
                    this.forget(&ended.unit);
                    this.redraw(&ended.unit);
                    if let Some(pause) = ended.again {
                        let this = this.clone();
                        glib::timeout_add_local_once(pause, move || {
                            this.hub.borrow_mut().again(&ended.unit);
                            this.redraw(&ended.unit);
                        });
                    }
                }
            }
        });
    }

    /// Follows whether the user is away, and whether a screen reader is running.
    fn follow_the_user(self: &Rc<Self>, left: async_channel::Receiver<bool>) {
        glib::spawn_future_local({
            let this = self.clone();
            async move {
                while let Ok(away) = left.recv().await {
                    this.away.set(away);
                    this.tell_who_is_seen();
                }
            }
        });
        reader::follow({
            let this = Rc::downgrade(self);
            move |runs| {
                if let Some(this) = this.upgrade() {
                    this.reader.set(runs);
                    this.tell_surroundings();
                }
            }
        });
    }

    /// Loads the bar's plugins for the compositor. Gives the compositor the bar's keys, what captures leave out
    /// and how the lens looks, again each time it has reloaded its config.
    fn follow_the_compositor(self: &Rc<Self>) {
        if !window::guest() {
            lens::ready_plugins(self.setup.borrow().folders.plugin_script());
        }
        let (reloaded, reloads) = async_channel::unbounded();
        self.lens.start({
            let reloaded = reloaded.clone();
            move || _ = reloaded.send_blocking(Changed::Lens)
        });
        compositor::on_reload_or_lens(move |change| _ = reloaded.send_blocking(change));
        glib::spawn_future_local({
            let this = self.clone();
            async move {
                while let Ok(change) = reloads.recv().await {
                    if change == Changed::Reloaded {
                        this.shortcuts_soon();
                        this.set_captures(true);
                    }
                    this.lens.set(&this.setup.borrow(), change == Changed::Reloaded);
                    let lens = this.lens_now();
                    if this.lens_told.replace(lens.clone()) != lens {
                        this.tell_managers();
                    }
                }
            }
        });
    }

    /// Updates the popups each time a card opens or closes, because the two can be in each other's way.
    fn popups_follow_cards(self: &Rc<Self>) {
        self.shared.connect_open({
            let this = Rc::downgrade(self);
            move || {
                if let Some(this) = this.upgrade() {
                    this.show_popups();
                }
            }
        });
    }

    fn ask_now_and_then(self: &Rc<Self>) {
        glib::timeout_add_seconds_local(ASKED_EVERY, {
            let this = Rc::downgrade(self);
            move || {
                let Some(this) = this.upgrade() else { return glib::ControlFlow::Break };
                this.ask(None);
                glib::ControlFlow::Continue
            }
        });
    }

    /// Builds the bars again when a screen is connected or removed, or when its name or size changes.
    fn follow_screens(self: &Rc<Self>) {
        let again: Rc<dyn Fn()> = Rc::new({
            let this = Rc::downgrade(self);
            move || {
                let this = this.clone();
                glib::idle_add_local_once(move || {
                    if let Some(this) = this.upgrade() {
                        this.rebuild();
                    }
                });
            }
        });
        let monitors = self.display.monitors();
        // A new screen gets its name only after it has appeared in the list, so its name is followed too.
        let follow = {
            let again = again.clone();
            move |monitors: &gio::ListModel, at: u32, count: u32| {
                for monitor in
                    (at..at + count).filter_map(|i| monitors.item(i).and_downcast::<gdk::Monitor>())
                {
                    let (named, sized) = (again.clone(), again.clone());
                    monitor.connect_connector_notify(move |_| named());
                    monitor.connect_geometry_notify(move |_| sized());
                }
            }
        };
        follow(&monitors, 0, monitors.n_items());
        monitors.connect_items_changed(move |monitors, at, _, added| {
            follow(monitors, at, added);
            again();
        });
    }

    /// Takes the commands that the user gives with `ostrobar <command>`.
    fn serve_commands(self: &Rc<Self>) {
        if let Some(bus) = self.app.dbus_connection() {
            let this = Rc::downgrade(self);
            let heard = move |words: Vec<String>, answer: Answer| match this.upgrade() {
                Some(this) => this.command(&words, answer),
                None => answer(Err("the bar is closing".into())),
            };
            if let Err(e) = commands::serve(&bus, heard) {
                log::warn!("no commands from outside: {e}");
            }
        }
    }

    /// Updates everything that depends on the user's files. It is called each time they have been read.
    fn setup_read(self: &Rc<Self>) {
        {
            let setup = self.setup.borrow();
            if let Err(e) = keep(&setup) {
                log::warn!("the config can't be kept for a start with a broken one: {e}");
            }
            self.css.load_from_string(&style::css(&setup.theme));
            self.modes.borrow_mut().read(setup.config.data());
        }
        self.follow_windows();
        self.mode_commands_soon();
        self.rebuild();
        self.locate();
        self.set_captures(false);
        self.lens.set(&self.setup.borrow(), false);
        if let Some(idle) = &self.idle {
            idle.set(away_after(&self.setup.borrow()));
        }
        self.automations_soon();
        self.tell_managers();
        self.theme_apps_soon();
        self.shortcuts_soon();
    }

    /// Tells the pills that manage the bar that something they know about it has changed.
    fn tell_managers(&self) {
        for pill in self.managers.borrow().iter() {
            self.hub.borrow().tell(pill, ToPill::Changed);
        }
    }

    /// Watches every file that the bar is made from: those of the user's setup and those of the pills.
    fn follow(self: &Rc<Self>, setup: &Setup) {
        let changed: Rc<dyn Fn()> = Rc::new({
            let this = Rc::downgrade(self);
            move || {
                if let Some(this) = this.upgrade() {
                    this.read_setup();
                    this.setup_read();
                }
            }
        });
        let mut files = setup.files();
        files.extend(self.wanted.borrow().keys().flat_map(|p| pills::Found::files(&setup.folders, p)));
        self.watch.borrow_mut().set(files, &changed);
    }

    // ── modes ──

    /// Starts to follow the compositor's windows as soon as a mode or an automation needs them. It then goes
    /// on for as long as the bar runs.
    fn follow_windows(self: &Rc<Self>) {
        let needed = self.modes.borrow().need_windows() || self.automations_need_windows();
        if self.follows.get() || !needed {
            return;
        }
        let (changed, changes) = async_channel::bounded(1);
        // If the channel is full, a change is already waiting to be looked at, so this one can be dropped.
        let Some(watch) = compositor::Watch::start(move || _ = changed.try_send(())) else { return };
        self.follows.set(true);
        let this = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            while changes.recv().await.is_ok() {
                let (Some(this), Some(state)) = (this.upgrade(), watch.take()) else { continue };
                let mut to = None;
                this.in_mode(|modes| to = modes.take(state));
                if let Some(window) = to {
                    this.go_to(&window);
                }
                if this.automations_need_windows() {
                    this.automations_soon();
                }
            }
        });
    }

    /// Runs `then` on the modes. If that turns another mode on or off, the bars are built again.
    fn in_mode<T>(self: &Rc<Self>, then: impl FnOnce(&mut Modes) -> T) -> T {
        let name = || self.modes.borrow().name().map(str::to_owned);
        let before = name();
        let given = then(&mut self.modes.borrow_mut());
        let now = name();
        if now != before {
            log::info!("the mode: {}", now.as_deref().unwrap_or("none"));
            self.rebuild();
            self.mode_commands_soon();
        }
        given
    }

    fn mode(self: &Rc<Self>, what: &str, name: Option<&str>) -> Given {
        match what {
            "set" => self.in_mode(|modes| modes.set(name.unwrap_or("auto")))?,
            "toggle" => match self.in_mode(|modes| modes.toggle(name))? {
                Go::Nowhere => {}
                Go::To(window) => self.go_to(&window),
                Go::Start(line) => start(&line),
            },
            _ => {}
        }
        Ok(self.modes.borrow().said())
    }

    fn go_to(&self, window: &str) {
        let sent = self.compositor.as_ref().map(|c| c.send(Command::FocusWindow(window)));
        if let Some(Err(e)) = sent {
            log::warn!("a mode's window can't be gone to: {e}");
        }
    }

    /// Returns the bars of a screen, as the config or the current mode has them.
    fn bars(&self, setup: &Setup, screen: &str) -> Vec<Bar> {
        let modes = self.modes.borrow();
        setup.config.bars_over(screen, modes.now().and_then(|mode| mode.get("bar")))
    }

    // ── commands from outside ──

    fn command(self: &Rc<Self>, words: &[String], answer: Answer) {
        let words: Vec<_> = words.iter().map(String::as_str).collect();
        let given = match words[..] {
            ["bar", "nav"] => {
                self.nav();
                Ok(String::new())
            }
            ["bar", "navTo", pill] => {
                let there = self.screen_bars().iter().any(|bar| bar.nav_onto(pill));
                if there { Ok(String::new()) } else { Err(format!("no pill \"{pill}\" on the bar")) }
            }
            ["bar", "pills"] => Ok(self.pills()),
            ["bar", "restart"] => {
                self.give_way(false);
                Ok(String::new())
            }
            ["config", "problems"] => Ok(self.problems_said()),
            ["config", "open"] => {
                open_file(self.setup.borrow().config.path());
                Ok(String::new())
            }
            ["automations", what @ ("now" | "pause" | "pauseState")] => self.automations_told(what, None),
            ["automations", what @ "setPause", on @ ("true" | "false")] => {
                self.automations_told(what, Some(on == "true"))
            }
            ["mode", what @ "get"] => self.mode(what, None),
            ["mode", what @ ("set" | "toggle"), name] => self.mode(what, Some(name)),
            ["mode", what @ "toggle"] => self.mode(what, None),
            ["lens", "state"] => {
                let state = self.lens_now().map_or("none", |lens| if lens.on { "on" } else { "off" });
                Ok(state.into())
            }
            ["lens", what @ ("on" | "off" | "toggle" | "in" | "out")] => self.tell_lens(what),
            ["theme", what @ ("get" | "light" | "dark" | "toggle")] => self.change(
                |setup| match what {
                    "get" => Ok(()),
                    "toggle" => setup.wear_light(!setup.theme.light),
                    light => setup.wear_light(light == "light"),
                },
                |setup| setup.theme.name.clone(),
            ),
            ["theme", "set", name] => self.change(|setup| setup.wear(name), |setup| setup.theme.name.clone()),
            ["lang", "get"] => Ok(self.setup.borrow().language.code.clone()),
            ["lang", "set", code] => {
                self.change(|setup| setup.speak(code), |setup| setup.language.code.clone())
            }
            ["location", ref what @ ..] if !what.is_empty() => match Task::of(what) {
                Some(task) => return self.place(task, answer),
                None => Err(format!("that isn't one of:\n{}", self.all_commands(Some("location")))),
            },
            ["share", "catalog"] => Ok(self.catalog()),
            ["share", "send", kind, data, ref label @ ..] if label.len() < 2 => {
                let label = label.first().copied().unwrap_or_default().into();
                self.outside(Parcel { kind: kind.into(), data: data.into(), label, key: None })
            }
            [pill, command, ref args @ ..] if self.takes(pill, command) => {
                return self.call(pill, command, args, answer);
            }
            [] | ["commands"] => Ok(self.all_commands(None)),
            [target, ref rest @ ..] => match self.all_commands(Some(target)) {
                all if all.is_empty() => {
                    Err(format!("no \"{target}\" (ostrobar commands lists what there is)"))
                }
                all if rest.is_empty() => Ok(all),
                all => Err(format!("that isn't one of:\n{all}")),
            },
        };
        answer(given);
    }

    /// Changes something that holds until the config changes, such as the theme, and saves it for the next
    /// start. Returns what `now` says after the change.
    fn change(
        self: &Rc<Self>,
        change: impl FnOnce(&mut Setup) -> Result<(), String>,
        now: impl FnOnce(&Setup) -> String,
    ) -> Given {
        let before = self.setup.borrow().now();
        change(&mut self.setup.borrow_mut())?;
        let after = self.setup.borrow().now();
        if after != before {
            self.keep_now();
            self.setup_read();
        }
        Ok(now(&self.setup.borrow()))
    }

    fn takes(&self, pill: &str, command: &str) -> bool {
        self.commands.borrow().get(pill).is_some_and(|all| all.iter().any(|c| c == command))
    }

    /// Passes a command on to the pill that it is for. The pill has [`ANSWERS`] to answer it.
    fn call(self: &Rc<Self>, pill: &str, command: &str, args: &[&str], answer: Answer) {
        let request = self.called.get() + 1;
        self.called.set(request);
        self.calls.borrow_mut().insert(request, (pill.into(), answer));
        let args = args.iter().map(|a| (*a).to_owned()).collect();
        self.hub.borrow().tell(pill, ToPill::Call { request, command: command.into(), args });
        let this = Rc::downgrade(self);
        glib::timeout_add_local_once(ANSWERS, move || {
            if let Some(this) = this.upgrade() {
                this.called_back(request, Err("it didn't answer".into()));
            }
        });
    }

    fn called_back(&self, request: u64, given: Given) {
        let call = self.calls.borrow_mut().remove(&request);
        if let Some((_, answer)) = call {
            answer(given);
        }
    }

    /// Lists the commands that can be given, one on each line. With `of`, only those of that pill or part of
    /// the bar.
    fn all_commands(&self, of: Option<&str>) -> String {
        let own = OWN.iter().map(|(target, function, args)| (*target, format!("{target} {function} {args}")));
        let commands = self.commands.borrow();
        let pills =
            commands.iter().flat_map(|(p, all)| all.iter().map(move |c| (p.as_str(), format!("{p} {c}"))));
        let all = own.chain(pills).filter(|(target, _)| of.is_none_or(|of| of == *target));
        all.map(|(_, line)| line.trim_end().to_owned()).collect::<Vec<_>>().join("\n")
    }

    /// Returns every tab on every screen as JSON.
    fn pills(&self) -> String {
        let mut all = Vec::new();
        for ((screen, edge), window) in self.windows.borrow().iter() {
            for (tab, at, open) in window.bar.all() {
                let cards = tab.cards();
                all.push(json!({
                    "screen": screen, "edge": edge.name(), "pill": tab.pill, "instance": tab.instance, "tab": tab.id,
                    "x": at.x, "y": at.y, "width": at.w, "height": at.h,
                    "opens": cards.view(Part::Full).is_some(), "open": open,
                }));
            }
        }
        Json::Array(all).to_string()
    }

    fn problems_said(&self) -> String {
        let (problems, setup) = (self.problems.borrow(), self.setup.borrow());
        if problems.is_empty() {
            "none".into()
        } else {
            problems.iter().map(|p| setup.language.problem_at(p)).collect::<Vec<_>>().join("\n")
        }
    }

    // ── what pills say to the bar and each other ──

    fn says(self: &Rc<Self>, pill: &str, message: FromPill) {
        match message {
            FromPill::Hello { commands, receivers, manages, needs, .. } => {
                self.needs(pill, &needs);
                if manages {
                    log::info!("{pill}: manages the bar");
                    self.managers.borrow_mut().insert(pill.into());
                }
                // The list of problems is made again because the pill may have been started again, and because
                // the button that opens a pill's settings is there only while a pill manages the bar.
                if self.find_problems(&self.setup.borrow()) {
                    self.rows_again();
                }
                for wrong in self.share.borrow_mut().registered(pill, receivers) {
                    log::warn!("{pill}: {wrong}");
                }
                self.automations_soon();
                let own = |c: &String| !OWN.iter().any(|(target, name, _)| *target == pill && name == c);
                self.commands.borrow_mut().insert(pill.into(), commands.into_iter().filter(own).collect());
            }
            FromPill::Reply { request, ok, text } => {
                // Only the pill that was asked may answer.
                if self.calls.borrow().get(&request).is_some_and(|(whose, _)| whose == pill) {
                    self.called_back(request, if ok { Ok(text) } else { Err(text) });
                }
            }
            FromPill::Open { place, part: part @ (Part::Peek | Part::Full) } => {
                let bars = self.screen_bars_of(place.screen.as_deref());
                if !bars.iter().any(|bar| bar.open_for(pill, &place, part)) {
                    log::info!("{pill}: has no card to open there");
                }
            }
            FromPill::Indicate { icon, level, text, off } => {
                self.indicate(&indicator::node(icon, level, text, off));
            }
            FromPill::Large { text, spoken } => self.show_large(pill, &text, &spoken),
            FromPill::Popups { place, group, spot, over, captured, popups, more } => {
                let key = (pill.to_owned(), place.instance.clone(), group);
                let here = self.compositor.as_ref().and_then(|c| c.focused_screen()).unwrap_or_default();
                let mut all = self.popups.borrow_mut();
                let before = all.remove(&key);
                if popups.is_empty() || !self.hub.borrow().has(pill, &place.instance) {
                    return;
                }
                let known = |id: &String| before.iter().flat_map(|b| &b.popups).any(|one| one.id == *id);
                let new = popups.iter().any(|one| !known(&one.id));
                let (screen, told, window) = before.map(|b| (b.screen, b.told, b.window)).unwrap_or_default();
                let moves = new && screen != here;
                let (screen, window) = if moves { (here, None) } else { (screen, window) };
                all.insert(key, Held { place, spot, over, captured, popups, more, screen, told, window });
                drop(all);
                self.set_captures(false);
                self.show_popups();
            }
            FromPill::Announce { place, text } => {
                let bars = self.screen_bars_of(place.screen.as_deref());
                bars.iter().for_each(|bar| bar.announce_for(pill, &place, &text));
            }
            FromPill::Close { place, away } => {
                let bars = if place.screen.is_some() {
                    self.screen_bars_of(place.screen.as_deref())
                } else {
                    self.screen_bars()
                };
                bars.iter().for_each(|bar| bar.close_for(pill, &place, away));
            }
            FromPill::Tabs { place, tabs } => self.tabs_said(pill, place, tabs),
            FromPill::Wrong { instance, says } => {
                self.wrong.borrow_mut().insert((pill.into(), instance), says);
                if self.find_problems(&self.setup.borrow()) {
                    self.rows_again();
                }
            }
            FromPill::Manage { request, command, data } => self.manage_said(pill, request, &command, &data),
            FromPill::Set { instance, setting, value } => {
                if let Err(why) = self.keep_setting(pill, &instance, &setting, value) {
                    log::warn!("{pill}: \"{setting}\" can't be kept: {why}");
                }
            }
            FromPill::Keep { request, instance, setting, value } => {
                let task = Task::Keep { pill: pill.into(), instance, setting, value };
                self.keep(pill, request, task);
            }
            FromPill::Move { request, location } => self.moves(pill, request, &location),
            message => {
                let out = self.share.borrow_mut().heard(pill, message, Instant::now());
                self.pass(out);
            }
        }
    }

    /// Takes the list of tabs that an entry has now, and forgets what was shown in the tabs that are gone.
    fn tabs_said(self: &Rc<Self>, pill: &str, place: Place, tabs: Vec<String>) {
        let changed = {
            let mut all = self.tabs.borrow_mut();
            let Some(views) = all.get_mut(pill) else { return };
            let its = |at: &Place| at.instance == place.instance && at.screen == place.screen;
            views.at.retain(|(at, _), _| !its(at) || at.tab.as_ref().is_none_or(|id| tabs.contains(id)));
            views.tabs.insert((place.instance, place.screen), tabs.clone()) != Some(tabs)
        };
        if changed {
            self.rows_again();
        }
    }

    // ── the pills that manage the bar ──

    fn manage_said(self: &Rc<Self>, pill: &str, request: u64, command: &str, data: &Json) {
        let (this, whose) = (Rc::downgrade(self), pill.to_owned());
        let answer = move |result| {
            if let Some(this) = this.upgrade() {
                this.hub.borrow().tell(&whose, ToPill::Managed { request, result });
            }
        };
        let manages = self.managers.borrow().contains(pill);
        match Task::managed(command, data) {
            // The task may have to wait until the user has unlocked the keyring, so its answer comes later.
            Some(task) if manages => {
                self.place(task, Box::new(move |given| answer(given.map(Json::String))));
            }
            _ if command == "apps" && manages => self.tell_apps(answer),
            _ if command == "setUp" && manages => self.tell_set_up(answer),
            _ => answer(self.managed(pill, command, data)),
        }
    }

    /// Does what a pill that manages the bar asks for: returns something, or changes something.
    fn managed(self: &Rc<Self>, pill: &str, command: &str, data: &Json) -> Result<Json, String> {
        if !self.managers.borrow().contains(pill) {
            return Err("it hasn't said that it manages the bar (hello's \"manages\")".into());
        }
        match command {
            "get" => {
                let mut what: Vec<String> =
                    serde_json::from_value(data.clone()).map_err(|_| "a list of what to get")?;
                // The rest is known from the setup alone.
                let mut takes = |name: &str| {
                    let all = what.len();
                    what.retain(|one| one != name);
                    what.len() < all
                };
                let [keys, lens, automations] = ["keys", "lens", automations::WHO].map(&mut takes);
                let mut got = manage::get(&self.setup.borrow(), &self.on_bar(), &what)?;
                if keys {
                    got["keys"] = self.keys_for_managers();
                }
                if lens {
                    got["lens"] = json!(self.lens_now());
                }
                if automations {
                    got[automations::WHO] = self.automations_for_managers();
                }
                if let Some(wallpaper) = got.get_mut("wallpaper") {
                    wallpaper["now"] = self.automations.borrow().wallpaper().unwrap_or_default().into();
                }
                Ok(got)
            }
            "set" => {
                let Change { key, member, value } =
                    manage::change(&self.setup.borrow(), &self.on_bar(), data)?;
                self.change_config(|text| match &member {
                    Some(member) => {
                        let one = [(member.clone(), value.clone().unwrap_or_default())].into_iter().collect();
                        edit::members(text, &key, &one)
                    }
                    None => edit::value(text, &key, value.as_ref()),
                })?;
                if key == "keyboardVim" {
                    self.set_vim(value == Some(Json::Bool(true)))?;
                }
                // A theme or a language that was chosen with a command gives way to the one that is chosen
                // here.
                self.setup.borrow_mut().no_longer(&key);
                self.keep_now();
                self.read_soon();
                Ok(Json::Null)
            }
            "setKeys" => self.set_keys(data),
            "lens" => self.tell_lens(data.as_str().unwrap_or_default()).map(|_| Json::Null),
            "preview" => self.preview(data),
            "saveTheme" => self.save_theme(data),
            "setPill" => {
                let said = |key: &str| data.get(key).and_then(Json::as_str).unwrap_or_default();
                let on_bar = self.on_bar();
                let its = on_bar.iter().find(|p| p.pill == said("pill") && p.instance == said("instance"));
                let its = its.ok_or_else(|| format!("no \"{}\" on the bar", said("instance")))?;
                let value = data.get("value").filter(|v| !v.is_null());
                let change = about::change(&self.setup.borrow().folders, its, said("key"), value)?;
                self.change_entry(&its.pill, &its.own, &change)?;
                self.drop_secrets(its, &change);
                Ok(Json::Null)
            }
            "placePill" => self.place_entry(data).map(|()| Json::Null),
            "setService" => {
                let (all, extras) = manage::service(&self.setup.borrow(), &self.on_bar(), data)?;
                self.change_config(|text| {
                    let text = edit::value(text, "services", all.as_ref())?;
                    if extras.is_empty() { Some(text) } else { edit::members(&text, "extras", &extras) }
                })?;
                Ok(Json::Null)
            }
            "open" if data == "config" || data == "privacy" => {
                let setup = self.setup.borrow();
                open_file(&if data == "config" {
                    setup.config.path().into()
                } else {
                    setup.folders.privacy()
                });
                Ok(Json::Null)
            }
            _ => Err(format!("there's no \"{command}\" like that")),
        }
    }

    /// Moves a pill's entry to another row, removes it from the config, or adds a new one.
    ///
    /// The settings that the pill sends as the entry's `own` must still match the config. An instance's name
    /// depends on the order of the entries, which may have changed since the pill read them.
    fn place_entry(self: &Rc<Self>, data: &Json) -> Result<(), String> {
        let said = |key: &str| data.get(key).and_then(Json::as_str);
        let pill = said("pill").ok_or("which pill?")?;
        let own = data.get("own").and_then(Json::as_object).cloned().unwrap_or_default();
        let was = match said("instance") {
            Some(instance) => {
                let on_bar = self.on_bar();
                let its = on_bar.iter().find(|p| p.pill == pill && p.instance == instance);
                let its = its.filter(|its| own.iter().all(|(key, value)| its.own.get(key) == Some(value)));
                Some(own_settings(&its.ok_or_else(|| format!("no \"{instance}\" like that on the bar"))?.own))
            }
            None => None,
        };
        let row: Option<Vec<_>> = said("row").map(|row| row.split('/').collect());
        let (defaults, now) = {
            let setup = self.setup.borrow();
            (folders::read(&setup.folders.default_config()).ok().flatten(), setup.config.data().clone())
        };
        self.change_config(|text| {
            let (text, entry) = match &was {
                Some(was) => edit::remove_entry(text, pill, was, said("from"))?,
                None if own.is_empty() => (text.to_owned(), json!(pill)),
                None => (text.to_owned(), json!({ pill: own })),
            };
            match &row {
                Some(row) => edit::add_entry(&text, &defaults.unwrap_or_default(), &now, row, &entry),
                None => Some(text),
            }
        })
    }

    /// Returns the pills on the bars, with each entry once, and the pills that run only for their services.
    fn on_bar(&self) -> Vec<OnBar> {
        let (wanted, tabs, hub) = (self.wanted.borrow(), self.tabs.borrow(), self.hub.borrow());
        let (windows, told, services) = (self.windows.borrow(), self.told.borrow(), self.services.borrow());
        let one = |pill: &String, instance: &String, own: &Object| {
            let views = hub.unit(pill, instance).and_then(|(unit, _)| tabs.get(unit));
            let opens = |(place, part): &(Place, Part)| place.instance == *instance && *part != Part::Tab;
            let mut on_side = false;
            for (_, window) in windows.iter().filter(|((_, edge), _)| edge.is_side()) {
                window.bar.for_tabs(|tab| on_side |= tab.pill == *pill && tab.instance == *instance);
            }
            OnBar {
                pill: pill.clone(),
                instance: instance.clone(),
                own: own.clone(),
                told: told.contains_key(pill),
                opens: !services.contains(pill) && views.is_some_and(|v| v.at.keys().any(opens)),
                only_service: services.contains(pill),
                on_side,
            }
        };
        wanted.iter().flat_map(|(pill, all)| all.iter().map(move |(i, own)| one(pill, i, own))).collect()
    }

    // ── the user's config ──

    /// Changes one of a pill's own settings, in the entry that the instance stands for. Null puts the setting
    /// back to the pill's default.
    fn keep_setting(
        self: &Rc<Self>,
        pill: &str,
        instance: &str,
        setting: &str,
        value: Json,
    ) -> Result<(), String> {
        let on_bar = self.on_bar();
        let its = on_bar.iter().find(|p| p.pill == pill && p.instance == instance);
        let its = its.ok_or_else(|| format!("no instance \"{instance}\""))?;
        let value = Some(&value).filter(|v| !v.is_null());
        let change = about::change(&self.setup.borrow().folders, its, setting, value)?;
        self.change_entry(pill, &its.own, &change)?;
        self.drop_secrets(its, &change);
        Ok(())
    }

    /// Changes the settings of a pill's entry. The right entry is the one whose settings are exactly `own`.
    fn change_entry(self: &Rc<Self>, pill: &str, own: &Object, change: &Object) -> Result<(), String> {
        let defaults = folders::read(&self.setup.borrow().folders.default_config());
        let defaults = defaults.ok().flatten().unwrap_or_default();
        self.change_config(|text| edit::pill(text, &defaults, pill, Some(own), change))
    }

    /// Changes the user's config. The file is read again first, so nothing that was written in the meantime
    /// is lost.
    fn change_config(self: &Rc<Self>, change: impl FnOnce(&str) -> Option<String>) -> Result<(), String> {
        let path = self.setup.borrow().config.path().to_path_buf();
        self.change_file(&path, edit::NEW, change)
    }

    /// Changes one of the user's files in the same way. `new` is the text to start from if the file is
    /// missing or empty.
    fn change_file(
        self: &Rc<Self>,
        path: &Path,
        new: &str,
        change: impl FnOnce(&str) -> Option<String>,
    ) -> Result<(), String> {
        // In a dotfiles folder, the file is often a link. Writing to the file it leads to keeps the link.
        let path = path.canonicalize().unwrap_or_else(|_| path.into());
        let text = folders::read(&path).map_err(|e| format!("{}: {e}", path.display()))?.unwrap_or_default();
        let text = if text.trim().is_empty() { new.to_owned() } else { text };
        let Some(new) = change(&text) else {
            return Err(format!("{} can't be changed as it is", path.display()));
        };
        if new != text {
            write_whole(&path, &new).map_err(|e| format!("{}: {e}", path.display()))?;
            self.read_soon();
        }
        Ok(())
    }

    /// Reads the files again. Several calls in a row lead to a single read.
    fn read_soon(self: &Rc<Self>) {
        if self.reading.replace(true) {
            return;
        }
        let this = Rc::downgrade(self);
        glib::idle_add_local_once(move || {
            if let Some(this) = this.upgrade() {
                this.reading.set(false);
                this.read_setup();
                this.setup_read();
            }
        });
    }

    fn read_setup(&self) {
        self.setup.borrow_mut().again();
        self.drop_old_choices();
    }

    /// Saves the choices made with a command again if some of them no longer hold. Otherwise an old choice
    /// would come back as soon as the config got its old value back.
    fn drop_old_choices(&self) {
        let path = self.setup.borrow().folders.now();
        let kept = folders::read(&path).ok().flatten();
        if kept.is_some_and(|kept| kept != self.setup.borrow().now()) {
            self.keep_now();
        }
    }

    fn keep_now(&self) {
        let setup = self.setup.borrow();
        let path = setup.folders.now();
        if let Err(e) = write_whole(&path, &setup.now()) {
            log::warn!("{}: can't be written: {e}", path.display());
        }
    }

    /// Sends the pills what the broker has for them, and sets the timer for the next answer that is late.
    fn pass(self: &Rc<Self>, out: Out) {
        for (pill, mut message) in out {
            if pill == automations::WHO {
                self.automations_hear(message);
                continue;
            }
            self.hide_home(&mut message);
            self.hub.borrow().tell(&pill, message);
        }
        self.share_kept();
        let wait = self.share.borrow().next_deadline().map(|at| at.saturating_duration_since(Instant::now()));
        let timer = wait.map(|wait| {
            let this = Rc::downgrade(self);
            glib::timeout_add_local_once(wait, move || {
                let Some(this) = this.upgrade() else { return };
                this.share_timer.take();
                let out = this.share.borrow_mut().expire(Instant::now());
                this.pass(out);
            })
        });
        if let Some(before) = self.share_timer.replace(timer) {
            before.remove();
        }
    }

    /// Saves which receiver each pill last sent each type of thing to. What was sent isn't saved.
    fn share_kept(&self) {
        let path = self.setup.borrow().folders.share_last();
        let last = self.share.borrow().last.clone();
        if self.share_written.borrow().as_ref() != Some(&last) {
            if self.share_written.borrow().is_some()
                && let Err(e) = write_whole(&path, &json!(last).to_string())
            {
                log::warn!("{}: can't be written: {e}", path.display());
            }
            self.share_written.replace(Some(last));
        }
    }

    /// Forgets what a pill has said, when it has ended or was started again. Whatever still waits for an
    /// answer from it gets an error.
    fn forget(self: &Rc<Self>, pill: &str) {
        self.wrong.borrow_mut().retain(|(whose, _), _| whose != pill);
        self.commands.borrow_mut().remove(pill);
        if self.managers.borrow_mut().remove(pill) {
            self.no_preview();
        }
        self.told.borrow_mut().remove(pill);
        self.popups.borrow_mut().retain(|(unit, ..), _| unit != pill);
        self.large.borrow_mut().take_if(|(whose, _)| whose == pill);
        let its: Vec<_> =
            self.calls.borrow().iter().filter(|(_, (p, _))| p == pill).map(|(n, _)| *n).collect();
        its.into_iter().for_each(|request| self.called_back(request, Err("it stopped".into())));
        let out = self.share.borrow_mut().gone(pill, Instant::now());
        self.pass(out);
    }

    /// Takes something that a script or another app sends. If exactly one receiver only shows such things, it
    /// goes there. Otherwise the user is asked where it should go.
    fn outside(self: &Rc<Self>, parcel: Parcel) -> Given {
        let outcome = self.share.borrow_mut().outside(&parcel, Instant::now());
        let setup = self.setup.borrow();
        match outcome {
            Outside::Shown(out) => {
                drop(setup);
                self.pass(out);
                Ok(String::new())
            }
            Outside::Choose(who) => {
                let (this, sent) = (Rc::downgrade(self), parcel.clone());
                self.asking.ask(&parcel, &who, &setup.language, move |to| {
                    if let Some(this) = this.upgrade() {
                        let out = this.share.borrow_mut().pass_on(sent, &to, Instant::now());
                        this.pass(out);
                    }
                });
                Ok(String::new())
            }
            Outside::Nobody => Err(plain(&setup.language.t("nothing_on_the_bar_takes_this", &[]))),
            Outside::Refused(why) => Err(why.into()),
        }
    }

    /// Lists all receivers for people who write pills: what each one takes and answers, and whether it is on.
    fn catalog(&self) -> String {
        let share = self.share.borrow();
        let one = |(r, on): (&Receiver, bool)| {
            let mut one = json!(r);
            one["on"] = json!(on);
            one
        };
        let all: Vec<_> = share.receivers().map(one).collect();
        serde_json::to_string_pretty(&all).unwrap_or_default()
    }

    /// Shows a level, such as the volume, on the user's screen when no bar can be seen there. That is so when
    /// a fullscreen window covers the bar, or when the screen has none.
    fn indicate(self: &Rc<Self>, node: &Node) {
        let Some(state) = self.compositor.as_ref().and_then(|c| c.state().ok()) else { return };
        let Some(screen) = state.screens.iter().find(|screen| screen.focused) else { return };
        let edges: Vec<Edge> = self
            .windows
            .borrow()
            .keys()
            .filter(|(name, _)| *name == screen.name)
            .map(|(_, edge)| *edge)
            .collect();
        let Some(monitor) =
            self.monitors().into_iter().find(|m| m.connector().is_some_and(|c| c == screen.name))
        else {
            return;
        };
        if !edges.is_empty() && !state.covered(screen) {
            return;
        }
        let setup = self.setup.borrow();
        let stays = card_time(&setup, "indicator");
        let mut shown = self.indicator.borrow_mut();
        if !shown.as_mut().is_some_and(|now| now.set(&monitor, node)) {
            let below = edges.contains(&Edge::Bottom) && !edges.contains(&Edge::Top);
            let look = (Rc::new(setup.theme.clone()), says(&setup, None));
            *shown = Some(Indicator::new(&self.app, &monitor, below, look, node));
        }
        let this = Rc::downgrade(self);
        let goes = glib::timeout_add_local_once(stays, move || {
            if let Some(mut gone) = this.upgrade().and_then(|this| this.indicator.take()) {
                // The timer has run, so it must not be removed again.
                gone.goes = None;
            }
        });
        if let Some(before) = shown.as_mut().and_then(|now| now.goes.replace(goes)) {
            before.remove();
        }
    }

    /// Tells the compositor what screenshots and recordings leave out. `anew` means that the compositor has
    /// forgotten what it was told.
    fn set_captures(&self, anew: bool) {
        let Some(compositor) = &self.compositor else { return };
        let popups = self.popups.borrow();
        let own = popups.iter().filter_map(|((_, _, group), held)| Some((group.as_str(), held.captured?)));
        self.captures.set(compositor.as_ref(), &self.setup.borrow(), own, anew);
    }

    /// Returns the lens as it is now, or None if there is none.
    fn lens_now(&self) -> Option<compositor::Lens> {
        self.compositor.as_ref()?.lens().ok()?
    }

    fn tell_lens(&self, what: &str) -> Given {
        let does = LensDoes::named(what).ok_or("on, off, toggle, in or out")?;
        let missing = "the lens isn't installed (ostrobar setup --lens)";
        let compositor = self.compositor.as_ref().ok_or(missing)?;
        compositor.tell_lens(does).map(|()| String::new()).map_err(|e| match e.kind() {
            io::ErrorKind::Unsupported => missing.into(),
            _ => e.to_string(),
        })
    }

    /// Shows a pill's large characters, on the screen that the user was on when the first of them came. An
    /// empty text removes them.
    fn show_large(&self, pill: &str, text: &str, spoken: &str) {
        let mut large = self.large.borrow_mut();
        if text.is_empty() {
            large.take_if(|(whose, _)| whose == pill);
        } else if let Some((whose, shown)) = large.as_mut() {
            pill.clone_into(whose);
            shown.set(text);
        } else {
            let here = self.compositor.as_ref().and_then(|c| c.focused_screen());
            let monitors = self.monitors();
            let its = monitors.iter().find(|m| m.connector().map(String::from) == here);
            if let Some(monitor) = its.or(monitors.first()) {
                let theme = &self.setup.borrow().theme;
                *large = Some((pill.into(), Large::new(&self.app, monitor, theme, text)));
            }
        }
        // A bar makes the announcement, because its window is always there. The window with the large
        // characters has nothing for a screen reader.
        if !spoken.is_empty()
            && let Some(bar) = self.windows.borrow().values().next()
        {
            bar.window.announce(spoken, gtk::AccessibleAnnouncementPriority::High);
        }
    }

    /// Shows each group of popups in its place. The groups that belong at a tab wait while a card is open on
    /// that screen.
    fn show_popups(self: &Rc<Self>) {
        let setup = self.setup.borrow();
        for ((unit, _, group), held) in self.popups.borrow_mut().iter_mut() {
            let monitors = self.monitors();
            let named = |name: &str| monitors.iter().find(|m| m.connector().is_some_and(|c| c == name));
            let own = held.spot.as_ref().and_then(|spot| named(spot.screen.as_deref()?));
            let Some(monitor) = own.or_else(|| named(&held.screen)).or(monitors.first()) else { continue };
            let bars = self.screen_bars_of(Some(&held.screen));
            let bar =
                bars.iter().find(|r| held.spot.is_none() && r.under(unit, &held.place, (1, 1)).is_some());
            if bar.is_some() && bars.iter().any(ScreenBar::is_open) {
                held.window = None;
                continue;
            }
            let window = held.window.get_or_insert_with(|| {
                let place = Place { screen: Some(held.screen.clone()), ..held.place.clone() };
                let (this, its, at) = (Rc::downgrade(self), unit.clone(), place.clone());
                let used = move |action: &str, value: Option<Value>| {
                    if let Some(this) = this.upgrade() {
                        let action = ToPill::Action { place: at.clone(), action: action.into(), value };
                        this.hub.borrow().tell(&its, action);
                    }
                };
                let (this, its, of) = (Rc::downgrade(self), unit.clone(), group.clone());
                let gone = move |id: &str| {
                    if let Some(this) = this.upgrade() {
                        let gone =
                            ToPill::PopupGone { place: place.clone(), group: of.clone(), id: id.into() };
                        this.hub.borrow().tell(&its, gone);
                    }
                };
                let look = (Rc::new(setup.theme.clone()), says(&setup, None));
                Popups::new(&self.app, monitor, group, held.over, look, Box::new(used), gone)
            });
            window.set(&held.popups, held.more.as_ref(), &mut held.told);
            let under =
                bar.and_then(|r| Some(At::Under(r.edge(), r.under(unit, &held.place, window.size())?)));
            window.put(&under.unwrap_or_else(|| At::Corner(held.spot.clone().unwrap_or_default())));
        }
    }

    // ── the bars ──

    fn monitors(&self) -> Vec<gdk::Monitor> {
        let all = self.display.monitors();
        (0..all.n_items()).filter_map(|i| all.item(i).and_downcast()).collect()
    }

    /// Returns all the bars. A bar that has the keyboard comes first, then the bars on the user's screen.
    fn screen_bars(&self) -> Vec<ScreenBar> {
        let here = self.compositor.as_ref().and_then(|c| c.focused_screen());
        let windows = self.windows.borrow();
        let mut all: Vec<_> =
            windows.iter().map(|((screen, edge), window)| (screen, *edge, &window.bar)).collect();
        let place = |edge| Edge::ALL.iter().position(|e| *e == edge);
        all.sort_by_key(|(screen, edge, bar)| {
            (!bar.holds(), Some(*screen) != here.as_ref(), *screen, place(*edge))
        });
        all.into_iter().map(|(_, _, bar)| bar.clone()).collect()
    }

    /// Returns the bars of a screen. If no screen is given, it returns all bars, with those on the user's
    /// screen first.
    fn screen_bars_of(&self, screen: Option<&str>) -> Vec<ScreenBar> {
        let Some(screen) = screen else { return self.screen_bars() };
        self.windows
            .borrow()
            .iter()
            .filter(|((s, _), _)| s == screen)
            .map(|(_, window)| window.bar.clone())
            .collect()
    }

    /// Gives the keyboard to the first bar on the user's screen, or gives it back if that bar has it already.
    fn nav(&self) {
        if let Some(bar) = self.screen_bars().first() {
            bar.toggle_nav();
        }
    }

    /// Asks one pill or all of them whether they still answer, and deals with those that don't.
    fn ask(self: &Rc<Self>, only: Option<&str>) {
        let Some(request) = self.hub.borrow_mut().ping(only) else { return };
        let this = self.clone();
        glib::timeout_add_local_once(PATIENCE, move || {
            let silent = this.hub.borrow_mut().silent(request);
            if silent.is_empty() {
                return;
            }
            silent.iter().for_each(|unit| this.redraw(unit));
            glib::timeout_add_local_once(MORE_PATIENCE, move || this.hub.borrow_mut().give_up(request));
        });
    }

    /// Collects what is wrong for the ⚠ box: mistakes in the user's files, pills that can't be run, and what
    /// the pills report themselves. Problems that are new are also written to the log.
    ///
    /// Returns whether the list has changed.
    fn find_problems(&self, setup: &Setup) -> bool {
        // A pill may have reported a problem with an entry that is gone by now.
        let is_there = |(pill, instance): &(String, String)| {
            self.wanted.borrow().get(pill).is_some_and(|its| its.contains_key(instance))
        };
        self.wrong.borrow_mut().retain(|whose, _| is_there(whose));
        let mut problems = entries::problems(setup);
        problems.extend(self.key_problems(setup));
        let file = setup.config.path();
        let is_managed = !self.managers.borrow().is_empty();
        for ((pill, instance), says) in &*self.wrong.borrow() {
            problems.extend(says.iter().map(|says| {
                let fix = Fix::Settings { pill: pill.clone(), instance: instance.clone() };
                Problem {
                    key: "problem.pill_says",
                    values: vec![("pill", pill.as_str().into()), ("says", says.as_str().into())],
                    file: file.to_path_buf(),
                    line: None,
                    fixes: if is_managed { vec![fix] } else { Vec::new() },
                }
            }));
        }
        problems.extend(
            self.hub.borrow().missing().iter().map(|(pill, why)| {
                why.problem(pill, pills::package(&setup.folders, pill), file.to_path_buf())
            }),
        );
        let before = self.problems.replace(problems);
        let now = self.problems.borrow();
        for new in now.iter().filter(|new| !before.iter().any(|old| old.is_same(new))) {
            log::warn!("{}", setup.language.problem_at(new));
        }
        *now != before
    }

    /// Deals with a click, a key or another use of a tab or its card. For a pill that has stopped, the only
    /// thing to use is the button on the bar's own card, which starts the pill again.
    fn used(self: &Rc<Self>, pill: &str, place: &Place, what: Use) {
        let unit =
            self.hub.borrow().unit(pill, &place.instance).map(|(unit, state)| (unit.to_owned(), state));
        match unit {
            Some((unit, State::Waits | State::Stopped)) => {
                if matches!(what, Use::Action(..)) {
                    self.hub.borrow_mut().restart(&unit);
                    self.redraw(&unit);
                }
            }
            Some((unit, _)) => {
                let place = place.clone();
                if let Use::Key(key, at) = what {
                    let hub = self.hub.borrow();
                    if let Some(action) = self.setup.borrow().keys.of_pill(pill, hub.keys(pill), &key) {
                        hub.tell(&unit, ToPill::Key { place, action, at });
                    }
                    return;
                }
                if matches!(what, Use::Action(..)) {
                    self.pressed.borrow_mut().insert(unit.clone(), Instant::now());
                }
                let asks = !matches!(what, Use::Prepare | Use::Laid(..) | Use::Closed { .. });
                if matches!(what, Use::Opened(Part::Full, _)) {
                    self.look_again(&unit);
                }
                let message = match what {
                    Use::Click(button) => ToPill::Click { place, button },
                    Use::Prepare => ToPill::Prepare { place },
                    Use::Opened(part, rows) => ToPill::Opened { place, part, rows },
                    Use::Closed { by_tab } => ToPill::Closed { place, by_tab },
                    Use::Action(action, value) => ToPill::Action { place, action, value },
                    Use::Laid(action, room) => {
                        ToPill::Action { place, action, value: Some(Value::Text(room)) }
                    }
                    Use::Key(..) => return,
                };
                self.hub.borrow().tell(&unit, message);
                if asks {
                    self.ask(Some(&unit));
                }
            }
            None => {}
        }
    }

    fn surroundings(&self, setup: &Setup) -> Surroundings {
        let modes = self.modes.borrow();
        let on = modes.name().zip(modes.now());
        let mode = on.map(|(name, says)| BarMode { name: name.into(), says: says.clone() });
        let screen_reader = self.reader.get() || setup.config.is_on("screenReader");
        Surroundings { mode, screen_reader, ..surroundings(setup) }
    }

    /// Tells the pills about their surroundings when nothing else has changed, so the bars stay as they are.
    fn tell_surroundings(&self) {
        let setup = self.setup.borrow();
        let (wanted, services) = (self.wanted.borrow(), self.services.borrow());
        self.hub.borrow_mut().set(&wanted, &services, &self.surroundings(&setup), &setup.keys);
    }

    /// Builds the bars of every screen again from the current config.
    fn rebuild(self: &Rc<Self>) {
        let setup = self.setup.borrow();
        let screens: Vec<_> = self
            .monitors()
            .into_iter()
            .filter_map(|m| Some((m.connector()?.to_string(), m)))
            .map(|(name, monitor)| (self.bars(&setup, &name), name, monitor))
            .collect();

        self.windows.borrow_mut().retain(|(name, edge), bar| {
            let stays = screens.iter().any(|(bars, n, monitor)| {
                n == name && *monitor == bar.monitor && bars.iter().any(|b| b.edge == *edge)
            });
            if !stays {
                bar.window.destroy();
            }
            stays
        });
        let mut wanted = pills::wanted(screens.iter().flat_map(|(bars, ..)| bars));
        let services = pills::add_services(&mut wanted, &setup.config.services());
        self.hub.borrow_mut().set(&wanted, &services, &self.surroundings(&setup), &setup.keys);
        let leaving = self.hub.borrow().leaving();
        if !leaving.is_empty() {
            let this = self.clone();
            glib::timeout_add_local_once(LEAVES, move || this.hub.borrow_mut().leave(&leaving));
        }
        self.tabs.borrow_mut().retain(|unit, views| {
            // The check goes by instance, because a unit is either a whole pill or one instance of it.
            let there = |instance: &str| wanted.values().any(|i| i.contains_key(instance));
            views.at.retain(|(place, _), _| there(&place.instance));
            there(unit)
        });
        self.wanted.replace(wanted);
        self.services.replace(services);
        self.share.borrow_mut().set_on(setup.config.data().get("extras"));
        // Forget the pills that were taken off the bar.
        let known: Vec<_> = self.commands.borrow().keys().cloned().collect();
        known.iter().filter(|pill| !self.hub.borrow().is_there(pill)).for_each(|pill| self.forget(pill));
        self.find_problems(&setup);
        self.follow(&setup);

        let theme = Rc::new(setup.theme.clone());
        let keys = Rc::new(setup.keys.clone());
        let modes = self.modes.borrow();
        // A mode that has a bar of its own also has its own `"giveWay"`.
        let steps = modes.now().filter(|mode| mode.contains_key("bar")).unwrap_or(setup.config.data());
        let give: Vec<String> = steps
            .get("giveWay")
            .and_then(Json::as_array)
            .into_iter()
            .flatten()
            .filter_map(|s| s.as_str().map(Into::into))
            .collect();
        for wrong in give::steps(&[], &give, true).1 {
            log::warn!("config: \"giveWay\": \"{wrong}\" isn't \"shrink <pill>\" or \"hide <name>\"");
        }
        for (bars, name, monitor) in &screens {
            for (i, bar) in bars.iter().enumerate() {
                let mut windows = self.windows.borrow_mut();
                let window = windows.entry((name.clone(), bar.edge)).or_insert_with(|| {
                    let window = BarWindow::new(&self.app, monitor, bar.edge, self.shared.clone());
                    let this = Rc::downgrade(self);
                    window.bar.connect_hidden(move || {
                        if let Some(this) = this.upgrade() {
                            this.tell_who_is_seen();
                        }
                    });
                    window
                });
                let thickness = window.thickness(&theme, bar.wide);
                window.set_thickness(thickness);
                window.set_over(modes.is_over());
                let rows = self.all_rows(name, i == 0, bar, &theme);
                let screen = monitor.geometry();
                let ms = |key| card_time(&setup, key);
                let times = Times {
                    opens: ms("opens"),
                    closes: ms("closes"),
                    fade_in: ms("fadeIn"),
                    fade_out: ms("fadeOut"),
                };
                let manner = Manner {
                    theme: theme.clone(),
                    hover: setup.config.is_on("hoverPeek"),
                    times,
                    screen: (screen.width(), screen.height()),
                    screen_name: name.clone(),
                    keys: keys.clone(),
                    keyboard_peek: setup.config.is_on("keyboardPeek"),
                    start: setup.config.text("keyboardStart").into(),
                    give: give.clone(),
                    second_row: setup.config.text("overflow") != "scroll",
                };
                window.bar.set(rows, manner, thickness);
                window.window.present();
            }
        }
        self.tell_who_is_seen();
        // The popups' windows are made again, because the theme may have changed.
        self.popups.borrow_mut().retain(|(unit, instance, _), _| self.hub.borrow().has(unit, instance));
        self.popups.borrow_mut().values_mut().for_each(|held| held.window = None);
        let this = Rc::downgrade(self);
        glib::idle_add_local_once(move || {
            if let Some(this) = this.upgrade() {
                this.show_popups();
            }
        });
    }

    /// Tells each pill whether it can be seen. A pill that nobody sees doesn't have to fetch anything.
    fn tell_who_is_seen(&self) {
        let (windows, here) = (self.windows.borrow(), !self.away.get());
        let shows =
            |pill: &str, instance: &str| windows.values().any(|window| window.bar.shows(pill, instance));
        self.hub.borrow_mut().see(|pill, instance| here && shows(pill, instance));
    }

    fn rows(self: &Rc<Self>, screen: &str, bar: &Bar, theme: &Rc<Theme>) -> [Vec<TabBox>; 3] {
        let (hub, wanted, setup, views) =
            (self.hub.borrow(), self.wanted.borrow(), self.setup.borrow(), self.tabs.borrow());
        let boxed = |b: &PillBox| {
            let tabs = b.pills.iter().flat_map(|pill| {
                let look = look(bar, theme, hub.side_text(&pill.name, &pill.settings));
                let instance = wanted.get(&pill.name).and_then(|i| pills::instance(i, &pill.settings));
                let instance = instance.unwrap_or(&pill.name).to_owned();
                // An entry can have several tabs. Then each gets a tab on the bar, in the pill's order.
                let several = hub.unit(&pill.name, &instance).and_then(|(unit, _)| {
                    let listed = &views.get(unit)?.tabs;
                    let at = |screen: Option<&str>| listed.get(&(instance.clone(), screen.map(Into::into)));
                    at(Some(screen)).or_else(|| at(None)).cloned()
                });
                let ids = several.map_or_else(|| vec![None], |ids| ids.into_iter().map(Some).collect());
                ids.into_iter()
                    .map(|id| {
                        let place = Place {
                            instance: instance.clone(),
                            screen: Some(screen.into()),
                            tab: id.clone(),
                        };
                        let mut tab = Tab::new(&pill.name, &instance, pill.anchor, look.clone(), {
                            let (this, name) = (Rc::downgrade(self), pill.name.clone());
                            move |what| {
                                if let Some(this) = this.upgrade() {
                                    this.used(&name, &place, what);
                                }
                            }
                        });
                        tab.id = id;
                        tab.says = says(&setup, pill.settings.get("dateTime"));
                        tab.keys = hub.keys(&pill.name).cloned();
                        tab.yields = pill.yields;
                        tab.optional =
                            hub.setting(&pill.name, &tab.instance, "optional") == Some(&Json::Bool(true));
                        tab
                    })
                    .collect::<Vec<_>>()
            });
            TabBox {
                name: b.name.clone(),
                stays: false,
                anchor: b.anchor,
                grow: b.grow.as_deref().and_then(Grow::named),
                tabs: tabs.collect(),
            }
        };
        let rows = [&bar.start, &bar.center, &bar.end].map(|row| row.iter().map(boxed).collect::<Vec<_>>());
        drop((hub, wanted, setup, views));
        rows.iter().flatten().flat_map(|b| &b.tabs).for_each(|tab| self.draw(tab, screen));
        rows
    }

    /// Returns the rows of a bar: the pills' boxes, the ⋯ tabs, and the ⚠ box if something is wrong. Only the
    /// first bar of each screen has the ⚠ box.
    fn all_rows(
        self: &Rc<Self>,
        screen: &str,
        first: bool,
        bar: &Bar,
        theme: &Rc<Theme>,
    ) -> [Vec<TabBox>; 3] {
        let mut rows = self.rows(screen, bar, theme);
        // The ⚠ box is on every screen, first in the end row of its first bar.
        if first && !self.problems.borrow().is_empty() {
            rows[2].insert(0, self.check(bar, theme, &self.setup.borrow()));
        }
        // The start row and the end row each get a ⋯ tab, at the end nearest to the centre.
        let setup = self.setup.borrow();
        rows[0].push(more(bar, theme, &setup));
        rows[2].insert(0, more(bar, theme, &setup));
        rows
    }

    /// Fills the bars again with the current rows, for example because an entry's tabs or the problems have
    /// changed.
    fn rows_again(self: &Rc<Self>) {
        let windows: Vec<_> =
            self.windows.borrow().iter().map(|((s, e), w)| (s.clone(), *e, w.bar.clone())).collect();
        for (screen, edge, shown) in windows {
            let bars = self.bars(&self.setup.borrow(), &screen);
            let Some((i, bar)) = bars.iter().enumerate().find(|(_, b)| b.edge == edge) else { continue };
            let Some((manner, thickness)) = shown.manner() else { continue };
            let rows = self.all_rows(&screen, i == 0, bar, &manner.theme);
            shown.set(rows, manner, thickness);
        }
        self.tell_who_is_seen();
    }

    /// Does what a button in the ⚠ box offers.
    fn put_right(self: &Rc<Self>, fix: &Fix) {
        if let Fix::Settings { pill, instance } = fix {
            let show = ToPill::ShowSettings { pill: pill.clone(), instance: instance.clone() };
            for manager in &*self.managers.borrow() {
                self.hub.borrow().tell(manager, show.clone());
            }
            return;
        }
        let now = self.setup.borrow().config.data().clone();
        let defaults = folders::read(&self.setup.borrow().folders.default_config()).ok().flatten();
        let done = self.change_config(|text| fix.apply(text, &defaults.unwrap_or_default(), &now));
        if let Err(why) = done {
            log::warn!("it can't be put right: {why}");
        }
    }

    /// Makes the ⚠ box, with a card that lists the problems.
    fn check(self: &Rc<Self>, bar: &Bar, theme: &Rc<Theme>, setup: &Setup) -> TabBox {
        let problems = self.problems.borrow();
        let file = setup.config.path().to_path_buf();
        let fixes: Vec<_> = problems.iter().flat_map(|problem| problem.fixes.clone()).collect();
        let this = Rc::downgrade(self);
        let tab = Tab::new(CHECK, CHECK, false, look(bar, theme, true), move |what| {
            let Use::Action(action, _) = what else { return };
            let fix = action.strip_prefix(own::FIX).and_then(|at| fixes.get(at.parse::<usize>().ok()?));
            match (fix, this.upgrade()) {
                (Some(fix), Some(this)) => this.put_right(fix),
                _ => open_file(&file),
            }
        });
        tab.set_cards(Cards { peek: Some(own::problems(&problems, setup)), ..Cards::default() });
        let said: Vec<_> = problems.iter().map(|p| setup.language.problem(p)).collect();
        let said = format!("{}: {}", setup.language.t("config_problems", &[]), said.join(". "));
        tab.problems(problems.len(), &said);
        TabBox { name: CHECK.into(), stays: true, anchor: false, grow: None, tabs: vec![tab] }
    }

    /// Updates a tab and its cards with what its pill shows. What the pill shows on this screen goes before
    /// what it shows on every screen.
    fn draw(&self, tab: &Tab, screen: &str) {
        let hub = self.hub.borrow();
        let Some((unit, state)) = hub.unit(&tab.pill, &tab.instance) else {
            // The pill can't be run. The ⚠ box says why.
            return tab.show(None, None);
        };
        let (tabs, setup) = (self.tabs.borrow(), self.setup.borrow());
        let views = tabs.get(unit);
        let part = |part: Part| {
            let at = |screen: Option<&str>| {
                let place = Place {
                    instance: tab.instance.clone(),
                    screen: screen.map(Into::into),
                    tab: tab.id.clone(),
                };
                views?.at.get(&(place, part))
            };
            at(Some(screen)).or_else(|| at(None))
        };
        let view = part(Part::Tab);
        let opens_as = hub.setting(&tab.pill, &tab.instance, "opensAs").and_then(Json::as_str);
        let mut cards = Cards {
            peek: part(Part::Peek).cloned(),
            full: part(Part::Full).cloned(),
            opens_as: match opens_as {
                Some("card") => Some(Style::Card),
                Some("panel") => Some(Style::Panel),
                _ => None,
            },
        };
        let name = view.map(|v| v.name.as_str()).filter(|n| !n.is_empty()).unwrap_or(&tab.pill);
        let t = |key: &str, what: &'static str| setup.language.t(key, &[(what, Say::from(name))]);
        match state {
            State::Waits | State::Stopped => {
                let stopped = t("stopped", "type");
                tab.trouble(&stopped);
                cards = Cards {
                    peek: Some(own::stopped(&stopped, &hub.errors(unit), &setup)),
                    ..Cards::default()
                };
            }
            State::Silent if view.is_none() => tab.trouble(&t("not_answering", "type")),
            State::Silent => tab.show(view, Some(&t("not_answering", "type"))),
            State::Runs | State::Done => match views.and_then(|v| v.refused.as_deref()) {
                Some(why) if view.is_none() => {
                    let values = [("pill", Say::from(name)), ("error", Say::from(why))];
                    tab.trouble(&setup.language.t("problem.pill_not_made", &values));
                }
                _ => tab.show(view, None),
            },
        }
        tab.set_cards(cards);
    }

    /// Updates a pill's tabs on every bar.
    fn redraw(&self, unit: &str) {
        for ((screen, _), window) in self.windows.borrow().iter() {
            window.bar.for_tabs(|tab| {
                let its = self.hub.borrow().unit(&tab.pill, &tab.instance).is_some_and(|(u, _)| u == unit);
                if its {
                    self.draw(tab, screen);
                    window.bar.refresh(tab);
                }
            });
        }
    }

    fn heard(self: &Rc<Self>, all: Vec<Said>) {
        let mut changed = Vec::new();
        for said in all {
            if !self.hub.borrow().counts(&said) {
                continue;
            }
            if let What::Answers(request) = said.what {
                if self.hub.borrow_mut().answered(&said.unit, request) && !changed.contains(&said.unit) {
                    changed.push(said.unit);
                }
                continue;
            }
            // The pill has never had this entry, or it was removed in the meantime.
            if let What::Shows(place, ..) | What::Hides(place) = &said.what
                && !self.hub.borrow().has(&said.unit, &place.instance)
            {
                log::info!("{}: \"{}\" isn't one of its instances", said.unit, place.instance);
                continue;
            }
            let anew = self.tabs.borrow().get(&said.unit).is_none_or(|views| views.run != said.run);
            if anew {
                // The pill was started again. What it showed before has stayed on the bar until now.
                self.forget(&said.unit);
                let views = Views { run: said.run, ..Views::default() };
                self.tabs.borrow_mut().insert(said.unit.clone(), views);
            }
            if let What::Says(message) = said.what {
                // Draw what the pill sent before this message, so that the card opens with the newest
                // content, and so that the keyboard focus doesn't move after the announcement. A screen reader
                // would stop talking.
                if let FromPill::Open { .. } | FromPill::Announce { .. } = *message
                    && let Some(at) = changed.iter().position(|unit| *unit == said.unit)
                {
                    self.redraw(&changed.remove(at));
                }
                self.says(&said.unit, *message);
                continue;
            }
            let mut tabs = self.tabs.borrow_mut();
            let Some(views) = tabs.get_mut(&said.unit) else { continue };
            match said.what {
                What::Shows(place, part, view) => {
                    if part == Part::Tab {
                        views.refused = None;
                    }
                    views.at.insert((place, part), *view);
                }
                What::Answers(_) | What::Says(_) => continue,
                What::Hides(place) => {
                    views.refused = None;
                    views.at.retain(|(at, _), _| *at != place);
                }
                What::Refused(why) => views.refused = Some(why),
            }
            if !changed.contains(&said.unit) {
                changed.push(said.unit);
            }
        }
        changed.iter().for_each(|unit| self.redraw(unit));
    }
}

fn more(bar: &Bar, theme: &Rc<Theme>, setup: &Setup) -> TabBox {
    let tab = Tab::new(MORE, MORE, false, look(bar, theme, true), |_| {});
    tab.more(&setup.language.t("more", &[]));
    TabBox { name: MORE.into(), stays: true, anchor: false, grow: None, tabs: vec![tab] }
}

/// Returns one of the `"cardTimes"` in the config, which are in milliseconds.
fn card_time(setup: &Setup, key: &str) -> Duration {
    let ms = setup.config.get("cardTimes", key).and_then(Json::as_f64).unwrap_or_default();
    Duration::from_millis(ms.clamp(0.0, 10_000.0) as u64)
}

fn look(bar: &Bar, theme: &Rc<Theme>, text: bool) -> Look {
    let side = bar.edge.is_side().then_some(Side { characters: if bar.wide { 4 } else { 2 }, text });
    Look { theme: theme.clone(), side, folded: false, ink: None }
}

/// Runs a command line in a shell. It gets a scope of its own in systemd, so it goes on when the bar stops.
fn start(line: &str) {
    run(&shell(line));
}

/// Returns the command that runs a line in a shell. By default, systemd would replace a `${…}` or `$$` in the
/// line, but those are for the shell.
fn shell(line: &str) -> [&str; 10] {
    let [scope, plain] = ["--scope", "--expand-environment=no"];
    ["systemd-run", "--user", scope, plain, "--quiet", "--collect", "--", "sh", "-c", line]
}

fn run(command: &[&str]) {
    let all: Vec<_> = command.iter().map(std::ffi::OsStr::new).collect();
    if let Err(e) = gio::Subprocess::newv(&all, gio::SubprocessFlags::STDOUT_SILENCE) {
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

/// Returns how a pill's cards write times and percentages. `own` is the pill's `"dateTime"` setting.
fn says(setup: &Setup, own: Option<&Json>) -> Says {
    let percent = setup.language.t("percent", &[("n", "{n}".into())]);
    Says { twelve: twelve(setup, own), percent: percent.into() }
}

/// Whether a pill shows times with a 12-hour clock. The pill's own `"dateTime"` goes first, then the one in
/// the config, then what is usual in the language.
fn twelve(setup: &Setup, own: Option<&Json>) -> bool {
    let all = [own, setup.config.data().get("dateTime")];
    let all: Vec<_> = all.into_iter().flatten().filter_map(Json::as_object).collect();
    clock::is_twelve(&all, &setup.language.locale)
}

/// Returns what every pill is told about the setup.
fn surroundings(setup: &Setup) -> Surroundings {
    let of = |key: &str| -> Vec<_> {
        setup.config.data().get(key).and_then(Json::as_object).into_iter().collect()
    };
    Surroundings {
        language: setup.language.code.clone(),
        locale: setup.language.locale.clone(),
        date_time: formats::date_time(&of("dateTime"), &setup.language.locale),
        units: formats::units(&of("units"), &setup.language.locale),
        theme: setup.theme.name.clone(),
        light: setup.theme.light,
        reduce_motion: setup.theme.reduce_motion,
        colors: setup.theme.hexes(),
        // Each pill gets its own keys later.
        keys: BTreeMap::new(),
        service: false,
        screen_reader: false,
        mode: None,
    }
}

/// Saves a copy of the user's config if it works, for a start when the config is broken.
fn keep(setup: &Setup) -> io::Result<()> {
    let Some(text) = setup.to_keep() else { return Ok(()) };
    write_whole(&setup.folders.last_good_config(), text)
}

/// Writes a file so that it is never left half written: the text goes to a new file, which then replaces the
/// old one.
fn write_whole(path: &Path, text: &str) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let new = path.with_extension("ostrobar-new");
    std::fs::write(&new, text)?;
    // The new file gets the permissions of the old one.
    if let Ok(old) = std::fs::metadata(path) {
        std::fs::set_permissions(&new, old.permissions())?;
    }
    std::fs::rename(new, path)
}

/// Reads one of the bar's own files. Returns None if it is missing or can't be read as JSON.
fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}
