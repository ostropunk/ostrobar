//! The calendar pill. It shows the date, and its card is a calendar with the events. khal reads the
//! calendars, and vdirsyncer syncs them.

mod agenda;
mod calendars;
mod change;
mod month;
mod place;
mod setup;
mod share;
mod view;

use agenda::{Agenda, Event, Trouble};
use calendars::{Calendar, Colors};
use change::{Change, Failed, Form};
use jiff::{ToSpan, civil::Date};
use ostrobar_pill::{
    Bar, Clock, Geo, Hello, Program, SentViews, Settings, Start, Units, Words, Work, date_of, first_settings,
    home::expand, load_texts, minutes_of_day, notice, now, number_setting, places, run, setup::set_up,
    text_setting, time_on_date,
};
use ostrobar_protocol::{
    message::{FromPill, Location, Parcel, ParcelState, Place, Receiver, Surroundings, ToPill, Value},
    view::Part,
};
use place::{Places, Spot};
use serde_json::{Value as Json, json};
use share::{Ledger, Shared};
use std::{
    collections::{BTreeMap, HashMap},
    io,
    path::PathBuf,
    process::ExitCode,
};
use view::{Doing, Editing, Page, Way};

const MINUTE: i64 = 60_000;
/// The format of the events that are sent between pills.
const EVENT: &str = "text/calendar";
const GEO: &str = "geo";
/// The question about when to leave to be somewhere in time. The departures pill and the map pill answer it.
const LEAVE_BY: &str = "leave-by";
/// The icon for notifications, from the desktop's icon theme.
const ICON: &str = "x-office-calendar";
/// The question that the weather pill answers.
const WEATHER: &str = "weather";

/// The result of reading the calendars for a month.
struct Came {
    days: (Date, Date),
    agenda: Result<Agenda, Trouble>,
    colors: Colors,
    calendars: Vec<Calendar>,
}

