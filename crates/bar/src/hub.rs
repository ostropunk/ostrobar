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
    pills::{self, Form, Found, Instances, Missing},
    steady::{self, Throttle},
};
use ostrobar_protocol::{
    API, check,
    line::{self, Line},
    message::{FromPill, Place, Surroundings, ToPill},
    simple,
    view::{Part, View},
};
use std::{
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
const WAITING: usize = 256;
/// The most views that a pill may have at once. A pill needs its instances times the screens, and this leaves
/// room to spare.
const VIEWS: usize = 256;
/// The most tabs that an entry may have.
const TABS: usize = 64;
/// The most problems that a pill may report for an entry, and the most characters in each.
const WRONG: usize = 8;
const WRONG_TEXT: usize = 300;
/// The most bytes in a tab's id.
const TAB_ID: usize = 64;
/// The most characters that a pill may show large on the screen.
const LARGE: usize = 4;
/// How long a pill has to end by itself after it was told to.
const FAREWELL: Duration = Duration::from_secs(2);
/// How many messages a pill may send at once, and how many per second after that, which is a little more than
/// one for each frame. A long message counts as several. A pill that sends more is read more slowly, so it
/// has to wait.
const MESSAGES: (f64, f64) = (200.0, 100.0);
/// A message counts as one more for each time it has this many bytes.
const COUNTS_AS_ONE: f64 = 8192.0;
/// How many lines a pill may write to the log at once, and how many per second after that. Any more are left
/// out and counted.
const LINES: (f64, f64) = (50.0, 2.0);

#[derive(Debug)]
pub struct Said {
    /// The name of the program that said it: the pill's name, or the instance's name for a pill of the simple
    /// form.
    pub unit: String,
    /// The run of the program that said it. What an earlier run still had to say doesn't count.
    pub run: u64,
    pub what: What,
}

#[derive(Debug)]
pub enum What {
    Shows(Place, Part, Box<View>),
    Hides(Place),
    /// A message that isn't about how the pill looks, such as its commands, a card to open or something for
    /// another pill.
    Says(Box<FromPill>),
    /// Why something that the pill sent can't be shown.
    Refused(String),
    /// The answer to the ping with this number.
    Answers(u64),
}

/// How a pill is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Runs,
    /// The pill doesn't answer.
    Silent,
    /// The pill has crashed, and will be started again in a moment.
    Waits,
    /// The pill has crashed too often, or couldn't be started. The user has to start it again.
    Stopped,
    /// A pill of the simple form that has ended by itself without an error. What it showed last stays.
    Done,
}

pub struct Hub {
    folders: Folders,
    scopes: Scopes,
    /// The pills' programs by unit, see [`Said::unit`].
    units: HashMap<String, Unit>,
    missing: BTreeMap<String, Missing>,
    /// The programs that were told to end but haven't ended yet, by run.
    leaving: HashMap<u64, Program>,
    runs: u64,
    pings: u64,
    say: Sender<Said>,
    ended: Sender<(u64, ExitStatus)>,
}

/// A program that belongs on the bar, whether it is running or not.
struct Unit {
    pill: String,
    found: Found,
    instances: Instances,
    surroundings: Surroundings,
    state: State,
    /// The number of its latest run. `program` is that run, for as long as it goes on.
    run: u64,
    program: Option<Program>,
    /// How many times it has crashed in a row.
    crashes: u32,
    /// The oldest ping that it hasn't answered.
    asked: Option<u64>,
    /// The last lines that it wrote on stderr. They are shown on its card if it has stopped.
    errors: Errors,
    /// Whether somebody can see the pill, as the pill was last told.
    seen: bool,
}

type Errors = Arc<Mutex<VecDeque<String>>>;
/// How many of those lines are kept.
const ERRORS: usize = 6;

struct Program {
    run: u64,
    scope: String,
    child: Child,
    since: Instant,
    to: SyncSender<ToPill>,
    /// Why the bar killed it, if the bar did.
    why: Option<&'static str>,
}

