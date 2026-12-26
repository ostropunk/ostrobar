//! The clock pill: the time, a timer and alarms. There is only one timer and one list of alarms, no matter
//! how many bars the pill is on. They ring even when the bar isn't running, thanks to `systemd_timers`.

mod alarms;
mod ring;
mod systemd_timers;
mod timer;
mod view;

use alarms::{Alarm, Alarms};
use ostrobar_pill::{
    Bar, CalendarEvent, DateTimeFormat, Program, SentViews, Settings, Start, Texts, Waker, file,
    first_settings, is_not_turned_off, load_texts, now, number_setting, read_time, run,
    texts::padded_minutes_and_seconds,
};
use ostrobar_protocol::{
    message::{ElementValue, FromPill, Parcel, ParcelState, Place, Receiver, Surroundings, ToPill},
    view::Part,
};
use ring::{Answer, NotificationTexts, Ring};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    io,
    ops::RangeInclusive,
    path::PathBuf,
    process::ExitCode,
    sync::mpsc::{Receiver as AnswerReceiver, Sender, channel},
};
use systemd_timers::{PlannedRing, SystemdTimers};
use timer::{MAX_SECONDS, Timer, TimerState};
use view::{NewAlarm, Page};

/// How often the icon blinks while something rings, in milliseconds.
const BLINK_MS: i64 = 450;
/// How late an alarm can be when the pill starts and still ring, in milliseconds. An alarm that is later than
/// this was missed. One that isn't may still have its systemd timer on the way to ask about it.
const MAX_LATE_AT_START_MS: i64 = 30_000;
/// The id that other pills send events to.
const RECEIVER_ID: &str = "clock.alarm";

struct Pill {
    texts: Texts,
    surroundings: Surroundings,
    /// The pill's entries in config.json, with their settings.
    instances: BTreeMap<String, Settings>,
    folder: PathBuf,
    timer: Timer,
    saved_timer: Timer,
    alarms: Alarms,
    saved_alarms: Alarms,
    /// The sound and the notification while something rings. `ringing_alarms` and the state of `timer` say what it
    /// is that rings.
    ring: Option<Ring>,
    ringing_alarms: Vec<Alarm>,
    /// What has rung, or was paused, moved or deleted, with the time it was due in seconds since 1970. A systemd
    /// timer asks about this, to know whether it has to ring by itself.
    finished_rings: HashSet<(String, i64)>,
    /// The channel for the answers that the user gives in the notifications.
    answer_channel: (Sender<Answer>, AnswerReceiver<Answer>),
    waker: Waker,
    systemd_timers: SystemdTimers,
    last_planned_rings: Option<Vec<PlannedRing>>,
    page: Page,
    new_alarm: NewAlarm,
    /// Whether anyone can see the pill. If not, the seconds don't have to be shown.
    is_visible: bool,
    /// The places where the panel is open.
    open_places: HashSet<Place>,
    /// The pill has asked the bar to open the panel, and it isn't open yet.
    is_opening: bool,
    sent_views: SentViews,
    /// Notifications that wait for the bar to say which pills can take them, by the number of the request.
    pending_parcels: HashMap<u64, Parcel>,
    last_request: u64,
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|argument| argument == "ringFromTimer") {
        return systemd_timers::ring_for_unit(&args[1..]);
    }
    run::<Pill>()
}

