//! Runs the pills' programs. Each one is written to and read from in threads of its own, so the bar never
//! waits for a pill. What a pill says is read, checked and kept there, and the bar gets complete views.
//!
//! A pill that ends, doesn't answer or says too much harms only itself. It is started again after pauses that
//! get longer, and stays stopped after some crashes in a row.

use crate::scope::Scopes;
use async_channel::{Receiver, Sender};
use gtk4::glib;
use ostrobar_core::{
    Object,
    folders::Folders,
    formats,
    keys::Keys,
    limits::{self, Throttle},
    pills::{self, InstalledPill, Instances, MissingPart, ProtocolForm},
};
use ostrobar_protocol::{
    API_VERSION, check,
    line::{self, Line},
    message::{FromPill, Place, Surroundings, ToPill},
    simple,
    view::{Part, View},
};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque},
    io::{self, BufReader, Read, Write},
    os::unix::process::ExitStatusExt,
    process::{Child, ChildStdin, ExitStatus, Stdio},
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{self, SyncSender, TrySendError},
    },
    thread,
    time::{Duration, Instant},
};

/// How many messages can wait for a pill that doesn't read them. Any more are dropped.
const MAX_WAITING_MESSAGES: usize = 256;
/// The most views that a pill may have at once. A pill needs its instances times the screens, and this leaves
/// room to spare.
const MAX_VIEWS: usize = 256;
/// The most tabs that an entry may have.
const MAX_TABS: usize = 64;
/// The most problems that a pill may report for an entry, and the most characters in each.
const MAX_PROBLEMS: usize = 8;
const MAX_PROBLEM_CHARACTERS: usize = 300;
/// The most bytes in a tab's id.
const MAX_TAB_ID_BYTES: usize = 64;
/// The most characters that a pill may show large on the screen.
const MAX_LARGE_CHARACTERS: usize = 4;
/// How long a pill has to end by itself after it was told to.
pub const STOP_TIME_LIMIT: Duration = Duration::from_secs(2);
/// How many messages a pill may send at once, and how many per second after that, which is a little more than
/// one for each frame. A long message counts as several. A pill that sends more is read more slowly, so it
/// has to wait.
const MESSAGE_RATE: (f64, f64) = (200.0, 100.0);
/// A message counts as one more for each time it has this many bytes.
const BYTES_PER_MESSAGE: f64 = 8192.0;
/// How many lines a pill may write to the log at once, and how many per second after that. Any more are left
/// out and counted.
const LOG_LINE_RATE: (f64, f64) = (50.0, 2.0);

#[derive(Debug)]
pub struct PillOutput {
    /// The name of the program that said it: the pill's name, or the instance's name for a pill of the simple
    /// form.
    pub unit: String,
    /// The run of the program that said it. What an earlier run still had to say doesn't count.
    pub run_number: u64,
    pub event: PillEvent,
}

#[derive(Debug)]
pub enum PillEvent {
    ViewShown(Place, Part, Box<View>),
    PlaceHidden(Place),
    /// A message that isn't about how the pill looks, such as its commands, a card to open or something for
    /// another pill.
    MessageSent(Box<FromPill>),
    /// Why something that the pill sent can't be shown.
    Refused(String),
    /// The answer to the ping with this number.
    PingAnswered(u64),
}

/// How a pill is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PillState {
    Running,
    /// The pill doesn't answer.
    Silent,
    /// The pill has crashed, and will be started again in a moment.
    WaitingToRestart,
    /// The pill has crashed too often, or couldn't be started. The user has to start it again.
    Stopped,
    /// A pill of the simple form that has ended by itself without an error. What it showed last stays.
    Finished,
}

pub struct PillRunner {
    folders: Folders,
    scopes: Scopes,
    /// The pills' programs by unit, see [`PillOutput::unit`].
    units: HashMap<String, Unit>,
    missing: BTreeMap<String, MissingPart>,
    /// The programs that were told to end but haven't ended yet, by run.
    ending: HashMap<u64, RunningProgram>,
    run_count: u64,
    ping_count: u64,
    output_sender: Sender<PillOutput>,
    ended_sender: Sender<(u64, ExitStatus)>,
}

/// A program that belongs on the bar, whether it is running or not.
struct Unit {
    pill: String,
    found_pill: InstalledPill,
    instances: Instances,
    surroundings: Surroundings,
    state: UnitState,
    /// How many times it has crashed in a row.
    crashes: u32,
    /// The last lines that it wrote on stderr. They are shown on its card if it has stopped.
    error_lines: ErrorLines,
    /// Whether the pill is shown on a screen, as the pill was last told.
    is_visible: bool,
    /// Whether the user is away, as the pill was last told.
    is_user_away: bool,
}

