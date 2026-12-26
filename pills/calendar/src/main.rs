//! The calendar pill. It shows the date, and its card is a calendar with the events. khal reads the
//! calendars, and vdirsyncer syncs them.

mod agenda;
mod calendars;
mod change;
mod event_place;
mod month;
mod setup;
mod share;
mod view;

use agenda::{Agenda, Event, ReadError};
use calendars::{Calendar, CalendarColors};
use change::{Change, ChangeError, EventData};
use event_place::{CachedPlaces, PlaceSearchState};
use jiff::{ToSpan, civil::Date};
use ostrobar_pill::{
    Bar, DateTimeFormat, GeoUri, Hello, Program, SentViews, Settings, Start, Texts, Units, Work, date_of,
    first_settings, home_folder::expand, load_texts, minutes_of_day, notification, now, number_setting,
    places, run, setup::run_setup_if_asked, text_setting, time_on_date,
};
use ostrobar_protocol::{
    message::{ElementValue, FromPill, Location, Parcel, ParcelState, Place, Receiver, Surroundings, ToPill},
    view::Part,
};
use serde_json::{Value as Json, json};
use share::{ReceivedEvent, ReceivedEvents};
use std::{
    collections::{BTreeMap, HashMap},
    io,
    path::PathBuf,
    process::ExitCode,
};
use view::{ChangeKind, EditForm, Page, TravelOption};

const MINUTE_MS: i64 = 60_000;
/// The format of the events that are sent between pills.
const EVENT_TYPE: &str = "text/calendar";
const PLACE_TYPE: &str = "geo";
/// The question about when to leave to be somewhere in time. The departures pill and the map pill answer it.
const LEAVE_BY_QUESTION: &str = "leave-by";
/// The question that the weather pill answers.
const WEATHER_QUESTION: &str = "weather";

/// The result of reading the calendars for a month.
struct ReadResult {
    days: (Date, Date),
    agenda: Result<Agenda, ReadError>,
    colors: CalendarColors,
    calendars: Vec<Calendar>,
}

