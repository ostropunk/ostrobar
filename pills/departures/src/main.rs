//! Departures from a stop and the next one that can be made, from a public transport provider. Asked for only when
//! the board runs low.

mod board;
mod kept;
mod reminder;
mod search;
mod source;
mod timetable;
mod trip;
mod view;

use board::{Board, Destination, Goal, Journey, Stop, When};
use kept::{Kept, Place as StopPlace};
use ostrobar_pill::{
    Bar, Clock, Geo, Next, Settings, Waker, Words, Work, file, gpx, notice, now, number, web, words,
};
use ostrobar_protocol::{
    message::{FromPill, Parcel, Place, Receiver, Surroundings, ToPill, Value},
    view::{Part, View},
};
use reminder::{Receipt, Subject};
use search::Search;
use serde_json::{Value as Json, json};
use source::Source;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    io,
    path::{Path, PathBuf},
    process::ExitCode,
    sync::LazyLock,
};
use timetable::{GRACE, Limits, Need, Timetable};
use trip::{Mode, Trip};
use view::Page;

/// What other pills may send here ("geo") and ask.
const RECEIVER: &str = "departures.trip";
const LEAVE_BY: &str = "leave-by";
const EVENT: &str = "text/calendar";
const TRIP: &str = "application/gpx+xml";
const MINUTE: i64 = 60_000;

/// What came of something that was asked for.
enum Came {
    /// The stop's id for departures.
    Board(String, Option<Board>),
    Stops(u64, Option<Vec<Stop>>),
    Trip(u64, Option<Vec<Journey>>),
    /// To another pill's question, with this request.
    LeaveBy(u64, Option<Vec<Journey>>),
}

/// What the bar was asked.
enum Asked {
    /// Who takes a reminder, or shows a trip.
    Takers,
    Showers,
    Sent(Subject, Receiver),
    State {
        to: String,
        id: String,
    },
}