/// What a unit's program is doing. What only a running program has is only here while it runs.
enum UnitState {
    Running(RunningProgram),
    WaitingToRestart,
    Stopped,
    /// The number of the run. What the program sent just before it ended may not have been read yet, and it is shown.
    Finished(u64),
}

/// Whether a program answers the bar. The numbers are those of the ping that it hasn't answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PingState {
    Answered,
    Waiting(u64),
    Silent(u64),
}

type ErrorLines = Arc<Mutex<VecDeque<String>>>;
/// How many of those lines are kept.
const MAX_ERROR_LINES: usize = 6;

struct RunningProgram {
    run_number: u64,
    scope: String,
    child: Child,
    started_at: Instant,
    messages: MessageQueue,
    ping_state: PingState,
    /// Why the bar killed it, if the bar did.
    kill_reason: Option<&'static str>,
}

/// What a program is told, in order.
struct MessageQueue {
    sender: SyncSender<ToPill>,
    /// Where its cards are open, as it was last told.
    open_places: RefCell<HashSet<Place>>,
}

impl MessageQueue {
    /// Adds a message, or returns false if too many are waiting already.
    fn send(&self, message: ToPill) -> bool {
        match &message {
            ToPill::Opened { place, .. } => _ = self.open_places.borrow_mut().insert(place.clone()),
            ToPill::Closed { place, .. } => _ = self.open_places.borrow_mut().remove(place),
            _ => {}
        }
        !matches!(self.sender.try_send(message), Err(TrySendError::Full(_)))
    }

    /// Says that the cards of all other instances are closed, because they are going away. Nothing can be said
    /// about them afterwards.
    fn close_cards_except(&self, instances: &Instances) {
        let is_going_away = |place: &&Place| !instances.contains_key(&place.instance);
        let places: Vec<_> = self.open_places.borrow().iter().filter(is_going_away).cloned().collect();
        for place in places {
            self.send(ToPill::Closed { place, by_tab: false });
        }
    }
}

/// What should happen after a program has ended.
#[derive(Debug)]
pub struct EndedPill {
    pub unit: String,
    /// How long to wait before starting it again. None if it isn't to be started.
    pub restart_delay: Option<Duration>,
}

impl PillRunner {
    /// Returns the runner, with a channel for what the pills say and one for the runs that have ended. The first
    /// channel holds only a little, so a pill that says more has to wait.
    pub fn new(folders: Folders) -> (Self, Receiver<PillOutput>, Receiver<(u64, ExitStatus)>) {
        let (output_sender, output_receiver) = async_channel::bounded(64);
        let (ended_sender, ended_receiver) = async_channel::unbounded();
        let runner = Self {
            folders,
            scopes: Scopes::new(),
            units: HashMap::new(),
            missing: BTreeMap::new(),
            ending: HashMap::new(),
            run_count: 0,
            ping_count: 0,
            output_sender,
            ended_sender,
        };
        (runner, output_receiver, ended_receiver)
    }