impl Program for Pill {
    fn start(
        bar: &Bar,
        Start { instances, surroundings, state_folder: folder, waker }: Start,
    ) -> io::Result<Self> {
        let saved_timer: Timer = file::read(&folder.join("timer.json"));
        let saved_alarms: Alarms = file::read(&folder.join("alarms.json"));
        let rang_file = folder.join("rang-without-bar");
        let mut pill = Self {
            texts: load_texts(&surroundings),
            surroundings,
            instances,
            timer: Timer::restored(saved_timer.clone(), now()),
            saved_timer,
            alarms: saved_alarms.clone(),
            saved_alarms,
            ring: None,
            ringing_alarms: Vec::new(),
            finished_rings: HashSet::new(),
            answer_channel: channel(),
            waker,
            systemd_timers: SystemdTimers::start(rang_file.clone()),
            last_planned_rings: None,
            page: Page::Timer,
            new_alarm: NewAlarm { minutes: 7 * 60, is_daily: false },
            is_visible: true,
            open_places: HashSet::new(),
            is_opening: false,
            sent_views: SentViews::default(),
            pending_parcels: HashMap::new(),
            last_request: 0,
            folder,
        };
        pill.handle_missed_alarms(&systemd_timers::take_rang_list(&rang_file));
        pill.send_hello(bar)?;
        Ok(pill)
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.instances = instances;
                self.sent_views.retain_instances(&self.instances);
                self.open_places.retain(|place| self.instances.contains_key(&place.instance));
            }
            ToPill::Surroundings { surroundings } => {
                if surroundings.language != self.surroundings.language {
                    self.texts = load_texts(&surroundings);
                    self.send_hello(bar)?;
                }
                self.surroundings = surroundings;
            }
            ToPill::Visible { visible, .. } => self.is_visible = visible,
            // The view is sent again, because a closed panel isn't updated every second.
            ToPill::Prepare { .. } => self.sent_views.forget_part(Part::Full),
            ToPill::Opened { place, .. } => {
                self.open_places.insert(place);
                // The user clicked the tab while something rings, and that silences it.
                if !std::mem::take(&mut self.is_opening) && self.ring.is_some() {
                    self.handle_answer(bar, Answer::Stop)?;
                }
            }
            ToPill::Closed { place, by_tab } => {
                self.open_places.remove(&place);
                if by_tab && self.ring.is_some() {
                    self.handle_answer(bar, Answer::Stop)?;
                }
            }
            ToPill::Action { place, action, value } => {
                self.handle_action(bar, &action, value)?;
                self.announce_new_time(bar, place, &action)?;
            }
            ToPill::Parcel { request, id, parcel, .. } => {
                let (info, reason) = match self.add_event_alarm(&id, &parcel) {
                    Ok(info) => (Some(info), String::new()),
                    Err(reason) => {
                        ring::notify(&self.t("no_alarm_set"), &reason);
                        (None, reason)
                    }
                };
                bar.send(&FromPill::Receipt { request, info, reason })?;
            }
            ToPill::ParcelState { request, id, .. } => {
                let state = match self.alarms.for_event(&id) {
                    Some(alarm) if alarm.due_at().is_some() => ParcelState::Active,
                    Some(_) => ParcelState::Done,
                    None => ParcelState::Gone,
                };
                bar.send(&FromPill::ParcelState { request, state })?;
            }
            ToPill::Withdraw { id, .. } => {
                if let Some(alarm_id) = self.alarms.for_event(&id).map(|alarm| alarm.id.clone()) {
                    self.remove_alarm(bar, &alarm_id)?;
                }
            }
            ToPill::Receivers { request, receivers } => {
                let Some(parcel) = self.pending_parcels.remove(&request) else { return Ok(()) };
                for receiver in receivers {
                    self.last_request += 1;
                    let parcel = parcel.clone();
                    bar.send(&FromPill::Send { request: self.last_request, to: receiver.id, parcel })?;
                }
            }
            ToPill::Call { request, command, args } => {
                let args: Vec<_> = args.iter().map(String::as_str).collect();
                let (is_ok, answer) = match self.run_command(bar, &command, &args)? {
                    Ok(answer) => (true, answer),
                    Err(reason) => (false, reason),
                };
                bar.reply(request, is_ok, answer)?;
            }
            _ => {}
        }
        Ok(())
    }

    /// Rings what is due, saves what has changed, and shows it.
    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        if let Ok(answer) = self.answer_channel.1.try_recv()
            && self.ring.is_some()
        {
            self.handle_answer(bar, answer)?;
        }
        self.ring_due(bar)?;
        if self.ring.as_ref().is_some_and(|ring| ring.ends_at <= now()) {
            // Nobody answered, so the user isn't here. The music that was paused stays paused.
            self.ring = None;
            self.clear_ringing_state();
            self.close_cards(bar)?;
        }
        if self.saved_timer != self.timer {
            file::save(&self.folder.join("timer.json"), &self.timer);
            self.saved_timer = self.timer.clone();
        }
        if self.saved_alarms != self.alarms {
            file::save(&self.folder.join("alarms.json"), &self.alarms);
            self.saved_alarms = self.alarms.clone();
        }
        let planned_rings = Some(self.planned_rings());
        if planned_rings != self.last_planned_rings {
            self.systemd_timers.set_rings(planned_rings.clone().unwrap_or_default());
            let is_planned = |ring: &PlannedRing| {
                planned_rings.iter().flatten().any(|planned_ring| {
                    (&planned_ring.ring_id, planned_ring.due_seconds) == (&ring.ring_id, ring.due_seconds)
                })
            };
            // The systemd timer isn't stopped at once, so it may still ask.
            let earlier_rings = self.last_planned_rings.take().into_iter().flatten();
            let finished_rings = earlier_rings.filter(|ring| !is_planned(ring));
            self.finished_rings.extend(finished_rings.map(|ring| (ring.ring_id, ring.due_seconds)));
            self.last_planned_rings = planned_rings;
        }
        self.send_views(bar)
    }

    /// Returns when there is something to do or to show next.
    fn next_wake(&self) -> Option<i64> {
        let now = now();
        let alarm_at = self.alarms.next_alarm().and_then(Alarm::due_at);
        if !self.is_visible {
            let ring_end = self.ring.as_ref().map(|ring| ring.ends_at);
            return [self.timer.ends_at(), ring_end, alarm_at].into_iter().flatten().min();
        }
        let next_minute = (now.div_euclid(60_000) + 1) * 60_000;
        let ring_change = self.ring.as_ref().map(|ring| {
            let interval = if self.surroundings.reduce_motion { 1000 } else { BLINK_MS };
            ring.ends_at.min(now - (now - ring.ends_at).rem_euclid(interval) + interval)
        });
        [Some(next_minute), self.timer.next_change(now), ring_change, alarm_at].into_iter().flatten().min()
    }
}