/// What should happen after a program has ended.
#[derive(Debug)]
pub struct Ended {
    pub unit: String,
    /// How long to wait before starting it again. None if it isn't to be started.
    pub again: Option<Duration>,
}

impl Hub {
    /// Returns the hub, with a channel for what the pills say and one for the runs that have ended. The first
    /// channel holds only a little, so a pill that says more has to wait.
    pub fn new(folders: Folders) -> (Self, Receiver<Said>, Receiver<(u64, ExitStatus)>) {
        let (say, said) = async_channel::bounded(64);
        let (ended, ends) = async_channel::unbounded();
        let hub = Self {
            folders,
            scopes: Scopes::new(),
            units: HashMap::new(),
            missing: BTreeMap::new(),
            leaving: HashMap::new(),
            runs: 0,
            pings: 0,
            say,
            ended,
        };
        (hub, said, ends)
    }

    /// Sets which pills should run, and with which entries. Pills are started and stopped as needed, and the
    /// others are told what has changed. `services` are the pills that aren't on a bar.
    pub fn set(
        &mut self,
        wanted: &BTreeMap<String, Instances>,
        services: &BTreeSet<String>,
        surroundings: &Surroundings,
        keys: &Keys,
    ) {
        self.missing.clear();
        let mut units = BTreeMap::new();
        for (pill, entries) in wanted {
            match Found::new(&self.folders, pill) {
                Err(why) => _ = self.missing.insert(pill.clone(), why),
                Ok(found) if services.contains(pill) && found.service().is_none() => {
                    self.missing.insert(pill.clone(), Missing::Service);
                }
                Ok(found) => {
                    let filled = found.filled(entries);
                    match found.form() {
                        Form::Full => _ = units.insert(pill.clone(), (pill, found, filled)),
                        Form::Simple => units.extend(
                            filled
                                .into_iter()
                                .map(|(i, s)| (i.clone(), (pill, found.clone(), [(i, s)].into()))),
                        ),
                    }
                }
            }
        }
        let gone: Vec<_> = self.units.keys().filter(|unit| !units.contains_key(*unit)).cloned().collect();
        for unit in gone {
            self.stop(&unit);
        }
        for (name, (pill, found, instances)) in units {
            let keys = keys.all_of_pill(pill, found.about.get("keys"));
            let surroundings =
                Surroundings { keys, service: services.contains(pill), ..surroundings.clone() };
            if let Some(unit) = self.units.get_mut(&name) {
                let anew = match found.form() {
                    Form::Full => false,
                    Form::Simple => {
                        // A pill of the simple form is told these only when it starts, so it has to be
                        // started again when one of them changes.
                        let (old, new) = (&unit.surroundings, &surroundings);
                        unit.instances != instances
                            || (&old.language, &old.date_time, &old.units)
                                != (&new.language, &new.date_time, &new.units)
                    }
                };
                let same = unit.found.form() == found.form()
                    && (&unit.found.program, unit.found.changed) == (&found.program, found.changed);
                if same && !anew {
                    unit.found = found;
                    if unit.instances != instances {
                        unit.instances = instances;
                        unit.tell(ToPill::Settings { instances: unit.instances.clone() });
                    }
                    if unit.surroundings != surroundings {
                        unit.surroundings = surroundings.clone();
                        unit.tell(ToPill::Surroundings { surroundings: surroundings.clone() });
                    }
                    continue;
                }
                self.stop(&name);
            }
            let unit = Unit {
                pill: pill.clone(),
                found,
                instances,
                surroundings,
                state: State::Runs,
                run: 0,
                program: None,
                crashes: 0,
                asked: None,
                errors: Errors::default(),
                seen: true,
            };
            self.units.insert(name.clone(), unit);
            self.start(&name);
        }
    }

    /// Returns the unit that shows an instance of a pill, and how it is doing.
    pub fn unit(&self, pill: &str, instance: &str) -> Option<(&str, State)> {
        [pill, instance].into_iter().find_map(|name| {
            let (name, unit) = self.units.get_key_value(name)?;
            (unit.pill == pill && unit.instances.contains_key(instance))
                .then_some((name.as_str(), unit.state))
        })
    }