    /// Sets which pills should run, and with which entries. Pills are started and stopped as needed, and the
    /// others are told what has changed. `services` are the pills that aren't on a bar.
    pub fn update_pills(
        &mut self,
        wanted_pills: &BTreeMap<String, Instances>,
        services: &BTreeSet<String>,
        surroundings: &Surroundings,
        keys: &Keys,
    ) {
        self.missing.clear();
        let mut units = BTreeMap::new();
        for (pill, wanted_instances) in wanted_pills {
            match InstalledPill::new(&self.folders, pill) {
                Err(reason) => _ = self.missing.insert(pill.clone(), reason),
                Ok(pill_info) if services.contains(pill) && pill_info.service_description().is_none() => {
                    self.missing.insert(pill.clone(), MissingPart::Service);
                }
                Ok(pill_info) => {
                    let filled_instances = pill_info.with_default_settings(wanted_instances);
                    match pill_info.protocol_form() {
                        ProtocolForm::Full => {
                            _ = units.insert(pill.clone(), (pill, pill_info, filled_instances))
                        }
                        ProtocolForm::Simple => {
                            units.extend(filled_instances.into_iter().map(|(instance, settings)| {
                                (instance.clone(), (pill, pill_info.clone(), [(instance, settings)].into()))
                            }))
                        }
                    }
                }
            }
        }
        let removed_units: Vec<_> =
            self.units.keys().filter(|unit| !units.contains_key(*unit)).cloned().collect();
        for unit in removed_units {
            self.stop(&unit);
        }
        for (unit_name, (pill, pill_info, instances)) in units {
            let keys = keys.pill_keys(pill, pill_info.config.get("keys"));
            let surroundings =
                Surroundings { keys, runs_in_background: services.contains(pill), ..surroundings.clone() };
            if let Some(unit) = self.units.get_mut(&unit_name) {
                let needs_restart = match pill_info.protocol_form() {
                    ProtocolForm::Full => false,
                    ProtocolForm::Simple => {
                        // A pill of the simple form is told these only when it starts, so it has to be
                        // started again when one of them changes.
                        let (old, new) = (&unit.surroundings, &surroundings);
                        unit.instances != instances
                            || (&old.language, &old.date_time, &old.units)
                                != (&new.language, &new.date_time, &new.units)
                    }
                };
                let is_same_program = unit.found_pill.protocol_form() == pill_info.protocol_form()
                    && (&unit.found_pill.program, unit.found_pill.changed_at)
                        == (&pill_info.program, pill_info.changed_at);
                if is_same_program && !needs_restart {
                    unit.found_pill = pill_info;
                    if unit.instances != instances {
                        unit.instances = instances;
                        if let UnitState::Running(program) = &unit.state {
                            program.messages.close_cards_except(&unit.instances);
                        }
                        unit.send(ToPill::Settings { instances: unit.instances.clone() });
                    }
                    if unit.surroundings != surroundings {
                        unit.surroundings = surroundings.clone();
                        unit.send(ToPill::Surroundings { surroundings: surroundings.clone() });
                    }
                    continue;
                }
                self.stop(&unit_name);
            }
            let unit = Unit {
                pill: pill.clone(),
                found_pill: pill_info,
                instances,
                surroundings,
                state: UnitState::Stopped,
                crashes: 0,
                error_lines: ErrorLines::default(),
                is_visible: true,
                is_user_away: false,
            };
            self.units.insert(unit_name.clone(), unit);
            self.start(&unit_name);
        }
    }

    /// Returns the name of the pill that a unit runs.
    pub fn pill_of_unit(&self, unit: &str) -> Option<&str> {
        self.units.get(unit).map(|unit| unit.pill.as_str())
    }

    /// Returns the unit that shows an instance of a pill, and how it is doing.
    pub fn find_unit(&self, pill: &str, instance: &str) -> Option<(&str, PillState)> {
        [pill, instance].into_iter().find_map(|name| {
            let (name, unit) = self.units.get_key_value(name)?;
            (unit.pill == pill && unit.instances.contains_key(instance))
                .then_some((name.as_str(), unit.state.pill_state()))
        })
    }

    /// Returns the last lines that a pill wrote on stderr.
    pub fn error_lines(&self, unit: &str) -> Vec<String> {
        let error_lines =
            self.units.get(unit).map(|u| u.error_lines.lock().unwrap_or_else(PoisonError::into_inner));
        error_lines.map(|e| e.iter().cloned().collect()).unwrap_or_default()
    }

    /// Returns the keys that a pill comes with, before any changes by the user.
    pub fn default_keys(&self, pill: &str) -> Option<&serde_json::Value> {
        self.units.values().find(|u| u.pill == pill)?.found_pill.config.get("keys")
    }

    /// Returns one of a pill's settings: the user's value, or the pill's default.
    pub fn setting(&self, pill: &str, instance: &str, key: &str) -> Option<&serde_json::Value> {
        self.units.values().find(|u| u.pill == pill)?.instances.get(instance)?.get(key)
    }

    pub fn has_instance(&self, unit: &str, instance: &str) -> bool {
        self.units.get(unit).is_some_and(|u| u.instances.contains_key(instance))
    }

    /// Whether the unit is still there.
    pub fn has_unit(&self, unit: &str) -> bool {
        self.units.contains_key(unit)
    }

    pub fn shows_side_text(&self, pill: &str, settings: &Object) -> bool {
        self.units
            .values()
            .find(|u| u.pill == pill)
            .is_some_and(|u| u.found_pill.shows_text_on_side(settings))
    }

    /// Returns the pills that can't be run, and why.
    pub fn missing(&self) -> &BTreeMap<String, MissingPart> {
        &self.missing
    }

    pub fn send(&self, unit: &str, message: ToPill) {
        if let Some(unit) = self.units.get(unit) {
            unit.send(message);
        }
    }

    /// Tells each pill whether any of its instances is shown and whether the user is away, if that has changed.
    pub fn update_visibility(&mut self, is_user_away: bool, is_visible: impl Fn(&str, &str) -> bool) {
        for unit in self.units.values_mut() {
            let is_visible_now = unit.instances.keys().any(|instance| is_visible(&unit.pill, instance));
            if (is_visible_now, is_user_away) != (unit.is_visible, unit.is_user_away) {
                (unit.is_visible, unit.is_user_away) = (is_visible_now, is_user_away);
                unit.send(ToPill::Visible { visible: is_visible_now, user_away: is_user_away });
            }
        }
    }

