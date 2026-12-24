//! A pill that shows departures from a stop, and the next one that the user can catch. They come from a
//! public transport provider, which is only asked for more when the board is running low.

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
    Bar, Clock, Geo, Program, SentViews, Settings, Start, Texts, Work, file, first_settings, gpx, load_texts,
    notice, now, number_setting, provider::MissingProviders, run, text_setting, web,
};
use ostrobar_protocol::{
    message::{FromPill, Parcel, Place, Receiver, Surroundings, ToPill, Value},
    view::Part,
};
use reminder::{Receipt, Subject};
use search::Search;
use serde_json::{Value as Json, json};
use source::Service;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    io,
    path::PathBuf,
    process::ExitCode,
};
use timetable::{GRACE, Limits, Need, Timetable};
use trip::{Mode, Trip};
use view::{Choice, Page};

/// The id that other pills send a place to, or ask a question. A place comes as "geo".
const RECEIVER: &str = "departures.trip";
const LEAVE_BY: &str = "leave-by";
const EVENT: &str = "text/calendar";
const MINUTE: i64 = 60_000;

/// An answer to something that was asked for in the background.
enum Came {
    /// The text is the stop's id for departures.
    Board(StopPlace, Option<Board>),
    Stops(u64, Option<Vec<Stop>>),
    Trip(u64, Option<Vec<Journey>>),
    /// The answer to a question from another pill. The number is that question's request.
    LeaveBy(u64, Option<Vec<Journey>>),
}

/// What the bar has been asked, until it answers.
enum Asked {
    /// Which pills can take a reminder.
    Takers,
    /// Which pills can show a trip.
    Showers,
    Sent(Subject, Receiver),
    /// A trip was sent to a pill that shows trips.
    TripSent(Receiver),
    State {
        to: String,
        id: String,
    },
}

struct Pill {
    words: Texts,
    surroundings: Surroundings,
    /// Each entry in config.json. The pill uses the provider and the home stop of the first one.
    instances: BTreeMap<String, Settings>,
    source: Service,
    /// Whether the other pills have been told that this one plans trips.
    offers_trips: bool,
    missing: MissingProviders,
    home: Option<StopPlace>,
    kept: Kept,
    file: PathBuf,
    table: Timetable,
    page: Page,
    /// The search for another stop, or for a trip's destination.
    search: Search,
    trip: Trip,
    /// What the user is choosing a reminder for.
    choosing: Option<Subject>,
    /// The pills that can take a reminder.
    takers: Vec<Receiver>,
    /// Which choices are unfolded above the board.
    unfolded: Option<Choice>,
    /// The action of the button that gets the keyboard focus back on this page. It is a bell, or what was
    /// last folded or unfolded.
    back_to: Option<String>,
    /// The id of the pill that can show a trip on a map.
    shower: Option<Receiver>,
    request: u64,
    asked: HashMap<u64, Asked>,
    work: Work<Came>,
    seen: bool,
    open: HashSet<Place>,
    /// When the first of the open cards was opened. Departures that have left since then stay on the card.
    opened: Option<i64>,
    sent: SentViews,
}

fn main() -> ExitCode {
    run::<Pill>()
}

/// Returns the provider that an entry uses.
fn source_of(settings: &Settings) -> Service {
    Service::named(text_setting(settings, "provider"))
}