    /// Returns the last lines that a pill wrote on stderr.
    pub fn errors(&self, unit: &str) -> Vec<String> {
        let errors = self.units.get(unit).map(|u| u.errors.lock().unwrap_or_else(PoisonError::into_inner));
        errors.map(|e| e.iter().cloned().collect()).unwrap_or_default()
    }

    /// Returns the keys that a pill comes with, before any changes by the user.
    pub fn keys(&self, pill: &str) -> Option<&serde_json::Value> {
        self.units.values().find(|u| u.pill == pill)?.found.about.get("keys")
    }

    /// Returns one of a pill's settings: the user's value, or the pill's default.
    pub fn setting(&self, pill: &str, instance: &str, key: &str) -> Option<&serde_json::Value> {
        self.units.values().find(|u| u.pill == pill)?.instances.get(instance)?.get(key)
    }

    pub fn has(&self, unit: &str, instance: &str) -> bool {
        self.units.get(unit).is_some_and(|u| u.instances.contains_key(instance))
    }

    /// Whether the unit is still there.
    pub fn is_there(&self, unit: &str) -> bool {
        self.units.contains_key(unit)
    }

    pub fn side_text(&self, pill: &str, settings: &Object) -> bool {
        self.units.values().find(|u| u.pill == pill).is_some_and(|u| u.found.side_text(settings))
    }

    /// Returns the pills that can't be run, and why.
    pub fn missing(&self) -> &BTreeMap<String, Missing> {
        &self.missing
    }

    pub fn tell(&self, unit: &str, message: ToPill) {
        if let Some(unit) = self.units.get(unit) {
            unit.tell(message);
        }
    }

    /// Tells each pill whether any of its instances can be seen, if that has changed.
    pub fn see(&mut self, seen: impl Fn(&str, &str) -> bool) {
        for unit in self.units.values_mut() {
            let now = unit.instances.keys().any(|instance| seen(&unit.pill, instance));
            if now != unit.seen {
                unit.seen = now;
                unit.tell(ToPill::Seen { seen: now });
            }
        }
    }

    /// Whether this comes from the run of the program that is going on now.
    pub fn counts(&self, said: &Said) -> bool {
        self.units.get(&said.unit).is_some_and(|u| u.run == said.run)
    }

    /// Asks one pill or all of them whether they still answer. Returns the number of the ping, or None if
    /// there was nobody to ask. Call [`Self::silent`] and then [`Self::give_up`] with that number, each after
    /// a while.
    ///
    /// Pills of the simple form aren't asked, because they have no way to answer.
    pub fn ping(&mut self, only: Option<&str>) -> Option<u64> {
        self.pings += 1;
        let mut any = None;
        for (name, unit) in &mut self.units {
            let asks = unit.found.form() == Form::Full && unit.state == State::Runs && unit.asked.is_none();
            if asks && only.is_none_or(|only| only == name) {
                unit.asked = Some(self.pings);
                unit.tell(ToPill::Ping { request: self.pings });
                any = unit.asked;
            }
        }
        any
    }

    pub fn answered(&mut self, unit: &str, request: u64) -> bool {
        let Some(unit) = self.units.get_mut(unit).filter(|u| u.asked == Some(request)) else { return false };
        unit.asked = None;
        let was = std::mem::replace(&mut unit.state, State::Runs);
        was != State::Runs
    }

    /// Marks the pills that haven't answered this ping yet as silent, and returns them.
    pub fn silent(&mut self, request: u64) -> Vec<String> {
        let silent =
            self.units.iter_mut().filter(|(_, u)| u.asked == Some(request) && u.state == State::Runs);
        silent
            .map(|(name, unit)| {
                log::warn!("{name}: doesn't answer");
                unit.state = State::Silent;
                name.clone()
            })
            .collect()
    }

    /// Kills the pills that still haven't answered this ping. This counts as a crash.
    pub fn give_up(&mut self, request: u64) {
        for unit in self.units.values_mut().filter(|u| u.asked == Some(request)) {
            if let Some(program) = &mut unit.program {
                program.why = Some("it didn't answer");
                program.kill(&self.scopes);
            }
        }
    }