    /// Whether this comes from the run of the program that is going on now.
    pub fn is_current_run(&self, output: &PillOutput) -> bool {
        self.units.get(&output.unit).is_some_and(|u| u.state.run_number() == Some(output.run_number))
    }

    /// Asks one pill or all of them whether they still answer. Returns the number of the ping, or None if
    /// there was nobody to ask. Call [`Self::mark_silent`] and then [`Self::kill_unanswering`] with that number, each after
    /// a while.
    ///
    /// Pills of the simple form aren't asked, because they have no way to answer.
    pub fn ping(&mut self, only_unit: Option<&str>) -> Option<u64> {
        self.ping_count += 1;
        let mut sent_ping = None;
        for (name, unit) in &mut self.units {
            let UnitState::Running(program) = &mut unit.state else { continue };
            let can_ask = unit.found_pill.protocol_form() == ProtocolForm::Full
                && program.ping_state == PingState::Answered;
            if can_ask && only_unit.is_none_or(|only| only == name) {
                program.ping_state = PingState::Waiting(self.ping_count);
                unit.send(ToPill::Ping { request: self.ping_count });
                sent_ping = Some(self.ping_count);
            }
        }
        sent_ping
    }

    /// Returns whether the pill was silent before this answer.
    pub fn handle_answer(&mut self, unit: &str, request: u64) -> bool {
        let Some(UnitState::Running(program)) = self.units.get_mut(unit).map(|u| &mut u.state) else {
            return false;
        };
        let was_silent = program.ping_state == PingState::Silent(request);
        if was_silent || program.ping_state == PingState::Waiting(request) {
            program.ping_state = PingState::Answered;
        }
        was_silent
    }

    /// Marks the pills that haven't answered this ping yet as silent, and returns them.
    pub fn mark_silent(&mut self, request: u64) -> Vec<String> {
        let mut silent_units = Vec::new();
        for (name, unit) in &mut self.units {
            if let UnitState::Running(program) = &mut unit.state
                && program.ping_state == PingState::Waiting(request)
            {
                log::warn!("{name}: doesn't answer");
                program.ping_state = PingState::Silent(request);
                silent_units.push(name.clone());
            }
        }
        silent_units
    }

    /// Kills the pills that still haven't answered this ping. This counts as a crash.
    pub fn kill_unanswering(&mut self, request: u64) {
        for unit in self.units.values_mut() {
            if let UnitState::Running(program) = &mut unit.state
                && [PingState::Waiting(request), PingState::Silent(request)].contains(&program.ping_state)
            {
                program.kill_reason = Some("it didn't answer");
                program.kill(&self.scopes);
            }
        }
    }

    /// Deals with the end of a program. Returns None if the program was meant to end.
    pub fn handle_end(&mut self, run_number: u64, status: ExitStatus) -> Option<EndedPill> {
        if let Some(program) = self.ending.remove(&run_number) {
            // End what the program started too, in case it left something running.
            self.scopes.kill(&program.scope);
            return None;
        }
        let (name, unit) = self
            .units
            .iter_mut()
            .find(|(_, u)| matches!(&u.state, UnitState::Running(p) if p.run_number == run_number))?;
        let ended_pill = |restart_delay| Some(EndedPill { unit: name.clone(), restart_delay });
        // What it sent just before it ended may not have been read yet. After a crash it must not be shown, since nobody can
        // remove it.
        let UnitState::Running(program) = std::mem::replace(&mut unit.state, UnitState::Stopped) else {
            return None;
        };
        self.scopes.kill(&program.scope);
        if status.success() && unit.found_pill.protocol_form() == ProtocolForm::Simple {
            log::info!("{name}: done");
            unit.state = UnitState::Finished(run_number);
            return ended_pill(None);
        }
        let memory_limit = unit.found_pill.limits().memory_mb;
        let reason = match program.kill_reason {
            Some(reason) => reason.into(),
            // Nothing else ends a pill with this signal.
            None if status.signal() == Some(SIGKILL) => {
                format!("killed, most likely for using more than its {memory_limit} MB of memory")
            }
            None => status.to_string(),
        };
        unit.crashes =
            if program.started_at.elapsed() > limits::STABLE_RUN_TIME { 1 } else { unit.crashes + 1 };
        let restart_delay = limits::restart_delay(unit.crashes);
        if restart_delay.is_some() {
            unit.state = UnitState::WaitingToRestart;
        }
        match restart_delay {
            Some(pause) => log::warn!("{name}: ended ({reason}); again in {} s", pause.as_secs()),
            None => log::warn!("{name}: ended ({reason}) {} times in a row: it stays stopped", unit.crashes),
        }
        ended_pill(restart_delay)
    }