/// What a request to the bar was for.
enum Asked {
    Weather,
    Leave,
    /// Which pills can take something of this format.
    Takers(&'static str),
    /// Something was sent. The text is the receiver's name, which is shown if the receiver doesn't describe
    /// what it did.
    Sent(String),
}

/// What the open event's card also shows: when to leave for the event, and the pills it can be sent to.
#[derive(Default)]
struct Around {
    /// The event that this is about, as [`view::key`] writes it.
    key: String,
    ways: Vec<Way>,
    /// The number of the question about when to leave, if it has been asked. `answered` is true when all
    /// answers have come.
    leave: Option<u64>,
    answered: bool,
    takers: HashMap<&'static str, Vec<Receiver>>,
    /// The receivers that the event has been sent to while it is open. Each is listed once.
    sent_to: Vec<String>,
}

/// The result of work on another thread.
enum Done {
    /// The search for a place is done. The text is the event's location.
    Place(String, Result<Spot, ()>),
    Changed(Changed),
    /// An event from another pill was added, or one was withdrawn. The text is the title of an added event,
    /// for the message if it failed.
    Received(Result<(), Failed>, Option<String>),
    /// The events were read to answer a question from another pill.
    Read {
        request: u64,
        from: i64,
        to: i64,
        agenda: Option<Agenda>,
    },
}

/// The result when the user adds, changes or deletes an event. `place` is the card that then gets the
/// keyboard focus.
struct Changed {
    done: Result<(), Failed>,
    doing: Doing,
    place: Place,
}

struct Pill {
    words: Words,
    surroundings: Surroundings,
    /// The pill's entries in config.json, with their settings. The calendars are read with the first one's.
    instances: BTreeMap<String, Settings>,
    agenda: Agenda,
    trouble: Option<Trouble>,
    colors: Colors,
    calendars: Vec<Calendar>,
    /// The first and last day that `agenda` covers, and when it was read. With `None`, it has to be read
    /// again.
    read: Option<((Date, Date), i64)>,
    reading: bool,
    /// Whether something changed while the calendars were being read. What is being read may then be old, so they
    /// have to be read once more.
    outdated: bool,
    work: Work<Came>,
    today: Date,
    /// `month` is any day in the month that is shown, `selected` is the day that is chosen, and `page` is
    /// whether that day or its week is shown.
    month: Date,
    selected: Date,
    page: Page,
    /// The user went to another month with a button or the wheel, so a screen reader says which one it is.
    /// With the keys, the keyboard focus moves to a day, which is read with its month.
    says_month: bool,
    /// The event that is open, as [`view::key`] writes it.
    event: Option<String>,
    lists_keys: bool,
    /// The id of the element that gets the keyboard focus, such as an event's row. With `None`, it is the
    /// month.
    focus: Option<String>,
    /// The form for a new event, or for changing the open one.
    form: Option<Editing>,
    /// How many forms have been opened. The number is part of the ids of the fields, so that a new form
    /// doesn't show what was typed in the last one.
    forms: u64,
    /// The card asks the user to confirm that the open event should be deleted.
    asks_delete: bool,
    jobs: Work<Done>,
    /// The events that other pills have sent.
    ledger: Ledger,
    doing: Option<Doing>,
    /// The key of a text that says how the last change went.
    said: Option<&'static str>,
    weather: Vec<Json>,
    location: Option<Location>,
    request: u64,
    asked: HashMap<u64, Asked>,
    places: Places,
    around: Around,
    open: HashMap<Place, Part>,
    sent: SentViews,
}

/// The text that says that an event can't be saved without a title.
const NO_TITLE: &str = "it_needs_a_title";

fn main() -> ExitCode {
    set_up(&setup::SET_UP).unwrap_or_else(run::<Pill>)
}

impl Program for Pill {
    fn start(bar: &Bar, Start { instances, surroundings, folder, waker }: Start) -> io::Result<Self> {
        let today = date_of(now());
        let pill = Self {
            words: load_texts(&surroundings),
            surroundings,
            instances,
            agenda: Agenda::default(),
            trouble: None,
            colors: Colors::default(),
            calendars: Vec::new(),
            read: None,
            reading: false,
            outdated: false,
            work: Work::new(waker.clone()),
            form: None,
            forms: 0,
            asks_delete: false,
            jobs: Work::new(waker),
            ledger: Ledger::read(folder.join("calendar-share.json")),
            doing: None,
            said: None,
            today,
            month: today,
            selected: today,
            page: Page::Day,
            says_month: false,
            event: None,
            lists_keys: false,
            focus: None,
            weather: Vec::new(),
            location: None,
            request: 0,
            asked: HashMap::new(),
            places: Places::default(),
            around: Around::default(),
            open: HashMap::new(),
            sent: SentViews::default(),
        };
        pill.greet(bar)?;
        Ok(pill)
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.instances = instances;
                self.sent.retain_entries(&self.instances);
                self.read_again();
            }
            ToPill::Surroundings { surroundings } => {
                if surroundings.language != self.surroundings.language {
                    self.words = load_texts(&surroundings);
                    self.greet(bar)?;
                }
                // The calendars' colours come from the theme, so they have to be chosen again.
                if surroundings.colors != self.surroundings.colors {
                    self.read_again();
                }
                self.surroundings = surroundings;
            }
            ToPill::Location { location } => self.location = location,
            // The places that were searched for are the only thing about the user that is forgotten here.
            ToPill::Forget => self.places = Places::default(),
            ToPill::Opened { place, part, .. } => {
                if self.open.is_empty() {
                    self.start_over(bar)?;
                }
                self.open.insert(place, part);
            }
            ToPill::Closed { place, .. } => _ = self.open.remove(&place),
            ToPill::Answer { request, by, answer, last } => self.answered(request, by, &answer, last),
            ToPill::Targets { request, targets } => {
                if let Some(Asked::Takers(kind)) = self.asked.remove(&request) {
                    let others = targets.into_iter().filter(|one| one.id != share::RECEIVER).collect();
                    self.around.takers.insert(kind, others);
                }
            }
            ToPill::Sent { request, id, info } => {
                let Some(Asked::Sent(receiver)) = self.asked.remove(&request) else { return Ok(()) };
                if id.is_none() {
                    self.tell_not_sent(&receiver);
                    return Ok(());
                }
                let name = if info.is_empty() { receiver } else { info };
                if !self.around.sent_to.contains(&name) {
                    self.around.sent_to.push(name);
                }
            }
            ToPill::Action { place, action, value } => self.act(bar, place, &action, value)?,
            ToPill::Parcel { request, id, parcel, .. } => {
                let info = self.receive(&id, &parcel).then(|| self.t("in_the_calendar"));
                bar.send(&FromPill::Receipt { request, info, why: String::new() })?;
            }
            ToPill::ParcelState { request, id, .. } => {
                let state = match self.ledger.get(&id) {
                    Some(shared) if shared.end < now() => ParcelState::Done,
                    Some(_) => ParcelState::Active,
                    None => ParcelState::Unknown,
                };
                bar.send(&FromPill::ParcelState { request, state })?;
            }
            ToPill::Withdraw { id, .. } => self.take_back(&id),
            ToPill::Question { request, question, data, .. } => match share::days(&data) {
                Some((from, to, first, last)) if question == share::EVENTS => {
                    self.jobs.start(move || Done::Read {
                        request,
                        from,
                        to,
                        agenda: agenda::read(first, last).ok(),
                    });
                }
                _ => bar.send(&FromPill::Answer { request, answer: Json::Null })?,
            },
            ToPill::Key { place, action, at } => {
                let action = action.strip_prefix("calendar.").unwrap_or_default();
                // The event in the list that the keyboard focus is on.
                let on = at
                    .as_deref()
                    .and_then(|at| at.strip_prefix("event:")?.split_once(':'))
                    .map(|(_, key)| key);
                let on = self.event.clone().or_else(|| on.map(Into::into));
                self.key(bar, place, action, on)?;
            }
            ToPill::Call { request, command, .. } => {
                let part = match command.as_str() {
                    "peek" => Some(Part::Peek),
                    "open" => Some(Part::Full),
                    _ => None,
                };
                if let Some(part) = part {
                    let instance = self.instances.keys().next().cloned().unwrap_or_default();
                    bar.open(Place::of(instance), part)?;
                }
                bar.reply(request, part.is_some(), "")?;
            }
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        let now = now();
        while let Some(done) = self.jobs.take_result() {
            match done {
                Done::Changed(changed) => self.changed(bar, changed)?,
                Done::Place(text, Ok(spot)) => self.places.put(&text, spot),
                // The search couldn't be made, so it is tried again the next time.
                Done::Place(text, Err(())) => self.places.forget(&text),
                Done::Received(done, title) => {
                    self.read_again();
                    if let (Err(_), Some(title)) = (done, title) {
                        notice::show(ICON, false, &self.t("not_added_to_the_calendar"), &title);
                    }
                }
                Done::Read { request, from, to, agenda } => {
                    let answer = agenda
                        .map_or(Json::Null, |agenda| share::events(&agenda, from, to, &self.t("no_title")));
                    bar.send(&FromPill::Answer { request, answer })?;
                }
            }
        }
        while let Some(came) = self.work.take_result() {
            self.reading = false;
            self.read = (!self.outdated).then_some((came.days, now));
            self.colors = came.colors;
            self.calendars = came.calendars;
            self.trouble = came.agenda.as_ref().err().copied();
            self.agenda = came.agenda.unwrap_or_default();
        }
        if self.due().is_some_and(|due| due <= now) {
            self.read();
        }
        self.today = date_of(now);
        self.look_around(bar)?;
        self.show(bar)
    }

