//! The clock: the time, a timer and alarms. They're there once, however many bars the pill is on, and ring with the bar
//! down too (`backup`).

mod alarms;
mod backup;
mod ring;
mod timer;
mod view;

use alarms::{Alarm, Alarms};
use backup::{Backup, Wanted};
use ostrobar_pill::{Bar, Clock, Event, Next, Settings, Waker, Words, now, read_time, words};
use ostrobar_protocol::{
    message::{FromPill, Parcel, ParcelState, Place, Receiver, Surroundings, ToPill, Value},
    view::{Part, View},
};
use ring::{Answer, Ring, Says};
use serde::{Serialize, de::DeserializeOwned};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
    process::ExitCode,
    sync::mpsc::{Receiver as Come, Sender, channel},
};
use timer::{MOST, State, Timer, said};
use view::{New, Page};

/// Ringing, its sign changes this often.
const BLINK: i64 = 450;
/// An alarm this late (the computer slept) is told of, not rung.
const TOO_LATE: i64 = 10 * 60_000;
/// And one whose time passed this long before the pill started was missed. Until then its systemd timer may be on
/// its way here.
const JUST_NOW: i64 = 30_000;
/// What other pills send to: "clock.alarm".
const RECEIVER: &str = "clock.alarm";

struct Pill {
    words: Words,
    surroundings: Surroundings,
    /// Each entry in config.json.
    instances: BTreeMap<String, Settings>,
    folder: PathBuf,
    timer: Timer,
    kept: Timer,
    alarms: Alarms,
    kept_alarms: Alarms,
    /// The sound and the notification; `ringing` and the timer say what it's for.
    ring: Option<Ring>,
    ringing: Vec<Alarm>,
    /// What has rung, and when that was to be, in seconds since 1970: its systemd timer asks about it.
    rang: HashSet<(String, i64)>,
    /// Answers from the notifications.
    answers: (Sender<Answer>, Come<Answer>),
    waker: Waker,
    backup: Backup,
    backed: Option<Vec<Wanted>>,
    page: Page,
    new: New,
    /// Where its panel is open.
    open: HashSet<Place>,
    /// It asked for its panel itself, and that hasn't come yet.
    asked: bool,
    sent: HashMap<(String, Part), View>,
    /// What's to be sent to who takes a notification, by the question who that is.
    elsewhere: HashMap<u64, Parcel>,
    request: u64,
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
                let new = Pill::new(instances, surroundings, PathBuf::from(state_dir), bar.waker()?);
                new.greet(&bar)?;
                pill = Some(new);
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
    fn new(
        instances: BTreeMap<String, Settings>,
        surroundings: Surroundings,
        folder: PathBuf,
        waker: Waker,
    ) -> Self {
        let kept: Timer = read(&folder.join("timer.json"));
        let kept_alarms: Alarms = read(&folder.join("alarms.json"));
        let rang = folder.join("rang");
        let mut pill = Self {
            words: words(&surroundings.language),
            surroundings,
            instances,
            timer: Timer::restored(kept.clone(), now()),
            kept,
            alarms: kept_alarms.clone(),
            kept_alarms,
            ring: None,
            ringing: Vec::new(),
            rang: HashSet::new(),
            answers: channel(),
            waker,
            backup: Backup::start(rang.clone()),
            backed: None,
            page: Page::Timer,
            new: New { minutes: 7 * 60, daily: false },
            open: HashSet::new(),
            asked: false,
            sent: HashMap::new(),
            elsewhere: HashMap::new(),
            request: 0,
            folder,
        };
        pill.catch_up(&backup::rang(&rang));
        pill
    }

    /// Alarms whose time passed while the pill wasn't there: those that didn't ring by themselves are told of, once.
    fn catch_up(&mut self, rang: &[(String, i64)]) {
        let now = now();
        let rung = |a: &Alarm| rang.contains(&(which(a), due_of(a)));
        let passed = self.alarms.take(now, |a| rung(a) || a.due().is_some_and(|due| due <= now - JUST_NOW));
        let missed: Vec<_> = passed.iter().filter(|a| !rung(a)).map(|alarm| self.calls(alarm)).collect();
        if !missed.is_empty() {
            let text = format!("{} {}", missed.join(", "), self.t("the_computer_was_off"));
            ring::tell(&self.t("missed_alarm"), &text);
        }
    }