    /// Starts a pill again after the pause. In the meantime it may have been taken off the bar or started in
    /// another way, and then nothing happens.
    pub fn restart_after_crash(&mut self, name: &str) {
        if self.units.get(name).is_some_and(|u| matches!(u.state, UnitState::WaitingToRestart)) {
            self.start(name);
        }
    }

    /// Starts a stopped pill again because the user asks for it.
    pub fn restart(&mut self, name: &str) {
        let Some(unit) = self.units.get_mut(name) else { return };
        if !matches!(unit.state, UnitState::Running(_)) {
            unit.crashes = 0;
            self.start(name);
        }
    }

    fn start(&mut self, name: &str) {
        let Some(unit) = self.units.get_mut(name) else { return };
        self.run_count += 1;
        let starter =
            ProgramStarter { name, run_number: self.run_count, scopes: &self.scopes, folders: &self.folders };
        match starter.start(unit, &self.output_sender) {
            Ok(program) => {
                log::info!("{name}: started");
                let (run_number, ended) = (program.run_number, self.ended_sender.clone());
                if let Ok(pid) = i32::try_from(program.child.id()) {
                    glib::child_watch_add_local(glib::Pid(pid), move |_, status| {
                        // This fails if the bar is closing, but then nobody needs to know.
                        _ = ended.try_send((run_number, ExitStatus::from_raw(status)));
                    });
                }
                unit.state = UnitState::Running(program);
            }
            Err(e) => {
                // Trying again wouldn't help: the program can't be run, or there can't be any more processes.
                log::warn!("{name}: can't be started: {e}");
                unit.state = UnitState::Stopped;
            }
        }
    }

    fn stop(&mut self, name: &str) {
        let Some(UnitState::Running(program)) = self.units.remove(name).map(|u| u.state) else { return };
        log::info!("{name}: stopped");
        // A pill that doesn't read its messages may not get this one. It is killed in a moment, see
        // [`Self::kill_ending`].
        program.messages.send(ToPill::Bye);
        self.ending.insert(program.run_number, program);
    }

    /// Kills the programs that were told to end [`STOP_TIME_LIMIT`] ago and are still running.
    pub fn kill_ending(&mut self, run_numbers: &[u64]) {
        for run_number in run_numbers {
            if let Some(program) = self.ending.get_mut(run_number) {
                program.kill(&self.scopes);
            }
        }
    }

    pub fn ending_run_numbers(&self) -> Vec<u64> {
        self.ending.keys().copied().collect()
    }

    /// Stops all pills because the bar is closing. Together they get [`STOP_TIME_LIMIT`] to end by themselves, and
    /// are then killed.
    pub fn stop_all(&mut self) {
        let running_program = |unit: Unit| match unit.state {
            UnitState::Running(program) => Some(program),
            _ => None,
        };
        let mut programs: Vec<_> = self.units.drain().filter_map(|(_, u)| running_program(u)).collect();
        for program in &programs {
            program.messages.send(ToPill::Bye);
        }
        programs.extend(self.ending.drain().map(|(_, p)| p));
        let check_interval = Duration::from_millis(10);
        for _ in 0..(STOP_TIME_LIMIT.as_millis() / check_interval.as_millis()) {
            // If this returns an error, the program has ended and its result was already collected.
            if programs.iter_mut().all(|p| !matches!(p.child.try_wait(), Ok(None))) {
                break;
            }
            thread::sleep(check_interval);
        }
        for program in &mut programs {
            program.kill(&self.scopes);
        }
    }
}

const SIGKILL: i32 = 9;

impl Unit {
    fn send(&self, message: ToPill) {
        let UnitState::Running(program) = &self.state else { return };
        if !program.messages.send(message) {
            log::warn!("{}: doesn't read what it's told", self.pill);
        }
    }
}

impl UnitState {
    fn pill_state(&self) -> PillState {
        match self {
            Self::Running(program) if matches!(program.ping_state, PingState::Silent(_)) => PillState::Silent,
            Self::Running(_) => PillState::Running,
            Self::WaitingToRestart => PillState::WaitingToRestart,
            Self::Stopped => PillState::Stopped,
            Self::Finished(_) => PillState::Finished,
        }
    }

    /// The run whose messages are shown.
    fn run_number(&self) -> Option<u64> {
        match self {
            Self::Running(program) => Some(program.run_number),
            Self::Finished(run_number) => Some(*run_number),
            Self::WaitingToRestart | Self::Stopped => None,
        }
    }
}

impl RunningProgram {
    /// Kills the program and everything it has started. This is only for a program whose end hasn't been
    /// reported yet: until then, its process id can't belong to another program.
    fn kill(&mut self, scopes: &Scopes) {
        _ = self.child.kill();
        scopes.kill(&self.scope);
    }
}