    /// Deals with the end of a program. Returns None if the program was meant to end.
    pub fn ended(&mut self, run: u64, status: ExitStatus) -> Option<Ended> {
        if let Some(program) = self.leaving.remove(&run) {
            // End what the program started too, in case it left something running.
            self.scopes.end(&program.scope);
            return None;
        }
        let (name, unit) =
            self.units.iter_mut().find(|(_, u)| u.program.as_ref().is_some_and(|p| p.run == run))?;
        let ended = |again| Some(Ended { unit: name.clone(), again });
        unit.asked = None;
        let program = unit.program.take()?;
        self.scopes.end(&program.scope);
        if status.success() && unit.found.form() == Form::Simple {
            log::info!("{name}: done");
            unit.state = State::Done;
            return ended(None);
        }
        let limit = unit.found.limits().memory;
        let why = match program.why {
            Some(why) => why.into(),
            // Nothing else ends a pill with this signal.
            None if status.signal() == Some(SIGKILL) => {
                format!("killed, most likely for using more than its {limit} MB of memory")
            }
            None => status.to_string(),
        };
        unit.crashes = if program.since.elapsed() > steady::A_WHILE { 1 } else { unit.crashes + 1 };
        let again = steady::pause(unit.crashes);
        unit.state = if again.is_some() { State::Waits } else { State::Stopped };
        match again {
            Some(pause) => log::warn!("{name}: ended ({why}); again in {} s", pause.as_secs()),
            None => log::warn!("{name}: ended ({why}) {} times in a row: it stays stopped", unit.crashes),
        }
        ended(again)
    }

    /// Starts a pill again after the pause. In the meantime it may have been taken off the bar or started in
    /// another way, and then nothing happens.
    pub fn again(&mut self, name: &str) {
        if self.units.get(name).is_some_and(|u| u.state == State::Waits && u.program.is_none()) {
            self.start(name);
        }
    }

    /// Starts a stopped pill again because the user asks for it.
    pub fn restart(&mut self, name: &str) {
        let Some(unit) = self.units.get_mut(name) else { return };
        if unit.program.is_none() {
            unit.crashes = 0;
            self.start(name);
        }
    }

    fn start(&mut self, name: &str) {
        let Some(unit) = self.units.get_mut(name) else { return };
        self.runs += 1;
        let started = Started { name, run: self.runs, scopes: &self.scopes, folders: &self.folders };
        match started.go(unit, &self.say) {
            Ok(program) => {
                log::info!("{name}: started");
                let (run, ended) = (program.run, self.ended.clone());
                unit.run = run;
                if let Ok(pid) = i32::try_from(program.child.id()) {
                    glib::child_watch_add_local(glib::Pid(pid), move |_, status| {
                        // This fails if the bar is closing, but then nobody needs to know.
                        _ = ended.try_send((run, ExitStatus::from_raw(status)));
                    });
                }
                unit.program = Some(program);
                unit.state = State::Runs;
                unit.asked = None;
            }
            Err(e) => {
                // Trying again wouldn't help: the program can't be run, or there can't be any more processes.
                log::warn!("{name}: can't be started: {e}");
                unit.state = State::Stopped;
            }
        }
    }

    fn stop(&mut self, name: &str) {
        let Some(program) = self.units.remove(name).and_then(|u| u.program) else { return };
        log::info!("{name}: stopped");
        // A pill that doesn't read its messages may not get this one. It is killed in a moment, see
        // [`Self::leave`].
        _ = program.to.try_send(ToPill::Bye);
        self.leaving.insert(program.run, program);
    }

    /// Kills the programs that were told to end [`FAREWELL`] ago and are still running.
    pub fn leave(&mut self, runs: &[u64]) {
        for run in runs {
            if let Some(program) = self.leaving.get_mut(run) {
                program.kill(&self.scopes);
            }
        }
    }

    pub fn leaving(&self) -> Vec<u64> {
        self.leaving.keys().copied().collect()
    }

