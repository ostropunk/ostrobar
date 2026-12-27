//! A pill that shows departures from a stop, and the next one that the user can catch. They come from a
//! public transport provider, which is only asked for more when the board is running low.

mod board;
mod choices;
mod live_board;
mod provider;
mod reminder;
mod search;
mod trip;
mod view;

use board::{DepartureBoard, Destination, Goal, Journey, Stop, TripTime};
use choices::{SavedChoices, SavedStop};
use live_board::{FetchLimits, FetchNeed, GRACE_MS, LiveBoard};
use ostrobar_pill::{
    Bar, DateTimeFormat, GeoUri, Program, SentViews, Settings, Start, Texts, Work, file, first_settings, gpx,
    load_texts, notification, now, number_setting, provider::MissingProviders, run, text_setting, web,
};
use ostrobar_protocol::{
    message::{ElementValue, FromPill, Parcel, Place, Receiver, Surroundings, ToPill},
    view::Part,
};
use provider::DepartureProvider;
use reminder::{Receipt, ReminderSubject};
use search::StopSearch;
use serde_json::{Value as Json, json};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    io,
    path::PathBuf,
    process::ExitCode,
};
use trip::{SearchDirection, TimeMode, TripPlan, TripQuestion, WANTED_JOURNEYS};
use view::{Choice, Page};

/// The id that other pills send a place to, or ask a question. A place comes as "geo".
const RECEIVER_ID: &str = "departures.trip";
const LEAVE_BY_QUESTION: &str = "leave-by";
/// How many journeys to ask for when only the best one is needed.
const LEAVE_BY_JOURNEYS: usize = 3;
const EVENT_TYPE: &str = "text/calendar";
const MINUTE_MS: i64 = 60_000;

/// An answer to something that was asked for in the background.
enum WorkResult {
    /// The stop and its departures. None means that the fetch failed.
    Board(SavedStop, Option<DepartureBoard>),
    Stops(u64, Option<Vec<Stop>>),
    Trip(u64, Option<Vec<Journey>>),
    /// The answer to a question from another pill. The number is that question's request.
    LeaveBy(u64, Option<Vec<Journey>>),
}

/// What the bar has been asked, until it answers.
enum PendingRequest {
    /// Which pills can take a reminder.
    ReminderReceivers,
    /// Which pills can show a trip.
    MapReceivers,
    ReminderSent(ReminderSubject, Receiver),
    /// A trip was sent to a pill that shows trips.
    SentToMap(Receiver),
    ReminderState {
        receiver_id: String,
        id: String,
    },
}

struct Pill {
    texts: Texts,
    surroundings: Surroundings,
    /// Each entry in config.json. The pill uses the provider and the home stop of the first one.
    instances: BTreeMap<String, Settings>,
    provider: DepartureProvider,
    /// Whether the other pills have been told that this one plans trips.
    offers_trips: bool,
    missing_providers: MissingProviders,
    home_stop: Option<SavedStop>,
    choices: SavedChoices,
    file: PathBuf,
    live_board: LiveBoard,
    page: Page,
    /// The search for another stop, or for a trip's destination.
    search: StopSearch,
    trip: TripPlan,
    /// What the user is choosing a reminder for.
    reminder_subject: Option<ReminderSubject>,
    /// The pills that can take a reminder.
    reminder_receivers: Vec<Receiver>,
    /// Which choices are unfolded above the board.
    unfolded_choice: Option<Choice>,
    /// The action of the button that gets the keyboard focus back on this page. It is a bell, or what was
    /// last folded or unfolded.
    focus_action: Option<String>,
    /// The id of the pill that can show a trip on a map.
    map_receiver: Option<Receiver>,
    last_request: u64,
    pending_requests: HashMap<u64, PendingRequest>,
    work: Work<WorkResult>,
    is_visible: bool,
    is_user_away: bool,
    open_places: HashSet<Place>,
    /// When the first of the open cards was opened. Departures that have left since then stay on the card.
    opened_at: Option<i64>,
    sent_views: SentViews,
}

fn main() -> ExitCode {
    run::<Pill>()
}

/// Returns the provider that an entry uses.
fn provider_of(settings: &Settings) -> DepartureProvider {
    DepartureProvider::from_id(text_setting(settings, "provider"))
}