impl Pill {
    /// Handles the alarms whose time passed while the pill wasn't running. The user is told once about those
    /// that didn't ring by themselves.
    fn handle_missed_alarms(&mut self, rang_without_pill: &[(String, i64)]) {
        let now = now();
        let has_rung = |alarm: &Alarm| rang_without_pill.contains(&(ring_id(alarm), due_seconds(alarm)));
        let passed_alarms = self.alarms.take_due_where(now, |alarm| {
            has_rung(alarm) || alarm.due_at().is_some_and(|due_at| due_at <= now - MAX_LATE_AT_START_MS)
        });
        let missed_alarms: Vec<_> = passed_alarms
            .iter()
            .filter(|alarm| !has_rung(alarm))
            .map(|alarm| self.describe_alarm(alarm))
            .collect();
        if !missed_alarms.is_empty() {
            let text = format!("{} {}", missed_alarms.join(", "), self.t("the_computer_was_off"));
            ring::notify(&self.t("missed_alarm"), &text);
        }
    }

    /// Says hello to the bar. The name of what the pill can receive is in the user's language, so this is
    /// done again when the language changes.
    fn send_hello(&self, bar: &Bar) -> io::Result<()> {
        let receiver = Receiver {
            id: RECEIVER_ID.into(),
            types: vec!["text/calendar".into()],
            questions: Vec::new(),
            label: self.t("alarm"),
            icon: "alarmClock".into(),
            shows: false,
        };
        bar.send_hello(&["timer", "alarm", "ringFromTimer"], vec![receiver])
    }

    fn t(&self, key: &str) -> String {
        self.texts.t(key, &[])
    }

    /// Returns how the first entry writes times. It is used for texts that aren't shown on the bar.
    fn date_time_format(&self) -> DateTimeFormat {
        DateTimeFormat::new(&self.surroundings, first_settings(&self.instances))
    }