/// What a request to the bar was for.
enum PendingRequest {
    Weather,
    LeaveBy,
    /// Which pills can take something of this format.
    Receivers(&'static str),
    /// Something about an event was sent. The receiver's name is shown if the receiver doesn't describe what it did.
    Sent {
        receiver_name: String,
        event_key: String,
    },
}

/// What the open event's card also shows: when to leave for the event, and the pills it can be sent to.
#[derive(Default)]
struct EventExtras {
    /// The event that this is about, as [`view::event_key`] writes it.
    event_key: String,
    travel_options: Vec<TravelOption>,
    /// The number of the question about when to leave, if it has been asked. `has_all_answers` is true when all
    /// answers have come.
    leave_by_request: Option<u64>,
    has_all_answers: bool,
    receivers: HashMap<&'static str, Vec<Receiver>>,
    /// The receivers that the event has been sent to while it is open. Each is listed once.
    sent_to: Vec<String>,
}

/// The result of work on another thread.
enum WorkResult {
    /// The search for a place is done. The text is the event's location.
    Place(String, Result<PlaceSearchState, ()>),
    Changed(ChangeResult),
    /// An event from another pill was added. `id` is the sender's own id for it, and `uid` the one it
    /// has in the calendar.
    Received {
        request: u64,
        id: String,
        uid: String,
        outcome: Result<(), ChangeError>,
    },
    Withdrawn,
    /// The events were read to answer a question from another pill.
    Read {
        request: u64,
        range_start: i64,
        range_end: i64,
        agenda: Option<Agenda>,
    },
}

/// The result when the user adds, changes or deletes an event. `place` is the card that then gets the
/// keyboard focus.
struct ChangeResult {
    result: Result<(), ChangeError>,
    kind: ChangeKind,
    place: Place,
    source: ChangeSource,
}

/// What the card showed when the user saved or deleted an event. They may be doing something else when the change is
/// done.
#[derive(Clone)]
struct ChangeSource {
    form: Option<EditForm>,
    event_key: Option<String>,
    day: Date,
}

struct Pill {
    texts: Texts,
    surroundings: Surroundings,
    /// The pill's entries in config.json, with their settings. The calendars are read with the first one's.
    instances: BTreeMap<String, Settings>,
    agenda: Agenda,
    read_error: Option<ReadError>,
    colors: CalendarColors,
    calendars: Vec<Calendar>,
    /// The first and last day that `agenda` covers, and when it was read. With `None`, it has to be read
    /// again.
    last_read: Option<((Date, Date), i64)>,
    is_reading: bool,
    /// Whether something changed while the calendars were being read. What is being read may then be old, so they
    /// have to be read once more.
    is_outdated: bool,
    read_work: Work<ReadResult>,
    today: Date,
    /// `month` is any day in the month that is shown, `selected_day` is the day that is chosen, and `page` is
    /// whether that day or its week is shown.
    month: Date,
    selected_day: Date,
    page: Page,
    /// The user went to another month with a button or the wheel, so a screen reader says which one it is.
    /// With the keys, the keyboard focus moves to a day, which is read with its month.
    announces_month: bool,
    /// The event that is open, as [`view::event_key`] writes it.
    open_event_key: Option<String>,
    shows_shortcuts: bool,
    /// The id of the element that gets the keyboard focus, such as an event's row. With `None`, it is the
    /// month.
    focus_id: Option<String>,
    /// The form for a new event, or for changing the open one.
    form: Option<EditForm>,
    /// How many forms have been opened. The number is part of the ids of the fields, so that a new form
    /// doesn't show what was typed in the last one.
    form_count: u64,
    /// The card asks the user to confirm that the open event should be deleted.
    is_confirming_delete: bool,
    event_work: Work<WorkResult>,
    /// The events that other pills have sent.
    received_events: ReceivedEvents,
    ongoing_change: Option<ChangeKind>,
    /// A change failed while the card was closed. The next time it opens, it shows what the user wrote.
    has_unseen_failure: bool,
    /// The key of a text that says how the last change went.
    message_key: Option<&'static str>,
    weather: Vec<Json>,
    location: Option<Location>,
    last_request: u64,
    pending_requests: HashMap<u64, PendingRequest>,
    places: CachedPlaces,
    event_extras: EventExtras,
    open_parts: HashMap<Place, Part>,
    sent_views: SentViews,
}

/// The text that says that an event can't be saved without a title.
const TITLE_NEEDED_KEY: &str = "it_needs_a_title";

fn main() -> ExitCode {
    run_setup_if_asked(&setup::SETUP_STEPS).unwrap_or_else(run::<Pill>)
}

impl Program for Pill {
    fn start(
        bar: &Bar,
        Start { instances, surroundings, state_folder: folder, waker }: Start,
    ) -> io::Result<Self> {
        let today = date_of(now());
        let pill = Self {
            texts: load_texts(&surroundings),
            surroundings,
            instances,
            agenda: Agenda::default(),
            read_error: None,
            colors: CalendarColors::default(),
            calendars: Vec::new(),
            last_read: None,
            is_reading: false,
            is_outdated: false,
            read_work: Work::new(waker.clone()),
            form: None,
            form_count: 0,
            is_confirming_delete: false,
            event_work: Work::new(waker),
            received_events: ReceivedEvents::read(folder.join("received-events.json")),
            ongoing_change: None,
            has_unseen_failure: false,
            message_key: None,
            today,
            month: today,
            selected_day: today,
            page: Page::Day,
            announces_month: false,
            open_event_key: None,
            shows_shortcuts: false,
            focus_id: None,
            weather: Vec::new(),
            location: None,
            last_request: 0,
            pending_requests: HashMap::new(),
            places: CachedPlaces::default(),
            event_extras: EventExtras::default(),
            open_parts: HashMap::new(),
            sent_views: SentViews::default(),
        };
        pill.send_hello(bar)?;
        Ok(pill)
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.instances = instances;
                self.sent_views.retain_instances(&self.instances);
                self.mark_outdated();
            }
            ToPill::Surroundings { surroundings } => {
                if surroundings.language != self.surroundings.language {
                    self.texts = load_texts(&surroundings);
                    self.send_hello(bar)?;
                }
                // The calendars' colours come from the theme, so they have to be chosen again.
                if surroundings.colors != self.surroundings.colors {
                    self.mark_outdated();
                }
                self.surroundings = surroundings;
            }
            ToPill::Location { location } => self.location = location,
            // The places that were searched for are the only thing about the user that is forgotten here.
            ToPill::ForgetUser => self.places = CachedPlaces::default(),
            ToPill::Opened { place, part, .. } => {
                if self.open_parts.is_empty() {
                    self.reset_card(bar)?;
                }
                self.open_parts.insert(place, part);
            }
            ToPill::Closed { place, .. } => _ = self.open_parts.remove(&place),
            ToPill::Answer { request, by, answer, last } => self.handle_answer(request, by, &answer, last),
            ToPill::Receivers { request, receivers } => {
                if let Some(PendingRequest::Receivers(kind)) = self.pending_requests.remove(&request) {
                    let receivers =
                        receivers.into_iter().filter(|receiver| receiver.id != share::RECEIVER_ID).collect();
                    self.event_extras.receivers.insert(kind, receivers);
                }
            }
            ToPill::Sent { request, id, info } => {
                let Some(PendingRequest::Sent { receiver_name, event_key }) =
                    self.pending_requests.remove(&request)
                else {
                    return Ok(());
                };
                if id.is_none() {
                    self.notify_not_sent(&receiver_name);
                    return Ok(());
                }
                let name = if info.is_empty() { receiver_name } else { info };
                // The user may have opened another event meanwhile.
                if self.event_extras.event_key == event_key && !self.event_extras.sent_to.contains(&name) {
                    self.event_extras.sent_to.push(name);
                }
            }
            ToPill::Action { place, action, value } => self.run_action(bar, place, &action, value)?,
            ToPill::Parcel { request, id, parcel, .. } => {
                if !self.add_received_event(request, &id, &parcel) {
                    bar.send(&FromPill::Receipt { request, info: None, reason: String::new() })?;
                }
            }
            ToPill::ParcelState { request, id, .. } => {
                let state = match self.received_events.get(&id) {
                    Some(event) if event.end < now() => ParcelState::Done,
                    Some(_) => ParcelState::Active,
                    None => ParcelState::Unknown,
                };
                bar.send(&FromPill::ParcelState { request, state })?;
            }
            ToPill::Withdraw { id, .. } => self.withdraw_event(&id),
            ToPill::Question { request, question, data, .. } => match share::read_question(&data) {
                Some((from, to, first_day, last_day)) if question == share::EVENTS_QUESTION => {
                    self.event_work.start(move || WorkResult::Read {
                        request,
                        range_start: from,
                        range_end: to,
                        agenda: agenda::read_events(first_day, last_day).ok(),
                    });
                }
                _ => bar.send(&FromPill::Answer { request, answer: Json::Null })?,
            },
            ToPill::Key { place, action, at } => {
                let action = action.strip_prefix("calendar.").unwrap_or_default();
                // The event in the list that the keyboard focus is on.
                let focused_key = at
                    .as_deref()
                    .and_then(|id| id.strip_prefix("event:")?.split_once(':'))
                    .map(|(_, key)| key);
                let event_key = self.open_event_key.clone().or_else(|| focused_key.map(Into::into));
                self.run_shortcut(bar, place, action, event_key)?;
            }
            ToPill::Call { request, command, .. } => {
                let part = match command.as_str() {
                    "peek" => Some(Part::Peek),
                    "open" => Some(Part::Full),
                    _ => None,
                };
                if let Some(part) = part {
                    let instance = self.instances.keys().next().cloned().unwrap_or_default();
                    bar.open_card(Place::for_instance(instance), part)?;
                }
                bar.reply(request, part.is_some(), "")?;
            }
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        let now = now();
        while let Some(result) = self.event_work.take_result() {
            match result {
                WorkResult::Changed(changed) => self.handle_change_result(bar, changed)?,
                WorkResult::Place(text, state) => self.places.handle_result(&text, state.ok(), now),
                WorkResult::Received { request, id, uid, outcome } => {
                    self.mark_outdated();
                    let (info, reason) = if outcome.is_ok() {
                        (Some(self.t("in_the_calendar")), String::new())
                    } else {
                        // It may have been withdrawn or sent again since.
                        if self.received_events.get(&id).is_some_and(|event| event.uid == uid) {
                            self.received_events.set(&id, None);
                        }
                        (None, self.t("not_added_to_the_calendar"))
                    };
                    bar.send(&FromPill::Receipt { request, info, reason })?;
                }
                WorkResult::Withdrawn => self.mark_outdated(),
                WorkResult::Read { request, range_start: from, range_end: to, agenda } => {
                    let answer = agenda.map_or(Json::Null, |agenda| {
                        share::answer_events(&agenda, from, to, &self.t("no_title"))
                    });
                    bar.send(&FromPill::Answer { request, answer })?;
                }
            }
        }
        while let Some(read_result) = self.read_work.take_result() {
            self.is_reading = false;
            self.last_read = (!self.is_outdated).then_some((read_result.days, now));
            self.colors = read_result.colors;
            self.calendars = read_result.calendars;
            self.read_error = read_result.agenda.as_ref().err().copied();
            self.agenda = read_result.agenda.unwrap_or_default();
        }
        if self.next_read_at().is_some_and(|due_at| due_at <= now) {
            self.start_reading();
        }
        self.today = date_of(now);
        self.look_up_event_extras(bar)?;
        self.send_views(bar)
    }