    /// Stops all pills because the bar is closing. Together they get [`FAREWELL`] to end by themselves, and
    /// are then killed.
    pub fn stop_all(&mut self) {
        let mut programs: Vec<_> = self.units.drain().filter_map(|(_, u)| u.program).collect();
        for program in &programs {
            _ = program.to.try_send(ToPill::Bye);
        }
        programs.extend(self.leaving.drain().map(|(_, p)| p));
        let step = Duration::from_millis(10);
        for _ in 0..(FAREWELL.as_millis() / step.as_millis()) {
            // If this returns an error, the program has ended and its result was already collected.
            if programs.iter_mut().all(|p| !matches!(p.child.try_wait(), Ok(None))) {
                break;
            }
            thread::sleep(step);
        }
        for program in &mut programs {
            program.kill(&self.scopes);
        }
    }
}

const SIGKILL: i32 = 9;

pub const LEAVES: Duration = FAREWELL;

impl Unit {
    fn tell(&self, message: ToPill) {
        let Some(program) = &self.program else { return };
        if let Err(TrySendError::Full(_)) = program.to.try_send(message) {
            log::warn!("{}: doesn't read what it's told", self.pill);
        }
    }
}

impl Program {
    /// Kills the program and everything it has started. This is only for a program whose end hasn't been
    /// reported yet: until then, its process id can't belong to another program.
    fn kill(&mut self, scopes: &Scopes) {
        _ = self.child.kill();
        scopes.end(&self.scope);
    }
}

/// What is needed to start a program.
struct Started<'a> {
    name: &'a str,
    run: u64,
    scopes: &'a Scopes,
    folders: &'a Folders,
}

impl Started<'_> {
    fn go(&self, unit: &Unit, say: &Sender<Said>) -> io::Result<Program> {
        let state = self.folders.pill_state(&unit.pill);
        std::fs::create_dir_all(&state)?;
        // The name of a scope must never be used twice. The bar's process id makes the names differ after a
        // restart.
        let scope = format!("ostrobar-{}-{}-{}", std::process::id(), self.run, unit.pill);
        let form = unit.found.form();
        let mut command = unit.found.command(&self.folders.shipped, |program| {
            self.scopes.command(&scope, program, unit.found.limits())
        });
        if form == Form::Simple {
            let settings = unit.instances.values().next().cloned().unwrap_or_default();
            command.env(pills::SETTINGS, serde_json::to_string(&settings)?);
            command.env(pills::LANGUAGE, &unit.surroundings.language);
            let Surroundings { date_time, units, locale, .. } = &unit.surroundings;
            command.env(pills::FORMATS, formats::told(&settings, date_time, units, locale).to_string());
        }
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = command.current_dir(&unit.found.folder).spawn()?;
        let pipes = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let (Some(stdin), Some(stdout), Some(stderr)) = pipes else {
            return Err(io::Error::other("no pipes"));
        };
        let (to, messages) = mpsc::sync_channel(WAITING);
        let thread = |what: &str| thread::Builder::new().name(format!("{} {what}", unit.pill));
        thread("in").spawn(move || write(stdin, &messages, form))?;
        thread("log").spawn({
            let (name, errors) = (self.name.to_owned(), unit.errors.clone());
            errors.lock().unwrap_or_else(PoisonError::into_inner).clear();
            move || repeat(&name, stderr, &errors)
        })?;
        thread("out").spawn({
            let mut listener = Listener {
                name: self.name.into(),
                pill: unit.pill.clone(),
                form,
                run: self.run,
                say: say.clone(),
                views: HashMap::new(),
                lines: Lines::new(self.name),
            };
            move || listener.listen(stdout)
        })?;
        let program = Program { run: self.run, scope, child, since: Instant::now(), to, why: None };
        for message in [
            ToPill::Hello {
                api: API,
                pill: unit.pill.clone(),
                instances: unit.instances.clone(),
                surroundings: unit.surroundings.clone(),
                state_dir: state.display().to_string(),
            },
            ToPill::Seen { seen: unit.seen },
        ] {
            _ = program.to.try_send(message);
        }
        Ok(program)
    }
}