    /// Makes an alarm of an event from another pill. It rings at the event's reminder, or at its start if it
    /// has none.
    fn add_event_alarm(&mut self, id: &str, parcel: &Parcel) -> Result<String, String> {
        let event = CalendarEvent::from_ical(&parcel.data).ok_or_else(|| self.t("this_isn_t_an_event"))?;
        let text_with_title = |key: &str| self.texts.t(key, &[("title", event.title.as_str().into())]);
        if event.is_all_day {
            return Err(text_with_title("a_whole_day_has_no_time"));
        }
        let rings_at =
            event.start.saturating_sub(event.alarm_minutes.unwrap_or(0).max(0).saturating_mul(60_000));
        if rings_at <= now() {
            return Err(text_with_title("that_time_has_passed"));
        }
        let label = if event.title.is_empty() { self.t("alarm") } else { event.title.clone() };
        self.alarms.add_for_event(id, &label, rings_at, now());
        Ok(self.texts.t("alarm_at", &[("time", self.date_time_format().time(rings_at).into())]))
    }

    /// Removes an alarm. If it is ringing, it is silenced first.
    fn remove_alarm(&mut self, bar: &Bar, id: &str) -> io::Result<()> {
        if self.ringing_alarms.iter().any(|alarm| alarm.id == id) {
            self.handle_answer(bar, Answer::Stop)?;
        }
        self.alarms.remove(id);
        Ok(())
    }

    fn handle_action(&mut self, bar: &Bar, action: &str, value: Option<ElementValue>) -> io::Result<()> {
        let (name, argument) = action.split_once(':').unwrap_or((action, ""));
        let amount: i64 = argument.parse().unwrap_or(0);
        let is_on = value == Some(ElementValue::Bool(true));
        match (name, &value) {
            ("again", _) => return self.handle_answer(bar, Answer::RestartOrSnooze),
            ("stop", _) => return self.handle_answer(bar, Answer::Stop),
            ("page", _) => {
                self.page = if argument == "alarm" { Page::Alarms } else { Page::Timer };
                return Ok(());
            }
            ("delete", _) => return self.remove_alarm(bar, argument),
            // The field also sends its value when it loses the keyboard focus, which happens when something
            // rings. So this doesn't count as an answer.
            ("newTime", Some(ElementValue::Number(minutes))) => {
                self.new_alarm.minutes = *minutes as u16 % (24 * 60);
                return Ok(());
            }
            _ => {}
        }
        // If the user changes something while it rings, that counts as an answer too, but the panel stays
        // open.
        self.stop_ringing_and_resume_music();
        let now = now();
        match (name, value) {
            ("wheel", Some(ElementValue::Number(steps))) => {
                self.timer.add_seconds(amount * steps as i64, now)
            }
            ("add", _) => self.timer.add_seconds(amount, now),
            ("set", _) => self.timer.set_duration(amount),
            ("clear", _) => self.timer.set_duration(0),
            ("reset", _) => self.timer.reset(),
            ("start", _) => self.timer.set_running(true, now),
            ("pause", _) => self.timer.set_running(false, now),
            ("newWheel", Some(ElementValue::Number(steps))) => self.shift_new_alarm(amount * steps as i64),
            ("new", _) => self.shift_new_alarm(amount),
            ("newTime", _) => self.new_alarm.minutes = amount as u16 % (24 * 60),
            ("newDaily", _) => self.new_alarm.is_daily = is_on,
            ("addAlarm", _) => self.alarms.add(self.new_alarm.minutes, self.new_alarm.is_daily, now),
            ("turn", _) => self.alarms.set_on(argument, is_on, now),
            ("daily", _) => self.alarms.set_daily(argument, is_on),
            _ => eprintln!("no action \"{action}\""),
        }
        Ok(())
    }