    /// The pill wakes when the calendars should be read again, when the next event starts, and at midnight.
    fn next_wake(&self) -> Option<i64> {
        let midnight = time_on_date(self.today.saturating_add(1.day()), 0);
        let next = self.agenda.next(self.today, minutes_of_day(now()));
        let next = next.and_then(|event| Some(time_on_date(event.first, event.times?.0)));
        [Some(midnight), self.due(), next].into_iter().flatten().min()
    }
}

impl Pill {
    /// Tells the user that a receiver didn't accept what was sent to it.
    fn tell_not_sent(&self, receiver: &str) {
        let title = self.words.t("it_wasn_t_sent", &[("receiver", receiver.into())]);
        notice::show("dialog-warning", false, &title, "");
    }

    /// Says hello to the bar. The name of what other pills can send to is in the user's language, so this is
    /// done again when the language changes.
    fn greet(&self, bar: &Bar) -> io::Result<()> {
        let add = Receiver {
            id: share::RECEIVER.into(),
            types: vec![EVENT.into()],
            questions: vec![share::EVENTS.into()],
            label: self.t("calendar"),
            icon: "calendar".into(),
            shows: false,
        };
        let hello =
            Hello { commands: &["peek", "open"], receivers: vec![add], location: true, ..Hello::default() };
        bar.hello_with(hello)
    }