fn write(mut to: ChildStdin, messages: &mpsc::Receiver<ToPill>, form: Form) {
    // A pill of the simple form is told only once that its card is open. It has a single card, which is shown
    // both as a peek and pinned.
    let mut open = HashSet::new();
    for message in messages {
        let again = match &message {
            ToPill::Opened { place, .. } => !open.insert(place.clone()),
            ToPill::Closed { place, .. } => !open.remove(place),
            _ => false,
        };
        let line = match form {
            Form::Simple if again => None,
            Form::Full => serde_json::to_string(&message).ok(),
            Form::Simple => simple::event(&message),
        };
        let gone = line.is_some_and(|line| to.write_all(format!("{line}\n").as_bytes()).is_err());
        if gone || message == ToPill::Bye {
            return;
        }
    }
}

/// Copies what a pill writes on stderr to the bar's log, and keeps the last lines.
fn repeat(name: &str, from: impl Read, errors: &Errors) {
    let mut from = BufReader::new(from);
    let mut lines = Lines::new(name);
    loop {
        match line::read(&mut from, 4096) {
            Ok(Line::Text(text)) => {
                lines.say(log::Level::Warn, &text);
                let mut errors = errors.lock().unwrap_or_else(PoisonError::into_inner);
                errors.push_back(text);
                while errors.len() > ERRORS {
                    errors.pop_front();
                }
            }
            Ok(Line::Refused(why)) => lines.say(log::Level::Warn, &format!("(a line {why})")),
            Ok(Line::End) | Err(_) => return,
        }
    }
}

/// Writes a pill's lines to the log, but no more than anyone could read.
struct Lines {
    name: String,
    throttle: Throttle,
    left_out: u64,
}

impl Lines {
    fn new(name: &str) -> Self {
        Self { name: name.into(), throttle: Throttle::new(LINES.0, LINES.1, Instant::now()), left_out: 0 }
    }

    fn say(&mut self, level: log::Level, what: &str) {
        if !self.throttle.allows(Instant::now()) {
            self.left_out += 1;
            return;
        }
        self.catch_up();
        log::log!(level, "{}: {what}", self.name);
    }

    fn catch_up(&mut self) {
        if self.left_out > 0 {
            log::info!("{}: ({} lines left out)", self.name, std::mem::take(&mut self.left_out));
        }
    }
}

impl Drop for Lines {
    fn drop(&mut self) {
        self.catch_up();
    }
}

struct Listener {
    name: String,
    pill: String,
    form: Form,
    run: u64,
    say: Sender<Said>,
    /// What the pill shows now. Updates are applied to these views.
    views: HashMap<(Place, Part), View>,
    lines: Lines,
}

impl Listener {
    fn listen(&mut self, from: impl Read) {
        let mut from = BufReader::new(from);
        let mut throttle = Throttle::new(MESSAGES.0, MESSAGES.1, Instant::now());
        loop {
            let read = line::read(&mut from, check::LINE);
            let long = match &read {
                Ok(Line::Text(text)) => text.len() as f64,
                _ => 0.0,
            };
            let wait = throttle.take(1.0 + long / COUNTS_AS_ONE, Instant::now());
            if !wait.is_zero() {
                self.lines.say(log::Level::Warn, "says too much: it's read more slowly");
                thread::sleep(wait);
            }
            let text = match read {
                Ok(Line::Text(text)) => text,
                Ok(Line::Refused(why)) => {
                    self.refuse(&format!("a message {why}"));
                    continue;
                }
                Ok(Line::End) => return,
                Err(e) => return self.lines.say(log::Level::Warn, &format!("can't be listened to: {e}")),
            };
            match self.form {
                Form::Full => match serde_json::from_str(&text) {
                    Ok(message) => self.heard(message),
                    Err(e) => self.refuse(&format!("a message that can't be read: {e}")),
                },
                Form::Simple => self.heard_simple(&text),
            }
        }
    }