    /// Has a screen reader say the time that a button gave the timer or the new alarm. The digits themselves
    /// can't announce it, because they change every second and can have the keyboard focus.
    fn announce_new_time(&self, bar: &Bar, place: Place, action: &str) -> io::Result<()> {
        let new_alarm_time = || self.date_time_format().time_of_day(self.new_alarm.minutes);
        let text = match action.split_once(':').map_or(action, |(name, _)| name) {
            "add" | "clear" | "reset" => {
                view::spoken_timer(&self.texts, &self.date_time_format(), &self.timer, now())
            }
            "new" => new_alarm_time(),
            "addAlarm" => self.texts.t("alarm_at", &[("time", new_alarm_time().into())]),
            _ => return Ok(()),
        };
        bar.send(&FromPill::Announce { place, text })
    }

    /// Changes the time of the new alarm. It continues on the other side of midnight.
    fn shift_new_alarm(&mut self, minutes: i64) {
        self.new_alarm.minutes = (i64::from(self.new_alarm.minutes) + minutes).rem_euclid(24 * 60) as u16;
    }

    /// Runs a command from outside, such as `timer start 10`, and returns its answer.
    fn run_command(&mut self, bar: &Bar, command: &str, args: &[&str]) -> io::Result<Result<String, String>> {
        match (command, args) {
            ("timer", []) => return self.toggle_page(bar, Page::Timer).map(Ok),
            ("alarm", []) => return self.toggle_page(bar, Page::Alarms).map(Ok),
            ("alarm", ["add", time @ ..]) => {
                let Some(minutes) = read_time(&time.join(" ")) else { return Ok(Err("when? 07:30".into())) };
                self.alarms.add(minutes, false, now());
                return Ok(Ok(self
                    .texts
                    .t("alarm_at", &[("time", self.date_time_format().time_of_day(minutes).into())])));
            }
            ("alarm", ["remove", time @ ..]) => {
                let minutes = read_time(&time.join(" "));
                let Some(alarm_id) = self
                    .alarms
                    .0
                    .iter()
                    .find(|alarm| Some(alarm.minutes) == minutes)
                    .map(|alarm| alarm.id.clone())
                else {
                    return Ok(Err("there's none at that time".into()));
                };
                self.remove_alarm(bar, &alarm_id)?;
                return Ok(Ok(String::new()));
            }
            ("alarm", [answer_name @ ("stop" | "snooze")]) => {
                if self.ring.is_none() {
                    return Ok(Err("nothing rings".into()));
                }
                self.handle_answer(
                    bar,
                    if *answer_name == "stop" { Answer::Stop } else { Answer::RestartOrSnooze },
                )?;
                return Ok(Ok(String::new()));
            }
            ("timer", ["start", minutes]) => {
                let minute_count =
                    minutes.parse::<i64>().ok().filter(|count| (1..=MAX_SECONDS / 60).contains(count));
                let Some(seconds) = minute_count.map(|count| count * 60) else {
                    return Ok(Err(format!("how many minutes? 1 to {}", MAX_SECONDS / 60)));
                };
                self.stop_ringing_and_resume_music();
                self.timer.set_duration(seconds);
                self.timer.set_running(true, now());
            }
            ("timer", ["toggle"]) => {
                self.stop_ringing_and_resume_music();
                self.timer.set_running(self.timer.ends_at().is_none(), now());
            }
            ("timer", ["setRunning", running @ ("true" | "false")]) => {
                self.stop_ringing_and_resume_music();
                self.timer.set_running(*running == "true", now());
            }
            ("timer", ["reset"]) => {
                self.stop_ringing_and_resume_music();
                self.timer.reset();
            }
            ("timer", ["state"]) => {}
            // A systemd timer asks whether this pill rings.
            ("ringFromTimer", [ring_id, due_seconds]) => {
                self.ring_due(bar)?;
                let is_finished =
                    self.finished_rings.contains(&((*ring_id).to_owned(), due_seconds.parse().unwrap_or(0)));
                return Ok(if is_finished { Ok("ok".into()) } else { Err("not here".into()) });
            }
            ("alarm", _) => return Ok(Err("alarm [add <time> | remove <time> | stop | snooze]".into())),
            _ => {
                return Ok(Err(
                    "timer [start <minutes> | toggle | setRunning true|false | state | reset]".into()
                ));
            }
        }
        Ok(Ok(self.timer.state_name().into()))
    }