    fn settings(&self) -> &Settings {
        first_settings(&self.instances)
    }

    fn clock(&self) -> Clock {
        Clock::new(&self.surroundings, self.settings())
    }

    /// Returns the first and the last day that are shown for the month.
    fn days(&self) -> (Date, Date) {
        let days = month::days(self.month, self.clock().week_start);
        (days[0], days[days.len() - 1])
    }

    /// Returns when the calendars should be read again. For another month it is at once. Otherwise it is
    /// after a while, but only when a card is open.
    fn due(&self) -> Option<i64> {
        match self.read {
            _ if self.reading => None,
            Some((days, at)) if days == self.days() => {
                let after = number_setting(self.settings(), "refreshAfter", 1..=1440) * MINUTE;
                (!self.open.is_empty()).then_some(at + after)
            }
            _ => Some(0),
        }
    }

    /// Makes sure that the calendars are read again, also if they are being read right now.
    fn read_again(&mut self) {
        self.read = None;
        self.outdated = true;
    }

    fn read(&mut self) {
        self.reading = true;
        self.outdated = false;
        let days = self.days();
        let folder = folder(self.settings());
        let theme = self.surroundings.colors.clone();
        self.work.start(move || {
            let calendars = calendars::all(&folder);
            let colors = Colors::new(&calendars, |name| theme.get(name).map(|c| calendars::hue(c)));
            Came { days, agenda: agenda::read(days.0, days.1), colors, calendars }
        });
    }

    /// Called when a card opens and none was open before. Goes to today and asks for the weather. If the
    /// calendars couldn't be read the last time, they are read again.
    fn start_over(&mut self, bar: &Bar) -> io::Result<()> {
        self.go_to(self.today);
        self.page = Page::Day;
        if self.trouble.is_some() {
            self.read = None;
        }
        self.ask(bar, Asked::Weather, |request| FromPill::Ask {
            request,
            question: WEATHER.into(),
            data: json!({}),
        })
    }

    fn ask(&mut self, bar: &Bar, asked: Asked, message: impl FnOnce(u64) -> FromPill) -> io::Result<()> {
        self.request += 1;
        self.asked.insert(self.request, asked);
        bar.send(&message(self.request))
    }

    /// Finds out more about the open event. It searches for its place, and asks which pills the event can be
    /// sent to. When the place is known, it also asks when to leave.
    fn look_around(&mut self, bar: &Bar) -> io::Result<()> {
        let Some(event) = self.open_event().filter(|_| self.form.is_none()).cloned() else { return Ok(()) };
        let key = view::key(&event);
        if self.around.key != key {
            self.around = Around { key, ..Around::default() };
            for kind in [EVENT, GEO] {
                self.ask(bar, Asked::Takers(kind), |request| FromPill::Targets {
                    request,
                    kind: kind.into(),
                })?;
            }
        }
        if self.places.wants(&event.location) {
            let (text, near) =
                (event.location.clone(), self.location.as_ref().map(|home| (home.lat, home.lon)));
            let language = self.surroundings.language.clone();
            self.jobs.start(move || Done::Place(text.clone(), place::find(&text, near, &language)));
        }
        let start =
            event.times.map(|(start, _)| time_on_date(event.first, start)).filter(|start| *start > now());
        let place = match self.places.get(&event.location) {
            Some(Spot::Found(geo)) => Some(geo.clone()),
            _ => None,
        };
        let (Some(start), Some(to), Some(home)) = (start, place, self.location.as_ref()) else {
            return Ok(());
        };
        if self.around.leave.is_some() || places::is_same((to.lat, to.lon), (home.lat, home.lon)) {
            return Ok(());
        }
        let from = Geo { lat: home.lat, lon: home.lon, name: String::new() };
        let by = self.settings().get("travelBy").and_then(Json::as_str).unwrap_or("transit").to_owned();
        let data = json!({ "to": to.write(), "from": from.write(), "arrive": start, "modes": [by] });
        self.ask(bar, Asked::Leave, |request| FromPill::Ask { request, question: LEAVE_BY.into(), data })?;
        self.around.leave = Some(self.request);
        Ok(())
    }