    /// The pill wakes when the calendars should be read again, when the next event starts, at midnight, and when the
    /// search for the open event's place should be tried again.
    fn next_wake(&self) -> Option<i64> {
        let midnight = time_on_date(self.today.saturating_add(1.day()), 0);
        let next_event = self.agenda.next_event_after(self.today, minutes_of_day(now()));
        let next_start = next_event.and_then(|event| Some(time_on_date(event.first_day, event.times?.0)));
        let open_event = self.open_event().filter(|_| self.shows_open_event());
        let next_search = open_event.and_then(|event| self.places.next_retry_at(&event.location));
        [Some(midnight), self.next_read_at(), next_start, next_search].into_iter().flatten().min()
    }
}

impl Pill {
    /// Tells the user that a receiver didn't accept what was sent to it.
    fn notify_not_sent(&self, receiver_label: &str) {
        let title = self.texts.t("it_wasn_t_sent", &[("receiver", receiver_label.into())]);
        self.notify_problem(&title, "");
    }

    /// Says hello to the bar. The name of what other pills can send to is in the user's language, so this is
    /// done again when the language changes.
    fn send_hello(&self, bar: &Bar) -> io::Result<()> {
        let receiver = Receiver {
            id: share::RECEIVER_ID.into(),
            types: vec![EVENT_TYPE.into()],
            questions: vec![share::EVENTS_QUESTION.into()],
            label: self.t("calendar"),
            icon: "calendar".into(),
            shows: false,
        };
        let hello = Hello {
            commands: &["peek", "open"],
            receivers: vec![receiver],
            needs_location: true,
            ..Hello::default()
        };
        bar.send_hello_with(hello)
    }

    fn settings(&self) -> &Settings {
        first_settings(&self.instances)
    }

    fn date_time_format(&self) -> DateTimeFormat {
        DateTimeFormat::new(&self.surroundings, self.settings())
    }

    /// Returns the first and the last day that are shown for the month.
    fn first_and_last_shown_day(&self) -> (Date, Date) {
        let days = month::shown_days(self.month, self.date_time_format().week_start);
        (days[0], days[days.len() - 1])
    }

    /// Returns when the calendars should be read again. For another month it is at once. Otherwise it is
    /// after a while, but only when a card is open.
    fn next_read_at(&self) -> Option<i64> {
        match self.last_read {
            _ if self.is_reading => None,
            Some((days, read_at)) if days == self.first_and_last_shown_day() => {
                let refresh_after_ms =
                    number_setting(self.settings(), "updateEveryMinutes", 1..=1440) * MINUTE_MS;
                (!self.open_parts.is_empty()).then_some(read_at + refresh_after_ms)
            }
            _ => Some(0),
        }
    }

    /// Makes sure that the calendars are read again, also if they are being read right now.
    fn mark_outdated(&mut self) {
        self.last_read = None;
        self.is_outdated = true;
    }

    fn start_reading(&mut self) {
        self.is_reading = true;
        self.is_outdated = false;
        let days = self.first_and_last_shown_day();
        let calendars_folder = calendars_folder(self.settings());
        let theme = self.surroundings.colors.clone();
        self.read_work.start(move || {
            let calendars = calendars::read_calendars(&calendars_folder);
            let colors =
                CalendarColors::new(&calendars, |name| theme.get(name).map(|color| calendars::hue(color)));
            ReadResult { days, agenda: agenda::read_events(days.0, days.1), colors, calendars }
        });
    }

    /// Called when a card opens and none was open before. Goes to today, unless the card has something to tell, and asks
    /// for the weather. If the calendars couldn't be read the last time, they are read again.
    fn reset_card(&mut self, bar: &Bar) -> io::Result<()> {
        if !std::mem::take(&mut self.has_unseen_failure) {
            self.go_to_day(self.today);
            self.page = Page::Day;
        }
        if self.read_error.is_some() {
            self.last_read = None;
        }
        self.send_request(bar, PendingRequest::Weather, |request| FromPill::Ask {
            request,
            question: WEATHER_QUESTION.into(),
            data: json!({}),
        })
    }

    fn send_request(
        &mut self,
        bar: &Bar,
        pending_request: PendingRequest,
        create_message: impl FnOnce(u64) -> FromPill,
    ) -> io::Result<()> {
        self.last_request += 1;
        self.pending_requests.insert(self.last_request, pending_request);
        bar.send(&create_message(self.last_request))
    }