    /// Opens the panel on a page. If that page is already open, the panel is closed.
    fn toggle_page(&mut self, bar: &Bar, page: Page) -> io::Result<String> {
        let is_page_open = !self.open_places.is_empty() && self.page == page;
        self.page = page;
        if is_page_open {
            self.close_cards(bar)?;
        } else if self.open_places.is_empty() {
            // The view is sent again, because a closed panel isn't updated.
            self.sent_views.forget_part(Part::Full);
            self.send_views(bar)?;
            self.is_opening = true;
            bar.open_card(self.command_place(), Part::Full)?;
        }
        Ok(String::new())
    }

    /// Returns the place that commands use: the first entry, on the screen that the user is on.
    fn command_place(&self) -> Place {
        Place::for_instance(self.instances.keys().next().cloned().unwrap_or_default())
    }

    /// Rings for everything whose time has come. An alarm that is too late, because the computer was asleep,
    /// only gives a notification.
    fn ring_due(&mut self, bar: &Bar) -> io::Result<()> {
        let now = now();
        if self.timer.is_over(now) {
            self.finished_rings.insert(("timer".into(), self.timer.ends_at().map_or(0, whole_seconds)));
            self.timer.state = TimerState::Rang;
            self.page = Page::Timer;
            self.start_ringing(bar, &self.timer_notification_texts())?;
        }
        let late_limit_ms = self.first_number_setting("maxLateMinutes", 1..=24 * 60) * 60_000;
        for alarm in self.alarms.take_due_alarms(now) {
            self.finished_rings.insert((ring_id(&alarm), due_seconds(&alarm)));
            if now - alarm.due_at().unwrap_or(now) >= late_limit_ms {
                let text = format!("{} {}", self.describe_alarm(&alarm), self.t("the_computer_was_asleep"));
                ring::notify(&self.t("missed_alarm"), &text);
                continue;
            }
            let texts = self.alarm_notification_texts(&alarm);
            self.page = Page::Alarms;
            self.send_to_other_pills(bar, &alarm, &texts)?;
            self.ringing_alarms.push(alarm);
            self.start_ringing(bar, &texts)?;
        }
        Ok(())
    }

    fn start_ringing(&mut self, bar: &Bar, texts: &NotificationTexts) -> io::Result<()> {
        let answer_sender = Some((self.answer_channel.0.clone(), self.waker.clone()));
        let ends_at = now() + self.ring_seconds() * 1000;
        match &mut self.ring {
            Some(ring) => ring.add_notification(ends_at, texts, answer_sender),
            None => {
                // Throws away an answer that came too late for the last time it rang.
                while self.answer_channel.1.try_recv().is_ok() {}
                self.ring = Some(Ring::start(ends_at, texts, answer_sender));
            }
        }
        if !self.open_places.is_empty() || self.is_opening {
            return Ok(());
        }
        self.is_opening = true;
        // The view is sent first, so that the panel opens as it is now, with the keyboard focus on Stop.
        self.sent_views.forget_part(Part::Full);
        self.send_views(bar)?;
        bar.open_card(self.command_place(), Part::Full)
    }

    /// Sends the alarm to the pills that can take a notification, such as one for a phone, unless the user
    /// has turned that off.
    fn send_to_other_pills(&mut self, bar: &Bar, alarm: &Alarm, texts: &NotificationTexts) -> io::Result<()> {
        if !self.instances.values().all(|settings| is_not_turned_off(settings, "ringElsewhere")) {
            return Ok(());
        }
        let label_part = if alarm.label.is_empty() { String::new() } else { format!(" · {}", alarm.label) };
        let parcel = Parcel {
            kind: "notification".into(),
            data: format!("⏰ {}{label_part}", texts.title),
            label: texts.title.clone(),
            key: Some(format!("{}@{}", alarm.id, due_seconds(alarm))),
        };
        self.last_request += 1;
        self.pending_parcels.insert(self.last_request, parcel);
        bar.send(&FromPill::Receivers { request: self.last_request, kind: "notification".into() })
    }

