//! The clock pill: the time, a timer and alarms. There is only one timer and one list of alarms, no matter
//! how many bars the pill is on. They ring even when the bar isn't running, thanks to `backup`.

mod alarms;
mod backup;
mod ring;
mod timer;
mod view;

use alarms::{Alarm, Alarms};
use backup::{Backup, Wanted};
use ostrobar_pill::{
    Bar, Clock, Event, Program, SentViews, Settings, Start, Texts, Waker, file, first_settings, is_on,
    load_texts, now, number_setting, read_time, run, texts::padded_minutes_and_seconds,
};
use ostrobar_protocol::{
    message::{FromPill, Parcel, ParcelState, Place, Receiver, Surroundings, ToPill, Value},
    view::Part,
};
use ring::{Answer, Ring, Says};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    io,
    ops::RangeInclusive,
    path::PathBuf,
    process::ExitCode,
    sync::mpsc::{Receiver as Come, Sender, channel},
};
use timer::{MOST, State, Timer};
use view::{New, Page};

/// How often the icon blinks while something rings, in milliseconds.
const BLINK: i64 = 450;
/// How late an alarm can be when the pill starts and still ring, in milliseconds. An alarm that is later than
/// this was missed. One that isn't may still have its systemd timer on the way to ask about it.
const JUST_NOW: i64 = 30_000;
/// The id that other pills send events to.
const RECEIVER: &str = "clock.alarm";

struct Pill {
    words: Texts,
    surroundings: Surroundings,
    /// The pill's entries in config.json, with their settings.
    instances: BTreeMap<String, Settings>,
    folder: PathBuf,
    timer: Timer,
    kept: Timer,
    alarms: Alarms,
    kept_alarms: Alarms,
    /// The sound and the notification while something rings. `ringing` and the state of `timer` say what it
    /// is that rings.
    ring: Option<Ring>,
    ringing: Vec<Alarm>,
    /// What has rung, with the time it was due in seconds since 1970. A systemd timer asks about this, to
    /// know whether it has to ring by itself.
    rang: HashSet<(String, i64)>,
    /// The channel for the answers that the user gives in the notifications.
    answers: (Sender<Answer>, Come<Answer>),
    waker: Waker,
    backup: Backup,
    backed: Option<Vec<Wanted>>,
    page: Page,
    new: New,
    /// The places where the panel is open.
    open: HashSet<Place>,
    /// The pill has asked the bar to open the panel, and it isn't open yet.
    asked: bool,
    sent: SentViews,
    /// Notifications that wait for the bar to say which pills can take them, by the number of the request.
    elsewhere: HashMap<u64, Parcel>,
    request: u64,
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|first| first == "fire") {
        return backup::fire(&args[1..]);
    }
    run::<Pill>()
}

impl Program for Pill {
    fn start(bar: &Bar, Start { instances, surroundings, folder, waker }: Start) -> io::Result<Self> {
        let kept: Timer = file::read(&folder.join("timer.json"));
        let kept_alarms: Alarms = file::read(&folder.join("alarms.json"));
        let rang = folder.join("rang");
        let mut pill = Self {
            words: load_texts(&surroundings),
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
            sent: SentViews::default(),
            elsewhere: HashMap::new(),
            request: 0,
            folder,
        };
        pill.catch_up(&backup::rang(&rang));
        pill.greet(bar)?;
        Ok(pill)
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.instances = instances;
                self.sent.retain_entries(&self.instances);
                self.open.retain(|place| self.instances.contains_key(&place.instance));
            }
            ToPill::Surroundings { surroundings } => {
                if surroundings.language != self.surroundings.language {
                    self.words = load_texts(&surroundings);
                    self.greet(bar)?;
                }
                self.surroundings = surroundings;
            }
            // The view is sent again, because a closed panel isn't updated every second.
            ToPill::Prepare { .. } => self.sent.forget(Part::Full),
            ToPill::Opened { place, .. } => {
                self.open.insert(place);
                // The user clicked the tab while something rings, and that silences it.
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
            ToPill::Action { place, action, value } => {
                self.act(bar, &action, value)?;
                self.say_new_time(bar, place, &action)?;
            }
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

    /// Rings what is due, saves what has changed, and shows it.
    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        if let Ok(answer) = self.answers.1.try_recv()
            && self.ring.is_some()
        {
            self.answer(bar, answer)?;
        }
        self.ring_due(bar)?;
        if self.ring.as_ref().is_some_and(|ring| ring.until <= now()) {
            // Nobody answered, so the user isn't here. The music that was paused stays paused.
            self.ring = None;
            self.rung();
            self.close(bar)?;
        }
        if self.kept != self.timer {
            file::save(&self.folder.join("timer.json"), &self.timer);
            self.kept = self.timer.clone();
        }
        if self.kept_alarms != self.alarms {
            file::save(&self.folder.join("alarms.json"), &self.alarms);
            self.kept_alarms = self.alarms.clone();
        }
        let wanted = Some(self.wanted());
        if wanted != self.backed {
            self.backup.want(wanted.clone().unwrap_or_default());
            self.backed = wanted;
        }
        self.show(bar)
    }