struct Pill {
    words: Words,
    surroundings: Surroundings,
    /// Each entry in config.json. The first one's provider and home stop are the pill's.
    instances: BTreeMap<String, Settings>,
    source: &'static dyn Source,
    home: Option<StopPlace>,
    kept: Kept,
    file: PathBuf,
    table: Timetable,
    page: Page,
    /// For another stop, or where a trip goes.
    search: Search,
    trip: Trip,
    /// The reminder that's being chosen, and who takes one.
    choosing: Option<Subject>,
    takers: Vec<Receiver>,
    /// The key of the last reminder that was chosen or removed, while the card is open.
    rung: Option<String>,
    /// Who shows a trip.
    shower: Option<String>,
    request: u64,
    asked: HashMap<u64, Asked>,
    work: Work<Came>,
    seen: bool,
    open: HashSet<Place>,
    /// Since then a card has been: what leaves meanwhile stays on it.
    opened: Option<i64>,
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
        let wake = pill.as_ref().and_then(|pill| pill.wakes(now()));
        let message = match bar.next_by(wake)? {
            Next::Message(message) => Some(*message),
            Next::Time => None,
            Next::End => return Ok(()),
        };
        match (&mut pill, message) {
            (_, Some(ToPill::Hello { instances, surroundings, state_dir, .. })) => {
                let new = Pill::new(instances, surroundings, Path::new(&state_dir), bar.waker()?);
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

/// Where an entry's departures come from.
fn source_of(settings: Option<&Settings>) -> &'static dyn Source {
    let said = settings.and_then(|settings| settings.get("provider")).and_then(Json::as_str);
    said.and_then(source::named).unwrap_or(source::ALL[0])
}

impl Pill {
    fn new(
        instances: BTreeMap<String, Settings>,
        surroundings: Surroundings,
        folder: &Path,
        waker: Waker,
    ) -> Self {
        let file = folder.join("departures.json");
        let mut new = Self {
            words: words(&surroundings),
            surroundings,
            source: source_of(instances.values().next()),
            instances,
            home: None,
            kept: Kept::read(&file),
            file,
            table: Timetable::default(),
            page: Page::Board,
            search: Search::default(),
            trip: Trip::default(),
            choosing: None,
            takers: Vec::new(),
            rung: None,
            shower: None,
            request: 0,
            asked: HashMap::new(),
            work: Work::new(waker),
            seen: false,
            open: HashSet::new(),
            opened: None,
            sent: HashMap::new(),
        };
        new.take_settings();
        new
    }

    fn greet(&self, bar: &Bar) -> io::Result<()> {
        let trip = Receiver {
            id: RECEIVER.into(),
            types: vec!["geo".into()],
            questions: vec![LEAVE_BY.into()],
            label: self.words.t("plan_a_trip", &[]),
            icon: "tram".into(),
            shows: true,
        };
        bar.hello(&["toggle", "refresh"], vec![trip])
    }

    fn settings(&self) -> &Settings {
        static NONE: LazyLock<Settings> = LazyLock::new(Settings::new);
        self.instances.values().next().unwrap_or(&NONE)
    }

    /// The provider, the home stop and the walk may be others now.
    fn take_settings(&mut self) {
        let source = source_of(Some(self.settings()));
        if source.id() != self.source.id() {
            self.source = source;
            self.trip = Trip::default();
            self.start_over();
        }
        self.home = self.settings().get("stop").and_then(|stop| StopPlace::read(stop, source));
        let walk = number(self.settings(), "walk", 0..=kept::LONGEST_WALK);
        let home = self.home.clone();
        self.change(|kept| _ = kept.take(home, walk));
    }

    /// Nothing from another stop or provider is shown.
    fn start_over(&mut self) {
        self.table = Timetable::default();
        self.search.clear();
        if self.page == Page::Stop {
            self.page = Page::Board;
        }
        self.trip.again(now());
    }

    /// A stop of another provider's means nothing to this one.
    fn stop(&self) -> Option<&StopPlace> {
        self.kept.stop.as_ref().filter(|stop| stop.provider == self.source.id())
    }

    /// Something that's kept.
    fn change(&mut self, how: impl FnOnce(&mut Kept)) {
        let before = self.kept.clone();
        how(&mut self.kept);
        if self.kept != before {
            file::keep(&self.file, &self.kept);
        }
        if self.kept.stop.as_ref().map(|stop| &stop.id) != before.stop.as_ref().map(|stop| &stop.id) {
            self.start_over();
        }
    }

    fn need(&self) -> Need {
        if self.kept.reminders.waits(self.walk(), now()) {
            Need::Reminder
        } else if self.seen {
            Need::Seen
        } else {
            Need::Nobody
        }
    }

    /// To the stop, in milliseconds.
    fn walk(&self) -> i64 {
        self.kept.walk * MINUTE
    }

    fn board_due(&self, now: i64) -> Option<i64> {
        self.stop()?;
        self.table.due(self.need(), Limits::new(self.settings()), self.source.rates(), now)
    }

    fn wakes(&self, now: i64) -> Option<i64> {
        let changes = self
            .instances
            .values()
            .next()
            .filter(|_| self.seen)
            .and_then(|settings| self.shown(settings, now).changes(!self.open.is_empty()));
        [self.board_due(now), changes, self.search.due, self.trip.due, self.kept.reminders.next(self.walk())]
            .into_iter()
            .flatten()
            .min()
    }

    /// The board, now.
    fn fetch(&mut self) {
        let Some(id) = self.stop().map(|stop| stop.id.clone()) else { return };
        if self.table.ask(now()) {
            let source = self.source;
            self.work.start(move || {
                let board = source::board(source, &id);
                Came::Board(id, board)
            });
        }
    }

    fn fetch_if_older(&mut self, age: impl Fn(Limits) -> i64) {
        if self.table.is_older(age(Limits::new(self.settings())), now()) {
            self.fetch();
        }
    }

    fn hear(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.instances = instances;
                self.sent.retain(|(instance, _), _| self.instances.contains_key(instance));
                self.take_settings();
            }
            ToPill::Surroundings { surroundings } => {
                if surroundings.language != self.surroundings.language {
                    self.words = words(&surroundings);
                    self.greet(bar)?;
                }
                self.surroundings = surroundings;
            }
            ToPill::Seen { seen } => self.seen = seen,
            ToPill::Opened { place, .. } => {
                self.open.insert(place);
                self.opened.get_or_insert(now());
                self.ask(bar, Asked::Showers, |request| FromPill::Targets { request, kind: TRIP.into() })?;
                self.ask_states(bar)?;
                self.fetch_if_older(|limits| limits.open);
                if self.page == Page::Trip {
                    self.trip.renew(now());
                }
            }
            ToPill::Closed { place, .. } => {
                self.open.remove(&place);
                self.choosing = None;
                self.rung = None;
                if self.open.is_empty() {
                    self.opened = None;
                    self.table.closed();
                }
                if self.open.is_empty() && self.page == Page::Stop {
                    self.turn(Page::Board);
                }
            }
            ToPill::Parcel { request, parcel, .. } => self.receive(bar, request, &parcel)?,
            ToPill::Question { request, question, data, .. } => {
                self.question(bar, request, &question, &data)?
            }
            ToPill::Targets { request, targets } => match self.asked.remove(&request) {
                Some(Asked::Takers) => self.takers = targets,
                Some(Asked::Showers) => {
                    self.shower = targets.into_iter().find(|target| target.shows).map(|target| target.id);
                }
                _ => {}
            },
            ToPill::Sent { request, id, .. } => {
                if let (Some(Asked::Sent(subject, to)), Some(id)) = (self.asked.remove(&request), id) {
                    let receipt = Receipt { to: to.id, id, icon: to.icon, over: false };
                    self.change(|kept| kept.reminders.sent(&subject, receipt));
                }
            }
            ToPill::State { request, state } => {
                if let Some(Asked::State { to, id }) = self.asked.remove(&request) {
                    self.change(|kept| kept.reminders.state(&to, &id, state));
                }
            }
            ToPill::Forget => self.change(|kept| kept.recent.clear()),
            ToPill::Action { place, action, value } => self.act(bar, place, &action, value)?,
            ToPill::Call { request, command, .. } => {
                let known = match command.as_str() {
                    "toggle" => {
                        self.toggle(bar)?;
                        true
                    }
                    "refresh" => {
                        self.fetch();
                        true
                    }
                    _ => false,
                };
                bar.reply(request, known, "")?;
            }
            _ => {}
        }
        Ok(())
    }