impl Program for Pill {
    fn start(
        bar: &Bar,
        Start { instances, surroundings, state_folder: folder, waker }: Start,
    ) -> io::Result<Self> {
        let file = folder.join("departures.json");
        let mut pill = Self {
            texts: load_texts(&surroundings),
            surroundings,
            provider: provider_of(first_settings(&instances)),
            offers_trips: false,
            missing_providers: MissingProviders::default(),
            instances,
            home_stop: None,
            choices: SavedChoices::read(&file),
            file,
            live_board: LiveBoard::default(),
            page: Page::Board,
            search: StopSearch::default(),
            trip: TripPlan::default(),
            reminder_subject: None,
            reminder_receivers: Vec::new(),
            unfolded_choice: None,
            focus_action: None,
            map_receiver: None,
            last_request: 0,
            pending_requests: HashMap::new(),
            work: Work::new(waker),
            is_visible: false,
            is_user_away: false,
            open_places: HashSet::new(),
            opened_at: None,
            sent_views: SentViews::default(),
        };
        pill.apply_settings();
        pill.send_hello(bar)?;
        Ok(pill)
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.instances = instances;
                self.sent_views.retain_instances(&self.instances);
                self.apply_settings();
            }
            ToPill::Surroundings { surroundings } => {
                if surroundings.language != self.surroundings.language {
                    self.texts = load_texts(&surroundings);
                    self.send_hello(bar)?;
                }
                self.surroundings = surroundings;
            }
            ToPill::Visible { visible, user_away } => {
                (self.is_visible, self.is_user_away) = (visible, user_away);
            }
            ToPill::Opened { place, .. } => {
                self.open_places.insert(place);
                self.opened_at.get_or_insert(now());
                self.send_request(bar, PendingRequest::MapReceivers, |request| FromPill::Receivers {
                    request,
                    kind: gpx::MIME_TYPE.into(),
                })?;
                self.ask_reminder_states(bar)?;
                self.fetch_board_if_older(|limits| limits.max_age_when_opened_ms);
                if self.page == Page::Trip {
                    self.trip.renew_if_old(now());
                }
            }
            ToPill::Closed { place, .. } => {
                self.open_places.remove(&place);
                self.reminder_subject = None;
                (self.unfolded_choice, self.focus_action) = (None, None);
                if self.open_places.is_empty() {
                    self.opened_at = None;
                    self.live_board.tidy_after_close();
                }
                if self.open_places.is_empty() && self.page == Page::Stop {
                    self.go_to_page(Page::Board);
                }
            }
            ToPill::Parcel { request, parcel, .. } => {
                self.plan_trip_to_received_place(bar, request, &parcel)?
            }
            ToPill::Question { request, question, data, .. } => {
                self.answer_question(bar, request, &question, &data)?
            }
            ToPill::Receivers { request, receivers } => match self.pending_requests.remove(&request) {
                Some(PendingRequest::ReminderReceivers) => self.reminder_receivers = receivers,
                Some(PendingRequest::MapReceivers) => {
                    self.map_receiver = receivers.into_iter().find(|receiver| receiver.shows);
                }
                _ => {}
            },
            ToPill::Sent { request, id, .. } => match (self.pending_requests.remove(&request), id) {
                (Some(PendingRequest::ReminderSent(subject, receiver)), Some(id)) => {
                    let receipt = Receipt { to: receiver.id, id, icon: receiver.icon, over: false };
                    self.change_choices(|choices| choices.reminders.add_receipt(&subject, receipt));
                }
                (
                    Some(PendingRequest::ReminderSent(_, receiver) | PendingRequest::SentToMap(receiver)),
                    None,
                ) => {
                    self.notify_not_sent(&receiver.label);
                }
                _ => {}
            },
            ToPill::State { request, state } => {
                if let Some(PendingRequest::ReminderState { receiver_id, id }) =
                    self.pending_requests.remove(&request)
                {
                    self.change_choices(|choices| {
                        choices.reminders.set_receipt_state(&receiver_id, &id, state)
                    });
                }
            }
            ToPill::ForgetUser => self.change_choices(|choices| choices.recent.clear()),
            ToPill::Action { place, action, value } => self.run_action(bar, place, &action, value)?,
            ToPill::Call { request, command, .. } => {
                let is_known = match command.as_str() {
                    "toggle" => {
                        bar.toggle_card(self.open_places.iter().next(), self.instances.keys().next())?;
                        true
                    }
                    "refresh" => {
                        self.fetch_board();
                        true
                    }
                    _ => false,
                };
                bar.reply(request, is_known, "")?;
            }
            _ => {}
        }
        Ok(())
    }

    /// Runs after everything that happens. It takes in the answers that have arrived, asks for what is due,
    /// and shows the result.
    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        let now = now();
        self.update_provider(bar)?;
        while let Some(result) = self.work.take_result() {
            match result {
                // An answer for a stop that the board is no longer at is ignored.
                WorkResult::Board(stop, board)
                    if self.current_stop().is_some_and(|current_stop| current_stop.is_same_stop(&stop)) =>
                {
                    let name =
                        board.as_ref().map(|board| board.stop_name.clone()).filter(|name| !name.is_empty());
                    self.live_board.handle_board(board, !self.open_places.is_empty(), now);
                    if let Some(name) = name {
                        self.change_choices(|choices| _ = choices.stop.as_mut().map(|stop| stop.name = name));
                    }
                }
                WorkResult::Stops(search_number, stops) => self.search.handle_result(search_number, stops),
                WorkResult::LeaveBy(request, journeys) => {
                    let answer = self.leave_by_answer(journeys);
                    bar.send(&FromPill::Answer { request, answer })?;
                }
                WorkResult::Trip(question_number, journeys) => {
                    if let Some(next_question) = self.trip.handle_result(question_number, journeys, now) {
                        self.fetch_trip(next_question, now);
                    }
                }
                WorkResult::Board(..) => {}
            }
        }
        self.show_due_reminders(now);
        if self.next_board_fetch_at(now).is_some_and(|due| due <= now) {
            self.fetch_board();
        }
        if let Some((search_number, name)) = self.search.take_due_search(now) {
            let provider = self.provider;
            self.work.start(move || WorkResult::Stops(search_number, provider::fetch_stops(provider, &name)));
        }
        if self.current_stop().is_some()
            && let Some(question) = self.trip.take_due_question(now)
        {
            self.fetch_trip(question, now);
        }
        self.send_views(bar, now)
    }

    fn next_wake(&self) -> Option<i64> {
        let now = now();
        let next_change_at =
            self.instances.values().next().filter(|_| self.is_visible).and_then(|settings| {
                self.view_data(settings, now).next_change_at(!self.open_places.is_empty())
            });
        [
            self.next_board_fetch_at(now),
            next_change_at,
            self.search.due_at,
            // Without a stop to start from, the trip waits until the user has chosen one.
            self.trip.due_at.filter(|_| self.current_stop().is_some()),
            self.choices.reminders.next_due_at(self.walk_ms()),
        ]
        .into_iter()
        .flatten()
        .min()
    }
}