    /// Its hello, with what it takes from others by the name it has in this language.
    fn greet(&self, bar: &Bar) -> io::Result<()> {
        let alarm = Receiver {
            id: RECEIVER.into(),
            types: vec!["text/calendar".into()],
            questions: Vec::new(),
            label: self.t("alarm"),
            icon: "alarmClock".into(),
            shows: false,
        };
        bar.hello(&["timer", "alarm", "fire"], vec![alarm])
    }

    fn t(&self, key: &str) -> String {
        self.words.t(key, &[])
    }

    /// As its first entry says times: for what isn't on the bar.
    fn clock(&self) -> Clock {
        let first = self.instances.values().next().cloned().unwrap_or_default();
        Clock::new(&self.surroundings, &first)
    }

    /// When there's something to do or to show next.
    fn wakes(&self, now: i64) -> i64 {
        let minute = (now.div_euclid(60_000) + 1) * 60_000;
        let ring = self.ring.as_ref().map(|ring| {
            let next = if self.surroundings.reduce_motion { 1000 } else { BLINK };
            ring.until.min(now - (now - ring.until).rem_euclid(next) + next)
        });
        let alarm = self.alarms.next().and_then(Alarm::due);
        [self.timer.changes(now), ring, alarm].into_iter().flatten().fold(minute, i64::min)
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
                    self.greet(bar)?;
                }
                self.surroundings = surroundings;
            }
            // (shown as it is now: while it's closed it isn't kept up with each second)
            ToPill::Prepare { place } => _ = self.sent.remove(&(place.instance, Part::Full)),
            ToPill::Opened { place, .. } => {
                self.open.insert(place);
                // it rings, and its tab was clicked: that silences it
                if !std::mem::take(&mut self.asked) && self.ring.is_some() {
                    self.answer(bar, Answer::Stop)?;
                }
            }
            ToPill::Closed { place, by_tab } => {
                self.open.remove(&place);
                if by_tab && self.ring.is_some() {
                    self.answer(bar, Answer::Stop)?;
                }
            }
            ToPill::Action { action, value, .. } => self.act(bar, &action, value)?,
            ToPill::Parcel { request, id, parcel, .. } => {
                let (info, why) = match self.receive(&id, &parcel) {
                    Ok(info) => (Some(info), String::new()),
                    Err(why) => {
                        ring::tell(&self.t("no_alarm_set"), &why);
                        (None, why)
                    }
                };
                bar.send(&FromPill::Receipt { request, info, why })?;
            }
            ToPill::ParcelState { request, id, .. } => {
                let state = match self.alarms.made_by(&id) {
                    Some(alarm) if alarm.due().is_some() => ParcelState::Active,
                    Some(_) => ParcelState::Done,
                    None => ParcelState::Gone,
                };
                bar.send(&FromPill::ParcelState { request, state })?;
            }
            ToPill::Withdraw { id, .. } => {
                if let Some(alarm) = self.alarms.made_by(&id).map(|a| a.id.clone()) {
                    self.remove(bar, &alarm)?;
                }
            }
            ToPill::Targets { request, targets } => {
                let Some(parcel) = self.elsewhere.remove(&request) else { return Ok(()) };
                for to in targets {
                    self.request += 1;
                    let parcel = parcel.clone();
                    bar.send(&FromPill::Send { request: self.request, to: to.id, parcel })?;
                }
            }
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

    /// An event from another pill: an alarm at its reminder, or its start.
    fn receive(&mut self, id: &str, parcel: &Parcel) -> Result<String, String> {
        let event = Event::read(&parcel.data).ok_or_else(|| self.t("this_isn_t_an_event"))?;
        let titled = |key: &str| self.words.t(key, &[("title", event.title.as_str().into())]);
        if event.all_day {
            return Err(titled("a_whole_day_has_no_time"));
        }
        let at = event.start.saturating_sub(event.alarm.unwrap_or(0).max(0).saturating_mul(60_000));
        if at <= now() {
            return Err(titled("that_time_has_passed"));
        }
        let label = if event.title.is_empty() { self.t("alarm") } else { event.title.clone() };
        self.alarms.add_for(id, &label, at, now());
        Ok(self.words.t("alarm_2", &[("time", self.clock().time(at).into())]))
    }

    /// One that rings is silent then.
    fn remove(&mut self, bar: &Bar, id: &str) -> io::Result<()> {
        if self.ringing.iter().any(|a| a.id == id) {
            self.answer(bar, Answer::Stop)?;
        }
        self.alarms.remove(id);
        Ok(())
    }

    fn act(&mut self, bar: &Bar, action: &str, value: Option<Value>) -> io::Result<()> {
        let (what, of) = action.split_once(':').unwrap_or((action, ""));
        let number: i64 = of.parse().unwrap_or(0);
        let on = value == Some(Value::Bool(true));
        match (what, &value) {
            ("again", _) => return self.answer(bar, Answer::Again),
            ("stop", _) => return self.answer(bar, Answer::Stop),
            ("page", _) => {
                self.page = if of == "alarm" { Page::Alarms } else { Page::Timer };
                return Ok(());
            }
            ("delete", _) => return self.remove(bar, of),
            // (said when the field is left too, as it is when something rings: no answer)
            ("newTime", Some(Value::Number(minutes))) => {
                self.new.minutes = *minutes as u16 % (24 * 60);
                return Ok(());
            }
            _ => {}
        }
        // (something's changed while it rings: that's an answer too, and the panel stays)
        self.silence();
        let now = now();
        match (what, value) {
            ("wheel", Some(Value::Number(steps))) => self.timer.add(number * steps as i64, now),
            ("add", _) => self.timer.add(number, now),
            ("set", _) => self.timer.set(number),
            ("clear", _) => self.timer.set(0),
            ("reset", _) => self.timer.reset(),
            ("start", _) => self.timer.run(true, now),
            ("pause", _) => self.timer.run(false, now),
            ("newWheel", Some(Value::Number(steps))) => self.shift(number * steps as i64),
            ("new", _) => self.shift(number),
            ("newTime", _) => self.new.minutes = number as u16 % (24 * 60),
            ("newDaily", _) => self.new.daily = on,
            ("addAlarm", _) => self.alarms.add(self.new.minutes, self.new.daily, now),
            ("turn", _) => self.alarms.turn(of, on, now),
            ("daily", _) => self.alarms.repeat(of, on),
            _ => eprintln!("no action \"{action}\""),
        }
        Ok(())
    }

    /// The new alarm's time, round the clock.
    fn shift(&mut self, minutes: i64) {
        self.new.minutes = (i64::from(self.new.minutes) + minutes).rem_euclid(24 * 60) as u16;
    }

    /// A command from outside, and its answer: `timer start 10`.
    fn told(&mut self, bar: &Bar, command: &str, args: &[&str]) -> io::Result<Result<String, String>> {
        match (command, args) {
            ("timer", []) => return self.toggle(bar, Page::Timer).map(Ok),
            ("alarm", []) => return self.toggle(bar, Page::Alarms).map(Ok),
            ("alarm", ["add", time @ ..]) => {
                let Some(minutes) = read_time(&time.join(" ")) else { return Ok(Err("when? 07:30".into())) };
                self.alarms.add(minutes, false, now());
                return Ok(Ok(self
                    .words
                    .t("alarm_2", &[("time", self.clock().time_of_day(minutes).into())])));
            }
            ("alarm", ["remove", time @ ..]) => {
                let minutes = read_time(&time.join(" "));
                let Some(id) =
                    self.alarms.0.iter().find(|a| Some(a.minutes) == minutes).map(|a| a.id.clone())
                else {
                    return Ok(Err("there's none at that time".into()));
                };
                self.remove(bar, &id)?;
                return Ok(Ok(String::new()));
            }
            ("alarm", [what @ ("stop" | "snooze")]) => {
                if self.ring.is_none() {
                    return Ok(Err("nothing rings".into()));
                }
                self.answer(bar, if *what == "stop" { Answer::Stop } else { Answer::Again })?;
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
            // from a systemd timer: whether it rings here
            ("fire", [which, due]) => {
                self.ring_due(bar)?;
                let here = self.rang.contains(&((*which).to_owned(), due.parse().unwrap_or(0)));
                return Ok(if here { Ok("ok".into()) } else { Err("not here".into()) });
            }
            ("alarm", _) => return Ok(Err("alarm [add <time> | remove <time> | stop | snooze]".into())),
            _ => {
                return Ok(Err(
                    "timer [start <minutes> | toggle | setRunning true|false | state | reset]".into()
                ));
            }
        }
        Ok(Ok(self.timer.name().into()))
    }

    /// The panel on a page, or away when it's there.
    fn toggle(&mut self, bar: &Bar, page: Page) -> io::Result<String> {
        let there = !self.open.is_empty() && self.page == page;
        self.page = page;
        if there {
            self.close(bar)?;
        } else if self.open.is_empty() {
            // (as it is now: while it's closed it isn't kept up)
            self.sent.retain(|(_, part), _| *part != Part::Full);
            self.show(bar)?;
            self.asked = true;
            bar.send(&FromPill::Open { place: self.place(), part: Part::Full })?;
        }
        Ok(String::new())
    }

    /// For commands: its first entry, on the screen the user is on.
    fn place(&self) -> Place {
        Place { instance: self.instances.keys().next().cloned().unwrap_or_default(), screen: None }
    }

    /// Rings all whose time has come.
    fn ring_due(&mut self, bar: &Bar) -> io::Result<()> {
        let at = now();
        if self.timer.is_over(at) {
            self.rang.insert(("timer".into(), self.timer.ends().map_or(0, seconds)));
            self.timer.state = State::Rang;
            self.page = Page::Timer;
            self.begin(bar, &self.timer_says())?;
        }
        for alarm in self.alarms.take_due(at) {
            self.rang.insert((which(&alarm), due_of(&alarm)));
            if at - alarm.due().unwrap_or(at) >= TOO_LATE {
                let text = format!("{} {}", self.calls(&alarm), self.t("the_computer_was_asleep"));
                ring::tell(&self.t("missed_alarm"), &text);
                continue;
            }
            let says = self.alarm_says(&alarm);
            self.page = Page::Alarms;
            self.ring_elsewhere(bar, &alarm, &says)?;
            self.ringing.push(alarm);
            self.begin(bar, &says)?;
        }
        Ok(())
    }

    fn begin(&mut self, bar: &Bar, says: &Says) -> io::Result<()> {
        let to = Some((self.answers.0.clone(), self.waker.clone()));
        match &mut self.ring {
            Some(ring) => ring.also(now(), says, to),
            None => {
                // (one that came too late for the last)
                while self.answers.1.try_recv().is_ok() {}
                self.ring = Some(Ring::start(now(), says, to));
            }
        }
        if !self.open.is_empty() || self.asked {
            return Ok(());
        }
        self.asked = true;
        // (it opens as it is now, with the keyboard on Stop)
        self.sent.retain(|(_, part), _| *part != Part::Full);
        self.show(bar)?;
        bar.send(&FromPill::Open { place: self.place(), part: Part::Full })
    }

    /// To whoever takes a notification (a phone), unless the user doesn't want that.
    fn ring_elsewhere(&mut self, bar: &Bar, alarm: &Alarm, says: &Says) -> io::Result<()> {
        let off = |settings: &Settings| settings.get("ringElsewhere").is_some_and(|on| on == false);
        if self.instances.values().any(off) {
            return Ok(());
        }
        let label = if alarm.label.is_empty() { String::new() } else { format!(" · {}", alarm.label) };
        let parcel = Parcel {
            kind: "notification".into(),
            data: format!("⏰ {}{label}", says.title),
            label: says.title.clone(),
            key: Some(format!("{}@{}", alarm.id, due_of(alarm))),
        };
        self.request += 1;
        self.elsewhere.insert(self.request, parcel);
        bar.send(&FromPill::Targets { request: self.request, kind: "notification".into() })
    }

    fn timer_says(&self) -> Says {
        Says {
            title: self.t("timer_finished"),
            text: self.words.t("timer_is_done", &[("duration", said(self.timer.set).into())]),
            again: self.t("restart"),
            stop: self.t("stop"),
        }
    }

    fn alarm_says(&self, alarm: &Alarm) -> Says {
        let time = self.clock().time_of_day(alarm.minutes);
        Says {
            title: self.words.t("alarm_2", &[("time", time.as_str().into())]),
            text: if alarm.label.is_empty() { time } else { alarm.label.clone() },
            again: self.t("snooze_5_min"),
            stop: self.t("stop"),
        }
    }

    /// "07:40 · Dentist".
    fn calls(&self, alarm: &Alarm) -> String {
        let time = self.clock().time_of_day(alarm.minutes);
        if alarm.label.is_empty() { time } else { format!("{time} · {}", alarm.label) }
    }

    /// For all that rings now: what played goes on, and the panel closes.
    fn answer(&mut self, bar: &Bar, how: Answer) -> io::Result<()> {
        let timer = self.timer.state == State::Rang;
        let alarms = std::mem::take(&mut self.ringing);
        self.silence();
        if how == Answer::Again {
            if timer {
                self.timer.run(true, now());
            }
            alarms.iter().for_each(|alarm| self.alarms.snooze(&alarm.id, now()));
        }
        self.close(bar)
    }

    fn silence(&mut self) {
        if let Some(ring) = self.ring.take() {
            ring.answered();
            self.rung();
        }
    }

    /// It rings no more.
    fn rung(&mut self) {
        self.ringing.clear();
        if self.timer.state == State::Rang {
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

    /// Whatever has happened: rings what's due, keeps it all, and shows it.
    fn follow(&mut self, bar: &Bar) -> io::Result<()> {
        if let Ok(answer) = self.answers.1.try_recv()
            && self.ring.is_some()
        {
            self.answer(bar, answer)?;
        }
        self.ring_due(bar)?;
        if self.ring.as_ref().is_some_and(|ring| ring.until <= now()) {
            // nobody's here: what played stays silent
            self.ring = None;
            self.rung();
            self.close(bar)?;
        }
        if self.kept != self.timer {
            keep(&self.folder.join("timer.json"), &self.timer);
            self.kept = self.timer.clone();
        }
        if self.kept_alarms != self.alarms {
            keep(&self.folder.join("alarms.json"), &self.alarms);
            self.kept_alarms = self.alarms.clone();
        }
        let wanted = Some(self.wanted());
        if wanted != self.backed {
            self.backup.want(wanted.clone().unwrap_or_default());
            self.backed = wanted;
        }
        self.show(bar)
    }

    /// The systemd timers there should be.
    fn wanted(&self) -> Vec<Wanted> {
        let one = |which, due, Says { title, text, .. }| Wanted { which, due, title, text };
        let timer = self.timer.ends().map(|ends| one("timer".into(), seconds(ends), self.timer_says()));
        let alarms = self.alarms.0.iter().filter(|a| a.due().is_some());
        let alarms = alarms.map(|a| one(which(a), due_of(a), self.alarm_says(a)));
        timer.into_iter().chain(alarms).collect()
    }

    fn show(&mut self, bar: &Bar) -> io::Result<()> {
        let at = now();
        let rings = self.ring.as_ref().map(|ring| ring.until);
        let blinks = rings.is_some() && !self.surroundings.reduce_motion;
        let now = view::Now {
            words: &self.words,
            page: self.page,
            timer: &self.timer,
            alarms: &self.alarms,
            ringing: &self.ringing,
            new: self.new,
            now: at,
            rings,
            dimmed: blinks && rings.is_some_and(|until| (until - at).div_euclid(BLINK) % 2 == 0),
        };
        for (instance, settings) in &self.instances {
            let clock = Clock::new(&self.surroundings, settings);
            let mut views = vec![(Part::Tab, now.tab(&clock))];
            let key = (instance.clone(), Part::Full);
            if self.open.iter().any(|place| place.instance == *instance) || !self.sent.contains_key(&key) {
                views.push((Part::Full, now.panel(&clock)));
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

/// What its systemd timer calls it.
fn which(alarm: &Alarm) -> String {
    format!("alarm-{}", alarm.id)
}

/// When a systemd timer is to ring for that: never before the pill itself.
fn seconds(ms: i64) -> i64 {
    (ms + 999).div_euclid(1000)
}

fn due_of(alarm: &Alarm) -> i64 {
    seconds(alarm.due().unwrap_or(0))
}

/// What was kept, or nothing yet.
fn read<T: DeserializeOwned + Default>(file: &Path) -> T {
    let Ok(text) = fs::read(file) else { return T::default() };
    let read = serde_json::from_slice(&text);
    read.map_err(|e| eprintln!("{}: can't be read: {e}", file.display())).unwrap_or_default()
}

/// Whole or not at all.
fn keep(file: &Path, what: &impl Serialize) {
    let write = || -> io::Result<()> {
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder)?;
        }
        let new = file.with_extension("new");
        fs::write(&new, serde_json::to_vec(what)?)?;
        fs::rename(new, file)
    };
    if let Err(e) = write() {
        eprintln!("{}: can't be written: {e}", file.display());
    }
}