    fn ask(&mut self, bar: &Bar, what: Asked, message: impl FnOnce(u64) -> FromPill) -> io::Result<()> {
        self.request += 1;
        self.asked.insert(self.request, what);
        bar.send(&message(self.request))
    }

    /// What has become of the reminders that were sent.
    fn ask_states(&mut self, bar: &Bar) -> io::Result<()> {
        let sent = self.kept.reminders.all().iter().flat_map(|reminder| &reminder.receipts);
        let sent: Vec<_> = sent.map(|receipt| (receipt.to.clone(), receipt.id.clone())).collect();
        for (to, id) in sent {
            let asked = Asked::State { to: to.clone(), id: id.clone() };
            self.ask(bar, asked, |request| FromPill::State { request, to, id })?;
        }
        Ok(())
    }

    /// A trip to a place from another pill. Without a stop it waits for one.
    fn receive(&mut self, bar: &Bar, request: u64, parcel: &Parcel) -> io::Result<()> {
        let Some(geo) = Geo::read(&parcel.data) else {
            return bar.send(&FromPill::Receipt { request, info: None, why: String::new() });
        };
        let name = [geo.name, parcel.label.clone()].into_iter().find(|name| !name.is_empty());
        let name = name.unwrap_or_else(|| self.words.t("the_place", &[]));
        self.turn(Page::Trip);
        self.travel(Destination { name, goal: Goal::Place { lat: geo.lat, lon: geo.lon } });
        bar.send(&FromPill::Receipt { request, info: Some(String::new()), why: String::new() })?;
        let instance = self.instances.keys().next().cloned().unwrap_or_default();
        self.focus(bar, Place::of(instance))
    }

    /// "leave-by": when to go, by public transport, to be at a place in time. Not while the board is at another stop
    /// than the home stop: that isn't where the user starts.
    fn question(&mut self, bar: &Bar, request: u64, question: &str, data: &Json) -> io::Result<()> {
        let to = data["to"].as_str().and_then(Geo::read);
        let at = data["arrive"].as_i64().filter(|at| *at > now());
        let transit =
            data["modes"].as_array().is_some_and(|modes| modes.iter().any(|mode| mode == "transit"));
        let from = self.stop().filter(|stop| self.home.as_ref().is_none_or(|home| home.is(stop)));
        let (Some(to), Some(at), Some(from)) = (to, at, from) else {
            return bar.send(&FromPill::Answer { request, answer: Json::Null });
        };
        if question != LEAVE_BY || !transit {
            return bar.send(&FromPill::Answer { request, answer: Json::Null });
        }
        let (from, source) = (from.trip_id.clone(), self.source);
        let to = Destination { name: to.name, goal: Goal::Place { lat: to.lat, lon: to.lon } };
        let when = Some(When { at, arrive: true });
        self.work.start(move || Came::LeaveBy(request, source::trip(source, &from, &to, when, now())));
        Ok(())
    }