impl Pill {
    /// Tells the user that a receiver didn't accept what was sent to it.
    fn notify_not_sent(&self, receiver_label: &str) {
        let title = self.texts.t("it_wasn_t_sent", &[("receiver", receiver_label.into())]);
        notification::show("dialog-warning", false, &title, "");
    }

    fn send_hello(&mut self, bar: &Bar) -> io::Result<()> {
        let receiver = Receiver {
            id: RECEIVER_ID.into(),
            types: vec!["geo".into()],
            questions: vec![LEAVE_BY_QUESTION.into()],
            label: self.texts.t("plan_a_trip", &[]),
            icon: "tram".into(),
            shows: true,
        };
        self.offers_trips = self.provider.plans_trips();
        bar.send_hello(&["toggle", "refresh"], if self.offers_trips { vec![receiver] } else { Vec::new() })
    }

    /// Follows what the user does with their own provider, which can come, go and change at any time.
    fn update_provider(&mut self, bar: &Bar) -> io::Result<()> {
        self.provider = provider_of(self.settings());
        let instance = self.instances.keys().next().filter(|_| self.provider.is_missing());
        let problem = instance.map(|instance| {
            let values = [("provider_name", self.provider.id().into())];
            (instance.clone(), self.texts.t("no_such_provider", &values))
        });
        self.missing_providers.report(bar, problem.into_iter().collect())?;
        if self.provider.plans_trips() != self.offers_trips {
            self.send_hello(bar)?;
        }
        if !self.provider.plans_trips() && self.page == Page::Trip {
            self.page = Page::Board;
        }
        Ok(())
    }

    fn settings(&self) -> &Settings {
        first_settings(&self.instances)
    }

    /// Takes in the settings, where the provider, the home stop and the walk may have changed.
    fn apply_settings(&mut self) {
        let provider = provider_of(self.settings());
        if provider.id() != self.provider.id() {
            self.provider = provider;
            self.trip.clear();
            self.reset_board();
        }
        self.home_stop =
            self.settings().get("stop").and_then(|setting| SavedStop::from_setting(setting, provider));
        let walk_minutes = number_setting(self.settings(), "walkMinutes", 0..=choices::MAX_WALK_MINUTES);
        let home_stop = self.home_stop.clone();
        self.change_choices(|choices| _ = choices.apply_settings(home_stop, walk_minutes));
    }

    /// Clears what belongs to the old stop or provider, and looks up the trip again.
    fn reset_board(&mut self) {
        self.live_board = LiveBoard::default();
        self.search.clear();
        if self.page == Page::Stop {
            self.page = Page::Board;
        }
        self.trip.search_again(now());
    }