    /// Whether the user can see the open event now.
    fn shows_open_event(&self) -> bool {
        self.form.is_none() && !self.open_parts.is_empty()
    }

    /// Finds out more about the open event. It searches for its place, and asks which pills the event can be
    /// sent to. When the place is known, it also asks when to leave.
    fn look_up_event_extras(&mut self, bar: &Bar) -> io::Result<()> {
        let Some(event) = self.open_event().filter(|_| self.shows_open_event()).cloned() else {
            return Ok(());
        };
        let event_key = view::event_key(&event);
        if self.event_extras.event_key != event_key {
            self.event_extras = EventExtras { event_key, ..EventExtras::default() };
            for kind in [EVENT_TYPE, PLACE_TYPE] {
                self.send_request(bar, PendingRequest::Receivers(kind), |request| FromPill::Receivers {
                    request,
                    kind: kind.into(),
                })?;
            }
        }
        if self.places.start_search(&event.location, now()) {
            let (text, home_point) =
                (event.location.clone(), self.location.as_ref().map(|home| (home.lat, home.lon)));
            let language = self.surroundings.language.clone();
            self.event_work.start(move || {
                WorkResult::Place(text.clone(), event_place::find_place(&text, home_point, &language))
            });
        }
        let starts_at = event
            .times
            .map(|(start, _)| time_on_date(event.first_day, start))
            .filter(|starts_at| *starts_at > now());
        let address = match self.places.get(&event.location) {
            Some(PlaceSearchState::Found(address)) => Some(address.clone()),
            _ => None,
        };
        let (Some(starts_at), Some(destination), Some(home)) = (starts_at, address, self.location.as_ref())
        else {
            return Ok(());
        };
        if self.event_extras.leave_by_request.is_some()
            || places::is_same_place((destination.lat, destination.lon), (home.lat, home.lon))
        {
            return Ok(());
        }
        let home_address = GeoUri { lat: home.lat, lon: home.lon, name: String::new() };
        let travel_mode =
            self.settings().get("travelBy").and_then(Json::as_str).unwrap_or("transit").to_owned();
        let data = json!({ "to": destination.to_uri(), "from": home_address.to_uri(), "arrive": starts_at, "modes": [travel_mode] });
        self.send_request(bar, PendingRequest::LeaveBy, |request| FromPill::Ask {
            request,
            question: LEAVE_BY_QUESTION.into(),
            data,
        })?;
        self.event_extras.leave_by_request = Some(self.last_request);
        Ok(())
    }

    /// Sends something to another pill: the open event, its place, or a reminder for when it is time to
    /// leave.
    fn send_to_receiver(&mut self, bar: &Bar, item: &str, receiver_id: &str) -> io::Result<()> {
        let Some(event) = self.open_event().cloned() else { return Ok(()) };
        let alarm_minutes = number_setting(self.settings(), "alarmMinutesBefore", 0..=1440);
        let (kind, parcel) = match item {
            "event" => (EVENT_TYPE, view::event_parcel(&event, alarm_minutes, None)),
            "leave" => {
                let travel_option = self.event_extras.travel_options.first();
                let minutes_before = travel_option.zip(event.times).map(|(option, (start, _))| {
                    (time_on_date(event.first_day, start) - option.leaves_at) / MINUTE_MS
                });
                (
                    EVENT_TYPE,
                    minutes_before.and_then(|minutes| view::event_parcel(&event, minutes, Some("leave"))),
                )
            }
            _ => match self.places.get(&event.location) {
                Some(PlaceSearchState::Found(address)) => {
                    let parcel = Parcel {
                        kind: PLACE_TYPE.into(),
                        data: address.to_uri(),
                        label: address.name.clone(),
                        key: None,
                    };
                    (PLACE_TYPE, Some(parcel))
                }
                _ => (PLACE_TYPE, None),
            },
        };
        let Some(parcel) = parcel else { return Ok(()) };
        let receivers = self.event_extras.receivers.get(kind).into_iter().flatten();
        let receiver_name = receivers
            .into_iter()
            .find(|receiver| receiver.id == receiver_id)
            .map_or_else(|| receiver_id.to_owned(), |receiver| receiver.label.clone());
        let to = receiver_id.to_owned();
        let event_key = view::event_key(&event);
        self.send_request(bar, PendingRequest::Sent { receiver_name, event_key }, |request| FromPill::Send {
            request,
            to,
            parcel,
        })
    }

    fn go_to_day(&mut self, day: Date) {
        self.month = day;
        self.selected_day = day;
        self.open_event_key = None;
        self.shows_shortcuts = false;
        self.focus_id = None;
        self.form = None;
        self.is_confirming_delete = false;
        self.message_key = None;
    }

    /// Goes some months forward or back. In the current month, today is chosen, and in others the first day.
    fn change_month(&mut self, months: i64) {
        let first_day = self.month.first_of_month().saturating_add(months.months());
        let is_current_month = first_day == self.today.first_of_month();
        self.go_to_day(if is_current_month { self.today } else { first_day });
    }