/// What is needed to start a program.
struct ProgramStarter<'a> {
    name: &'a str,
    run_number: u64,
    scopes: &'a Scopes,
    folders: &'a Folders,
}

impl ProgramStarter<'_> {
    fn start(&self, unit: &Unit, output_sender: &Sender<PillOutput>) -> io::Result<RunningProgram> {
        let state_folder = self.folders.pill_state_folder(&unit.pill);
        std::fs::create_dir_all(&state_folder)?;
        // The name of a scope must never be used twice. The bar's process id makes the names differ after a
        // restart.
        let scope = format!("ostrobar-{}-{}-{}", std::process::id(), self.run_number, unit.pill);
        let form = unit.found_pill.protocol_form();
        let mut command = unit.found_pill.command_to_run(&self.folders.shipped, |program| {
            self.scopes.command(&scope, program, unit.found_pill.limits())
        });
        if form == ProtocolForm::Simple {
            let settings = unit.instances.values().next().cloned().unwrap_or_default();
            command.env(pills::SETTINGS_VARIABLE, serde_json::to_string(&settings)?);
            command.env(pills::LANGUAGE_VARIABLE, &unit.surroundings.language);
            let Surroundings { date_time, units, locale, .. } = &unit.surroundings;
            command.env(
                pills::FORMATS_VARIABLE,
                formats::formats_for_pill(&settings, date_time, units, locale).to_string(),
            );
        }
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = command.current_dir(&unit.found_pill.folder).spawn()?;
        let pipes = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let (Some(stdin), Some(stdout), Some(stderr)) = pipes else {
            return Err(io::Error::other("no pipes"));
        };
        let (message_sender, messages) = mpsc::sync_channel(MAX_WAITING_MESSAGES);
        // Starts the threads that talk with the program.
        let start_threads = || {
            let thread_builder =
                |purpose: &str| thread::Builder::new().name(format!("{} {purpose}", unit.pill));
            thread_builder("in").spawn(move || write_messages(stdin, &messages, form))?;
            thread_builder("log").spawn({
                let (name, error_lines) = (self.name.to_owned(), unit.error_lines.clone());
                error_lines.lock().unwrap_or_else(PoisonError::into_inner).clear();
                move || copy_errors(&name, stderr, &error_lines)
            })?;
            thread_builder("out").spawn({
                let mut reader = OutputReader {
                    name: self.name.into(),
                    pill: unit.pill.clone(),
                    form,
                    run_number: self.run_number,
                    output_sender: output_sender.clone(),
                    views: HashMap::new(),
                    pill_log: PillLog::new(self.name),
                };
                move || reader.read_output(stdout)
            })
        };
        if let Err(e) = start_threads() {
            _ = child.kill();
            _ = child.wait();
            return Err(e);
        }
        let program = RunningProgram {
            run_number: self.run_number,
            scope,
            child,
            started_at: Instant::now(),
            messages: MessageQueue { sender: message_sender, open_places: RefCell::default() },
            ping_state: PingState::Answered,
            kill_reason: None,
        };
        for message in [
            ToPill::Hello {
                api: API_VERSION,
                pill: unit.pill.clone(),
                instances: unit.instances.clone(),
                surroundings: unit.surroundings.clone(),
                state_dir: state_folder.display().to_string(),
            },
            ToPill::Visible { visible: unit.is_visible, user_away: unit.is_user_away },
        ] {
            program.messages.send(message);
        }
        Ok(program)
    }
}

fn write_messages(mut stdin: ChildStdin, messages: &mpsc::Receiver<ToPill>, form: ProtocolForm) {
    // A pill of the simple form is told only once that its card is open. It has a single card, which is shown
    // both as a peek and pinned.
    let mut open_places = HashSet::new();
    for message in messages {
        let is_repeated = match &message {
            ToPill::Opened { place, .. } => !open_places.insert(place.clone()),
            ToPill::Closed { place, .. } => !open_places.remove(place),
            _ => false,
        };
        let line = match form {
            ProtocolForm::Simple if is_repeated => None,
            ProtocolForm::Full => serde_json::to_string(&message).ok(),
            ProtocolForm::Simple => simple::event_line(&message),
        };
        let is_closed = line.is_some_and(|line| stdin.write_all(format!("{line}\n").as_bytes()).is_err());
        if is_closed || message == ToPill::Bye {
            return;
        }
    }
}