    fn timer_notification_texts(&self) -> NotificationTexts {
        NotificationTexts {
            title: self.t("timer_finished"),
            text: self.texts.t(
                "timer_is_done",
                &[("duration", padded_minutes_and_seconds(self.timer.set_seconds).into())],
            ),
            again_button: self.t("restart"),
            stop_button: self.t("stop"),
        }
    }

    fn alarm_notification_texts(&self, alarm: &Alarm) -> NotificationTexts {
        let time = self.date_time_format().time_of_day(alarm.minutes);
        NotificationTexts {
            title: self.texts.t("alarm_at", &[("time", time.as_str().into())]),
            text: if alarm.label.is_empty() { time } else { alarm.label.clone() },
            again_button: self.texts.t("snooze_min", &[("n", self.snooze_minutes().to_string().into())]),
            stop_button: self.t("stop"),
        }
    }

    /// Reads a setting from the first entry, since there is only one timer and one list of alarms.
    fn first_number_setting(&self, key: &str, range: RangeInclusive<i64>) -> i64 {
        number_setting(first_settings(&self.instances), key, range)
    }

    fn snooze_minutes(&self) -> i64 {
        self.first_number_setting("snoozeMinutes", 1..=60)
    }

    /// Returns for how many seconds it rings if nobody answers.
    fn ring_seconds(&self) -> i64 {
        self.first_number_setting("ringSeconds", 1..=600)
    }

    /// Describes an alarm, such as "07:40 · Dentist".
    fn describe_alarm(&self, alarm: &Alarm) -> String {
        let time = self.date_time_format().time_of_day(alarm.minutes);
        if alarm.label.is_empty() { time } else { format!("{time} · {}", alarm.label) }
    }

    /// Answers everything that rings now. The music that was paused goes on, and the panel closes.
    fn handle_answer(&mut self, bar: &Bar, answer: Answer) -> io::Result<()> {
        let is_timer_ringing = self.timer.state == TimerState::Rang;
        let ringing_alarms = std::mem::take(&mut self.ringing_alarms);
        self.stop_ringing_and_resume_music();
        if answer == Answer::RestartOrSnooze {
            if is_timer_ringing {
                self.timer.set_running(true, now());
            }
            let snoozed_until = now() + self.snooze_minutes() * 60_000;
            ringing_alarms.iter().for_each(|alarm| self.alarms.snooze(&alarm.id, snoozed_until));
        }
        self.close_cards(bar)
    }

    fn stop_ringing_and_resume_music(&mut self) {
        if let Some(ring) = self.ring.take() {
            ring.resume_music();
            self.clear_ringing_state();
        }
    }

    /// Resets what was ringing, now that it no longer rings.
    fn clear_ringing_state(&mut self) {
        self.ringing_alarms.clear();
        if self.timer.state == TimerState::Rang {
            self.timer.reset();
        }
    }

    fn close_cards(&mut self, bar: &Bar) -> io::Result<()> {
        self.is_opening = false;
        for instance in self.instances.keys() {
            let place = Place::for_instance(instance.clone());
            bar.close_card(&place)?;
        }
        Ok(())
    }

    /// Returns the systemd timers that there should be.
    fn planned_rings(&self) -> Vec<PlannedRing> {
        let planned_ring = |ring_id, due_seconds, NotificationTexts { title, text, .. }| PlannedRing {
            ring_id,
            due_seconds,
            ring_seconds: self.ring_seconds(),
            title,
            text,
        };
        let timer = self.timer.ends_at().map(|ends_at| {
            planned_ring("timer".into(), whole_seconds(ends_at), self.timer_notification_texts())
        });
        let alarms = self.alarms.0.iter().filter(|alarm| alarm.due_at().is_some());
        let alarms = alarms.map(|alarm| {
            planned_ring(ring_id(alarm), due_seconds(alarm), self.alarm_notification_texts(alarm))
        });
        timer.into_iter().chain(alarms).collect()
    }