    /// Returns the stop that the board is at. A stop from another provider doesn't count, because its id
    /// means nothing to this one.
    fn current_stop(&self) -> Option<&SavedStop> {
        self.choices.stop.as_ref().filter(|stop| stop.provider == self.provider.id())
    }

    /// Changes something that is saved, and saves it.
    fn change_choices(&mut self, change: impl FnOnce(&mut SavedChoices)) {
        let before = self.choices.clone();
        change(&mut self.choices);
        if self.choices != before {
            file::save(&self.file, &self.choices);
        }
        let stop_key = |choices: &SavedChoices| {
            choices.stop.as_ref().map(|stop| (stop.provider.clone(), stop.id.clone()))
        };
        if stop_key(&self.choices) != stop_key(&before) {
            self.reset_board();
        }
    }

    fn fetch_need(&self) -> FetchNeed {
        if self.choices.reminders.has_waiting(self.walk_ms(), now()) {
            FetchNeed::Reminder
        } else if self.is_visible && !self.is_user_away {
            FetchNeed::Visible
        } else {
            FetchNeed::Nobody
        }
    }

    /// The walk to the stop, in milliseconds.
    fn walk_ms(&self) -> i64 {
        self.choices.walk_minutes * MINUTE_MS
    }

    fn next_board_fetch_at(&self, now: i64) -> Option<i64> {
        self.current_stop()?;
        self.live_board.next_fetch_at(
            self.fetch_need(),
            FetchLimits::new(self.settings()),
            self.provider.fetch_intervals(),
            now,
        )
    }

    /// Fetches the board now.
    fn fetch_board(&mut self) {
        let Some(stop) = self.current_stop().cloned() else { return };
        if self.live_board.start_fetch(now()) {
            let provider = self.provider;
            self.work.start(move || {
                let board = provider::fetch_board(provider, &stop.id);
                WorkResult::Board(stop, board)
            });
        }
    }

