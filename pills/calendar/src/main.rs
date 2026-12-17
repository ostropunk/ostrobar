//! The date. Its card is a calendar with an agenda: khal reads the calendars, vdirsyncer keeps them in step.

mod agenda;
mod calendars;
mod change;
mod month;
mod place;
mod share;
mod view;

use agenda::{Agenda, Event, Trouble};
use calendars::{Calendar, Colors};
use change::{Change, Failed, Form};
use jiff::{ToSpan, civil::Date};
use ostrobar_pill::{
    Bar, Clock, Event as Sent, Geo, Hello, Next, Settings, Units, Waker, Words, Work, minutes, moment,
    notice, now, number, today, words,
};
use ostrobar_protocol::{
    message::{FromPill, Location, Parcel, ParcelState, Place, Receiver, Surroundings, ToPill, Value},
    view::{Part, View},
};
use place::{Places, Spot};
use serde_json::{Value as Json, json};
use share::{Ledger, Shared};
use std::{
    collections::{BTreeMap, HashMap},
    io,
    path::{Path, PathBuf},
    process::ExitCode,
    sync::LazyLock,
};
use view::{Doing, Editing, Page, Way};

const MINUTE: i64 = 60_000;
/// What it takes from other pills.
const EVENT: &str = "text/calendar";
const GEO: &str = "geo";
/// When to go, to be somewhere in time: what departures and the map answer.
const LEAVE_BY: &str = "leave-by";
/// A notification's, of the desktop's icon theme.
const ICON: &str = "x-office-calendar";
/// What the weather pill answers.
const WEATHER: &str = "weather";

/// The calendars, read for a month.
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
    /// Who takes what's sent, by its type.
    Takers(&'static str),
    /// What a receiver is called, if its receipt doesn't say.
    Sent(String),
}

/// What's around the open event: its place, when to leave for it, where it can be sent.
#[derive(Default)]
struct Around {
    /// The event, by [`view::key`].
    key: String,
    ways: Vec<Way>,
    /// Asked when to leave; and every answer's in.
    leave: Option<u64>,
    answered: bool,
    takers: HashMap<&'static str, Vec<Receiver>>,
    /// Where it was sent while it's open: each once.
    sent_to: Vec<String>,
}

/// What's done beside the pill's own thread.
enum Done {
    /// An event's place, searched.
    Place(String, Result<Spot, ()>),
    Changed(Changed),
    /// Sent from another pill (its title, to say it failed), or taken back (none).
    Received(Result<(), Failed>, Option<String>),
    /// Read for a question.
    Read {
        request: u64,
        from: i64,
        to: i64,
        agenda: Option<Agenda>,
    },
}

/// An event added, changed or deleted, and where the keyboard is to go after.
struct Changed {
    done: Result<(), Failed>,
    doing: Doing,
    place: Place,
}

struct Pill {
    words: Words,
    surroundings: Surroundings,
    /// Each entry in config.json. The first one's calendars are the pill's.
    instances: BTreeMap<String, Settings>,
    agenda: Agenda,
    trouble: Option<Trouble>,
    colors: Colors,
    calendars: Vec<Calendar>,
    /// The days the agenda is for, and when it was read.
    read: Option<((Date, Date), i64)>,
    reading: bool,
    work: Work<Came>,
    today: Date,
    /// A day in the month that's shown, the day that's chosen, and how it's shown.
    month: Date,
    selected: Date,
    page: Page,
    /// The event that's open, by [`view::key`].
    event: Option<String>,
    lists_keys: bool,
    /// What's to have the keyboard, when that isn't the month: an event's row.
    focus: Option<String>,
    /// The form, for a new event or the open one.
    form: Option<Editing>,
    /// How many forms there have been: a new one's fields start empty.
    forms: u64,
    /// The open event is to be deleted, when that's said again.
    asks_delete: bool,
    jobs: Work<Done>,
    /// What other pills have sent in.
    ledger: Ledger,
    doing: Option<Doing>,
    /// How the last change went, as a word's key.
    said: Option<&'static str>,
    weather: Vec<Json>,
    location: Option<Location>,
    request: u64,
    asked: HashMap<u64, Asked>,
    places: Places,
    around: Around,
    open: HashMap<Place, Part>,
    sent: HashMap<(String, Part), View>,
}