    fn send_views(&mut self, bar: &Bar) -> io::Result<()> {
        let now = now();
        let ringing_ends_at = self.ring.as_ref().map(|ring| ring.ends_at);
        let is_blinking = ringing_ends_at.is_some() && !self.surroundings.reduce_motion;
        let view_data = view::ViewData {
            texts: &self.texts,
            page: self.page,
            timer: &self.timer,
            alarms: &self.alarms,
            ringing_alarms: &self.ringing_alarms,
            new_alarm: self.new_alarm,
            snooze_minutes: self.snooze_minutes(),
            now,
            ringing_ends_at,
            is_dimmed: is_blinking
                && ringing_ends_at.is_some_and(|ends_at| (ends_at - now).div_euclid(BLINK_MS) % 2 == 0),
        };
        for (instance, settings) in &self.instances {
            let date_time_format = DateTimeFormat::new(&self.surroundings, settings);
            let mut views = vec![(Part::Tab, view_data.tab(&date_time_format))];
            let is_open = self.open_places.iter().any(|place| place.instance == *instance);
            let place = Place::for_instance(instance.clone());
            if is_open || !self.sent_views.has(&place, Part::Full) {
                views.push((Part::Full, view_data.full_card(&date_time_format)));
            }
            self.sent_views.show(bar, &place, views)?;
        }
        Ok(())
    }
}

/// Returns the name of an alarm in the systemd units.
fn ring_id(alarm: &Alarm) -> String {
    format!("alarm-{}", alarm.id)
}

/// Turns milliseconds into seconds for a systemd timer. It is rounded up, so that the systemd timer never
/// rings before the pill does.
fn whole_seconds(ms: i64) -> i64 {
    (ms + 999).div_euclid(1000)
}

fn due_seconds(alarm: &Alarm) -> i64 {
    whole_seconds(alarm.due_at().unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn visible_message(visible: bool, user_away: bool) -> ToPill {
        ToPill::Visible { visible, user_away }
    }

    #[test]
    fn a_timer_that_was_paused_isnt_rung_by_its_old_systemd_timer() {
        let (bar, mut pill) = test_pill();
        pill.timer.set_duration(600);
        pill.timer.set_running(true, now());
        let due_at = pill.timer.ends_at().map(whole_seconds).expect("it runs").to_string();
        pill.update(&bar).expect("updated");
        pill.timer.set_running(false, now());
        pill.update(&bar).expect("updated");
        let mut answer = |due_at: &str| {
            pill.run_command(&bar, "ringFromTimer", &["timer", due_at]).expect("an answer").is_ok()
        };
        assert!(answer(&due_at), "the pill has taken care of it");
        assert!(!answer("1797000000"), "this one ended while the pill wasn't running");
    }

    #[test]
    fn a_clock_that_isnt_shown_only_wakes_to_ring() {
        let (bar, mut pill) = test_pill();
        pill.handle_message(&bar, visible_message(false, false)).expect("handled");
        assert_eq!(pill.next_wake(), None);
        pill.timer.set_duration(600);
        pill.timer.set_running(true, now());
        assert_eq!(pill.next_wake(), pill.timer.ends_at());
        pill.handle_message(&bar, visible_message(true, false)).expect("handled");
        assert!(pill.next_wake() < pill.timer.ends_at(), "the seconds are shown again");
    }

    #[test]
    fn the_time_and_the_countdown_go_on_while_the_user_is_away() {
        let (bar, mut pill) = test_pill();
        pill.handle_message(&bar, visible_message(true, true)).expect("handled");
        assert!(pill.next_wake().is_some_and(|wake_at| wake_at <= now() + 60_000), "the minutes are shown");
        pill.timer.set_duration(600);
        pill.timer.set_running(true, now());
        assert!(pill.next_wake().is_some_and(|wake_at| wake_at <= now() + 1_000), "the seconds are shown");
    }

    fn test_pill() -> (Bar, Pill) {
        let mut bar = Bar::stand_in();
        let start = Start::for_test(&mut bar, "clock", json!({ "ringSeconds": 60 })).expect("a start");
        let pill = Pill::start(&bar, start).expect("a pill");
        (bar, pill)
    }
}
