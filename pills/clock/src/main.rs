//! The clock: the time, and a timer. One timer, however many bars the pill is on. It rings with the bar down too
//! (`backup`).

mod backup;
mod ring;
mod timer;
mod view;

use backup::{Backup, Wanted};
use ostrobar_pill::{Bar, Clock, Next, Settings, Words, now, words};
use ostrobar_protocol::{
    message::{FromPill, Place, Surroundings, ToPill, Value},
    view::{Part, View},
};
use ring::Ring;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs, io,
    path::PathBuf,
    process::ExitCode,
};
use timer::{MOST, State, Timer, said};

/// Ringing, its sign changes this often.
const BLINK: i64 = 450;

struct Pill {
    words: Words,
    surroundings: Surroundings,
    /// Each entry in config.json, and how it says times.
    instances: BTreeMap<String, Settings>,
    file: PathBuf,
    timer: Timer,
    kept: Timer,
    ring: Option<Ring>,
    /// The last it rang, in seconds since 1970: its systemd timer may ask about it yet.
    rang: i64,
    backup: Backup,
    backed: Option<Wanted>,
    /// Where its panel is open.
    open: HashSet<Place>,
    /// It asked for its panel itself, and that hasn't come yet.
    asked: bool,
    sent: HashMap<(String, Part), View>,
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|first| first == "fire") {
        return backup::fire(&args[1..]);
    }
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> io::Result<()> {
    let mut bar = Bar::connect();
    let mut pill: Option<Pill> = None;
    loop {
        let wake = pill.as_ref().map(|pill| pill.wakes(now()));
        let message = match bar.next_by(wake)? {
            Next::Message(message) => Some(*message),
            Next::Time => None,
            Next::End => return Ok(()),
        };
        match (&mut pill, message) {
            (_, Some(ToPill::Hello { instances, surroundings, state_dir, .. })) => {
                bar.hello(&["timer", "fire"], Vec::new())?;
                pill = Some(Pill::new(instances, surroundings, PathBuf::from(state_dir).join("timer.json")));
            }
            (Some(pill), Some(message)) => pill.hear(&bar, message)?,
            _ => {}
        }
        if let Some(pill) = &mut pill {
            pill.follow(&bar)?;
        }
    }
}

impl Pill {
    fn new(instances: BTreeMap<String, Settings>, surroundings: Surroundings, file: PathBuf) -> Self {
        let kept = match fs::read(&file) {
            Ok(text) => serde_json::from_slice(&text)
                .map_err(|e| eprintln!("{}: can't be read: {e}", file.display()))
                .unwrap_or_default(),
            Err(_) => Timer::default(),
        };
        let timer = Timer::restored(kept.clone(), now());
        let backup = Backup::start();
        if timer.ends().is_none() {
            // (one that's left from before)
            backup.want(None);
        }
        Self {
            words: words(&surroundings.language),
            surroundings,
            instances,
            file,
            timer,
            kept,
            ring: None,
            rang: 0,
            backup,
            backed: None,
            open: HashSet::new(),
            asked: false,
            sent: HashMap::new(),
        }
    }

    /// When there's something to do or to show next.
    fn wakes(&self, now: i64) -> i64 {
        let minute = (now.div_euclid(60_000) + 1) * 60_000;
        let ring = self.ring.as_ref().map(|ring| {
            let next = if self.surroundings.reduce_motion { 1000 } else { BLINK };
            ring.until.min(now - (now - ring.until).rem_euclid(next) + next)
        });
        [self.timer.changes(now), ring].into_iter().flatten().fold(minute, i64::min)
    }

