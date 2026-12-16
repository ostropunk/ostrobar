//! The pills' programs: started, told things and listened to, each from threads of its own, so the bar
//! never waits for one. What a pill says is read, checked and kept there; the bar gets whole views.

use async_channel::{Receiver, Sender};
use gtk4::glib;
use ostrobar_core::{
    folders::Folders,
    pills::{Found, Instances},
};
use ostrobar_protocol::{
    API, check,
    line::{self, Line},
    message::{FromPill, Place, Surroundings, ToPill},
    view::{Part, View},
};
use std::{
    collections::{BTreeMap, HashMap},
    io::{self, BufReader, Read, Write},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{self, SyncSender, TrySendError},
    },
    thread,
    time::Duration,
};

/// Messages waiting for a pill that doesn't read them, before they're dropped.
const WAITING: usize = 256;
/// Views a pill may have at once: its instances times the screens, with room to spare.
const VIEWS: usize = 256;
/// How long a pill has to end by itself.
const FAREWELL: Duration = Duration::from_secs(2);

#[derive(Debug)]
pub struct Said {
    pub pill: String,
    /// Which run of it: what an earlier one still had to say doesn't count.
    run: u64,
    pub what: What,
}

#[derive(Debug)]
pub enum What {
    Shows(Place, Part, Box<View>),
    Hides(Place),
    Ended(String),
}

pub struct Hub {
    folders: Folders,
    running: HashMap<String, Running>,
    runs: u64,
    say: Sender<Said>,
}

struct Running {
    found: Found,
    run: u64,
    instances: Instances,
    surroundings: Surroundings,
    to: SyncSender<ToPill>,
    child: Arc<Mutex<Child>>,
}

impl Hub {
    /// And where what the pills say comes out. It holds only a little: a pill that says more waits.
    pub fn new(folders: Folders) -> (Self, Receiver<Said>) {
        let (say, said) = async_channel::bounded(64);
        (Self { folders, running: HashMap::new(), runs: 0, say }, said)
    }

    /// The pills that are to run, with their entries: starts, stops and tells them what's changed.
    pub fn set(&mut self, wanted: &BTreeMap<String, Instances>, surroundings: &Surroundings) {
        let gone: Vec<_> = self.running.keys().filter(|name| !wanted.contains_key(*name)).cloned().collect();
        for name in gone {
            self.stop(&name);
        }
        for (name, entries) in wanted {
            let Some(found) = Found::new(&self.folders, name) else {
                self.stop(name);
                continue;
            };
            let instances = found.filled(entries);
            match self.running.get_mut(name) {
                Some(pill) if pill.found.program == found.program => {
                    pill.found = found;
                    if pill.instances != instances {
                        pill.instances = instances;
                        pill.tell(ToPill::Settings { instances: pill.instances.clone() });
                    }
                    if pill.surroundings != *surroundings {
                        pill.surroundings = surroundings.clone();
                        pill.tell(ToPill::Surroundings { surroundings: surroundings.clone() });
                    }
                }
                _ => {
                    self.stop(name);
                    if let Err(e) = self.start(name, found, instances, surroundings.clone()) {
                        log::warn!("{name}: can't be started: {e}");
                    }
                }
            }
        }
    }

    /// What's known of a pill that has a program.
    pub fn found(&self, pill: &str) -> Option<&Found> {
        self.running.get(pill).map(|p| &p.found)
    }

    pub fn tell(&self, pill: &str, message: ToPill) {
        if let Some(pill) = self.running.get(pill) {
            pill.tell(message);
        }
    }

    /// Whether it's from the pill as it runs now.
    pub fn counts(&self, said: &Said) -> bool {
        self.running.get(&said.pill).is_some_and(|p| p.run == said.run)
    }

    fn start(
        &mut self,
        name: &str,
        found: Found,
        instances: Instances,
        surroundings: Surroundings,
    ) -> io::Result<()> {
        let state = self.folders.pill_state(name);
        std::fs::create_dir_all(&state)?;
        let mut child = Command::new(&found.program)
            .current_dir(&found.folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let pipes = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let (Some(stdin), Some(stdout), Some(stderr)) = pipes else {
            return Err(io::Error::other("no pipes"));
        };
        let child = Arc::new(Mutex::new(child));
        self.runs += 1;
        let run = self.runs;
        let (to, messages) = mpsc::sync_channel(WAITING);
        let thread = |what: &str| thread::Builder::new().name(format!("{name} {what}"));
        thread("in").spawn(move || write(stdin, &messages))?;
        thread("log").spawn({
            let name = name.to_owned();
            move || repeat(&name, stderr)
        })?;
        thread("out").spawn({
            let (name, say, child) = (name.to_owned(), self.say.clone(), child.clone());
            move || {
                let mut listener = Listener { name: &name, run, say: &say, views: HashMap::new() };
                listener.listen(stdout);
                let why = end(&child);
                listener.say(What::Ended(why));
            }
        })?;
        let pill = Running { found, run, instances, surroundings, to, child };
        pill.tell(ToPill::Hello {
            api: API,
            pill: name.into(),
            instances: pill.instances.clone(),
            surroundings: pill.surroundings.clone(),
            state_dir: state.display().to_string(),
        });
        pill.tell(ToPill::Seen { seen: true });
        log::info!("{name}: started");
        self.running.insert(name.into(), pill);
        Ok(())
    }

    fn stop(&mut self, name: &str) {
        let Some(pill) = self.running.remove(name) else { return };
        pill.tell(ToPill::Bye);
        log::info!("{name}: stopped");
        // (letting go of `to` closes its input; one that stays anyway is ended)
        glib::timeout_add_once(FAREWELL, move || kill(&pill.child));
    }

    /// It ended by itself.
    pub fn ended(&mut self, name: &str) {
        self.running.remove(name);
    }

    /// The bar is closing: a moment for all of them at once, then no more.
    pub fn stop_all(&mut self) {
        let children: Vec<_> = self
            .running
            .drain()
            .map(|(_, pill)| {
                pill.tell(ToPill::Bye);
                pill.child
            })
            .collect();
        let step = Duration::from_millis(10);
        for _ in 0..(FAREWELL.as_millis() / step.as_millis()) {
            if children.iter().all(|c| has_ended(c)) {
                return;
            }
            thread::sleep(step);
        }
        children.iter().for_each(|c| kill(c));
    }
}

impl Running {
    fn tell(&self, message: ToPill) {
        if let Err(TrySendError::Full(_)) = self.to.try_send(message) {
            log::warn!("{}: doesn't read what it's told", self.found.folder.display());
        }
    }
}

fn locked(child: &Mutex<Child>) -> std::sync::MutexGuard<'_, Child> {
    child.lock().unwrap_or_else(PoisonError::into_inner)
}