    /// Null: there was no answer; an empty list: nothing's there in time.
    fn leave_by(&self, journeys: Option<Vec<Journey>>) -> Json {
        let Some(journeys) = journeys else { return Json::Null };
        let stop = self.stop().map_or("", |stop| stop.name.as_str());
        let one = |journey: &Journey| {
            let leave = journey.dep - self.walk();
            json!({
                "mode": "transit",
                "leave": leave,
                "duration": (journey.arr - leave) / 1000,
                "label": self.words.t("from", &[("stop", stop.into())]),
            })
        };
        journeys.iter().filter(|journey| journey.best).map(one).collect()
    }

    /// 🔔: a reminder is chosen, or the one there is goes, from all who have it.
    fn ring(&mut self, bar: &Bar, place: Place, key: &str) -> io::Result<()> {
        self.rung = Some(key.into());
        let mut gone = None;
        self.change(|kept| gone = kept.reminders.take(key));
        if let Some(gone) = gone {
            self.choosing = None;
            for receipt in gone.receipts.into_iter().filter(|receipt| !receipt.over) {
                bar.send(&FromPill::Withdraw { to: receipt.to, id: receipt.id })?;
            }
            return Ok(());
        }
        if self.choosing.take().is_some_and(|there| there.key == key) {
            return Ok(());
        }
        let now = now();
        let shown = self.shown(self.settings(), now);
        let departures = self.table.departures().iter().map(|departure| shown.departure_subject(departure));
        let journeys = self.trip.journeys(now).map(|journey| shown.journey_subject(journey));
        let subject = departures.chain(journeys).find(|subject| subject.key == key);
        self.choosing = subject;
        self.ask(bar, Asked::Takers, |request| FromPill::Targets { request, kind: EVENT.into() })?;
        self.focus(bar, place)
    }

    fn send_reminder(&mut self, bar: &Bar, to: &str) -> io::Result<()> {
        let taker = self.takers.iter().find(|taker| taker.id == to).cloned();
        let (Some(subject), Some(taker)) = (self.choosing.clone(), taker) else { return Ok(()) };
        let time = Clock::new(&self.surroundings, self.settings()).time(subject.depart);
        let parcel = subject.parcel(&time, self.walk(), now());
        let to = taker.id.clone();
        self.ask(bar, Asked::Sent(subject, taker), |request| FromPill::Send { request, to, parcel })
    }

    /// The journey that leaves then, to who shows trips.
    fn show_trip(&mut self, bar: &Bar, dep: i64) -> io::Result<()> {
        let now = now();
        let journey = self.trip.journeys(now).find(|journey| journey.dep == dep);
        let (Some(journey), Some(to)) = (journey, self.shower.clone()) else { return Ok(()) };
        let label = self.shown(self.settings(), now).journey_subject(journey).label;
        let kinds: Vec<_> = journey.legs.iter().map(board::Leg::kind).collect();
        let legs = journey.legs.iter().zip(&kinds).map(|(leg, kind)| gpx::Leg {
            line: &leg.line.name,
            kind,
            from: &leg.from,
            to: &leg.to,
            start: leg.dep,
            end: leg.arr,
            shape: &leg.shape,
        });
        let data = gpx::write(&label, &legs.collect::<Vec<_>>());
        self.request += 1;
        let parcel = Parcel { kind: TRIP.into(), data, label, key: None };
        bar.send(&FromPill::Send { request: self.request, to, parcel })
    }

    /// The departures may be later than they were, and it may be time to go.
    fn remind(&mut self, now: i64) {
        let walk = self.walk();
        let moved: Vec<_> = self.table.departures().iter().map(|d| (d.key(), d.expected)).collect();
        let mut due = Vec::new();
        self.change(|kept| {
            moved.iter().for_each(|(key, at)| kept.reminders.moved(key, *at));
            due = kept.reminders.due(walk, now);
        });
        // (one that has left while the computer slept is of no use)
        for reminder in due.into_iter().filter(|reminder| reminder.depart > now - GRACE) {
            let time = Clock::new(&self.surroundings, self.settings()).time(reminder.depart);
            let what = [("label", reminder.label.as_str().into()), ("time", time.into())];
            let mut text = self.words.t("leaves", &what);
            let left = board::minutes(reminder.depart - now);
            if left > 0 {
                text = format!("{text} {}", self.words.t("in_min", &[("left", left.to_string().into())]));
            }
            notice::tell("mark-location-symbolic", true, &self.words.t("time_to_go", &[]), &text);
        }
    }