fn main() -> ExitCode {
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
        let wake = pill.as_ref().map(Pill::wakes);
        let message = match bar.next_by(wake)? {
            Next::Message(message) => Some(*message),
            Next::Time => None,
            Next::End => return Ok(()),
        };
        match (&mut pill, message) {
            (_, Some(ToPill::Hello { instances, surroundings, state_dir, .. })) => {
                let file = Path::new(&state_dir).join("calendar-share.json");
                let new = Pill::new(instances, surroundings, Ledger::read(file), bar.waker()?);
                let add = Receiver {
                    id: share::RECEIVER.into(),
                    types: vec![EVENT.into()],
                    questions: vec![share::EVENTS.into()],
                    label: new.t("calendar"),
                    icon: "calendar".into(),
                    shows: false,
                };
                let hello = Hello {
                    commands: &["peek", "open"],
                    receivers: vec![add],
                    location: true,
                    ..Hello::default()
                };
                bar.hello_with(hello)?;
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
        ledger: Ledger,
        waker: Waker,
    ) -> Self {
        let today = today(now());
        Self {
            words: words(&surroundings),
            surroundings,
            instances,
            agenda: Agenda::default(),
            trouble: None,
            colors: Colors::default(),
            calendars: Vec::new(),
            read: None,
            reading: false,
            work: Work::new(waker.clone()),
            form: None,
            forms: 0,
            asks_delete: false,
            jobs: Work::new(waker),
            ledger,
            doing: None,
            said: None,
            today,
            month: today,
            selected: today,
            page: Page::Day,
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
            sent: HashMap::new(),
        }
    }

    fn settings(&self) -> &Settings {
        static NONE: LazyLock<Settings> = LazyLock::new(Settings::new);
        self.instances.values().next().unwrap_or(&NONE)
    }

    fn clock(&self) -> Clock {
        Clock::new(&self.surroundings, self.settings())
    }

    /// The first day the month shows, and the last.
    fn days(&self) -> (Date, Date) {
        let days = month::days(self.month, self.clock().week_start);
        (days[0], days[days.len() - 1])
    }

    /// When the calendars are to be read again: at once for another month, and while it's open after a while.
    fn due(&self) -> Option<i64> {
        match self.read {
            _ if self.reading => None,
            Some((days, at)) if days == self.days() => {
                let after = number(self.settings(), "refreshAfter", 1..=1440) * MINUTE;
                (!self.open.is_empty()).then_some(at + after)
            }
            _ => Some(0),
        }
    }

    /// For what's due, when the next event starts, and at midnight.
    fn wakes(&self) -> i64 {
        let midnight = moment(self.today.saturating_add(1.day()), 0);
        let next = self.agenda.next(self.today, minutes(now()));
        let next = next.and_then(|event| Some(moment(event.first, event.times?.0)));
        [self.due(), next].into_iter().flatten().fold(midnight, i64::min)
    }

    fn read(&mut self) {
        self.reading = true;
        let days = self.days();
        let folder = folder(self.settings());
        let theme = self.surroundings.colors.clone();
        self.work.start(move || {
            let calendars = calendars::all(&folder);
            let colors = Colors::new(&calendars, |name| theme.get(name).map(|c| calendars::hue(c)));
            Came { days, agenda: agenda::read(days.0, days.1), colors, calendars }
        });
    }

    fn hear(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.instances = instances;
                self.sent.retain(|(instance, _), _| self.instances.contains_key(instance));
                self.read = None;
            }
            ToPill::Surroundings { surroundings } => {
                if surroundings.language != self.surroundings.language {
                    self.words = words(&surroundings);
                }
                // (the calendars' colours are the theme's)
                if surroundings.colors != self.surroundings.colors {
                    self.read = None;
                }
                self.surroundings = surroundings;
            }
            ToPill::Location { location } => self.location = location,
            // (what it keeps about the user: the places found)
            ToPill::Forget => self.places = Places::default(),
            ToPill::Opened { place, part } => {
                if self.open.is_empty() {
                    self.start_over(bar)?;
                }
                self.open.insert(place, part);
            }
            ToPill::Closed { place, .. } => _ = self.open.remove(&place),
            ToPill::Answer { request, by, answer, last } => {
                match self.asked.get(&request) {
                    Some(Asked::Weather) => {
                        if let Some(days) = answer["days"].as_array() {
                            self.weather.clone_from(days);
                        }
                    }
                    Some(Asked::Leave) if self.around.leave == Some(request) => {
                        let by = by.map(|by| by.label).unwrap_or_default();
                        self.around.ways.extend(view::ways(&answer, &by, now()));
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
            ToPill::Targets { request, targets } => {
                if let Some(Asked::Takers(kind)) = self.asked.remove(&request) {
                    let others = targets.into_iter().filter(|one| one.id != share::RECEIVER).collect();
                    self.around.takers.insert(kind, others);
                }
            }
            ToPill::Sent { request, id, info } => {
                if let (Some(Asked::Sent(label)), Some(_)) = (self.asked.remove(&request), id) {
                    let name = if info.is_empty() { label } else { info };
                    if !self.around.sent_to.contains(&name) {
                        self.around.sent_to.push(name);
                    }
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
            ToPill::Withdraw { id, .. } => {
                if let Some(shared) = self.ledger.get(&id).cloned() {
                    self.ledger.put(&id, None);
                    let root = folder(self.settings());
                    self.jobs.start(move || {
                        Done::Received(
                            change::make(&root, &Change::Delete(shared.uid), &Form::default()),
                            None,
                        )
                    });
                }
            }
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
                // (the event the keyboard is on, in the agenda)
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
                    bar.send(&FromPill::Open { place: Place { instance, screen: None }, part })?;
                }
                bar.reply(request, part.is_some(), "")?;
            }
            _ => {}
        }
        Ok(())
    }

    /// Each time it opens: today, and what's new.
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

    /// For the open event: its place searched, who takes it asked, and when to leave asked once the place is known.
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
        let start = event.times.map(|(start, _)| moment(event.first, start)).filter(|start| *start > now());
        let place = match self.places.get(&event.location) {
            Some(Spot::Found(geo)) => Some(geo.clone()),
            _ => None,
        };
        let (Some(start), Some(to), Some(home)) = (start, place, self.location.as_ref()) else {
            return Ok(());
        };
        if self.around.leave.is_some() || place::same((to.lat, to.lon), (home.lat, home.lon)) {
            return Ok(());
        }
        let from = Geo { lat: home.lat, lon: home.lon, name: String::new() };
        let by = self.settings().get("travelBy").and_then(Json::as_str).unwrap_or("transit").to_owned();
        let data = json!({ "to": to.write(), "from": from.write(), "arrive": start, "modes": [by] });
        self.ask(bar, Asked::Leave, |request| FromPill::Ask { request, question: LEAVE_BY.into(), data })?;
        self.around.leave = Some(self.request);
        Ok(())
    }

    /// The open event, its place, or a reminder when it's time to leave, to another pill.
    fn send(&mut self, bar: &Bar, what: &str, to: &str) -> io::Result<()> {
        let Some(event) = self.open_event().cloned() else { return Ok(()) };
        let alarm = number(self.settings(), "alarmBefore", 0..=1440);
        let (kind, parcel) = match what {
            "event" => (EVENT, view::parcel(&event, alarm, None)),
            "leave" => {
                let way = self.around.ways.first();
                let before = way
                    .zip(event.times)
                    .map(|(way, (start, _))| (moment(event.first, start) - way.leave) / MINUTE);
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

    /// Months on: this one from today, another from its first day.
    fn step(&mut self, months: i64) {
        let first = self.month.first_of_month().saturating_add(months.months());
        let here = first == self.today.first_of_month();
        self.go_to(if here { self.today } else { first });
    }

    fn act(&mut self, bar: &Bar, place: Place, action: &str, value: Option<Value>) -> io::Result<()> {
        let (what, which) = action.split_once(':').unwrap_or((action, ""));
        let day = || which.parse::<Date>().ok();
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
                // ("2026-12-17:…": the row's day, for its id alone)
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
            ("title", Some(Value::Text(text))) => _ = self.form.as_mut().map(|form| form.title = text),
            ("location", Some(Value::Text(text))) => _ = self.form.as_mut().map(|form| form.location = text),
            ("allDay", _) => _ = self.form.as_mut().map(|form| form.all_day = !form.all_day),
            ("start", Some(Value::Number(minutes))) => {
                _ = self.form.as_mut().map(|form| form.start_at(minutes as u16))
            }
            ("end", Some(Value::Number(minutes))) => {
                _ = self.form.as_mut().map(|form| form.end = minutes as u16)
            }
            ("calendar", _) => _ = self.form.as_mut().map(|form| form.calendar = which.into()),
            ("save", _) => self.save(place),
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

    /// Where new events go: `"defaultCalendar"`, else the first that can be written to.
    fn home_calendar<'a>(&self, calendars: &'a [Calendar]) -> Option<&'a Calendar> {
        let wanted = self.settings().get("defaultCalendar").and_then(Json::as_str).unwrap_or_default();
        let mut writable = calendars.iter().filter(|one| !one.read_only);
        writable.clone().find(|one| one.name == wanted).or_else(|| writable.next())
    }

    /// An event from another pill, into the calendar, quietly: the same id again replaces what it put there.
    /// False: it's no event, or there's no calendar to put it in.
    fn receive(&mut self, id: &str, parcel: &Parcel) -> bool {
        let event = (parcel.kind == EVENT).then(|| Sent::read(&parcel.data)).flatten();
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

    /// The form for a new event on the chosen day, in the calendar new ones go in.
    fn new_event(&mut self, bar: &Bar, place: Place) -> io::Result<()> {
        let Some(calendar) = self.home_calendar(&self.calendars).map(|one| one.name.clone()) else {
            return Ok(());
        };
        // (today: from the next hour on)
        let hour = if self.selected == self.today { (minutes(now()) / 60 + 1).min(23) } else { 9 };
        self.event = None;
        self.lists_keys = false;
        self.open_form(Editing::new(None, calendar, hour * 60), bar, place)
    }

    /// The form for this event, filled in from it; or why it can't be changed.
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

    /// Asked first, in the event's view.
    fn ask_delete(&mut self, bar: &Bar, place: Place, key: Option<String>) -> io::Result<()> {
        self.event = key;
        let Some(event) = self.open_event() else { return Ok(()) };
        self.said = view::why_not(event, &self.calendars);
        self.asks_delete = self.said.is_none();
        self.form = None;
        self.focus(bar, place)
    }

    fn save(&mut self, place: Place) {
        let Some(form) = self.form.as_ref().filter(|form| !form.title.trim().is_empty()) else { return };
        if self.doing.is_some() {
            return;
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
                let Some(calendar) = calendar else { return };
                Change::Add(calendar.folder.clone(), None)
            }
        };
        self.change(place, Doing::Saving, change, said);
    }

    fn change(&mut self, place: Place, doing: Doing, change: Change, form: Form) {
        self.doing = Some(doing);
        self.said = None;
        let root = folder(self.settings());
        self.jobs.start(move || {
            Done::Changed(Changed { done: change::make(&root, &change, &form), doing, place })
        });
    }

    /// A change is done: the calendars are read again, and the keyboard goes back to the day. One that failed
    /// leaves the form or the event as it was, with why.
    fn changed(&mut self, bar: &Bar, changed: Changed) -> io::Result<()> {
        self.doing = None;
        let deleting = changed.doing == Doing::Deleting;
        self.said = match changed.done {
            Ok(()) => {
                self.read = None;
                self.form = None;
                self.asks_delete = false;
                self.event = None;
                self.focus = None;
                deleting.then_some("deleted")
            }
            Err(Failed::Repeats) => Some("a_repeating_event_change_it_in"),
            Err(Failed::Not) if deleting => Some("couldn_t_delete_the_event"),
            Err(Failed::Not) => Some("couldn_t_save_the_event"),
        };
        self.focus(bar, changed.place)
    }

    /// `on`: the event at hand, the open one or the one the keyboard is on.
    fn key(&mut self, bar: &Bar, place: Place, action: &str, on: Option<String>) -> io::Result<()> {
        match action {
            "new" => return self.new_event(bar, place),
            "edit" if on.is_some() => return self.edit(bar, place, on),
            "delete" if on.is_some() => return self.ask_delete(bar, place, on),
            _ => {}
        }
        self.focus = None;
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

    /// The arrows choose the day, or with a week shown, the week.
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

    /// Chosen in the peek: the whole calendar. Chosen there: on to the first event of those days.
    fn enter(&mut self, bar: &Bar, place: Place, first: Date, last: Date) -> io::Result<()> {
        if self.open.get(&place) == Some(&Part::Full) {
            let mut days = first.series(1.day()).take_while(|day| *day <= last);
            self.focus = days.find_map(|day| Some(view::row_id(self.agenda.on(day).next()?, day)));
        }
        self.focus(bar, place)
    }

    /// What's on the card is another now: the keyboard goes where it's needed.
    fn focus(&mut self, bar: &Bar, place: Place) -> io::Result<()> {
        self.show(bar)?;
        bar.send(&FromPill::Open { place, part: Part::Full })
    }

    fn follow(&mut self, bar: &Bar) -> io::Result<()> {
        let now = now();
        while let Some(done) = self.jobs.take() {
            match done {
                Done::Changed(changed) => self.changed(bar, changed)?,
                Done::Place(text, Ok(spot)) => self.places.put(&text, spot),
                // (asked again the next time)
                Done::Place(text, Err(())) => self.places.forget(&text),
                Done::Received(done, title) => {
                    self.read = None;
                    if let (Err(_), Some(title)) = (done, title) {
                        notice::tell(ICON, false, &self.t("not_added_to_the_calendar"), &title);
                    }
                }
                Done::Read { request, from, to, agenda } => {
                    let answer = agenda
                        .map_or(Json::Null, |agenda| share::events(&agenda, from, to, &self.t("no_title")));
                    bar.send(&FromPill::Answer { request, answer })?;
                }
            }
        }
        while let Some(came) = self.work.take() {
            self.reading = false;
            self.read = Some((came.days, now));
            self.colors = came.colors;
            self.calendars = came.calendars;
            self.trouble = came.agenda.as_ref().err().copied();
            self.agenda = came.agenda.unwrap_or_default();
        }
        if self.due().is_some_and(|due| due <= now) {
            self.read();
        }
        self.today = today(now);
        self.look_around(bar)?;
        self.show(bar)
    }

    fn show(&mut self, bar: &Bar) -> io::Result<()> {
        let event = self.open_event();
        let minutes = minutes(now());
        let mut new = Vec::new();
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
            for part in [Part::Tab, Part::Peek, Part::Full] {
                let view = shown.view(part);
                if self.sent.get(&(instance.clone(), part)) != Some(&view) {
                    new.push((instance.clone(), part, view));
                }
            }
        }
        for (instance, part, view) in new {
            let place = Place { instance: instance.clone(), screen: None };
            bar.send(&FromPill::Show { place, part, view: view.clone() })?;
            self.sent.insert((instance, part), view);
        }
        Ok(())
    }
}

/// Where the calendars are. "~/" is the user's home.
fn folder(settings: &Settings) -> PathBuf {
    let said = settings.get("folder").and_then(Json::as_str).unwrap_or_default();
    match (said.strip_prefix("~/"), std::env::home_dir()) {
        (Some(rest), Some(home)) => home.join(rest),
        _ => said.into(),
    }
}