    /// Sends something to another pill: the open event, its place, or a reminder for when it is time to
    /// leave.
    fn send(&mut self, bar: &Bar, what: &str, to: &str) -> io::Result<()> {
        let Some(event) = self.open_event().cloned() else { return Ok(()) };
        let alarm = number_setting(self.settings(), "alarmBefore", 0..=1440);
        let (kind, parcel) = match what {
            "event" => (EVENT, view::parcel(&event, alarm, None)),
            "leave" => {
                let way = self.around.ways.first();
                let before = way
                    .zip(event.times)
                    .map(|(way, (start, _))| (time_on_date(event.first, start) - way.leave) / MINUTE);
                (EVENT, before.and_then(|before| view::parcel(&event, before, Some("leave"))))
            }
            _ => match self.places.get(&event.location) {
                Some(Spot::Found(geo)) => {
                    let parcel =
                        Parcel { kind: GEO.into(), data: geo.write(), label: geo.name.clone(), key: None };
                    (GEO, Some(parcel))
                }
                _ => (GEO, None),
            },
        };
        let Some(parcel) = parcel else { return Ok(()) };
        let takers = self.around.takers.get(kind).into_iter().flatten();
        let label = takers
            .into_iter()
            .find(|one| one.id == to)
            .map_or_else(|| to.to_owned(), |one| one.label.clone());
        let to = to.to_owned();
        self.ask(bar, Asked::Sent(label), |request| FromPill::Send { request, to, parcel })
    }

    fn go_to(&mut self, day: Date) {
        self.month = day;
        self.selected = day;
        self.event = None;
        self.lists_keys = false;
        self.focus = None;
        self.form = None;
        self.asks_delete = false;
        self.said = None;
    }

    /// Goes some months forward or back. In the current month, today is chosen, and in others the first day.
    fn step(&mut self, months: i64) {
        let first = self.month.first_of_month().saturating_add(months.months());
        let here = first == self.today.first_of_month();
        self.go_to(if here { self.today } else { first });
    }