fn has_ended(child: &Mutex<Child>) -> bool {
    !matches!(locked(child).try_wait(), Ok(None))
}

fn kill(child: &Mutex<Child>) {
    // (one that has ended already is left alone: its number may be another's now)
    _ = locked(child).kill();
}

/// It closed its output, so it's ending: how it did, and none is left waiting to be collected.
fn end(child: &Mutex<Child>) -> String {
    let step = Duration::from_millis(20);
    for _ in 0..(FAREWELL.as_millis() / step.as_millis()) {
        if let Ok(Some(status)) = locked(child).try_wait() {
            return status.to_string();
        }
        thread::sleep(step);
    }
    kill(child);
    locked(child).wait().map_or_else(|e| e.to_string(), |status| status.to_string())
}

fn write(mut to: ChildStdin, messages: &mpsc::Receiver<ToPill>) {
    for message in messages {
        let Ok(mut line) = serde_json::to_vec(&message) else { continue };
        line.push(b'\n');
        if to.write_all(&line).is_err() || message == ToPill::Bye {
            return;
        }
    }
}

/// What it says on stderr, into the bar's log.
fn repeat(name: &str, from: impl Read) {
    let mut from = BufReader::new(from);
    loop {
        match line::read(&mut from, 4096) {
            Ok(Line::Text(text)) => log::info!("{name}: {text}"),
            Ok(Line::Refused(why)) => log::info!("{name}: (a line {why})"),
            Ok(Line::End) | Err(_) => return,
        }
    }
}

struct Listener<'a> {
    name: &'a str,
    run: u64,
    say: &'a Sender<Said>,
    /// What it shows now: what an update is put into.
    views: HashMap<(Place, Part), View>,
}

impl Listener<'_> {
    fn listen(&mut self, from: impl Read) {
        let mut from = BufReader::new(from);
        loop {
            let text = match line::read(&mut from, check::LINE) {
                Ok(Line::Text(text)) => text,
                Ok(Line::Refused(why)) => {
                    log::warn!("{}: a message {why}", self.name);
                    continue;
                }
                Ok(Line::End) => return,
                Err(e) => return log::warn!("{}: can't be listened to: {e}", self.name),
            };
            match serde_json::from_str(&text) {
                Ok(message) => self.heard(message),
                Err(e) => log::warn!("{}: a message that can't be read: {e}", self.name),
            }
        }
    }

    fn heard(&mut self, message: FromPill) {
        match message {
            FromPill::Show { place, part, view } => {
                let key = (place, part);
                let report = check::view(&view);
                self.tell(&report);
                if !report.ok() {
                    return;
                }
                if self.views.len() >= VIEWS && !self.views.contains_key(&key) {
                    return log::warn!("{}: shows more than {VIEWS} views", self.name);
                }
                self.views.insert(key.clone(), view);
                self.shows(key);
            }
            FromPill::Update { place, part, nodes } => {
                let key = (place, part);
                let Some(view) = self.views.get_mut(&key) else {
                    return log::warn!("{}: changes a {part:?} it hasn't shown", self.name);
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
            FromPill::Hello { api, .. } if api > API => {
                log::info!("{}: speaks version {api}, this bar {API}", self.name);
            }
            _ => {}
        }
    }

    fn shows(&self, (place, part): (Place, Part)) {
        if let Some(view) = self.views.get(&(place.clone(), part)) {
            self.say(What::Shows(place, part, Box::new(view.clone())));
        }
    }

    fn say(&self, what: What) {
        // (closed when the bar is: then nobody's there to hear it)
        _ = self.say.send_blocking(Said { pill: self.name.into(), run: self.run, what });
    }

    fn tell(&self, report: &check::Report) {
        for problem in &report.refused {
            log::warn!("{}: not shown: {problem}", self.name);
        }
        for problem in &report.reported {
            log::info!("{}: {problem}", self.name);
        }
    }
}
