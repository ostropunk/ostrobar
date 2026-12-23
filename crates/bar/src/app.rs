//! Puts it together: the user's setup, a window for each bar, and what the pills show in them.

use crate::{
    ask::{Asking, plain},
    captures::{self, Captures},
    commands::{self, Answer, Given, OWN},
    elements::Says,
    hub::{Hub, LEAVES, Said, State, What},
    idle::Idle,
    indicator::{self, Indicator},
    large::Large,
    modes::{Go, Modes},
    nodes::{Look, Side},
    own,
    popups::{At, Popups},
    rail::{MORE, Manner, Rail, Shared, TabBox, Times},
    reader, style,
    tab::{Cards, Tab, Use},
    watch::Watch,
    window::{self, BarWindow},
};
use gtk::{gdk, gio, glib, prelude::*};
use gtk4 as gtk;
use ostrobar_compositor::{self as compositor, Command, Compositor};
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

/// How often the pills are asked whether they're there. (One that's used is asked then.)
const ASKED_EVERY: u32 = 60;
/// How long one may take to answer before that's shown, and how much longer before it's started again.
const PATIENCE: Duration = Duration::from_secs(5);
const MORE_PATIENCE: Duration = Duration::from_secs(10);
/// Between one drawing of what the pills say and the next: however much they say, no more often than a
/// screen shows it.
const FRAME: Duration = Duration::from_millis(16);
/// How long a pill has to answer a command.
const ANSWERS: Duration = Duration::from_secs(10);
/// How long a window that a mode's key started is waited for, to be gone to.
const STARTS: Duration = Duration::from_secs(30);
/// The ⚠ box's pill, as the QML bar calls it.
const CHECK: &str = "configCheck";

pub struct App {
    app: gtk::Application,
    display: gdk::Display,
    css: gtk::CssProvider,
    setup: RefCell<Setup>,
    hub: RefCell<Hub>,
    /// By screen and edge.
    windows: RefCell<HashMap<(String, Edge), BarWindow>>,
    wanted: RefCell<BTreeMap<String, Instances>>,
    /// Those of them that aren't on a bar.
    services: RefCell<BTreeSet<String>>,
    /// By the unit that shows them ([`Said::unit`]).
    tabs: RefCell<HashMap<String, Views>>,
    problems: RefCell<Vec<Problem>>,
    /// What the pills say is wrong with their settings, by pill and instance.
    wrong: RefCell<BTreeMap<(String, String), Vec<String>>>,
    watch: RefCell<Watch>,
    own_program: RefCell<Watch>,
    shared: Rc<Shared>,
    modes: RefCell<Modes>,
    shortcuts: keys::Shortcuts,
    automations: RefCell<Automations>,
    /// The windows are followed, for the modes.
    follows: Cell<bool>,
    mode_changes: mode_commands::Changes,
    compositor: Option<Box<dyn Compositor>>,
    share: RefCell<Broker>,
    /// Waits for the next pill that takes too long.
    share_timer: RefCell<Option<glib::SourceId>>,
    /// Its `last`, as it's in the file.
    share_written: RefCell<Option<BTreeMap<String, String>>>,
    asking: Asking,
    /// What each pill can be told from outside, and what it's been told and hasn't answered.
    commands: RefCell<BTreeMap<String, Vec<String>>>,
    calls: RefCell<HashMap<u64, (String, Answer)>>,
    called: Cell<u64>,
    /// Those that have said they manage the bar.
    managers: RefCell<BTreeSet<String>>,
    /// Those that need to know where the bar is, and what they've been told.
    told: RefCell<BTreeMap<String, Option<Option<Location>>>>,
    /// The places read from the keyring; none while one is being read.
    kept: RefCell<BTreeMap<Which, Option<Option<Location>>>>,
    /// What's to be done with the places: one at a time, the first is being done.
    tasks: RefCell<VecDeque<(Task, Answer)>>,
    /// How many are waiting for the keyring now.
    waiting: Cell<u32>,
    /// How many times a keyring has started since the bar did, and whether there's one now.
    keyring: Cell<(u32, bool)>,
    /// Whether it was unlocked when it was last looked at, and whether it's about to be looked at.
    was_open: Cell<bool>,
    looks_at_keyring: Cell<bool>,
    reading: Cell<bool>,
    looking: Cell<bool>,
    /// When something was last used in a pill's card, by its unit: it may move the bar once for that.
    pressed: RefCell<HashMap<String, Instant>>,
    idle: Option<Idle>,
    indicator: RefCell<Option<Indicator>>,
    /// A pill's few large characters, and whose they are.
    large: RefCell<Option<(String, Large)>>,
    captures: Captures,
    /// The pills' popups, by unit, instance and group.
    popups: RefCell<BTreeMap<(String, String, String), Held>>,
    /// No input for a while: nobody sees the bar.
    away: Cell<bool>,
    /// A screen reader is found running.
    reader: Cell<bool>,
    theming: Theming,
}