/// Copies what a pill writes on stderr to the bar's log, and keeps the last lines.
fn copy_errors(name: &str, stderr: impl Read, error_lines: &ErrorLines) {
    let mut reader = BufReader::new(stderr);
    let mut pill_log = PillLog::new(name);
    loop {
        match line::read_line(&mut reader, 4096) {
            Ok(Line::Text(text)) => {
                pill_log.write(log::Level::Warn, &text);
                let mut error_lines = error_lines.lock().unwrap_or_else(PoisonError::into_inner);
                error_lines.push_back(text);
                while error_lines.len() > MAX_ERROR_LINES {
                    error_lines.pop_front();
                }
            }
            Ok(Line::Refused(reason)) => pill_log.write(log::Level::Warn, &format!("(a line {reason})")),
            Ok(Line::End) | Err(_) => return,
        }
    }
}

/// Writes a pill's lines to the log, but no more than anyone could read.
struct PillLog {
    name: String,
    throttle: Throttle,
    left_out_count: u64,
}

impl PillLog {
    fn new(name: &str) -> Self {
        Self {
            name: name.into(),
            throttle: Throttle::new(LOG_LINE_RATE.0, LOG_LINE_RATE.1, Instant::now()),
            left_out_count: 0,
        }
    }

    fn write(&mut self, level: log::Level, text: &str) {
        if !self.throttle.take_one_if_available(Instant::now()) {
            self.left_out_count += 1;
            return;
        }
        self.write_left_out();
        log::log!(level, "{}: {text}", self.name);
    }

    fn write_left_out(&mut self) {
        if self.left_out_count > 0 {
            log::info!("{}: ({} lines left out)", self.name, std::mem::take(&mut self.left_out_count));
        }
    }
}

impl Drop for PillLog {
    fn drop(&mut self) {
        self.write_left_out();
    }
}

struct OutputReader {
    name: String,
    pill: String,
    form: ProtocolForm,
    run_number: u64,
    output_sender: Sender<PillOutput>,
    /// What the pill shows now. Updates are applied to these views.
    views: HashMap<(Place, Part), View>,
    pill_log: PillLog,
}

impl OutputReader {
    fn read_output(&mut self, stdout: impl Read) {
        let mut reader = BufReader::new(stdout);
        let mut throttle = Throttle::new(MESSAGE_RATE.0, MESSAGE_RATE.1, Instant::now());
        loop {
            let line = line::read_line(&mut reader, check::MAX_LINE_BYTES);
            let byte_count = match &line {
                Ok(Line::Text(text)) => text.len() as f64,
                _ => 0.0,
            };
            let pause = throttle.take_amount(1.0 + byte_count / BYTES_PER_MESSAGE, Instant::now());
            if !pause.is_zero() {
                self.pill_log.write(log::Level::Warn, "says too much: it's read more slowly");
                thread::sleep(pause);
            }
            let text = match line {
                Ok(Line::Text(text)) => text,
                Ok(Line::Refused(reason)) => {
                    self.refuse(&format!("a message {reason}"));
                    continue;
                }
                Ok(Line::End) => return,
                Err(e) => {
                    return self.pill_log.write(log::Level::Warn, &format!("can't be listened to: {e}"));
                }
            };
            match self.form {
                ProtocolForm::Full => match serde_json::from_str(&text) {
                    Ok(message) => self.handle_message(message),
                    Err(e) => self.refuse(&format!("a message that can't be read: {e}")),
                },
                ProtocolForm::Simple => self.handle_simple_line(&text),
            }
        }
    }

    /// Reads a line from a pill of the simple form. The line holds everything that the pill shows.
    fn handle_simple_line(&mut self, text: &str) {
        let simple::SimpleViews { tab, peek } = match simple::read_views(text, &self.pill) {
            Ok(simple_view) => simple_view,
            Err(reason) => return self.refuse(&format!("a line that can't be read: {reason}")),
        };
        let place = Place::for_instance(self.name.clone());
        let Some(tab) = tab else { return self.handle_message(FromPill::Hide { place }) };
        self.handle_message(FromPill::Show { place: place.clone(), part: Part::Tab, view: tab });
        if let Some(view) = peek {
            self.handle_message(FromPill::Show { place, part: Part::Peek, view });
        }
    }

    fn refuse(&mut self, reason: &str) {
        self.pill_log.write(log::Level::Warn, reason);
        self.send_event(PillEvent::Refused(reason.into()));
    }