    /// Reads a line from a pill of the simple form. The line holds everything that the pill shows.
    fn heard_simple(&mut self, text: &str) {
        let simple::Simple { tab, peek } = match simple::read(text, &self.pill) {
            Ok(said) => said,
            Err(why) => return self.refuse(&format!("a line that can't be read: {why}")),
        };
        let place = Place::of(self.name.clone());
        let Some(tab) = tab else { return self.heard(FromPill::Hide { place }) };
        self.heard(FromPill::Show { place: place.clone(), part: Part::Tab, view: tab });
        if let Some(view) = peek {
            self.heard(FromPill::Show { place, part: Part::Peek, view });
        }
    }

    fn refuse(&mut self, why: &str) {
        self.lines.say(log::Level::Warn, why);
        self.say(What::Refused(why.into()));
    }

    fn heard(&mut self, message: FromPill) {
        match message {
            FromPill::Show { place, part, view } => {
                let key = (place, part);
                let report = check::view(&view);
                self.tell(&report);
                if !report.ok() {
                    let why = report.refused.first().map(ToString::to_string).unwrap_or_default();
                    return self.say(What::Refused(why));
                }
                if self.views.len() >= VIEWS && !self.views.contains_key(&key) {
                    return self.refuse(&format!("shows more than {VIEWS} views"));
                }
                self.views.insert(key.clone(), view);
                self.shows(key);
            }
            FromPill::Update { place, part, nodes } => {
                let key = (place, part);
                let Some(view) = self.views.get_mut(&key) else {
                    return self.refuse(&format!("changes a {part:?} it hasn't shown"));
                };
                let report = check::update(view, nodes);
                self.tell(&report);
                if report.ok() {
                    self.shows(key);
                }
            }
            FromPill::Hide { place } => {
                self.views.retain(|(at, _), _| *at != place);
                self.say(What::Hides(place));
            }
            FromPill::Tabs { ref place, ref tabs } => {
                let twice = tabs.iter().enumerate().any(|(i, id)| tabs[..i].contains(id));
                if tabs.len() > TABS || tabs.iter().any(|id| id.len() > TAB_ID) || twice {
                    return self
                        .refuse(&format!("tabs: at most {TABS}, each once, an id at most {TAB_ID} bytes"));
                }
                let gone = |at: &Place| at.instance == place.instance && at.screen == place.screen;
                self.views
                    .retain(|(at, _), _| !gone(at) || at.tab.as_ref().is_none_or(|id| tabs.contains(id)));
                self.say(What::Says(Box::new(message)));
            }
            FromPill::Wrong { ref says, .. }
                if says.len() > WRONG || says.iter().any(|one| one.chars().count() > WRONG_TEXT) =>
            {
                self.refuse(&format!("wrong: at most {WRONG}, each at most {WRONG_TEXT} characters"));
            }
            FromPill::Large { ref text, .. } if text.chars().count() > LARGE => {
                self.refuse(&format!("large: at most {LARGE} characters"));
            }
            FromPill::Popups { ref popups, ref more, .. } => {
                let report = check::popups(popups, more.as_ref());
                self.tell(&report);
                match report.refused.first() {
                    Some(why) => self.refuse(&why.clone()),
                    None => self.say(What::Says(Box::new(message))),
                }
            }
            FromPill::Hello { api, .. } => {
                if api > API {
                    self.lines.say(log::Level::Info, &format!("speaks version {api}, this bar {API}"));
                }
                self.say(What::Says(Box::new(message)));
            }
            FromPill::Pong { request } => self.say(What::Answers(request)),
            FromPill::Unknown => {}
            message => self.say(What::Says(Box::new(message))),
        }
    }

    fn shows(&self, (place, part): (Place, Part)) {
        if let Some(view) = self.views.get(&(place.clone(), part)) {
            self.say(What::Shows(place, part, Box::new(view.clone())));
        }
    }

    fn say(&self, what: What) {
        // This fails if the bar has closed, but then nobody needs to know.
        _ = self.say.send_blocking(Said { unit: self.name.clone(), run: self.run, what });
    }

    fn tell(&mut self, report: &check::Report) {
        for problem in &report.refused {
            self.lines.say(log::Level::Warn, &format!("not shown: {problem}"));
        }
        for problem in &report.reported {
            self.lines.say(log::Level::Info, &problem.to_string());
        }
    }
}