/// `"awayAfter"`, in minutes; 0: never.
fn away_after(setup: &Setup) -> Option<Duration> {
    let minutes = setup.config.data().get("awayAfter").and_then(Json::as_f64).unwrap_or_default();
    (minutes > 0.0).then(|| Duration::from_secs_f64(minutes.min(24.0 * 60.0) * 60.0))
}

/// A group of popups, as the pill says it, on the screen the user was on when the last one came.
struct Held {
    place: Place,
    spot: Option<Spot>,
    over: bool,
    /// Whether captures show them, if the pill says.
    captured: Option<bool>,
    popups: Vec<Popup>,
    more: Option<Node>,
    screen: String,
    /// Those a screen reader has said, with what it said.
    told: Vec<(String, String)>,
    /// None: they wait.
    window: Option<Popups>,
}

/// What a pill shows.
#[derive(Default)]
struct Views {
    run: u64,
    at: HashMap<(Place, Part), View>,
    /// An entry's tabs, for one that has several: by instance and screen (none: every screen).
    tabs: HashMap<(String, Option<String>), Vec<String>>,
    /// Why the last thing it said couldn't be shown.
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
            popups: RefCell::default(),
            idle: Idle::new(leaves),
            away: Cell::new(false),
            reader: Cell::new(false),
            theming: Theming::default(),
        });
        // (kept while no screen is on: the application ends with its last window otherwise)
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

    /// What the pills say.
    fn hear_the_pills(self: &Rc<Self>, said: async_channel::Receiver<Said>) {
        glib::spawn_future_local({
            let this = self.clone();
            async move {
                while let Ok(first) = said.recv().await {
                    // all that's waiting at once: only the newest of each is drawn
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

    /// A pill's program has ended: it may be started again.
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

    /// Whether the user is away, and whether a screen reader runs.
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

    /// What it's to know of the bar, and again when it has read its config anew.
    fn follow_the_compositor(self: &Rc<Self>) {
        if !window::guest() {
            captures::ready(self.setup.borrow().folders.capture_plugin());
        }
        let (reloaded, reloads) = async_channel::unbounded();
        compositor::on_reload(move || _ = reloaded.send_blocking(()));
        glib::spawn_future_local({
            let this = self.clone();
            async move {
                while reloads.recv().await.is_ok() {
                    this.shortcuts_soon();
                    this.set_captures(true);
                }
            }
        });
    }

    /// One opens or closes: they may stand in each other's way.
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

    /// One comes, goes, or has another name or size: the bars are made anew.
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
        // (a new screen's name comes after it)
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

    /// What `ostrobar <command>` asks of the bar.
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

    /// The files were read: everything that comes from them.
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
        if let Some(idle) = &self.idle {
            idle.set(away_after(&self.setup.borrow()));
        }
        self.automations_soon();
        self.tell_managers();
        self.theme_apps_soon();
        self.shortcuts_soon();
    }

    /// What they know of the bar is another now.
    fn tell_managers(&self) {
        for pill in self.managers.borrow().iter() {
            self.hub.borrow().tell(pill, ToPill::Changed);
        }
    }

    /// Follows every file the bar is made from: the setup's and the pills'.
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

    /// From the first mode that windows turn on, for as long as the bar runs.
    fn follow_windows(self: &Rc<Self>) {
        let needed = self.modes.borrow().need_windows() || self.automations_need_windows();
        if self.follows.get() || !needed {
            return;
        }
        let (changed, changes) = async_channel::bounded(1);
        // (full: it's about to look anyway)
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

    /// Does something with the modes: the bars are made anew when another is on.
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
                Go::Start(line) => {
                    start(&line);
                    let this = self.clone();
                    glib::timeout_add_local_once(STARTS, move || this.modes.borrow_mut().give_up());
                }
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

    /// A screen's bars, as the config or the mode has them.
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
                let there = self.rails().iter().any(|rail| rail.nav_onto(pill));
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

    /// Changes something for now, keeps it, and says what it is then.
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

    /// A pill's own command: it has a while to answer.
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

    /// What there is, a line each.
    fn all_commands(&self, of: Option<&str>) -> String {
        let own = OWN.iter().map(|(target, function, args)| (*target, format!("{target} {function} {args}")));
        let commands = self.commands.borrow();
        let pills =
            commands.iter().flat_map(|(p, all)| all.iter().map(move |c| (p.as_str(), format!("{p} {c}"))));
        let all = own.chain(pills).filter(|(target, _)| of.is_none_or(|of| of == *target));
        all.map(|(_, line)| line.trim_end().to_owned()).collect::<Vec<_>>().join("\n")
    }

    /// Every pill on every screen, as JSON.
    fn pills(&self) -> String {
        let mut all = Vec::new();
        for ((screen, edge), bar) in self.windows.borrow().iter() {
            for (tab, at, open) in bar.rail.all() {
                let cards = tab.cards.borrow();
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
                // (it begins anew: what it said before may not hold; and ⚙ can be opened once it's there)
                self.wrong.borrow_mut().retain(|(whose, _), _| whose != pill);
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
                // (only to what it was asked itself)
                if self.calls.borrow().get(&request).is_some_and(|(whose, _)| whose == pill) {
                    self.called_back(request, if ok { Ok(text) } else { Err(text) });
                }
            }
            FromPill::Open { place, part: part @ (Part::Peek | Part::Full) } => {
                let rails = self.rails_of(place.screen.as_deref());
                if !rails.iter().any(|rail| rail.open_for(pill, &place, part)) {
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
                let rails = self.rails_of(place.screen.as_deref());
                rails.iter().for_each(|rail| rail.announce_for(pill, &place, &text));
            }
            FromPill::Close { place, away } => {
                let rails = if place.screen.is_some() {
                    self.rails_of(place.screen.as_deref())
                } else {
                    self.rails()
                };
                rails.iter().for_each(|rail| rail.close_for(pill, &place, away));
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

    /// Which tabs an entry has now: what was shown in the others goes.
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
            // (it may wait for the user)
            Some(task) if manages => {
                self.place(task, Box::new(move |given| answer(given.map(Json::String))));
            }
            _ if command == "apps" && manages => self.tell_apps(answer),
            _ if command == "setUp" && manages => self.tell_set_up(answer),
            _ => answer(self.managed(pill, command, data)),
        }
    }

    /// What one asks for, or changes.
    fn managed(self: &Rc<Self>, pill: &str, command: &str, data: &Json) -> Result<Json, String> {
        if !self.managers.borrow().contains(pill) {
            return Err("it hasn't said that it manages the bar (hello's \"manages\")".into());
        }
        match command {
            "get" => {
                let mut what: Vec<String> =
                    serde_json::from_value(data.clone()).map_err(|_| "a list of what to get")?;
                let all = what.len();
                what.retain(|name| name != automations::WHO);
                let without_keys = what.iter().filter(|name| *name != "keys").cloned().collect::<Vec<_>>();
                let mut got = manage::get(&self.setup.borrow(), &self.on_bar(), &without_keys)?;
                if without_keys.len() < what.len() {
                    got["keys"] = self.keys_for_managers();
                }
                if what.len() < all {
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
                // (one chosen for now by a command gives way to what's chosen here)
                self.setup.borrow_mut().no_longer(&key);
                self.keep_now();
                self.read_soon();
                Ok(Json::Null)
            }
            "setKeys" => self.set_keys(data),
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

    /// One of a pill's entries to another row, or out of the config; or a new one. The settings said to be its `own` must
    /// still hold: the entries' names go by their order, which may have changed meanwhile.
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

    /// The pills on the bars, each entry once, and those kept for their services.
    fn on_bar(&self) -> Vec<OnBar> {
        let (wanted, tabs, hub) = (self.wanted.borrow(), self.tabs.borrow(), self.hub.borrow());
        let (windows, told, services) = (self.windows.borrow(), self.told.borrow(), self.services.borrow());
        let one = |pill: &String, instance: &String, own: &Object| {
            let views = hub.unit(pill, instance).and_then(|(unit, _)| tabs.get(unit));
            let opens = |(place, part): &(Place, Part)| place.instance == *instance && *part != Part::Tab;
            let mut on_side = false;
            for (_, bar) in windows.iter().filter(|((_, edge), _)| edge.is_side()) {
                bar.rail.for_tabs(|tab| on_side |= tab.pill == *pill && tab.instance == *instance);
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

    /// A pill's own setting, in the entry it's for. Null puts it back to the pill's default.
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

    /// Changes the settings of a pill's entry: the one that has just `own` now.
    fn change_entry(self: &Rc<Self>, pill: &str, own: &Object, change: &Object) -> Result<(), String> {
        let defaults = folders::read(&self.setup.borrow().folders.default_config());
        let defaults = defaults.ok().flatten().unwrap_or_default();
        self.change_config(|text| edit::pill(text, &defaults, pill, Some(own), change))
    }

    /// Changes the user's config: the file as it is at this moment, so nothing written meanwhile is lost.
    fn change_config(self: &Rc<Self>, change: impl FnOnce(&str) -> Option<String>) -> Result<(), String> {
        let path = self.setup.borrow().config.path().to_path_buf();
        self.change_file(&path, edit::NEW, change)
    }

    /// The same for one of the user's files. `new`: what it starts as.
    fn change_file(
        self: &Rc<Self>,
        path: &Path,
        new: &str,
        change: impl FnOnce(&str) -> Option<String>,
    ) -> Result<(), String> {
        // (through a link, as a dotfiles folder has them: the link stays)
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

    /// Reads the files again, once for all that's changed now.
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

    /// What was chosen for now and doesn't hold any more isn't kept: it would come back with the config's old value.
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

    /// Passes on what the broker has for the pills.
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

    /// Where each pill sent each type last: only which receiver, nothing of what was sent.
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

    /// A pill ended, or is started anew: nobody waits for what it was to answer.
    fn forget(self: &Rc<Self>, pill: &str) {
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

    /// Something from a script or another app. It goes to what only shows it, or the user is asked.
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

    /// What's on the bar for who makes a pill: each receiver, what it takes and answers, and if it's on.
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

    /// On the screen the user is on, if the bar can't be seen there: a fullscreen window covers it, or there's none.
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
                // (it has run)
                gone.goes = None;
            }
        });
        if let Some(before) = shown.as_mut().and_then(|now| now.goes.replace(goes)) {
            before.remove();
        }
    }

    /// What captures leave out. `anew`: the compositor has forgotten it.
    fn set_captures(&self, anew: bool) {
        let Some(compositor) = &self.compositor else { return };
        let popups = self.popups.borrow();
        let own = popups.iter().filter_map(|((_, _, group), held)| Some((group.as_str(), held.captured?)));
        self.captures.set(compositor.as_ref(), &self.setup.borrow(), own, anew);
    }

    /// On the screen the user was on when the first of them came.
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
        // (by a bar: it's there all the time, and nothing else of the large one is for a screen reader)
        if !spoken.is_empty()
            && let Some(bar) = self.windows.borrow().values().next()
        {
            bar.window.announce(spoken, gtk::AccessibleAnnouncementPriority::High);
        }
    }

    /// Each group where it belongs now, or waiting.
    fn show_popups(self: &Rc<Self>) {
        let setup = self.setup.borrow();
        for ((unit, _, group), held) in self.popups.borrow_mut().iter_mut() {
            let monitors = self.monitors();
            let named = |name: &str| monitors.iter().find(|m| m.connector().is_some_and(|c| c == name));
            let own = held.spot.as_ref().and_then(|spot| named(spot.screen.as_deref()?));
            let Some(monitor) = own.or_else(|| named(&held.screen)).or(monitors.first()) else { continue };
            let rails = self.rails_of(Some(&held.screen));
            let rail =
                rails.iter().find(|r| held.spot.is_none() && r.under(unit, &held.place, (1, 1)).is_some());
            if rail.is_some() && rails.iter().any(Rail::is_open) {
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
                rail.and_then(|r| Some(At::Under(r.edge(), r.under(unit, &held.place, window.size())?)));
            window.put(&under.unwrap_or_else(|| At::Corner(held.spot.clone().unwrap_or_default())));
        }
    }

    // ── the bars ──

    fn monitors(&self) -> Vec<gdk::Monitor> {
        let all = self.display.monitors();
        (0..all.n_items()).filter_map(|i| all.item(i).and_downcast()).collect()
    }

    /// All of them: the one with the keyboard first, then those of the screen the user is on.
    fn rails(&self) -> Vec<Rail> {
        let here = self.compositor.as_ref().and_then(|c| c.focused_screen());
        let windows = self.windows.borrow();
        let mut all: Vec<_> =
            windows.iter().map(|((screen, edge), bar)| (screen, *edge, &bar.rail)).collect();
        let place = |edge| Edge::ALL.iter().position(|e| *e == edge);
        all.sort_by_key(|(screen, edge, rail)| {
            (!rail.holds(), Some(*screen) != here.as_ref(), *screen, place(*edge))
        });
        all.into_iter().map(|(_, _, rail)| rail.clone()).collect()
    }

    /// Those of a screen; with none said, the one the user is on.
    fn rails_of(&self, screen: Option<&str>) -> Vec<Rail> {
        let Some(screen) = screen else { return self.rails() };
        self.windows
            .borrow()
            .iter()
            .filter(|((s, _), _)| s == screen)
            .map(|(_, bar)| bar.rail.clone())
            .collect()
    }

    /// The keyboard to the bar of the screen the user is on (its first, when there are more), or back.
    fn nav(&self) {
        if let Some(rail) = self.rails().first() {
            rail.toggle_nav();
        }
    }

    /// Asks a pill, or all, whether they're there, and sees to those that don't answer.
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

    /// What's wrong, for the ⚠ box: in the user's files, and the pills that aren't there. The log has each when it comes.
    /// True: they're others than before.
    fn find_problems(&self, setup: &Setup) -> bool {
        // (what a pill said of an entry that's gone)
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

    /// Something was done with a pill. One that stopped has only the bar's own card.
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

    /// Nothing but these has changed: the bars stay as they are.
    fn tell_surroundings(&self) {
        let setup = self.setup.borrow();
        let (wanted, services) = (self.wanted.borrow(), self.services.borrow());
        self.hub.borrow_mut().set(&wanted, &services, &self.surroundings(&setup), &setup.keys);
    }

    /// Every screen's bars as the config has them now.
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
            // (by instance: a unit is a pill, or one instance of it)
            let there = |instance: &str| wanted.values().any(|i| i.contains_key(instance));
            views.at.retain(|(place, _), _| there(&place.instance));
            there(unit)
        });
        self.wanted.replace(wanted);
        self.services.replace(services);
        self.share.borrow_mut().set_on(setup.config.data().get("extras"));
        // (those taken off the bar)
        let known: Vec<_> = self.commands.borrow().keys().cloned().collect();
        known.iter().filter(|pill| !self.hub.borrow().is_there(pill)).for_each(|pill| self.forget(pill));
        self.find_problems(&setup);
        self.follow(&setup);

        let theme = Rc::new(setup.theme.clone());
        let keys = Rc::new(setup.keys.clone());
        let modes = self.modes.borrow();
        // (a mode with a bar of its own has its own steps too)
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
                    window.rail.connect_hidden(move || {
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
                window.rail.set(rows, manner, thickness);
                window.window.present();
            }
        }
        self.tell_who_is_seen();
        // (in the look there is now)
        self.popups.borrow_mut().retain(|(unit, instance, _), _| self.hub.borrow().has(unit, instance));
        self.popups.borrow_mut().values_mut().for_each(|held| held.window = None);
        let this = Rc::downgrade(self);
        glib::idle_add_local_once(move || {
            if let Some(this) = this.upgrade() {
                this.show_popups();
            }
        });
    }

    /// A pill that nobody sees needn't fetch anything.
    fn tell_who_is_seen(&self) {
        let (windows, here) = (self.windows.borrow(), !self.away.get());
        let shows = |pill: &str, instance: &str| windows.values().any(|bar| bar.rail.shows(pill, instance));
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
                // (an entry with several tabs: one for each, in its order)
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

    /// A bar's rows: the pills' boxes, ⚠ when something's wrong (on a screen's first bar), and ⋯.
    fn all_rows(
        self: &Rc<Self>,
        screen: &str,
        first: bool,
        bar: &Bar,
        theme: &Rc<Theme>,
    ) -> [Vec<TabBox>; 3] {
        let mut rows = self.rows(screen, bar, theme);
        // what's wrong is on every screen, at the start of its first bar's end
        if first && !self.problems.borrow().is_empty() {
            rows[2].insert(0, self.check(bar, theme, &self.setup.borrow()));
        }
        // ⋯, at the outer rows' inner ends
        let setup = self.setup.borrow();
        rows[0].push(more(bar, theme, &setup));
        rows[2].insert(0, more(bar, theme, &setup));
        rows
    }

    /// The bars again with the rows as they are now: an entry's tabs changed.
    fn rows_again(self: &Rc<Self>) {
        let windows: Vec<_> =
            self.windows.borrow().iter().map(|((s, e), w)| (s.clone(), *e, w.rail.clone())).collect();
        for (screen, edge, rail) in windows {
            let bars = self.bars(&self.setup.borrow(), &screen);
            let Some((i, bar)) = bars.iter().enumerate().find(|(_, b)| b.edge == edge) else { continue };
            let Some((manner, thickness)) = rail.manner() else { continue };
            let rows = self.all_rows(&screen, i == 0, bar, &manner.theme);
            rail.set(rows, manner, thickness);
        }
        self.tell_who_is_seen();
    }

    /// A button in the ⚠ box.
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

    /// The ⚠ box.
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
        tab.cards.borrow_mut().peek = Some(own::problems(&problems, setup));
        let said: Vec<_> = problems.iter().map(|p| setup.language.problem(p)).collect();
        let said = format!("{}: {}", setup.language.t("config_problems", &[]), said.join(". "));
        tab.problems(problems.len(), &said);
        TabBox { name: CHECK.into(), stays: true, anchor: false, grow: None, tabs: vec![tab] }
    }

    /// A tab as its pill has it: this screen's own, else the one for every screen.
    fn draw(&self, tab: &Tab, screen: &str) {
        let hub = self.hub.borrow();
        let Some((unit, state)) = hub.unit(&tab.pill, &tab.instance) else {
            // (left out: the ⚠ box says why)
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
        tab.cards.replace(cards);
    }

    /// A pill's tabs, on every bar.
    fn redraw(&self, unit: &str) {
        for ((screen, _), bar) in self.windows.borrow().iter() {
            bar.rail.for_tabs(|tab| {
                let its = self.hub.borrow().unit(&tab.pill, &tab.instance).is_some_and(|(u, _)| u == unit);
                if its {
                    self.draw(tab, screen);
                    bar.rail.refresh(tab);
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
            // (an entry it doesn't have, or has no more)
            if let What::Shows(place, ..) | What::Hides(place) = &said.what
                && !self.hub.borrow().has(&said.unit, &place.instance)
            {
                log::info!("{}: \"{}\" isn't one of its instances", said.unit, place.instance);
                continue;
            }
            let anew = self.tabs.borrow().get(&said.unit).is_none_or(|views| views.run != said.run);
            if anew {
                // (started again: what it showed before has been there until now)
                self.forget(&said.unit);
                let views = Views { run: said.run, ..Views::default() };
                self.tabs.borrow_mut().insert(said.unit.clone(), views);
            }
            if let What::Says(message) = said.what {
                // (a card opens as it was last shown, not as it was before that)
                if let FromPill::Open { .. } = *message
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

/// One of `"cardTimes"`.
fn card_time(setup: &Setup, key: &str) -> Duration {
    let ms = setup.config.get("cardTimes", key).and_then(Json::as_f64).unwrap_or_default();
    Duration::from_millis(ms.clamp(0.0, 10_000.0) as u64)
}

fn look(bar: &Bar, theme: &Rc<Theme>, text: bool) -> Look {
    let side = bar.edge.is_side().then_some(Side { characters: if bar.wide { 4 } else { 2 }, text });
    Look { theme: theme.clone(), side, folded: false, ink: None }
}

/// A shell's command line, on its own: it goes on when the bar stops.
fn start(line: &str) {
    run(&shell(line));
}

/// (systemd would put in its own for a `${…}` or `$$` that's the shell's)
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

/// In the user's own editor.
fn open_file(file: &Path) {
    let uri = gio::File::for_path(file).uri();
    if let Err(e) = gio::AppInfo::launch_default_for_uri(&uri, gio::AppLaunchContext::NONE) {
        log::warn!("{}: can't be opened: {e}", file.display());
    }
}

/// How its cards say things. `own`: the pill's `"dateTime"`.
fn says(setup: &Setup, own: Option<&Json>) -> Says {
    let percent = setup.language.t("percent", &[("n", "{n}".into())]);
    Says { twelve: twelve(setup, own), percent: percent.into() }
}

/// Whether a pill's clock has 12 hours: its own `"dateTime"`, else the config's, else the language's.
fn twelve(setup: &Setup, own: Option<&Json>) -> bool {
    let all = [own, setup.config.data().get("dateTime")];
    let all: Vec<_> = all.into_iter().flatten().filter_map(Json::as_object).collect();
    clock::is_twelve(&all, &setup.language.locale)
}

/// What every pill is told of the setup.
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
        // (each pill is told its own)
        keys: BTreeMap::new(),
        service: false,
        screen_reader: false,
        mode: None,
    }
}

/// The user's config as it works now, for a start with a broken one.
fn keep(setup: &Setup) -> io::Result<()> {
    let Some(text) = setup.to_keep() else { return Ok(()) };
    write_whole(&setup.folders.last_good_config(), text)
}

/// Whole or not at all.
fn write_whole(path: &Path, text: &str) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let new = path.with_extension("ostrobar-new");
    std::fs::write(&new, text)?;
    // (who may read it stays as it was)
    if let Ok(old) = std::fs::metadata(path) {
        std::fs::set_permissions(&new, old.permissions())?;
    }
    std::fs::rename(new, path)
}

/// One of the bar's own files, if it's there and right.
fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}