    fn handle_message(&mut self, message: FromPill) {
        match message {
            FromPill::Show { place, part, view } => {
                let key = (place, part);
                let report = check::check_view(&view);
                self.log_report(&report);
                if !report.is_accepted() {
                    let reason = report.errors.first().map(ToString::to_string).unwrap_or_default();
                    return self.send_event(PillEvent::Refused(reason));
                }
                if self.views.len() >= MAX_VIEWS && !self.views.contains_key(&key) {
                    return self.refuse(&format!("shows more than {MAX_VIEWS} views"));
                }
                self.views.insert(key.clone(), view);
                self.send_view(key);
            }
            FromPill::Update { place, part, nodes } => {
                let key = (place, part);
                let Some(view) = self.views.get_mut(&key) else {
                    return self.refuse(&format!("changes a {part:?} it hasn't shown"));
                };
                let report = check::update_view(view, nodes);
                self.log_report(&report);
                if report.is_accepted() {
                    self.send_view(key);
                }
            }
            FromPill::Hide { place } => {
                self.views.retain(|(shown_place, _), _| *shown_place != place);
                self.send_event(PillEvent::PlaceHidden(place));
            }
            FromPill::Tabs { ref place, ref tabs } => {
                let has_duplicate = tabs.iter().enumerate().any(|(i, id)| tabs[..i].contains(id));
                if tabs.len() > MAX_TABS || tabs.iter().any(|id| id.len() > MAX_TAB_ID_BYTES) || has_duplicate
                {
                    return self.refuse(&format!(
                        "tabs: at most {MAX_TABS}, each once, an id at most {MAX_TAB_ID_BYTES} bytes"
                    ));
                }
                let is_same_instance = |shown_place: &Place| {
                    shown_place.instance == place.instance && shown_place.screen == place.screen
                };
                self.views.retain(|(shown_place, _), _| {
                    !is_same_instance(shown_place)
                        || shown_place.tab.as_ref().is_none_or(|id| tabs.contains(id))
                });
                self.send_event(PillEvent::MessageSent(Box::new(message)));
            }
            FromPill::SettingsProblems { problems: ref says, .. }
                if says.len() > MAX_PROBLEMS
                    || says.iter().any(|problem| problem.chars().count() > MAX_PROBLEM_CHARACTERS) =>
            {
                self.refuse(&format!(
                    "wrong: at most {MAX_PROBLEMS}, each at most {MAX_PROBLEM_CHARACTERS} characters"
                ));
            }
            FromPill::Large { ref text, .. } if text.chars().count() > MAX_LARGE_CHARACTERS => {
                self.refuse(&format!("large: at most {MAX_LARGE_CHARACTERS} characters"));
            }
            FromPill::Popups { ref popups, ref more, .. } => {
                let report = check::check_popups(popups, more.as_ref());
                self.log_report(&report);
                match report.errors.first() {
                    Some(reason) => self.refuse(&reason.clone()),
                    None => self.send_event(PillEvent::MessageSent(Box::new(message))),
                }
            }
            FromPill::Hello { api, .. } => {
                if api > API_VERSION {
                    self.pill_log
                        .write(log::Level::Info, &format!("speaks version {api}, this bar {API_VERSION}"));
                }
                self.send_event(PillEvent::MessageSent(Box::new(message)));
            }
            FromPill::Pong { request } => self.send_event(PillEvent::PingAnswered(request)),
            FromPill::Unknown => {}
            message => self.send_event(PillEvent::MessageSent(Box::new(message))),
        }
    }

    fn send_view(&self, (place, part): (Place, Part)) {
        if let Some(view) = self.views.get(&(place.clone(), part)) {
            self.send_event(PillEvent::ViewShown(place, part, Box::new(view.clone())));
        }
    }

    fn send_event(&self, event: PillEvent) {
        // This fails if the bar has closed, but then nobody needs to know.
        _ = self.output_sender.send_blocking(PillOutput {
            unit: self.name.clone(),
            run_number: self.run_number,
            event,
        });
    }

    fn log_report(&mut self, report: &check::Report) {
        for problem in &report.errors {
            self.pill_log.write(log::Level::Warn, &format!("not shown: {problem}"));
        }
        for problem in &report.warnings {
            self.pill_log.write(log::Level::Info, &problem.to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pill_is_told_that_the_card_of_a_removed_entry_is_closed() {
        let (sender, receiver) = mpsc::sync_channel(9);
        let messages = MessageQueue { sender, open_places: RefCell::default() };
        let place = |instance: &str| Place::for_instance(instance);
        for instance in ["maps", "maps 2", "maps 3"] {
            messages.send(ToPill::Opened { place: place(instance), part: Part::Full, rows: 0 });
        }
        messages.send(ToPill::Closed { place: place("maps 3"), by_tab: true });
        assert_eq!(receiver.try_iter().count(), 4);
        let remaining_instances: Instances = [("maps".into(), Object::new())].into();
        messages.close_cards_except(&remaining_instances);
        messages.close_cards_except(&remaining_instances);
        let sent: Vec<_> = receiver.try_iter().collect();
        assert_eq!(sent, [ToPill::Closed { place: place("maps 2"), by_tab: false }]);
    }
}