    fn run_action(
        &mut self,
        bar: &Bar,
        place: Place,
        action: &str,
        value: Option<ElementValue>,
    ) -> io::Result<()> {
        let (action_name, argument) = action.split_once(':').unwrap_or((action, ""));
        let read_day = || argument.parse::<Date>().ok();
        self.announces_month = matches!(action_name, "wheel" | "month" | "today");
        match (action_name, value) {
            ("wheel", Some(ElementValue::Number(steps))) => self.change_month(-steps as i64),
            ("month", _) => self.change_month(argument.parse().unwrap_or_default()),
            ("today", _) => self.go_to_day(self.today),
            ("day" | "show", _) if let Some(day) = read_day() => {
                self.go_to_day(day);
                self.page = Page::Day;
                self.open_days(bar, place, day, day)?;
            }
            ("week", _) if let Some(first_day) = read_day() => {
                self.go_to_day(first_day);
                self.page = Page::Week;
                self.open_days(bar, place, first_day, first_day.saturating_add(6.days()))?;
            }
            ("day", _) => self.page = Page::Day,
            ("week", _) => self.page = Page::Week,
            ("arrow", Some(ElementValue::Text(direction))) => self.move_selection(&direction),
            ("event", _) => {
                (self.form, self.is_confirming_delete, self.message_key) = (None, false, None);
                self.focus_id = Some(action.into());
                // The action also has the day of the row that was clicked, such as "2026-12-17:…". It is only
                // there to make the id of each row unique.
                self.open_event_key = argument.split_once(':').map(|(_, key)| key.into());
                if let Some(location) = self.open_event().map(|event| event.location.clone()) {
                    self.places.end_retry_pause(&location);
                }
                self.show_and_focus(bar, place)?;
            }
            ("back", _) => {
                self.open_event_key = None;
                self.shows_shortcuts = false;
                self.message_key = None;
                self.show_and_focus(bar, place)?;
            }
            ("new", _) => self.open_new_event_form(bar, place)?,
            ("edit", _) => self.open_edit_form(bar, place, self.open_event_key.clone())?,
            ("delete", _) => self.ask_to_confirm_delete(bar, place, self.open_event_key.clone())?,
            ("unconfirm", _) => {
                self.is_confirming_delete = false;
                self.show_and_focus(bar, place)?;
            }
            ("confirm", _) => {
                let uid = self.open_event().map(|event| event.uid.clone());
                if let Some(uid) = uid.filter(|_| self.ongoing_change.is_none()) {
                    self.start_change(place, ChangeKind::Deleting, Change::Delete(uid), EventData::default());
                }
            }
            ("cancel", _) => {
                self.form = None;
                self.message_key = None;
                self.show_and_focus(bar, place)?;
            }
            ("title", Some(ElementValue::Text(text))) => {
                if !text.trim().is_empty() {
                    self.message_key.take_if(|key| *key == TITLE_NEEDED_KEY);
                }
                _ = self.form.as_mut().map(|form| form.title = text);
            }
            ("location", Some(ElementValue::Text(text))) => {
                _ = self.form.as_mut().map(|form| form.location = text)
            }
            ("allDay", _) => _ = self.form.as_mut().map(|form| form.all_day = !form.all_day),
            ("start", Some(ElementValue::Number(minutes))) => {
                _ = self.form.as_mut().map(|form| form.move_start(minutes as u16))
            }
            ("end", Some(ElementValue::Number(minutes))) => {
                _ = self.form.as_mut().map(|form| form.end = minutes as u16)
            }
            ("calendar", _) => _ = self.form.as_mut().map(|form| form.calendar = argument.into()),
            ("save", _) => self.save_form(bar, place)?,
            ("send", _) => {
                let (item, receiver_id) = argument.split_once(':').unwrap_or_default();
                self.send_to_receiver(bar, item, receiver_id)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn open_event(&self) -> Option<&Event> {
        self.agenda
            .events()
            .iter()
            .find(|event| self.open_event_key.as_ref() == Some(&view::event_key(event)))
    }

    fn t(&self, key: &str) -> String {
        self.texts.t(key, &[])
    }

    /// Returns the calendar for new events. It is `"defaultCalendar"`, or else the first one that can be
    /// changed.
    fn default_calendar<'a>(&self, calendars: &'a [Calendar]) -> Option<&'a Calendar> {
        let wanted_name = text_setting(self.settings(), "defaultCalendar");
        let mut writable_calendars = calendars.iter().filter(|calendar| !calendar.read_only);
        writable_calendars
            .clone()
            .find(|calendar| calendar.name == wanted_name)
            .or_else(|| writable_calendars.next())
    }

    /// Handles an answer from another pill, about the weather or when to leave.
    fn handle_answer(&mut self, request: u64, receiver: Option<Receiver>, answer: &Json, is_last: bool) {
        match self.pending_requests.get(&request) {
            Some(PendingRequest::Weather) => {
                if let Some(days) = answer["days"].as_array() {
                    self.weather.clone_from(days);
                }
            }
            Some(PendingRequest::LeaveBy) if self.event_extras.leave_by_request == Some(request) => {
                let receiver_name = receiver.map(|receiver| receiver.label).unwrap_or_default();
                self.event_extras.travel_options.extend(view::read_travel_options(
                    answer,
                    &receiver_name,
                    now(),
                ));
                self.event_extras.travel_options.sort_by_key(|option| -option.leaves_at);
                self.event_extras.travel_options.truncate(3);
                self.event_extras.has_all_answers = is_last;
            }
            _ => {}
        }
        if is_last {
            self.pending_requests.remove(&request);
        }
    }

    /// Deletes an event that another pill has sent and now withdraws.
    fn withdraw_event(&mut self, id: &str) {
        let Some(event) = self.received_events.get(id).cloned() else { return };
        self.received_events.set(id, None);
        let calendars_folder = calendars_folder(self.settings());
        self.event_work.start(move || {
            _ = change::make_change(&calendars_folder, &Change::Delete(event.uid), &EventData::default());
            WorkResult::Withdrawn
        });
    }

    /// Adds an event from another pill to the calendar, without asking the user. If the same id comes again,
    /// the event replaces the one before. The pill gets its answer when the event is saved. Returns false if
    /// it isn't an event or if there is no calendar for it.
    fn add_received_event(&mut self, request: u64, id: &str, parcel: &Parcel) -> bool {
        let event = (parcel.kind == EVENT_TYPE)
            .then(|| ostrobar_pill::CalendarEvent::from_ical(&parcel.data))
            .flatten();
        let calendars_folder = calendars_folder(self.settings());
        let calendars = calendars::read_calendars(&calendars_folder);
        let (Some(event), Some(calendar)) = (event, self.default_calendar(&calendars)) else { return false };
        let previous_uid = self.received_events.get(id).map(|event| event.uid.clone());
        self.received_events.set(id, Some(ReceivedEvent { uid: event.uid.clone(), end: event.end }));
        let event_data = share::event_data_from_event(&event, self.t("no_title"));
        let (id, uid) = (id.to_owned(), event.uid.clone());
        let change = Change::Add(calendar.folder.clone(), Some(event.uid));
        self.event_work.start(move || {
            if let Some(previous_uid) = previous_uid {
                _ = change::make_change(
                    &calendars_folder,
                    &Change::Delete(previous_uid),
                    &EventData::default(),
                );
            }
            let outcome = change::make_change(&calendars_folder, &change, &event_data);
            WorkResult::Received { request, id, uid, outcome }
        });
        true
    }

    /// Opens the form for a new event on the chosen day, in the calendar for new events.
    fn open_new_event_form(&mut self, bar: &Bar, place: Place) -> io::Result<()> {
        let Some(calendar) = self.default_calendar(&self.calendars).map(|calendar| calendar.name.clone())
        else {
            return Ok(());
        };
        // Today, a new event starts at the next full hour. On other days, it starts at 9.
        let hour = if self.selected_day == self.today { (minutes_of_day(now()) / 60 + 1).min(23) } else { 9 };
        self.open_event_key = None;
        self.shows_shortcuts = false;
        self.open_form(EditForm::new(None, calendar, hour * 60), bar, place)
    }

    /// Opens the form with this event filled in. If the event can't be changed, the card says why.
    fn open_edit_form(&mut self, bar: &Bar, place: Place, event_key: Option<String>) -> io::Result<()> {
        self.open_event_key = event_key;
        let Some(event) = self.open_event().cloned() else { return Ok(()) };
        self.message_key = view::why_not_editable(&event, &self.calendars);
        if self.message_key.is_some() {
            return self.show_and_focus(bar, place);
        }
        let mut form = EditForm::new(Some(event.uid.clone()), event.calendar.clone(), 9 * 60);
        form.title.clone_from(&event.title);
        form.location.clone_from(&event.location);
        form.initial_texts = (event.title.clone(), event.location.clone());
        form.all_day = event.times.is_none();
        if let Some((start, end)) = event.times {
            (form.start, form.end) = (start, end);
        }
        (self.month, self.selected_day) = (event.first_day, event.first_day);
        self.open_form(form, bar, place)
    }

    fn open_form(&mut self, form: EditForm, bar: &Bar, place: Place) -> io::Result<()> {
        self.form_count += 1;
        self.form = Some(EditForm { form_number: self.form_count, ..form });
        self.is_confirming_delete = false;
        self.message_key = None;
        self.show_and_focus(bar, place)
    }

    /// Opens the event and asks the user to confirm that it should be deleted.
    fn ask_to_confirm_delete(
        &mut self,
        bar: &Bar,
        place: Place,
        event_key: Option<String>,
    ) -> io::Result<()> {
        self.open_event_key = event_key;
        let Some(event) = self.open_event() else { return Ok(()) };
        self.message_key = view::why_not_editable(event, &self.calendars);
        self.is_confirming_delete = self.message_key.is_none();
        self.form = None;
        self.show_and_focus(bar, place)
    }

    fn save_form(&mut self, bar: &Bar, place: Place) -> io::Result<()> {
        let Some(form) = self.form.as_ref().filter(|_| self.ongoing_change.is_none()) else { return Ok(()) };
        if form.title.trim().is_empty() {
            // The card already shows it if the user tries again, so then it is only said again.
            if self.message_key.replace(TITLE_NEEDED_KEY) == Some(TITLE_NEEDED_KEY) {
                return bar.send(&FromPill::Announce { place, text: self.t(TITLE_NEEDED_KEY) });
            }
            // If the keyboard focus moved now, a screen reader would stop saying this.
            return self.send_views(bar);
        }
        let event_data = EventData {
            title: form.title.clone(),
            day: self.selected_day,
            times: (!form.all_day).then_some((form.start, form.end)),
            location: form.location.clone(),
            alarm: None,
        };
        let change = match &form.uid {
            Some(uid) => Change::Edit(uid.clone()),
            None => {
                let calendar = self
                    .calendars
                    .iter()
                    .find(|calendar| calendar.name == form.calendar && !calendar.read_only);
                let Some(calendar) = calendar else {
                    self.message_key = Some("couldn_t_save_the_event");
                    return self.send_views(bar);
                };
                Change::Add(calendar.folder.clone(), None)
            }
        };
        self.start_change(place, ChangeKind::Saving, change, event_data);
        Ok(())
    }

    fn start_change(&mut self, place: Place, kind: ChangeKind, change: Change, event_data: EventData) {
        self.ongoing_change = Some(kind);
        self.message_key = None;
        let calendars_folder = calendars_folder(self.settings());
        let source = self.change_source();
        self.event_work.start(move || {
            WorkResult::Changed(ChangeResult {
                result: change::make_change(&calendars_folder, &change, &event_data),
                kind,
                place,
                source,
            })
        });
    }

    fn change_source(&self) -> ChangeSource {
        ChangeSource {
            form: self.form.clone(),
            event_key: self.open_event_key.clone(),
            day: self.selected_day,
        }
    }

    /// Called when a change is done. If the card still shows what was changed, the keyboard focus goes back to the month,
    /// or the form or the event stays as it was and the card says why the change failed. If the user is doing something
    /// else, they aren't disturbed. But what couldn't be saved isn't lost.
    fn handle_change_result(&mut self, bar: &Bar, change_result: ChangeResult) -> io::Result<()> {
        let ChangeResult { result, kind, place, source } = change_result;
        self.ongoing_change = None;
        let form_number = |form: &Option<EditForm>| form.as_ref().map(|form| form.form_number);
        let has_same_form = form_number(&self.form) == form_number(&source.form);
        let is_open = !self.open_parts.is_empty();
        let is_shown = is_open && has_same_form && self.open_event_key == source.event_key;
        let is_writing_another = is_open && !has_same_form && self.form.is_some();
        let is_deleting = kind == ChangeKind::Deleting;
        if is_shown {
            self.is_confirming_delete = false;
        }
        let problem_key = match result {
            Ok(()) => {
                self.mark_outdated();
                if !is_writing_another {
                    self.message_key = Some(if is_deleting { "deleted" } else { "saved" });
                }
                if !is_shown {
                    return self.send_views(bar);
                }
                (self.form, self.open_event_key, self.focus_id) = (None, None, None);
                return self.show_and_focus(bar, place);
            }
            Err(ChangeError::RepeatingEvent) => "a_repeating_event_change_it_in",
            Err(ChangeError::NotChanged) if is_deleting => "couldn_t_delete_the_event",
            Err(ChangeError::NotChanged) => "couldn_t_save_the_event",
        };
        if is_writing_another {
            let title = source.form.map_or_else(|| self.t("calendar"), |form| form.title);
            self.notify_problem(&title, &self.t(problem_key));
            return Ok(());
        }
        if is_shown {
            self.message_key = Some(problem_key);
            // If the keyboard focus moved now, a screen reader would stop saying why it failed.
            return self.send_views(bar);
        }
        self.go_to_day(source.day);
        self.open_event_key = source.event_key;
        self.form = source.form.map(|form| {
            // The fields are created again, so they need what the user has typed in them.
            self.form_count += 1;
            let initial_texts = (form.title.clone(), form.location.clone());
            EditForm { initial_texts, form_number: self.form_count, ..form }
        });
        self.message_key = Some(problem_key);
        self.has_unseen_failure = !is_open;
        self.show_and_focus(bar, place)
    }

    fn notify_problem(&self, title: &str, text: &str) {
        // The tests must not show anything on the desktop that they run on.
        if !cfg!(test) {
            notification::show("dialog-warning", false, title, text);
        }
    }

    /// Does what a shortcut stands for. `event_key` is the open event, or else the one that the keyboard focus is
    /// on.
    fn run_shortcut(
        &mut self,
        bar: &Bar,
        place: Place,
        action: &str,
        event_key: Option<String>,
    ) -> io::Result<()> {
        match action {
            "new" => return self.open_new_event_form(bar, place),
            "edit" if event_key.is_some() => return self.open_edit_form(bar, place, event_key),
            "delete" if event_key.is_some() => return self.ask_to_confirm_delete(bar, place, event_key),
            _ => {}
        }
        self.focus_id = None;
        self.announces_month = false;
        match action {
            "keys" if self.shows_shortcuts => return self.run_action(bar, place, "back", None),
            "keys" => self.shows_shortcuts = true,
            "today" => self.go_to_day(self.today),
            "dayView" => self.page = Page::Day,
            "weekView" => self.page = Page::Week,
            "weekFirst" | "weekLast" => {
                let first_day =
                    month::first_day_of_week(self.selected_day, self.date_time_format().week_start);
                self.go_to_day(if action == "weekFirst" {
                    first_day
                } else {
                    first_day.saturating_add(6.days())
                });
                self.page = Page::Day;
            }
            "monthBefore" => self.go_to_day(self.selected_day.saturating_sub(1.month())),
            "monthAfter" => self.go_to_day(self.selected_day.saturating_add(1.month())),
            "next" | "previous" => {
                let direction = if action == "next" { 1 } else { -1 };
                match self.page {
                    Page::Day => self.change_month(direction),
                    Page::Week => self.go_to_day(self.selected_day.saturating_add((direction * 7).days())),
                }
            }
            _ => return Ok(()),
        }
        self.show_and_focus(bar, place)
    }

    /// Moves with the arrow keys: between days when a day is shown, and up and down between weeks.
    fn move_selection(&mut self, direction: &str) {
        let days = match (direction, self.page) {
            ("up", _) => -7,
            ("down", _) => 7,
            ("left", Page::Day) => -1,
            ("right", Page::Day) => 1,
            _ => return,
        };
        self.go_to_day(self.selected_day.saturating_add(days.days()));
    }

    /// Opens the full card on the days that were chosen in the peek. If they were chosen in the full card,
    /// the keyboard focus moves to their first event.
    fn open_days(&mut self, bar: &Bar, place: Place, first_day: Date, last_day: Date) -> io::Result<()> {
        if self.open_parts.get(&place) == Some(&Part::Full) {
            let mut days = first_day.series(1.day()).take_while(|day| *day <= last_day);
            self.focus_id = days.find_map(|day| Some(view::row_id(self.agenda.events_on(day).next()?, day)));
        }
        self.show_and_focus(bar, place)
    }

    /// Shows the card again after something in it has changed, so that the keyboard focus goes to the right
    /// place.
    fn show_and_focus(&mut self, bar: &Bar, place: Place) -> io::Result<()> {
        self.send_views(bar)?;
        bar.open_card(place, Part::Full)
    }

    fn send_views(&mut self, bar: &Bar) -> io::Result<()> {
        let event = self.open_event();
        let minutes = minutes_of_day(now());
        let mut views_by_place = Vec::new();
        for (instance, settings) in &self.instances {
            let view_data = view::ViewData {
                texts: &self.texts,
                date_time_format: DateTimeFormat::new(&self.surroundings, settings),
                units: Units::new(&self.surroundings, settings),
                settings,
                agenda: &self.agenda,
                read_error: self.read_error,
                colors: &self.colors,
                today: self.today,
                minutes_now: minutes,
                selected_day: self.selected_day,
                month: self.month,
                page: self.page,
                announces_month: self.announces_month,
                open_event: event,
                form: self.form.as_ref(),
                is_confirming_delete: self.is_confirming_delete,
                ongoing_change: self.ongoing_change,
                message_key: self.message_key,
                calendars: &self.calendars,
                shows_shortcuts: self.shows_shortcuts,
                focus_id: self.focus_id.as_deref(),
                shortcuts: &self.surroundings.keys,
                weather: &self.weather,
                place_state: self.open_event().and_then(|event| self.places.get(&event.location)),
                extras: (self.event_extras.event_key == self.open_event_key.clone().unwrap_or_default())
                    .then_some(view::EventExtrasData {
                        travel_options: &self.event_extras.travel_options,
                        is_searching: self.event_extras.leave_by_request.is_some()
                            && !self.event_extras.has_all_answers,
                        was_asked: self.event_extras.leave_by_request.is_some(),
                        receivers: &self.event_extras.receivers,
                        sent_to: &self.event_extras.sent_to,
                    }),
                location: self.location.as_ref(),
            };
            let views = [Part::Tab, Part::Peek, Part::Full].map(|part| (part, view_data.view(part)));
            views_by_place.push((Place::for_instance(instance.clone()), views));
        }
        views_by_place.into_iter().try_for_each(|(place, views)| self.sent_views.show(bar, &place, views))
    }
}

/// Returns the folder with the calendars. "~/" stands for the user's home folder.
pub fn calendars_folder(settings: &Settings) -> PathBuf {
    let setting = text_setting(settings, "folder");
    std::env::home_dir().map_or_else(|| setting.into(), |home| expand(setting, &home))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns a pill whose card is open.
    fn test_pill() -> (Bar, Pill) {
        let mut bar = Bar::stand_in();
        let settings = json!({ "folder": "/nonexistent" });
        let start = Start::for_test(&mut bar, "calendar", settings).expect("a start");
        let mut pill = Pill::start(&bar, start).expect("a pill");
        let folder = "/nonexistent/home".into();
        pill.calendars =
            vec![Calendar { folder, name: "Home".into(), color: "green".into(), read_only: false }];
        set_card_open(&mut pill, &bar, true);
        (bar, pill)
    }

    fn set_card_open(pill: &mut Pill, bar: &Bar, is_open: bool) {
        let place = Place::for_instance("calendar");
        let message = if is_open {
            ToPill::Opened { place, part: Part::Full, rows: 40 }
        } else {
            ToPill::Closed { place, by_tab: false }
        };
        pill.handle_message(bar, message).expect("handled");
    }

    fn use_action(pill: &mut Pill, bar: &Bar, action: &str, text: &str) {
        let value = Some(ElementValue::Text(text.into()));
        pill.run_action(bar, Place::for_instance("calendar"), action, value).expect("handled");
    }

    fn write_event(pill: &mut Pill, bar: &Bar, title: &str) {
        use_action(pill, bar, "new", "");
        use_action(pill, bar, "title", title);
    }

    /// Does what happens when the user saves the form, without changing any calendar.
    fn start_saving(pill: &mut Pill) -> ChangeSource {
        pill.ongoing_change = Some(ChangeKind::Saving);
        pill.change_source()
    }

    fn finish_saving(pill: &mut Pill, bar: &Bar, source: ChangeSource, result: Result<(), ChangeError>) {
        let place = Place::for_instance("calendar");
        let change_result = ChangeResult { result, kind: ChangeKind::Saving, place, source };
        pill.handle_change_result(bar, change_result).expect("handled");
    }

    fn written_title(pill: &Pill) -> Option<&str> {
        pill.form.as_ref().map(|form| form.title.as_str())
    }

    #[test]
    fn a_new_event_isnt_lost_when_the_one_before_has_been_saved() {
        for result in [Ok(()), Err(ChangeError::NotChanged)] {
            let (bar, mut pill) = test_pill();
            write_event(&mut pill, &bar, "Dentist");
            let source = start_saving(&mut pill);
            use_action(&mut pill, &bar, "cancel", "");
            write_event(&mut pill, &bar, "Lunch");
            finish_saving(&mut pill, &bar, source, result);
            assert_eq!((written_title(&pill), pill.message_key), (Some("Lunch"), None));
        }
    }

    #[test]
    fn the_card_shows_what_couldnt_be_saved_after_it_was_closed() {
        let (bar, mut pill) = test_pill();
        write_event(&mut pill, &bar, "Dentist");
        let source = start_saving(&mut pill);
        set_card_open(&mut pill, &bar, false);
        bar.take_sent();
        finish_saving(&mut pill, &bar, source, Err(ChangeError::NotChanged));
        let opens_card =
            |bar: &Bar| bar.take_sent().iter().any(|message| matches!(message, FromPill::Open { .. }));
        assert!(opens_card(&bar));
        set_card_open(&mut pill, &bar, true);
        assert_eq!(
            (written_title(&pill), pill.message_key),
            (Some("Dentist"), Some("couldn_t_save_the_event"))
        );
        assert_eq!(pill.form.as_ref().map(|form| form.initial_texts.0.as_str()), Some("Dentist"));

        let source = start_saving(&mut pill);
        set_card_open(&mut pill, &bar, false);
        finish_saving(&mut pill, &bar, source, Ok(()));
        assert!(!opens_card(&bar), "there is nothing to do about an event that is saved");
        set_card_open(&mut pill, &bar, true);
        assert_eq!(written_title(&pill), None);
    }

    #[test]
    fn a_change_that_is_shown_ends_in_the_card() {
        let (bar, mut pill) = test_pill();
        write_event(&mut pill, &bar, "Dentist");
        let source = start_saving(&mut pill);
        finish_saving(&mut pill, &bar, source, Err(ChangeError::NotChanged));
        assert_eq!(
            (written_title(&pill), pill.message_key),
            (Some("Dentist"), Some("couldn_t_save_the_event"))
        );
        let source = start_saving(&mut pill);
        finish_saving(&mut pill, &bar, source, Ok(()));
        assert_eq!((written_title(&pill), pill.message_key), (None, Some("saved")));
    }

    #[test]
    fn an_event_isnt_marked_as_sent_because_another_was() {
        let (bar, mut pill) = test_pill();
        pill.event_extras.event_key = "lunch".into();
        for (request, event_key) in [(1, "dentist"), (2, "lunch")] {
            let sent = PendingRequest::Sent { receiver_name: "Phone".into(), event_key: event_key.into() };
            pill.pending_requests.insert(request, sent);
            let message = ToPill::Sent { request, id: Some("1".into()), info: String::new() };
            pill.handle_message(&bar, message).expect("handled");
            assert_eq!(!pill.event_extras.sent_to.is_empty(), event_key == "lunch");
        }
    }
}