    /// Returns when there is something to do or to show next.
    fn next_wake(&self) -> Option<i64> {
        let now = now();
        let minute = (now.div_euclid(60_000) + 1) * 60_000;
        let ring = self.ring.as_ref().map(|ring| {
            let next = if self.surroundings.reduce_motion { 1000 } else { BLINK };
            ring.until.min(now - (now - ring.until).rem_euclid(next) + next)
        });
        let alarm = self.alarms.next().and_then(Alarm::due);
        [Some(minute), self.timer.changes(now), ring, alarm].into_iter().flatten().min()
    }
}

impl Pill {
    /// Handles the alarms whose time passed while the pill wasn't running. The user is told once about those
    /// that didn't ring by themselves.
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

    /// Says hello to the bar. The name of what the pill can receive is in the user's language, so this is
    /// done again when the language changes.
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

    /// Returns how the first entry writes times. It is used for texts that aren't shown on the bar.
    fn clock(&self) -> Clock {
        Clock::new(&self.surroundings, first_settings(&self.instances))
    }

    /// Makes an alarm of an event from another pill. It rings at the event's reminder, or at its start if it
    /// has none.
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

    /// Removes an alarm. If it is ringing, it is silenced first.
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
            // The field also sends its value when it loses the keyboard focus, which happens when something
            // rings. So this doesn't count as an answer.
            ("newTime", Some(Value::Number(minutes))) => {
                self.new.minutes = *minutes as u16 % (24 * 60);
                return Ok(());
            }
            _ => {}
        }
        // If the user changes something while it rings, that counts as an answer too, but the panel stays
        // open.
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

    /// Has a screen reader say the time that a button gave the timer or the new alarm. The digits themselves
    /// can't announce it, because they change every second and can have the keyboard focus.
    fn say_new_time(&self, bar: &Bar, place: Place, action: &str) -> io::Result<()> {
        let time = || self.clock().time_of_day(self.new.minutes);
        let text = match action.split_once(':').map_or(action, |(what, _)| what) {
            "add" | "clear" | "reset" => view::timer_spoken(&self.words, &self.clock(), &self.timer, now()),
            "new" => time(),
            "addAlarm" => self.words.t("alarm_2", &[("time", time().into())]),
            _ => return Ok(()),
        };
        bar.send(&FromPill::Announce { place, text })
    }

    /// Changes the time of the new alarm. It continues on the other side of midnight.
    fn shift(&mut self, minutes: i64) {
        self.new.minutes = (i64::from(self.new.minutes) + minutes).rem_euclid(24 * 60) as u16;
    }

    /// Runs a command from outside, such as `timer start 10`, and returns its answer.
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
            // A systemd timer asks whether this pill rings.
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

    /// Opens the panel on a page. If that page is already open, the panel is closed.
    fn toggle(&mut self, bar: &Bar, page: Page) -> io::Result<String> {
        let there = !self.open.is_empty() && self.page == page;
        self.page = page;
        if there {
            self.close(bar)?;
        } else if self.open.is_empty() {
            // The view is sent again, because a closed panel isn't updated.
            self.sent.forget(Part::Full);
            self.show(bar)?;
            self.asked = true;
            bar.open(self.place(), Part::Full)?;
        }
        Ok(String::new())
    }

    /// Returns the place that commands use: the first entry, on the screen that the user is on.
    fn place(&self) -> Place {
        Place::of(self.instances.keys().next().cloned().unwrap_or_default())
    }

    /// Rings for everything whose time has come. An alarm that is too late, because the computer was asleep,
    /// only gives a notification.
    fn ring_due(&mut self, bar: &Bar) -> io::Result<()> {
        let at = now();
        if self.timer.is_over(at) {
            self.rang.insert(("timer".into(), self.timer.ends().map_or(0, seconds)));
            self.timer.state = State::Rang;
            self.page = Page::Timer;
            self.begin(bar, &self.timer_says())?;
        }
        let late = self.number("ringLate", 1..=24 * 60) * 60_000;
        for alarm in self.alarms.take_due(at) {
            self.rang.insert((which(&alarm), due_of(&alarm)));
            if at - alarm.due().unwrap_or(at) >= late {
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
        let until = now() + self.rings() * 1000;
        match &mut self.ring {
            Some(ring) => ring.also(until, says, to),
            None => {
                // Throws away an answer that came too late for the last time it rang.
                while self.answers.1.try_recv().is_ok() {}
                self.ring = Some(Ring::start(until, says, to));
            }
        }
        if !self.open.is_empty() || self.asked {
            return Ok(());
        }
        self.asked = true;
        // The view is sent first, so that the panel opens as it is now, with the keyboard focus on Stop.
        self.sent.forget(Part::Full);
        self.show(bar)?;
        bar.open(self.place(), Part::Full)
    }

    /// Sends the alarm to the pills that can take a notification, such as one for a phone, unless the user
    /// has turned that off.
    fn ring_elsewhere(&mut self, bar: &Bar, alarm: &Alarm, says: &Says) -> io::Result<()> {
        if !self.instances.values().all(|settings| is_on(settings, "ringElsewhere")) {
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
            text: self
                .words
                .t("timer_is_done", &[("duration", padded_minutes_and_seconds(self.timer.set).into())]),
            again: self.t("restart"),
            stop: self.t("stop"),
        }
    }

    fn alarm_says(&self, alarm: &Alarm) -> Says {
        let time = self.clock().time_of_day(alarm.minutes);
        Says {
            title: self.words.t("alarm_2", &[("time", time.as_str().into())]),
            text: if alarm.label.is_empty() { time } else { alarm.label.clone() },
            again: self.words.t("snooze_min", &[("n", self.snooze().to_string().into())]),
            stop: self.t("stop"),
        }
    }

    /// Reads a setting from the first entry, since there is only one timer and one list of alarms.
    fn number(&self, key: &str, within: RangeInclusive<i64>) -> i64 {
        number_setting(first_settings(&self.instances), key, within)
    }

    fn snooze(&self) -> i64 {
        self.number("snooze", 1..=60)
    }

    /// Returns for how many seconds it rings if nobody answers.
    fn rings(&self) -> i64 {
        self.number("ringFor", 1..=600)
    }

    /// Describes an alarm, such as "07:40 · Dentist".
    fn calls(&self, alarm: &Alarm) -> String {
        let time = self.clock().time_of_day(alarm.minutes);
        if alarm.label.is_empty() { time } else { format!("{time} · {}", alarm.label) }
    }

    /// Answers everything that rings now. The music that was paused goes on, and the panel closes.
    fn answer(&mut self, bar: &Bar, how: Answer) -> io::Result<()> {
        let timer = self.timer.state == State::Rang;
        let alarms = std::mem::take(&mut self.ringing);
        self.silence();
        if how == Answer::Again {
            if timer {
                self.timer.run(true, now());
            }
            let until = now() + self.snooze() * 60_000;
            alarms.iter().for_each(|alarm| self.alarms.snooze(&alarm.id, until));
        }
        self.close(bar)
    }

    fn silence(&mut self) {
        if let Some(ring) = self.ring.take() {
            ring.answered();
            self.rung();
        }
    }

    /// Resets what was ringing, now that it no longer rings.
    fn rung(&mut self) {
        self.ringing.clear();
        if self.timer.state == State::Rang {
            self.timer.reset();
        }
    }

    fn close(&mut self, bar: &Bar) -> io::Result<()> {
        self.asked = false;
        for instance in self.instances.keys() {
            let place = Place::of(instance.clone());
            bar.close(&place)?;
        }
        Ok(())
    }

    /// Returns the systemd timers that there should be.
    fn wanted(&self) -> Vec<Wanted> {
        let one =
            |which, due, Says { title, text, .. }| Wanted { which, due, rings: self.rings(), title, text };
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
            snooze: self.snooze(),
            now: at,
            rings,
            dimmed: blinks && rings.is_some_and(|until| (until - at).div_euclid(BLINK) % 2 == 0),
        };
        for (instance, settings) in &self.instances {
            let clock = Clock::new(&self.surroundings, settings);
            let mut views = vec![(Part::Tab, now.tab(&clock))];
            let is_open = self.open.iter().any(|place| place.instance == *instance);
            let place = Place::of(instance.clone());
            if is_open || !self.sent.has(&place, Part::Full) {
                views.push((Part::Full, now.panel(&clock)));
            }
            self.sent.show(bar, &place, views)?;
        }
        Ok(())
    }
}

/// Returns the name of an alarm in the systemd units.
fn which(alarm: &Alarm) -> String {
    format!("alarm-{}", alarm.id)
}

/// Turns milliseconds into seconds for a systemd timer. It is rounded up, so that the systemd timer never
/// rings before the pill does.
fn seconds(ms: i64) -> i64 {
    (ms + 999).div_euclid(1000)
}

fn due_of(alarm: &Alarm) -> i64 {
    seconds(alarm.due().unwrap_or(0))
}