    /// The card, on the screen the user is on, or away when it's there.
    fn toggle(&mut self, bar: &Bar) -> io::Result<()> {
        if let Some(place) = self.open.iter().next().cloned() {
            return bar.send(&FromPill::Close { place });
        }
        let instance = self.instances.keys().next().cloned().unwrap_or_default();
        bar.send(&FromPill::Open { place: Place::of(instance), part: Part::Full })
    }

    fn act(&mut self, bar: &Bar, place: Place, action: &str, value: Option<Value>) -> io::Result<()> {
        let (what, which) = action.split_once(':').unwrap_or((action, ""));
        match (what, value) {
            ("refresh", _) => self.fetch(),
            ("fold", _) => self.change(|kept| kept.folded = !kept.folded),
            ("walk", Some(Value::Number(steps))) => self.change(|kept| kept.change_walk(steps as i64)),
            ("walk", _) => self.change(|kept| kept.change_walk(which.parse().unwrap_or_default())),
            ("line", _) => {
                let departures = self.table.departures().to_vec();
                self.change(|kept| kept.choose_line(which, &departures));
                if !which.is_empty() {
                    self.fetch_if_older(|limits| limits.line);
                }
            }
            ("direction", _) => {
                let direction = which.parse().unwrap_or_default();
                self.change(|kept| kept.direction = direction);
            }
            ("bell", _) => self.ring(bar, place, which)?,
            ("notify", _) => {
                if let Some(subject) = self.choosing.take() {
                    self.change(|kept| kept.reminders.notify(&subject));
                }
            }
            // (Esc while it's chosen how: back to the bell)
            ("unchoose", _) => {
                self.choosing = None;
                self.focus(bar, place)?;
            }
            ("send", _) => self.send_reminder(bar, which)?,
            ("map", _) => self.show_trip(bar, which.parse().unwrap_or_default())?,
            ("home", _) => self.make_home(bar, place.instance)?,
            ("find", _) => {
                self.turn(if self.page == Page::Stop { Page::Board } else { Page::Stop });
                self.focus(bar, place)?;
            }
            ("page", _) => {
                self.turn(if which == "trip" { Page::Trip } else { Page::Board });
                self.trip.renew(now());
            }
            ("mode", _) => {
                let mode = match which {
                    "leave" => Mode::Leave,
                    "arrive" => Mode::Arrive,
                    _ => Mode::Now,
                };
                self.trip.set_mode(mode, now());
            }
            ("day", _) => {
                self.trip.tomorrow = !self.trip.tomorrow;
                self.trip.again(now());
            }
            ("time", Some(Value::Number(minutes))) => {
                self.trip.minutes = minutes as u16;
                self.trip.again(now());
            }
            ("recent", _) => {
                let to = which.parse().ok().and_then(|i: usize| self.kept.recent.get(i)).cloned();
                if let Some(to) = to {
                    self.travel(to);
                }
            }
            ("typed", Some(Value::Text(text))) => self.search.typed(&text, now()),
            // (Enter in the field: the first there is)
            ("search", _) => self.go(bar, place, 0)?,
            ("stop", _) => self.go(bar, place, which.parse().unwrap_or_default())?,
            ("goHome", _) => {
                if let Some(home) = self.home.clone() {
                    self.arrive(bar, place, home)?;
                }
            }
            ("credit", _) => {
                let credit = which.parse().ok().and_then(|i: usize| self.source.credits().get(i));
                if let Some((_, page)) = credit {
                    web::open(page);
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// The stop the board is at becomes the home stop, in the user's config.
    fn make_home(&mut self, bar: &Bar, instance: String) -> io::Result<()> {
        let Some(stop) = self.stop().cloned() else { return Ok(()) };
        let value = stop.setting();
        // (as it will be told it is)
        if let Some(settings) = self.instances.get_mut(&instance) {
            settings.insert("stop".into(), value.clone());
        }
        self.take_settings();
        bar.send(&FromPill::Set { instance, setting: "stop".into(), value })
    }

    /// To one of the stops that were found.
    fn go(&mut self, bar: &Bar, place: Place, i: usize) -> io::Result<()> {
        if self.page == Page::Trip {
            let Some(stop) = self.search.stop(i, |_| true) else { return Ok(()) };
            let to = Destination { name: stop.name.clone(), goal: Goal::Stop(stop.trip_id.clone()) };
            self.travel(to);
            return self.focus(bar, place);
        }
        let stop = self.search.stop(i, Stop::has_departures);
        let Some(stop) = stop.map(|stop| StopPlace::new(self.source, stop)) else { return Ok(()) };
        self.arrive(bar, place, stop)
    }

    /// Plans a trip there.
    fn travel(&mut self, to: Destination) {
        self.search.clear();
        self.change(|kept| kept.went(&to));
        self.trip.go(to, now());
    }

    fn turn(&mut self, page: Page) {
        if self.page != page {
            self.page = page;
            self.search.clear();
        }
    }

    /// What's on the card is another now: the keyboard goes where it's needed.
    fn focus(&mut self, bar: &Bar, place: Place) -> io::Result<()> {
        self.show(bar, now())?;
        bar.send(&FromPill::Open { place, part: Part::Full })
    }

    fn arrive(&mut self, bar: &Bar, place: Place, stop: StopPlace) -> io::Result<()> {
        self.change(|kept| _ = kept.go(stop));
        self.turn(Page::Board);
        self.fetch_if_older(|limits| limits.open);
        self.focus(bar, place)
    }

    /// Whatever has happened: takes what has come, asks for what's due, and shows it.
    fn follow(&mut self, bar: &Bar) -> io::Result<()> {
        let now = now();
        while let Some(came) = self.work.take() {
            match came {
                // (one for a stop it has left is passed by)
                Came::Board(id, board) if self.stop().is_some_and(|stop| stop.id == id) => {
                    let name = board.as_ref().map(|board| board.stop.clone()).filter(|name| !name.is_empty());
                    self.table.came(board, !self.open.is_empty(), now);
                    if let Some(name) = name {
                        self.change(|kept| _ = kept.stop.as_mut().map(|stop| stop.name = name));
                    }
                }
                Came::Stops(number, stops) => self.search.came(number, stops),
                Came::LeaveBy(request, journeys) => {
                    let answer = self.leave_by(journeys);
                    bar.send(&FromPill::Answer { request, answer })?;
                }
                Came::Trip(number, journeys) => self.trip.came(number, journeys, now),
                Came::Board(..) => {}
            }
        }
        self.remind(now);
        if self.board_due(now).is_some_and(|due| due <= now) {
            self.fetch();
        }
        if let Some((number, name)) = self.search.start(now) {
            let source = self.source;
            self.work.start(move || Came::Stops(number, source::stops(source, &name)));
        }
        let from = self.stop().map(|stop| stop.trip_id.clone());
        if let Some(from) = from
            && let Some((number, to, when)) = self.trip.start(now)
        {
            let source = self.source;
            self.work.start(move || Came::Trip(number, source::trip(source, &from, &to, when, now)));
        }
        self.show(bar, now)
    }

    fn shown<'a>(&'a self, settings: &'a Settings, now: i64) -> view::Now<'a> {
        view::Now {
            words: &self.words,
            clock: Clock::new(&self.surroundings, settings),
            settings,
            source: self.source,
            kept: &self.kept,
            stop: self.stop(),
            home: self.home.as_ref(),
            table: &self.table,
            page: self.page,
            search: &self.search,
            trip: &self.trip,
            choosing: self.choosing.as_ref().map(|subject| subject.key.as_str()),
            takers: &self.takers,
            rung: self.rung.as_deref(),
            shows_trips: self.shower.is_some(),
            // (not after now: the clock may be set back)
            since: self.opened.map_or(now, |opened| opened.min(now)),
            now,
        }
    }

    fn show(&mut self, bar: &Bar, now: i64) -> io::Result<()> {
        let mut new = Vec::new();
        for (instance, settings) in &self.instances {
            let shown = self.shown(settings, now);
            for (part, view) in [(Part::Tab, shown.tab()), (Part::Peek, shown.card())] {
                if self.sent.get(&(instance.clone(), part)) != Some(&view) {
                    new.push((instance.clone(), part, view));
                }
            }
        }
        for (instance, part, view) in new {
            let place = Place::of(instance.clone());
            bar.send(&FromPill::Show { place, part, view: view.clone() })?;
            self.sent.insert((instance, part), view);
        }
        Ok(())
    }
}