impl Program for Pill {
    fn start(bar: &Bar, Start { instances, surroundings, folder, waker }: Start) -> io::Result<Self> {
        let file = folder.join("departures.json");
        let mut pill = Self {
            words: load_texts(&surroundings),
            surroundings,
            source: source_of(first_settings(&instances)),
            offers_trips: false,
            missing: MissingProviders::default(),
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
            unfolded: None,
            back_to: None,
            shower: None,
            request: 0,
            asked: HashMap::new(),
            work: Work::new(waker),
            seen: false,
            open: HashSet::new(),
            opened: None,
            sent: SentViews::default(),
        };
        pill.take_settings();
        pill.greet(bar)?;
        Ok(pill)
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.instances = instances;
                self.sent.retain_entries(&self.instances);
                self.take_settings();
            }
            ToPill::Surroundings { surroundings } => {
                if surroundings.language != self.surroundings.language {
                    self.words = load_texts(&surroundings);
                    self.greet(bar)?;
                }
                self.surroundings = surroundings;
            }
            ToPill::Seen { seen } => self.seen = seen,
            ToPill::Opened { place, .. } => {
                self.open.insert(place);
                self.opened.get_or_insert(now());
                self.ask(bar, Asked::Showers, |request| FromPill::Targets {
                    request,
                    kind: gpx::MIME_TYPE.into(),
                })?;
                self.ask_states(bar)?;
                self.fetch_if_older(|limits| limits.open);
                if self.page == Page::Trip {
                    self.trip.renew(now());
                }
            }
            ToPill::Closed { place, .. } => {
                self.open.remove(&place);
                self.choosing = None;
                (self.unfolded, self.back_to) = (None, None);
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
                    self.shower = targets.into_iter().find(|target| target.shows);
                }
                _ => {}
            },
            ToPill::Sent { request, id, .. } => match (self.asked.remove(&request), id) {
                (Some(Asked::Sent(subject, to)), Some(id)) => {
                    let receipt = Receipt { to: to.id, id, icon: to.icon, over: false };
                    self.change(|kept| kept.reminders.sent(&subject, receipt));
                }
                (Some(Asked::Sent(_, receiver) | Asked::TripSent(receiver)), None) => {
                    self.tell_not_sent(&receiver.label);
                }
                _ => {}
            },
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
                        bar.toggle(self.open.iter().next(), self.instances.keys().next())?;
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

    /// Runs after everything that happens. It takes in the answers that have arrived, asks for what is due,
    /// and shows the result.
    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        let now = now();
        self.look_at_provider(bar)?;
        while let Some(came) = self.work.take_result() {
            match came {
                // An answer for a stop that the board is no longer at is ignored.
                Came::Board(stop, board) if self.stop().is_some_and(|now| now.is(&stop)) => {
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

    fn next_wake(&self) -> Option<i64> {
        let now = now();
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
}

impl Pill {
    /// Tells the user that a receiver didn't accept what was sent to it.
    fn tell_not_sent(&self, receiver: &str) {
        let title = self.words.t("it_wasn_t_sent", &[("receiver", receiver.into())]);
        notice::show("dialog-warning", false, &title, "");
    }

    fn greet(&mut self, bar: &Bar) -> io::Result<()> {
        let trip = Receiver {
            id: RECEIVER.into(),
            types: vec!["geo".into()],
            questions: vec![LEAVE_BY.into()],
            label: self.words.t("plan_a_trip", &[]),
            icon: "tram".into(),
            shows: true,
        };
        self.offers_trips = self.source.plans_trips();
        bar.hello(&["toggle", "refresh"], if self.offers_trips { vec![trip] } else { Vec::new() })
    }

    /// Follows what the user does with their own provider, which can come, go and change at any time.
    fn look_at_provider(&mut self, bar: &Bar) -> io::Result<()> {
        self.source = source_of(self.settings());
        let entry = self.instances.keys().next().filter(|_| self.source.is_missing());
        let missing = entry.map(|entry| {
            let name = [("provider_name", self.source.id().into())];
            (entry.clone(), self.words.t("no_such_provider", &name))
        });
        self.missing.report(bar, missing.into_iter().collect())?;
        if self.source.plans_trips() != self.offers_trips {
            self.greet(bar)?;
        }
        if !self.source.plans_trips() && self.page == Page::Trip {
            self.page = Page::Board;
        }
        Ok(())
    }

    fn settings(&self) -> &Settings {
        first_settings(&self.instances)
    }

    /// Takes in the settings, where the provider, the home stop and the walk may have changed.
    fn take_settings(&mut self) {
        let source = source_of(self.settings());
        if source.id() != self.source.id() {
            self.source = source;
            self.trip.forget();
            self.start_over();
        }
        self.home = self.settings().get("stop").and_then(|stop| StopPlace::read(stop, source));
        let walk = number_setting(self.settings(), "walk", 0..=kept::LONGEST_WALK);
        let home = self.home.clone();
        self.change(|kept| _ = kept.take(home, walk));
    }

    /// Clears what belongs to the old stop or provider, and looks up the trip again.
    fn start_over(&mut self) {
        self.table = Timetable::default();
        self.search.clear();
        if self.page == Page::Stop {
            self.page = Page::Board;
        }
        self.trip.again(now());
    }

    /// Returns the stop that the board is at. A stop from another provider doesn't count, because its id
    /// means nothing to this one.
    fn stop(&self) -> Option<&StopPlace> {
        self.kept.stop.as_ref().filter(|stop| stop.provider == self.source.id())
    }

    /// Changes something that is saved, and saves it.
    fn change(&mut self, how: impl FnOnce(&mut Kept)) {
        let before = self.kept.clone();
        how(&mut self.kept);
        if self.kept != before {
            file::save(&self.file, &self.kept);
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

    /// The walk to the stop, in milliseconds.
    fn walk(&self) -> i64 {
        self.kept.walk * MINUTE
    }

    fn board_due(&self, now: i64) -> Option<i64> {
        self.stop()?;
        self.table.due(self.need(), Limits::new(self.settings()), self.source.rates(), now)
    }

    /// Fetches the board now.
    fn fetch(&mut self) {
        let Some(stop) = self.stop().cloned() else { return };
        if self.table.ask(now()) {
            let source = self.source;
            self.work.start(move || {
                let board = source::board(source, &stop.id);
                Came::Board(stop, board)
            });
        }
    }

    fn fetch_if_older(&mut self, age: impl Fn(Limits) -> i64) {
        if self.table.is_older(age(Limits::new(self.settings())), now()) {
            self.fetch();
        }
    }

    fn ask(&mut self, bar: &Bar, what: Asked, message: impl FnOnce(u64) -> FromPill) -> io::Result<()> {
        self.request += 1;
        self.asked.insert(self.request, what);
        bar.send(&message(self.request))
    }

    /// Asks the other pills what has become of the reminders that were sent to them.
    fn ask_states(&mut self, bar: &Bar) -> io::Result<()> {
        let sent = self.kept.reminders.all().iter().flat_map(|reminder| &reminder.receipts);
        let sent: Vec<_> = sent.map(|receipt| (receipt.to.clone(), receipt.id.clone())).collect();
        for (to, id) in sent {
            let asked = Asked::State { to: to.clone(), id: id.clone() };
            self.ask(bar, asked, |request| FromPill::State { request, to, id })?;
        }
        Ok(())
    }

    /// Plans a trip to a place that another pill has sent. If no stop has been chosen, the trip waits for
    /// one.
    fn receive(&mut self, bar: &Bar, request: u64, parcel: &Parcel) -> io::Result<()> {
        let Some(geo) = Geo::read(&parcel.data).filter(|_| self.source.plans_trips()) else {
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

    /// Answers the question "leave-by": when to leave to be at a place in time with public transport. It
    /// isn't answered while the board is at another stop than the home stop, because that isn't where the
    /// user starts.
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

    /// Makes the answer to "leave-by". It is null if the provider didn't answer, and an empty list if no trip
    /// arrives in time.
    fn leave_by(&self, journeys: Option<Vec<Journey>>) -> Json {
        let Some(journeys) = journeys else { return Json::Null };
        let stop = self.stop().map_or("", |stop| stop.name.as_str());
        let one = |journey: &Journey| {
            let leave = journey.dep - self.walk();
            json!({
                "mode": "transit",
                "leave": leave,
                "arrive": journey.arr,
                "label": self.words.t("from", &[("stop", stop.into())]),
            })
        };
        journeys.iter().filter(|journey| journey.best).map(one).collect()
    }

    /// Handles a click on 🔔. If there is a reminder, it is removed, also from the pills that have it.
    /// Otherwise the user gets to choose a reminder.
    fn ring(&mut self, bar: &Bar, place: Place, key: &str) -> io::Result<()> {
        self.back_to = Some(format!("bell:{key}"));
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

    /// Sends the journey that leaves at `dep` to the pill that shows trips.
    fn show_trip(&mut self, bar: &Bar, dep: i64) -> io::Result<()> {
        let now = now();
        let journey = self.trip.journeys(now).find(|journey| journey.dep == dep);
        let (Some(journey), Some(receiver)) = (journey, self.shower.clone()) else { return Ok(()) };
        let label = self.shown(self.settings(), now).journey_subject(journey).label;
        let kinds: Vec<_> = journey.legs.iter().map(board::Leg::kind).collect();
        let legs = journey.legs.iter().zip(&kinds).map(|(leg, kind)| gpx::Leg {
            line: &leg.line.name,
            kind,
            from: &leg.from,
            to: &leg.to,
            start: Some(leg.dep),
            end: Some(leg.arr),
            shape: &leg.shape,
        });
        let data = gpx::write(&label, &legs.collect::<Vec<_>>());
        let parcel = Parcel { kind: gpx::MIME_TYPE.into(), data, label, key: None };
        let to = receiver.id.clone();
        self.ask(bar, Asked::TripSent(receiver), |request| FromPill::Send { request, to, parcel })
    }

    /// Updates the reminders with the latest delays, and shows a notification for those whose time has come.
    fn remind(&mut self, now: i64) {
        let walk = self.walk();
        let moved: Vec<_> = self.table.departures().iter().map(|d| (d.key(), d.expected)).collect();
        let mut due = Vec::new();
        self.change(|kept| {
            moved.iter().for_each(|(key, at)| kept.reminders.moved(key, *at));
            due = kept.reminders.due(walk, now);
        });
        // If the departure left while the computer was asleep, a reminder is of no use.
        for reminder in due.into_iter().filter(|reminder| reminder.depart > now - GRACE) {
            let time = Clock::new(&self.surroundings, self.settings()).time(reminder.depart);
            let what = [("label", reminder.label.as_str().into()), ("time", time.into())];
            let mut text = self.words.t("leaves", &what);
            let left = board::minutes(reminder.depart - now);
            if left > 0 {
                text = format!("{text} {}", self.words.t("in_min", &[("left", left.to_string().into())]));
            }
            notice::show("mark-location-symbolic", true, &self.words.t("time_to_go", &[]), &text);
        }
    }

    fn act(&mut self, bar: &Bar, place: Place, action: &str, value: Option<Value>) -> io::Result<()> {
        let (what, which) = action.split_once(':').unwrap_or((action, ""));
        match (what, value) {
            ("refresh", _) => self.fetch(),
            // Esc sends this without a choice, which folds the open one.
            ("fold", _) => {
                let choice = Choice::ALL.into_iter().find(|choice| choice.name() == which);
                let next = choice.filter(|_| self.unfolded != choice);
                self.back_to = self.unfolded.or(next).map(Choice::action);
                self.unfolded = next;
                if next.is_none() {
                    self.focus(bar, place)?;
                }
            }
            ("walk", Some(Value::Number(steps))) => self.change(|kept| kept.change_walk(steps as i64)),
            ("walk", _) => self.change(|kept| kept.change_walk(which.parse().unwrap_or_default())),
            ("lines", _) => self.change(Kept::choose_all),
            ("kind", _) => {
                let kind = self
                    .table
                    .departures()
                    .iter()
                    .map(|d| d.line.mode)
                    .find(|mode| mode.name() == Some(which));
                if let Some(kind) = kind {
                    self.change(|kept| kept.choose_kind(kind));
                    self.chose();
                }
            }
            ("line", _) => {
                let departures = self.table.departures().to_vec();
                self.change(|kept| kept.choose_line(which, &departures));
                self.chose();
            }
            ("direction", _) => {
                let direction = which.parse().unwrap_or_default();
                self.change(|kept| kept.direction = direction);
                self.back_to = self.unfolded.take().map(Choice::action);
                self.focus(bar, place)?;
            }
            ("bell", _) => self.ring(bar, place, which)?,
            ("notify", _) => {
                if let Some(subject) = self.choosing.take() {
                    self.change(|kept| kept.reminders.notify(&subject));
                }
            }
            // Esc was pressed while the user was choosing a reminder. The keyboard focus goes back to the
            // bell.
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
            // Enter was pressed in the search field. This picks the first result.
            ("search", _) => self.go(bar, place, 0)?,
            ("stop", _) => self.go(bar, place, which.parse().unwrap_or_default())?,
            ("goHome", _) => {
                if let Some(home) = self.home.clone() {
                    self.arrive(bar, place, home)?;
                }
            }
            ("credit", _) => {
                let credit = which.parse().ok().and_then(|i: usize| self.source.credits().get(i).copied());
                if let Some((_, page)) = credit.filter(|(_, page)| !page.is_empty()) {
                    web::open_in_browser(page);
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Makes the board's stop the home stop, in the user's config.
    fn make_home(&mut self, bar: &Bar, instance: String) -> io::Result<()> {
        let Some(stop) = self.stop().cloned() else { return Ok(()) };
        let value = stop.setting();
        // The setting is changed here right away, as it will be when the bar sends the new settings.
        if let Some(settings) = self.instances.get_mut(&instance) {
            settings.insert("stop".into(), value.clone());
        }
        self.take_settings();
        bar.send(&FromPill::Set { instance, setting: "stop".into(), value })
    }

    /// Goes to one of the stops that the search found. On the trip page it becomes the destination.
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

    /// Plans a trip to a destination.
    fn travel(&mut self, to: Destination) {
        self.search.clear();
        self.change(|kept| kept.went(&to));
        self.trip.go(to, now());
    }

    /// Fetches the board if it isn't fresh, since it may have too few departures of the chosen lines.
    fn chose(&mut self) {
        if !self.kept.is_all() {
            self.fetch_if_older(|limits| limits.line);
        }
    }

    fn turn(&mut self, page: Page) {
        if self.page != page {
            self.page = page;
            (self.unfolded, self.back_to) = (None, None);
            self.search.clear();
        }
    }

    /// Shows the card after its contents have changed, and moves the keyboard focus to where it is needed.
    fn focus(&mut self, bar: &Bar, place: Place) -> io::Result<()> {
        self.show(bar, now())?;
        bar.open(place, Part::Full)
    }

    fn arrive(&mut self, bar: &Bar, place: Place, stop: StopPlace) -> io::Result<()> {
        self.change(|kept| _ = kept.go(stop));
        self.turn(Page::Board);
        self.fetch_if_older(|limits| limits.open);
        self.focus(bar, place)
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
            unfolded: self.unfolded,
            back_to: self.back_to.as_deref(),
            shows_trips: self.shower.is_some(),
            // This can't be later than now, because the computer's clock may have been set back.
            since: self.opened.map_or(now, |opened| opened.min(now)),
            now,
        }
    }

    fn show(&mut self, bar: &Bar, now: i64) -> io::Result<()> {
        let views = |(instance, settings): (&String, &Settings)| {
            let shown = self.shown(settings, now);
            (Place::of(instance.clone()), [(Part::Tab, shown.tab()), (Part::Peek, shown.card())])
        };
        let all: Vec<_> = self.instances.iter().map(views).collect();
        all.into_iter().try_for_each(|(place, views)| self.sent.show(bar, &place, views))
    }
}