    fn fetch_board_if_older(&mut self, max_age_ms: impl Fn(FetchLimits) -> i64) {
        if self.live_board.is_older(max_age_ms(FetchLimits::new(self.settings())), now()) {
            self.fetch_board();
        }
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

    /// Asks the other pills what has become of the reminders that were sent to them.
    fn ask_reminder_states(&mut self, bar: &Bar) -> io::Result<()> {
        let receipts = self.choices.reminders.as_slice().iter().flat_map(|reminder| &reminder.receipts);
        let sent_ids: Vec<_> = receipts.map(|receipt| (receipt.to.clone(), receipt.id.clone())).collect();
        for (to, id) in sent_ids {
            let pending_request = PendingRequest::ReminderState { receiver_id: to.clone(), id: id.clone() };
            self.send_request(bar, pending_request, |request| FromPill::State { request, to, id })?;
        }
        Ok(())
    }

    /// Plans a trip to a place that another pill has sent. If no stop has been chosen, the trip waits for
    /// one.
    fn plan_trip_to_received_place(&mut self, bar: &Bar, request: u64, parcel: &Parcel) -> io::Result<()> {
        let Some(address) = GeoUri::parse(&parcel.data).filter(|_| self.provider.plans_trips()) else {
            return bar.send(&FromPill::Receipt { request, info: None, reason: String::new() });
        };
        let name = [address.name, parcel.label.clone()].into_iter().find(|name| !name.is_empty());
        let destination_name = name.unwrap_or_else(|| self.texts.t("the_place", &[]));
        self.go_to_page(Page::Trip);
        self.plan_trip(Destination {
            name: destination_name,
            goal: Goal::Place { lat: address.lat, lon: address.lon },
        });
        bar.send(&FromPill::Receipt { request, info: Some(String::new()), reason: String::new() })?;
        let instance = self.instances.keys().next().cloned().unwrap_or_default();
        self.show_and_focus(bar, Place::for_instance(instance))
    }

    fn fetch_more_trips(&mut self, direction: SearchDirection) {
        let now = now();
        if let Some(question) = self.trip.ask_for_more(direction, now) {
            self.fetch_trip(question, now);
        }
    }

    /// Asks the provider for journeys from the stop that the board is at.
    fn fetch_trip(&mut self, question: TripQuestion, now: i64) {
        let TripQuestion { number, destination, trip_time } = question;
        let Some(start_id) = self.current_stop().map(|stop| stop.planner_id.clone()) else {
            self.trip.handle_result(number, None, now);
            return;
        };
        let provider = self.provider;
        self.work.start(move || {
            let journeys =
                provider::fetch_journeys(provider, &start_id, &destination, trip_time, WANTED_JOURNEYS, now);
            WorkResult::Trip(number, journeys)
        });
    }

    /// Answers the question "leave-by": when to leave to be at a place in time with public transport. It
    /// isn't answered while the board is at another stop than the home stop, because that isn't where the
    /// user starts.
    fn answer_question(&mut self, bar: &Bar, request: u64, question: &str, data: &Json) -> io::Result<()> {
        let address = data["to"].as_str().and_then(GeoUri::parse);
        let arrives_at = data["arrive"].as_i64().filter(|time| *time > now());
        let allows_transit =
            data["modes"].as_array().is_some_and(|modes| modes.iter().any(|mode| mode == "transit"));
        let start_stop = self
            .current_stop()
            .filter(|stop| self.home_stop.as_ref().is_none_or(|home_stop| home_stop.is_same_stop(stop)));
        let (Some(address), Some(arrives_at), Some(start_stop)) = (address, arrives_at, start_stop) else {
            return bar.send(&FromPill::Answer { request, answer: Json::Null });
        };
        if question != LEAVE_BY_QUESTION || !allows_transit {
            return bar.send(&FromPill::Answer { request, answer: Json::Null });
        }
        let (start_id, provider) = (start_stop.planner_id.clone(), self.provider);
        let destination =
            Destination { name: address.name, goal: Goal::Place { lat: address.lat, lon: address.lon } };
        let trip_time = Some(TripTime { wanted_time: arrives_at, is_arrival: true });
        self.work.start(move || {
            WorkResult::LeaveBy(
                request,
                provider::fetch_journeys(
                    provider,
                    &start_id,
                    &destination,
                    trip_time,
                    LEAVE_BY_JOURNEYS,
                    now(),
                ),
            )
        });
        Ok(())
    }

    /// Makes the answer to "leave-by". It is null if the provider didn't answer, and an empty list if no trip
    /// arrives in time.
    fn leave_by_answer(&self, journeys: Option<Vec<Journey>>) -> Json {
        let Some(journeys) = journeys else { return Json::Null };
        let stop = self.current_stop().map_or("", |stop| stop.name.as_str());
        let describe_journey = |journey: &Journey| {
            let leaves_at = journey.departs_at - self.walk_ms();
            json!({
                "mode": "transit",
                "leave": leaves_at,
                "arrive": journey.arrives_at,
                "label": self.texts.t("from", &[("stop", stop.into())]),
            })
        };
        journeys.iter().filter(|journey| journey.is_best).map(describe_journey).collect()
    }

    /// Handles a click on 🔔. If there is a reminder, it is removed, also from the pills that have it.
    /// Otherwise the user gets to choose a reminder.
    fn toggle_reminder(&mut self, bar: &Bar, place: Place, key: &str) -> io::Result<()> {
        self.focus_action = Some(format!("bell:{key}"));
        let mut removed_reminder = None;
        self.change_choices(|choices| removed_reminder = choices.reminders.remove(key));
        if let Some(reminder) = removed_reminder {
            self.reminder_subject = None;
            for receipt in reminder.receipts.into_iter().filter(|receipt| !receipt.over) {
                bar.send(&FromPill::Withdraw { to: receipt.to, id: receipt.id })?;
            }
            return Ok(());
        }
        if self.reminder_subject.take().is_some_and(|subject| subject.key == key) {
            return Ok(());
        }
        let now = now();
        let view_data = self.view_data(self.settings(), now);
        let departures =
            self.live_board.departures().iter().map(|departure| view_data.departure_subject(departure));
        let journeys = self.trip.journeys_since(now).map(|journey| view_data.journey_subject(journey));
        let subject = departures.chain(journeys).find(|subject| subject.key == key);
        self.reminder_subject = subject;
        self.send_request(bar, PendingRequest::ReminderReceivers, |request| FromPill::Receivers {
            request,
            kind: EVENT_TYPE.into(),
        })?;
        self.show_and_focus(bar, place)
    }

    fn send_reminder(&mut self, bar: &Bar, receiver_id: &str) -> io::Result<()> {
        let receiver = self.reminder_receivers.iter().find(|receiver| receiver.id == receiver_id).cloned();
        let (Some(subject), Some(receiver)) = (self.reminder_subject.clone(), receiver) else {
            return Ok(());
        };
        let time = DateTimeFormat::new(&self.surroundings, self.settings()).time(subject.departs_at);
        let parcel = subject.to_parcel(&time, self.walk_ms(), now());
        let to = receiver.id.clone();
        self.send_request(bar, PendingRequest::ReminderSent(subject, receiver), |request| FromPill::Send {
            request,
            to,
            parcel,
        })
    }

    /// Sends the journey that leaves at `departs_at` to the pill that shows trips.
    fn send_journey_to_map(&mut self, bar: &Bar, departs_at: i64) -> io::Result<()> {
        let now = now();
        let journey = self.trip.journeys_since(now).find(|journey| journey.departs_at == departs_at);
        let (Some(journey), Some(receiver)) = (journey, self.map_receiver.clone()) else { return Ok(()) };
        let label = self.view_data(self.settings(), now).journey_subject(journey).label;
        let leg_modes: Vec<_> = journey.legs.iter().map(board::Leg::mode_for_other_pills).collect();
        let legs = journey.legs.iter().zip(&leg_modes).map(|(leg, mode)| gpx::Leg {
            line: &leg.line.name,
            kind: mode,
            from: &leg.from,
            to: &leg.to,
            start: Some(leg.departs_at),
            end: Some(leg.arrives_at),
            points: &leg.shape,
        });
        let data = gpx::to_xml(&label, &legs.collect::<Vec<_>>());
        let parcel = Parcel { kind: gpx::MIME_TYPE.into(), data, label, key: None };
        let to = receiver.id.clone();
        self.send_request(bar, PendingRequest::SentToMap(receiver), |request| FromPill::Send {
            request,
            to,
            parcel,
        })
    }

    /// Updates the reminders with the latest delays, and shows a notification for those whose time has come.
    fn show_due_reminders(&mut self, now: i64) {
        let walk_ms = self.walk_ms();
        let departure_times: Vec<_> = self
            .live_board
            .departures()
            .iter()
            .map(|departure| (departure.key(), departure.expected))
            .collect();
        let mut due_reminders = Vec::new();
        self.change_choices(|choices| {
            departure_times
                .iter()
                .for_each(|(key, departs_at)| choices.reminders.update_departure_time(key, *departs_at));
            due_reminders = choices.reminders.take_due(walk_ms, now);
        });
        // If the departure left while the computer was asleep, a reminder is of no use.
        for reminder in due_reminders.into_iter().filter(|reminder| reminder.depart > now - GRACE_MS) {
            let time = DateTimeFormat::new(&self.surroundings, self.settings()).time(reminder.depart);
            let values = [("label", reminder.label.as_str().into()), ("time", time.into())];
            let mut text = self.texts.t("leaves", &values);
            let minutes_left = board::ms_to_minutes(reminder.depart - now);
            if minutes_left > 0 {
                text = format!(
                    "{text} {}",
                    self.texts.t("in_min", &[("left", minutes_left.to_string().into())])
                );
            }
            notification::show("mark-location-symbolic", true, &self.texts.t("time_to_go", &[]), &text);
        }
    }

    /// Shows or hides all lines of one kind, such as buses.
    fn toggle_mode(&mut self, name: &str) {
        let mode = self
            .live_board
            .departures()
            .iter()
            .map(|departure| departure.line.mode)
            .find(|mode| mode.name() == Some(name));
        if let Some(mode) = mode {
            self.change_choices(|choices| choices.toggle_mode(mode));
            self.fetch_for_chosen_lines();
        }
    }

    fn run_action(
        &mut self,
        bar: &Bar,
        place: Place,
        action: &str,
        value: Option<ElementValue>,
    ) -> io::Result<()> {
        let (action_name, argument) = action.split_once(':').unwrap_or((action, ""));
        match (action_name, value) {
            ("refresh", _) => self.fetch_board(),
            // Esc sends this without a choice, which folds the open one.
            ("fold", _) => {
                let choice = Choice::ALL.into_iter().find(|choice| choice.name() == argument);
                let next_choice = choice.filter(|_| self.unfolded_choice != choice);
                self.focus_action = self.unfolded_choice.or(next_choice).map(Choice::action);
                self.unfolded_choice = next_choice;
                if next_choice.is_none() {
                    self.show_and_focus(bar, place)?;
                }
            }
            ("walk", Some(ElementValue::Number(steps))) => {
                self.change_choices(|choices| choices.change_walk_by(steps as i64))
            }
            ("walk", _) => {
                self.change_choices(|choices| choices.change_walk_by(argument.parse().unwrap_or_default()))
            }
            ("lines", _) => self.change_choices(SavedChoices::choose_all_lines),
            ("transportMode", _) => self.toggle_mode(argument),
            ("line", _) => {
                let departures = self.live_board.departures().to_vec();
                self.change_choices(|choices| choices.toggle_line(argument, &departures));
                self.fetch_for_chosen_lines();
            }
            ("direction", _) => {
                let direction = argument.parse().unwrap_or_default();
                self.change_choices(|choices| choices.direction = direction);
                self.focus_action = self.unfolded_choice.take().map(Choice::action);
                self.show_and_focus(bar, place)?;
            }
            ("bell", _) => self.toggle_reminder(bar, place, argument)?,
            ("notify", _) => {
                if let Some(subject) = self.reminder_subject.take() {
                    self.change_choices(|choices| choices.reminders.remind_by_notification(&subject));
                }
            }
            // Esc was pressed while the user was choosing a reminder. The keyboard focus goes back to the
            // bell.
            ("unchoose", _) => {
                self.reminder_subject = None;
                self.show_and_focus(bar, place)?;
            }
            ("send", _) => self.send_reminder(bar, argument)?,
            ("map", _) => self.send_journey_to_map(bar, argument.parse().unwrap_or_default())?,
            ("setHome", _) => self.save_home_stop(bar, place.instance)?,
            ("find", _) => {
                self.go_to_page(if self.page == Page::Stop { Page::Board } else { Page::Stop });
                self.show_and_focus(bar, place)?;
            }
            ("page", _) => {
                self.go_to_page(if argument == "trip" { Page::Trip } else { Page::Board });
                self.trip.renew_if_old(now());
            }
            ("timeMode", _) => {
                let mode = match argument {
                    "leave" => TimeMode::Leave,
                    "arrive" => TimeMode::Arrive,
                    _ => TimeMode::Now,
                };
                self.trip.set_time_mode(mode, now());
            }
            ("earlier", _) => self.fetch_more_trips(SearchDirection::Earlier),
            ("later", _) => self.fetch_more_trips(SearchDirection::Later),
            ("day", _) => {
                self.trip.is_tomorrow = !self.trip.is_tomorrow;
                self.trip.search_again(now());
            }
            ("time", Some(ElementValue::Number(minutes))) => {
                self.trip.time_minutes = minutes as u16;
                self.trip.search_again(now());
            }
            ("recent", _) => {
                let destination =
                    argument.parse().ok().and_then(|i: usize| self.choices.recent.get(i)).cloned();
                if let Some(destination) = destination {
                    self.plan_trip(destination);
                }
            }
            ("typed", Some(ElementValue::Text(text))) => self.search.update_text(&text, now()),
            // Enter was pressed in the search field. This picks the first result.
            ("search", _) => self.choose_stop(bar, place, 0)?,
            ("stop", _) => self.choose_stop(bar, place, argument.parse().unwrap_or_default())?,
            ("goHome", _) => {
                if let Some(home) = self.home_stop.clone() {
                    self.go_to_stop(bar, place, home)?;
                }
            }
            ("credit", _) => {
                let credit =
                    argument.parse().ok().and_then(|i: usize| self.provider.credits().get(i).copied());
                if let Some((_, page)) = credit.filter(|(_, page)| !page.is_empty()) {
                    web::open_in_browser(page);
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Makes the board's stop the home stop, in the user's config.
    fn save_home_stop(&mut self, bar: &Bar, instance: String) -> io::Result<()> {
        let Some(stop) = self.current_stop().cloned() else { return Ok(()) };
        let value = stop.to_setting();
        // The setting is changed here right away, as it will be when the bar sends the new settings.
        if let Some(settings) = self.instances.get_mut(&instance) {
            settings.insert("stop".into(), value.clone());
        }
        self.apply_settings();
        bar.send(&FromPill::Set { instance, setting: "stop".into(), value })
    }

    /// Goes to one of the stops that the search found. On the trip page it becomes the destination.
    fn choose_stop(&mut self, bar: &Bar, place: Place, index: usize) -> io::Result<()> {
        if self.page == Page::Trip {
            let Some(stop) = self.search.find_stop(index, |_| true) else { return Ok(()) };
            let destination =
                Destination { name: stop.name.clone(), goal: Goal::Stop(stop.planner_id.clone()) };
            self.plan_trip(destination);
            return self.show_and_focus(bar, place);
        }
        let stop = self.search.find_stop(index, Stop::has_departures);
        let Some(stop) = stop.map(|stop| SavedStop::new(self.provider, stop)) else { return Ok(()) };
        self.go_to_stop(bar, place, stop)
    }

    /// Plans a trip to a destination.
    fn plan_trip(&mut self, destination: Destination) {
        self.search.clear();
        self.change_choices(|choices| choices.add_recent(&destination));
        self.trip.set_destination(destination, now());
    }

    /// Fetches the board if it isn't fresh, since it may have too few departures of the chosen lines.
    fn fetch_for_chosen_lines(&mut self) {
        if !self.choices.has_all_lines() {
            self.fetch_board_if_older(|limits| limits.max_age_for_lines_ms);
        }
    }

    fn go_to_page(&mut self, page: Page) {
        if self.page != page {
            self.page = page;
            (self.unfolded_choice, self.focus_action) = (None, None);
            self.search.clear();
        }
    }

    /// Shows the card after its contents have changed, and moves the keyboard focus to where it is needed.
    fn show_and_focus(&mut self, bar: &Bar, place: Place) -> io::Result<()> {
        self.send_views(bar, now())?;
        bar.open_card(place, Part::Full)
    }

    fn go_to_stop(&mut self, bar: &Bar, place: Place, stop: SavedStop) -> io::Result<()> {
        self.change_choices(|choices| _ = choices.go_to_stop(stop));
        self.go_to_page(Page::Board);
        self.fetch_board_if_older(|limits| limits.max_age_when_opened_ms);
        self.show_and_focus(bar, place)
    }

    fn view_data<'a>(&'a self, settings: &'a Settings, now: i64) -> view::ViewData<'a> {
        view::ViewData {
            texts: &self.texts,
            date_time_format: DateTimeFormat::new(&self.surroundings, settings),
            settings,
            provider: self.provider,
            choices: &self.choices,
            stop: self.current_stop(),
            home_stop: self.home_stop.as_ref(),
            timetable: &self.live_board,
            page: self.page,
            search: &self.search,
            trip: &self.trip,
            choosing_reminder_for: self.reminder_subject.as_ref().map(|subject| subject.key.as_str()),
            reminder_receivers: &self.reminder_receivers,
            unfolded_choice: self.unfolded_choice,
            focus_action: self.focus_action.as_deref(),
            can_show_map: self.map_receiver.is_some(),
            // This can't be later than now, because the computer's clock may have been set back.
            shown_since: self.opened_at.map_or(now, |opened| opened.min(now)),
            now,
        }
    }

    fn send_views(&mut self, bar: &Bar, now: i64) -> io::Result<()> {
        let build_views = |(instance, settings): (&String, &Settings)| {
            let view_data = self.view_data(settings, now);
            (
                Place::for_instance(instance.clone()),
                [(Part::Tab, view_data.tab()), (Part::Peek, view_data.card())],
            )
        };
        let views_by_place: Vec<_> = self.instances.iter().map(build_views).collect();
        views_by_place.into_iter().try_for_each(|(place, views)| self.sent_views.show(bar, &place, views))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Departure;

    /// Returns a pill with a board that was fetched `minutes_ago`, where the only departure leaves in `departs_in_ms`.
    fn pill_with_board(minutes_ago: i64, departs_in_ms: i64) -> (Bar, Pill) {
        let mut bar = Bar::stand_in();
        let stop = json!({ "provider": "sl", "id": "1", "plannerId": "1", "name": "Main Street" });
        let start = Start::for_test(&mut bar, "departures", json!({ "provider": "sl", "stop": stop }));
        let mut pill = Pill::start(&bar, start.expect("a start")).expect("a pill");
        let expected = now() + departs_in_ms;
        let departure = Departure { expected, scheduled: expected, ..Departure::default() };
        let board = DepartureBoard { departures: vec![departure], ..DepartureBoard::default() };
        let fetched_at = now() - minutes_ago * MINUTE_MS;
        pill.live_board.start_fetch(fetched_at);
        pill.live_board.handle_board(Some(board), false, fetched_at);
        (bar, pill)
    }

    #[test]
    fn the_minutes_go_on_while_the_user_is_away_but_nothing_is_fetched() {
        let (bar, mut pill) = pill_with_board(90, 30 * MINUTE_MS);
        let mut next_wake = |visible, user_away| {
            pill.handle_message(&bar, ToPill::Visible { visible, user_away }).expect("handled");
            (
                pill.next_wake().is_some_and(|wake_at| wake_at <= now() + MINUTE_MS),
                pill.next_board_fetch_at(now()),
            )
        };
        assert_eq!(next_wake(true, true), (true, None), "the minutes that are left are shown");
        assert_eq!(next_wake(false, false), (false, None), "nobody sees it");
        assert!(next_wake(true, false).1.is_some_and(|fetch_at| fetch_at <= now()), "the user is back");
    }

    #[test]
    fn a_trip_without_a_stop_to_start_from_wakes_nobody() {
        let mut bar = Bar::stand_in();
        let start = Start::for_test(&mut bar, "departures", json!({ "provider": "sl" })).expect("a start");
        let mut pill = Pill::start(&bar, start).expect("a pill");
        let parcel = Parcel {
            kind: "geo".into(),
            data: "geo:59.3,18.1?q=The%20park".into(),
            label: String::new(),
            key: None,
        };
        pill.plan_trip_to_received_place(&bar, 1, &parcel).expect("sent");
        pill.update(&bar).expect("updated");
        assert!(pill.trip.due_at.is_some(), "the trip waits for a stop");
        assert_eq!(pill.next_wake(), None);
    }
}