    fn hear(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.instances = instances;
                self.sent.retain(|(instance, _), _| self.instances.contains_key(instance));
                self.open.retain(|place| self.instances.contains_key(&place.instance));
            }
            ToPill::Surroundings { surroundings } => {
                if surroundings.language != self.surroundings.language {
                    self.words = words(&surroundings.language);
                }
                self.surroundings = surroundings;
            }
            // (shown as it is now: while it's closed it isn't kept up with each second)
            ToPill::Prepare { place } => _ = self.sent.remove(&(place.instance, Part::Full)),
            ToPill::Opened { place, .. } => {
                self.open.insert(place);
                // it rings, and its tab was clicked: that silences it
                if !std::mem::take(&mut self.asked) && self.ring.is_some() {
                    self.answer(bar, false)?;
                }
            }
            ToPill::Closed { place, by_tab } => {
                self.open.remove(&place);
                if by_tab && self.ring.is_some() {
                    self.answer(bar, false)?;
                }
            }
            ToPill::Action { action, value, .. } => self.act(bar, &action, value)?,
            ToPill::Call { request, command, args } => {
                let args: Vec<_> = args.iter().map(String::as_str).collect();
                let (ok, text) = match self.told(bar, &command, &args)? {
                    Ok(text) => (true, text),
                    Err(why) => (false, why),
                };
                bar.reply(request, ok, text)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn act(&mut self, bar: &Bar, action: &str, value: Option<Value>) -> io::Result<()> {
        let (what, number) = action.split_once(':').unwrap_or((action, "0"));
        let number: i64 = number.parse().unwrap_or(0);
        match what {
            "again" => return self.answer(bar, true),
            "stop" => return self.answer(bar, false),
            _ => {}
        }
        // (set anew while it rings: that's an answer too, and the panel stays)
        self.silence();
        match (what, value) {
            ("wheel", Some(Value::Number(steps))) => self.timer.add(number * steps as i64, now()),
            ("add", _) => self.timer.add(number, now()),
            ("set", _) => self.timer.set(number),
            ("clear", _) => self.timer.set(0),
            ("reset", _) => self.timer.reset(),
            ("start", _) => self.timer.run(true, now()),
            ("pause", _) => self.timer.run(false, now()),
            _ => eprintln!("no action \"{action}\""),
        }
        Ok(())
    }

    /// A command from outside, and its answer: `timer start 10`.
    fn told(&mut self, bar: &Bar, command: &str, args: &[&str]) -> io::Result<Result<String, String>> {
        match (command, args) {
            ("timer", []) => {
                let open = !self.open.is_empty();
                let place = self.place();
                let part = Part::Full;
                bar.send(&if open { FromPill::Close { place } } else { FromPill::Open { place, part } })?;
                return Ok(Ok(String::new()));
            }
            ("timer", ["start", minutes]) => {
                let seconds = minutes.parse::<i64>().ok().filter(|m| (1..=MOST / 60).contains(m));
                let Some(seconds) = seconds.map(|m| m * 60) else {
                    return Ok(Err(format!("how many minutes? 1 to {}", MOST / 60)));
                };
                self.silence();
                self.timer.set(seconds);
                self.timer.run(true, now());
            }
            ("timer", ["toggle"]) => {
                self.silence();
                self.timer.run(self.timer.ends().is_none(), now());
            }
            ("timer", ["setRunning", on @ ("true" | "false")]) => {
                self.silence();
                self.timer.run(*on == "true", now());
            }
            ("timer", ["reset"]) => {
                self.silence();
                self.timer.reset();
            }
            ("timer", ["state"]) => {}
            // from its systemd timer: whether it rings here
            ("fire", ["timer", due]) => {
                let due = due.parse::<i64>().unwrap_or(0);
                if self.due() == Some(due) {
                    self.begin_ring(bar)?;
                }
                return Ok(if due == self.rang { Ok("ok".into()) } else { Err("not here".into()) });
            }
            _ => {
                return Ok(Err(
                    "timer [start <minutes> | toggle | setRunning true|false | state | reset]".into()
                ));
            }
        }
        Ok(Ok(self.timer.name().into()))
    }

    /// For commands: its first entry, on the screen the user is on.
    fn place(&self) -> Place {
        Place { instance: self.instances.keys().next().cloned().unwrap_or_default(), screen: None }
    }

    /// When its systemd timer is to ring, in seconds: never before the pill itself.
    fn due(&self) -> Option<i64> {
        self.timer.ends().map(|ends| (ends + 999).div_euclid(1000))
    }

    fn begin_ring(&mut self, bar: &Bar) -> io::Result<()> {
        self.rang = self.due().unwrap_or(0);
        self.timer.state = State::Rang;
        let (title, text) = self.says();
        self.ring = Some(Ring::start(now(), &title, &text));
        if !self.open.is_empty() {
            return Ok(());
        }
        self.asked = true;
        // (it opens as it is now, with the keyboard on Stop)
        self.sent.retain(|(_, part), _| *part != Part::Full);
        self.show(bar)?;
        bar.send(&FromPill::Open { place: self.place(), part: Part::Full })
    }

    fn says(&self) -> (String, String) {
        let text = self.words.t("timer_is_done", &[("duration", said(self.timer.set).into())]);
        (self.words.t("timer_finished", &[]), text)
    }

    /// ✓ or ↻: what played goes on, and the panel closes.
    fn answer(&mut self, bar: &Bar, again: bool) -> io::Result<()> {
        self.silence();
        if again {
            self.timer.run(true, now());
        }
        self.close(bar)
    }

    fn silence(&mut self) {
        if let Some(ring) = self.ring.take() {
            ring.answered();
            self.timer.reset();
        }
    }

    fn close(&mut self, bar: &Bar) -> io::Result<()> {
        self.asked = false;
        for instance in self.instances.keys() {
            let place = Place { instance: instance.clone(), screen: None };
            bar.send(&FromPill::Close { place })?;
        }
        Ok(())
    }

    /// Whatever has happened: rings when it's time, keeps the timer, and shows it all.
    fn follow(&mut self, bar: &Bar) -> io::Result<()> {
        if self.timer.is_over(now()) {
            self.begin_ring(bar)?;
        }
        if self.ring.as_ref().is_some_and(|ring| ring.until <= now()) {
            // nobody's here: what played stays silent
            self.ring = None;
            self.timer.reset();
            self.close(bar)?;
        }
        if self.kept != self.timer {
            self.kept = self.timer.clone();
            if let Err(e) = self.keep() {
                eprintln!("{}: can't be written: {e}", self.file.display());
            }
        }
        let (title, text) = self.says();
        let wanted = self.due().map(|due| Wanted { due, title, text });
        if wanted != self.backed {
            self.backup.want(wanted.clone());
            self.backed = wanted;
        }
        self.show(bar)
    }

    /// Whole or not at all.
    fn keep(&self) -> io::Result<()> {
        if let Some(folder) = self.file.parent() {
            fs::create_dir_all(folder)?;
        }
        let new = self.file.with_extension("new");
        fs::write(&new, serde_json::to_vec(&self.kept)?)?;
        fs::rename(new, &self.file)
    }

    fn show(&mut self, bar: &Bar) -> io::Result<()> {
        let at = now();
        let rings = self.ring.as_ref().map(|ring| ring.until);
        let blinks = rings.is_some() && !self.surroundings.reduce_motion;
        let now = view::Now {
            words: &self.words,
            timer: &self.timer,
            now: at,
            rings,
            dimmed: blinks && rings.is_some_and(|until| (until - at).div_euclid(BLINK) % 2 == 0),
        };
        for (instance, settings) in &self.instances {
            let clock = Clock::new(&self.surroundings, settings);
            let mut views = vec![(Part::Tab, now.tab(clock))];
            let key = (instance.clone(), Part::Full);
            if self.open.iter().any(|place| place.instance == *instance) || !self.sent.contains_key(&key) {
                views.push((Part::Full, now.panel(clock)));
            }
            for (part, view) in views {
                if self.sent.get(&(instance.clone(), part)) != Some(&view) {
                    let place = Place { instance: instance.clone(), screen: None };
                    bar.send(&FromPill::Show { place, part, view: view.clone() })?;
                    self.sent.insert((instance.clone(), part), view);
                }
            }
        }
        Ok(())
    }
}