    fn act(&mut self, bar: &Bar, place: Place, action: &str, value: Option<Value>) -> io::Result<()> {
        let (what, which) = action.split_once(':').unwrap_or((action, ""));
        let day = || which.parse::<Date>().ok();
        self.says_month = matches!(what, "wheel" | "month" | "today");
        match (what, value) {
            ("wheel", Some(Value::Number(steps))) => self.step(-steps as i64),
            ("month", _) => self.step(which.parse().unwrap_or_default()),
            ("today", _) => self.go_to(self.today),
            ("day" | "show", _) if let Some(day) = day() => {
                self.go_to(day);
                self.page = Page::Day;
                self.enter(bar, place, day, day)?;
            }
            ("week", _) if let Some(first) = day() => {
                self.go_to(first);
                self.page = Page::Week;
                self.enter(bar, place, first, first.saturating_add(6.days()))?;
            }
            ("day", _) => self.page = Page::Day,
            ("week", _) => self.page = Page::Week,
            ("arrow", Some(Value::Text(way))) => self.arrow(&way),
            ("event", _) => {
                (self.form, self.asks_delete, self.said) = (None, false, None);
                self.focus = Some(action.into());
                // The action also has the day of the row that was clicked, such as "2026-12-17:…". It is only
                // there to make the id of each row unique.
                self.event = which.split_once(':').map(|(_, key)| key.into());
                self.focus(bar, place)?;
            }
            ("back", _) => {
                self.event = None;
                self.lists_keys = false;
                self.said = None;
                self.focus(bar, place)?;
            }
            ("new", _) => self.new_event(bar, place)?,
            ("edit", _) => self.edit(bar, place, self.event.clone())?,
            ("delete", _) => self.ask_delete(bar, place, self.event.clone())?,
            ("unconfirm", _) => {
                self.asks_delete = false;
                self.focus(bar, place)?;
            }
            ("confirm", _) => {
                let uid = self.open_event().map(|event| event.uid.clone());
                if let Some(uid) = uid.filter(|_| self.doing.is_none()) {
                    self.change(place, Doing::Deleting, Change::Delete(uid), Form::default());
                }
            }
            ("cancel", _) => {
                self.form = None;
                self.said = None;
                self.focus(bar, place)?;
            }
            ("title", Some(Value::Text(text))) => {
                if !text.trim().is_empty() {
                    self.said.take_if(|said| *said == NO_TITLE);
                }
                _ = self.form.as_mut().map(|form| form.title = text);
            }
            ("location", Some(Value::Text(text))) => _ = self.form.as_mut().map(|form| form.location = text),
            ("allDay", _) => _ = self.form.as_mut().map(|form| form.all_day = !form.all_day),
            ("start", Some(Value::Number(minutes))) => {
                _ = self.form.as_mut().map(|form| form.start_at(minutes as u16))
            }
            ("end", Some(Value::Number(minutes))) => {
                _ = self.form.as_mut().map(|form| form.end = minutes as u16)
            }
            ("calendar", _) => _ = self.form.as_mut().map(|form| form.calendar = which.into()),
            ("save", _) => self.save(bar, place)?,
            ("send", _) => {
                let (what, to) = which.split_once(':').unwrap_or_default();
                self.send(bar, what, to)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn open_event(&self) -> Option<&Event> {
        self.agenda.events().iter().find(|event| self.event.as_ref() == Some(&view::key(event)))
    }

    fn t(&self, key: &str) -> String {
        self.words.t(key, &[])
    }

    /// Returns the calendar for new events. It is `"defaultCalendar"`, or else the first one that can be
    /// changed.
    fn home_calendar<'a>(&self, calendars: &'a [Calendar]) -> Option<&'a Calendar> {
        let wanted = text_setting(self.settings(), "defaultCalendar");
        let mut writable = calendars.iter().filter(|one| !one.read_only);
        writable.clone().find(|one| one.name == wanted).or_else(|| writable.next())
    }

    /// Handles an answer from another pill, about the weather or when to leave.
    fn answered(&mut self, request: u64, by: Option<Receiver>, answer: &Json, last: bool) {
        match self.asked.get(&request) {
            Some(Asked::Weather) => {
                if let Some(days) = answer["days"].as_array() {
                    self.weather.clone_from(days);
                }
            }
            Some(Asked::Leave) if self.around.leave == Some(request) => {
                let by = by.map(|by| by.label).unwrap_or_default();
                self.around.ways.extend(view::ways(answer, &by, now()));
                self.around.ways.sort_by_key(|way| -way.leave);
                self.around.ways.truncate(3);
                self.around.answered = last;
            }
            _ => {}
        }
        if last {
            self.asked.remove(&request);
        }
    }

    /// Deletes an event that another pill has sent and now withdraws.
    fn take_back(&mut self, id: &str) {
        let Some(shared) = self.ledger.get(id).cloned() else { return };
        self.ledger.put(id, None);
        let root = folder(self.settings());
        self.jobs.start(move || {
            Done::Received(change::make(&root, &Change::Delete(shared.uid), &Form::default()), None)
        });
    }

    /// Adds an event from another pill to the calendar, without asking the user. If the same id comes again,
    /// the event replaces the one before. Returns false if it isn't an event or if there is no calendar for
    /// it.
    fn receive(&mut self, id: &str, parcel: &Parcel) -> bool {
        let event = (parcel.kind == EVENT).then(|| ostrobar_pill::Event::read(&parcel.data)).flatten();
        let root = folder(self.settings());
        let calendars = calendars::all(&root);
        let (Some(event), Some(calendar)) = (event, self.home_calendar(&calendars)) else { return false };
        let before = self.ledger.get(id).map(|shared| shared.uid.clone());
        self.ledger.put(id, Some(Shared { uid: event.uid.clone(), end: event.end }));
        let form = share::form(&event, self.t("no_title"));
        let (add, title) = (Change::Add(calendar.folder.clone(), Some(event.uid)), form.title.clone());
        self.jobs.start(move || {
            if let Some(before) = before {
                _ = change::make(&root, &Change::Delete(before), &Form::default());
            }
            Done::Received(change::make(&root, &add, &form), Some(title))
        });
        true
    }

    /// Opens the form for a new event on the chosen day, in the calendar for new events.
    fn new_event(&mut self, bar: &Bar, place: Place) -> io::Result<()> {
        let Some(calendar) = self.home_calendar(&self.calendars).map(|one| one.name.clone()) else {
            return Ok(());
        };
        // Today, a new event starts at the next full hour. On other days, it starts at 9.
        let hour = if self.selected == self.today { (minutes_of_day(now()) / 60 + 1).min(23) } else { 9 };
        self.event = None;
        self.lists_keys = false;
        self.open_form(Editing::new(None, calendar, hour * 60), bar, place)
    }

    /// Opens the form with this event filled in. If the event can't be changed, the card says why.
    fn edit(&mut self, bar: &Bar, place: Place, key: Option<String>) -> io::Result<()> {
        self.event = key;
        let Some(event) = self.open_event().cloned() else { return Ok(()) };
        self.said = view::why_not(&event, &self.calendars);
        if self.said.is_some() {
            return self.focus(bar, place);
        }
        let mut form = Editing::new(Some(event.uid.clone()), event.calendar.clone(), 9 * 60);
        form.title.clone_from(&event.title);
        form.location.clone_from(&event.location);
        form.opened = (event.title.clone(), event.location.clone());
        form.all_day = event.times.is_none();
        if let Some((start, end)) = event.times {
            (form.start, form.end) = (start, end);
        }
        (self.month, self.selected) = (event.first, event.first);
        self.open_form(form, bar, place)
    }

    fn open_form(&mut self, form: Editing, bar: &Bar, place: Place) -> io::Result<()> {
        self.forms += 1;
        self.form = Some(Editing { round: self.forms, ..form });
        self.asks_delete = false;
        self.said = None;
        self.focus(bar, place)
    }

    /// Opens the event and asks the user to confirm that it should be deleted.
    fn ask_delete(&mut self, bar: &Bar, place: Place, key: Option<String>) -> io::Result<()> {
        self.event = key;
        let Some(event) = self.open_event() else { return Ok(()) };
        self.said = view::why_not(event, &self.calendars);
        self.asks_delete = self.said.is_none();
        self.form = None;
        self.focus(bar, place)
    }

    fn save(&mut self, bar: &Bar, place: Place) -> io::Result<()> {
        let Some(form) = self.form.as_ref().filter(|_| self.doing.is_none()) else { return Ok(()) };
        if form.title.trim().is_empty() {
            // The card already shows it if the user tries again, so then it is only said again.
            if self.said.replace(NO_TITLE) == Some(NO_TITLE) {
                return bar.send(&FromPill::Announce { place, text: self.t(NO_TITLE) });
            }
            // If the keyboard focus moved now, a screen reader would stop saying this.
            return self.show(bar);
        }
        let said = Form {
            title: form.title.clone(),
            day: self.selected,
            times: (!form.all_day).then_some((form.start, form.end)),
            location: form.location.clone(),
            alarm: None,
        };
        let change = match &form.uid {
            Some(uid) => Change::Edit(uid.clone()),
            None => {
                let calendar = self.calendars.iter().find(|one| one.name == form.calendar && !one.read_only);
                let Some(calendar) = calendar else { return Ok(()) };
                Change::Add(calendar.folder.clone(), None)
            }
        };
        self.change(place, Doing::Saving, change, said);
        Ok(())
    }

    fn change(&mut self, place: Place, doing: Doing, change: Change, form: Form) {
        self.doing = Some(doing);
        self.said = None;
        let root = folder(self.settings());
        self.jobs.start(move || {
            Done::Changed(Changed { done: change::make(&root, &change, &form), doing, place })
        });
    }

    /// Called when a change is done. The calendars are read again, and the keyboard focus goes back to the
    /// month. If the change failed, the form or the event stays as it was, and the card says why.
    fn changed(&mut self, bar: &Bar, changed: Changed) -> io::Result<()> {
        self.doing = None;
        self.asks_delete = false;
        let deleting = changed.doing == Doing::Deleting;
        let done = changed.done.is_ok();
        self.said = match changed.done {
            Ok(()) => {
                self.read_again();
                self.form = None;
                self.event = None;
                self.focus = None;
                Some(if deleting { "deleted" } else { "saved" })
            }
            Err(Failed::Repeats) => Some("a_repeating_event_change_it_in"),
            Err(Failed::Not) if deleting => Some("couldn_t_delete_the_event"),
            Err(Failed::Not) => Some("couldn_t_save_the_event"),
        };
        // If the keyboard focus moved now, a screen reader would stop saying why it failed.
        if !done && self.open.contains_key(&changed.place) {
            return self.show(bar);
        }
        self.focus(bar, changed.place)
    }

    /// Does what a shortcut stands for. `on` is the open event, or else the one that the keyboard focus is
    /// on.
    fn key(&mut self, bar: &Bar, place: Place, action: &str, on: Option<String>) -> io::Result<()> {
        match action {
            "new" => return self.new_event(bar, place),
            "edit" if on.is_some() => return self.edit(bar, place, on),
            "delete" if on.is_some() => return self.ask_delete(bar, place, on),
            _ => {}
        }
        self.focus = None;
        self.says_month = false;
        match action {
            "keys" if self.lists_keys => return self.act(bar, place, "back", None),
            "keys" => self.lists_keys = true,
            "today" => self.go_to(self.today),
            "dayView" => self.page = Page::Day,
            "weekView" => self.page = Page::Week,
            "weekFirst" | "weekLast" => {
                let first = month::week_of(self.selected, self.clock().week_start);
                self.go_to(if action == "weekFirst" { first } else { first.saturating_add(6.days()) });
                self.page = Page::Day;
            }
            "monthBefore" => self.go_to(self.selected.saturating_sub(1.month())),
            "monthAfter" => self.go_to(self.selected.saturating_add(1.month())),
            "next" | "previous" => {
                let way = if action == "next" { 1 } else { -1 };
                match self.page {
                    Page::Day => self.step(way),
                    Page::Week => self.go_to(self.selected.saturating_add((way * 7).days())),
                }
            }
            _ => return Ok(()),
        }
        self.focus(bar, place)
    }

    /// Moves with the arrow keys: between days when a day is shown, and up and down between weeks.
    fn arrow(&mut self, way: &str) {
        let days = match (way, self.page) {
            ("up", _) => -7,
            ("down", _) => 7,
            ("left", Page::Day) => -1,
            ("right", Page::Day) => 1,
            _ => return,
        };
        self.go_to(self.selected.saturating_add(days.days()));
    }

    /// Opens the full card on the days that were chosen in the peek. If they were chosen in the full card,
    /// the keyboard focus moves to their first event.
    fn enter(&mut self, bar: &Bar, place: Place, first: Date, last: Date) -> io::Result<()> {
        if self.open.get(&place) == Some(&Part::Full) {
            let mut days = first.series(1.day()).take_while(|day| *day <= last);
            self.focus = days.find_map(|day| Some(view::row_id(self.agenda.on(day).next()?, day)));
        }
        self.focus(bar, place)
    }

    /// Shows the card again after something in it has changed, so that the keyboard focus goes to the right
    /// place.
    fn focus(&mut self, bar: &Bar, place: Place) -> io::Result<()> {
        self.show(bar)?;
        bar.open(place, Part::Full)
    }

    fn show(&mut self, bar: &Bar) -> io::Result<()> {
        let event = self.open_event();
        let minutes = minutes_of_day(now());
        let mut all = Vec::new();
        for (instance, settings) in &self.instances {
            let shown = view::Now {
                words: &self.words,
                clock: Clock::new(&self.surroundings, settings),
                units: Units::new(&self.surroundings, settings),
                settings,
                agenda: &self.agenda,
                trouble: self.trouble,
                colors: &self.colors,
                today: self.today,
                minutes,
                selected: self.selected,
                month: self.month,
                page: self.page,
                says_month: self.says_month,
                event,
                form: self.form.as_ref(),
                asks_delete: self.asks_delete,
                doing: self.doing,
                said: self.said,
                calendars: &self.calendars,
                lists_keys: self.lists_keys,
                focus: self.focus.as_deref(),
                keys: &self.surroundings.keys,
                weather: &self.weather,
                place: self.open_event().and_then(|event| self.places.get(&event.location)),
                around: (self.around.key == self.event.clone().unwrap_or_default()).then_some(view::Around {
                    ways: &self.around.ways,
                    finding: self.around.leave.is_some() && !self.around.answered,
                    asked: self.around.leave.is_some(),
                    takers: &self.around.takers,
                    sent_to: &self.around.sent_to,
                }),
                location: self.location.as_ref(),
            };
            let views = [Part::Tab, Part::Peek, Part::Full].map(|part| (part, shown.view(part)));
            all.push((Place::of(instance.clone()), views));
        }
        all.into_iter().try_for_each(|(place, views)| self.sent.show(bar, &place, views))
    }
}

/// Returns the folder with the calendars. "~/" stands for the user's home folder.
pub fn folder(settings: &Settings) -> PathBuf {
    let said = text_setting(settings, "folder");
    std::env::home_dir().map_or_else(|| said.into(), |home| expand(said, &home))
}
