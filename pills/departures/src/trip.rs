//! The trip that is being planned: where to, when, and the journeys that were found.

use crate::{
    board::{Destination, Goal, Journey, MINUTE_MS, TripTime},
    live_board::GRACE_MS,
};
use jiff::{Timestamp, ToSpan, tz::TimeZone};
use ostrobar_pill::minutes_of_day;

const DAY_MINUTES: u16 = 24 * 60;
/// The first time that is suggested is the next quarter of an hour. In minutes.
const QUARTER_MINUTES: u16 = 15;
/// How long to wait after a change before the provider is asked, in milliseconds.
const REQUEST_DELAY_MS: i64 = 600;
/// Journeys that start from now are looked up again if they are older than this when the card is opened.
const MAX_AGE_MS: i64 = MINUTE_MS;
/// How many new journeys a search looks for. Some providers give only a few for each question, so the next
/// question goes on from where the last answer ended.
pub const WANTED_JOURNEYS: usize = 6;
/// The most questions for one search, so that the provider isn't asked too often.
const MAX_QUESTIONS: usize = 3;
/// The most journeys that are kept. If more are found, those at the other end of the list are removed.
const MAX_JOURNEYS: usize = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TimeMode {
    #[default]
    Now,
    Leave,
    Arrive,
}

#[derive(Debug, Default, PartialEq)]
pub enum TripState {
    #[default]
    NotAsked,
    Searching,
    /// In order of time. If it is empty, there is no trip at that time.
    Journeys(Vec<Journey>),
    Failed,
}

/// The journeys to look for: those before the ones in the list, or those after them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchDirection {
    Earlier,
    Later,
}

impl SearchDirection {
    /// Returns the time to ask about to get the journeys next to these, or None if there are none. Several
    /// providers only read whole minutes.
    fn next_trip_time(self, journeys: &[Journey], now: i64) -> Option<TripTime> {
        match self {
            Self::Earlier => {
                let first_arrival = journeys.iter().map(|journey| journey.arrives_at).min()?;
                Some(TripTime { wanted_time: first_arrival - 1000, is_arrival: true })
            }
            Self::Later => {
                // The walk to the first departure counts, because the provider lets the journey start with it.
                let starts = journeys.iter().filter_map(|journey| journey.legs.first());
                let last_start = starts.map(|leg| leg.departs_at).max()?;
                let next_minute = (last_start.div_euclid(MINUTE_MS) + 1) * MINUTE_MS;
                Some(TripTime { wanted_time: next_minute.max(now), is_arrival: false })
            }
        }
    }
}

/// A search that waits for an answer. It can take several questions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RunningSearch {
    direction: SearchDirection,
    /// The user has asked for more journeys than those in the list.
    is_for_more: bool,
    question_count: usize,
    found_count: usize,
}

/// What is shown beside a button for more journeys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoreStatus {
    Searching,
    NoneFound,
    Failed,
}

/// A question to the provider about journeys.
#[derive(Debug, PartialEq)]
pub struct TripQuestion {
    /// The number that the answer must have.
    pub number: u64,
    pub destination: Destination,
    pub trip_time: Option<TripTime>,
}

#[derive(Debug, Default)]
pub struct TripPlan {
    pub destination: Option<Destination>,
    pub time_mode: TimeMode,
    pub is_tomorrow: bool,
    /// The chosen time, in minutes after midnight.
    pub time_minutes: u16,
    pub state: TripState,
    running_search: Option<RunningSearch>,
    /// Why the latest search in this direction gave less than it should.
    search_problem: Option<(SearchDirection, MoreStatus)>,
    /// When the journey departs that a screen reader says when it is new: the first one of a search.
    pub announced_departure: Option<i64>,
    /// When to ask the provider.
    pub due_at: Option<i64>,
    /// When the journeys arrived.
    fetched_at: i64,
    /// The number of the latest question. Answers to earlier ones are ignored.
    request_number: u64,
}

impl TripPlan {
    pub fn set_destination(&mut self, destination: Destination, now: i64) {
        self.running_search = None;
        self.destination = Some(destination);
        self.due_at = Some(now);
        self.state = TripState::Searching;
    }

    /// Forgets the trip. The numbers go on, so that a late answer isn't taken for a new one.
    pub fn clear(&mut self) {
        *self = Self { request_number: self.request_number, ..Self::default() };
    }

    /// Looks up the same trip again, from another stop or at another time.
    pub fn search_again(&mut self, now: i64) {
        if self.destination.is_some() {
            self.running_search = None;
            self.due_at = Some(now + REQUEST_DELAY_MS);
            self.state = TripState::Searching;
        }
    }

    pub fn set_time_mode(&mut self, mode: TimeMode, now: i64) {
        if self.time_mode == TimeMode::Now && mode != TimeMode::Now {
            let quarter_minutes = (minutes_of_day(now) / QUARTER_MINUTES + 1) * QUARTER_MINUTES;
            (self.is_tomorrow, self.time_minutes) =
                (quarter_minutes >= DAY_MINUTES, quarter_minutes % DAY_MINUTES);
        }
        self.time_mode = mode;
        self.search_again(now);
    }

    /// Returns the time that the user has chosen. Returns None if the trip starts from now.
    pub fn chosen_time(&self, now: i64) -> Option<TripTime> {
        if self.time_mode == TimeMode::Now {
            return None;
        }
        let today = Timestamp::from_millisecond(now).ok()?.to_zoned_datetime(TimeZone::system()).date();
        let date = if self.is_tomorrow { today.tomorrow().ok()? } else { today };
        let date_time = date.at(0, 0, 0, 0).checked_add(i64::from(self.time_minutes).minutes()).ok()?;
        let requested_at = date_time.to_zoned_datetime(TimeZone::system()).ok()?.timestamp().as_millisecond();
        Some(TripTime { wanted_time: requested_at, is_arrival: self.time_mode == TimeMode::Arrive })
    }

    /// Looks the trip up again if it starts from now and the journeys are old. This is called when the user
    /// looks at it.
    pub fn renew_if_old(&mut self, now: i64) {
        let is_old = matches!(self.state, TripState::Journeys(_) | TripState::Failed)
            && now - self.fetched_at > MAX_AGE_MS;
        let is_idle = self.running_search.is_none();
        if self.time_mode == TimeMode::Now && is_old && is_idle && self.destination.is_some() {
            self.due_at = Some(now);
        }
    }

    /// Returns what to ask for if it is time.
    pub fn take_due_question(&mut self, now: i64) -> Option<TripQuestion> {
        self.destination.as_ref()?;
        self.due_at.take_if(|due_at| *due_at <= now)?;
        let direction = if self.time_mode == TimeMode::Arrive {
            SearchDirection::Earlier
        } else {
            SearchDirection::Later
        };
        let search = RunningSearch { direction, is_for_more: false, question_count: 0, found_count: 0 };
        self.ask(search, self.chosen_time(now))
    }

    /// Returns what to ask for to get more journeys. There is nothing to ask for if the list is empty, or if a
    /// search is already under way.
    pub fn ask_for_more(&mut self, direction: SearchDirection, now: i64) -> Option<TripQuestion> {
        if self.due_at.is_some() || self.running_search.is_some() {
            return None;
        }
        let trip_time = Some(direction.next_trip_time(self.journeys(), now)?);
        let search = RunningSearch { direction, is_for_more: true, question_count: 0, found_count: 0 };
        self.ask(search, trip_time)
    }

    fn ask(&mut self, search: RunningSearch, trip_time: Option<TripTime>) -> Option<TripQuestion> {
        let destination = self.destination.clone()?;
        self.request_number += 1;
        self.search_problem = None;
        self.running_search = Some(RunningSearch { question_count: search.question_count + 1, ..search });
        Some(TripQuestion { number: self.request_number, destination, trip_time })
    }

    /// Takes in the answer to the latest question. Returns the next one if there are too few journeys.
    pub fn handle_result(
        &mut self,
        question_number: u64,
        answer: Option<Vec<Journey>>,
        now: i64,
    ) -> Option<TripQuestion> {
        if question_number != self.request_number {
            return None;
        }
        let mut search = self.running_search.take()?;
        let is_new_list = !search.is_for_more && search.question_count == 1;
        let Some(journeys) = answer else {
            if is_new_list {
                self.fetched_at = now;
                self.state = TripState::Failed;
            } else {
                self.search_problem = Some((search.direction, MoreStatus::Failed));
            }
            return None;
        };
        let new_count = if is_new_list {
            let count = journeys.len();
            self.fetched_at = now;
            self.announced_departure = journeys.first().map(|journey| journey.departs_at);
            self.state = TripState::Journeys(journeys);
            count
        } else {
            self.add_journeys(journeys, search)
        };
        search.found_count += new_count;
        if new_count == 0 {
            let has_found_none = search.is_for_more && search.found_count == 0;
            self.search_problem = has_found_none.then_some((search.direction, MoreStatus::NoneFound));
        }
        let is_done =
            new_count == 0 || search.found_count >= WANTED_JOURNEYS || search.question_count >= MAX_QUESTIONS;
        if is_done {
            return None;
        }
        let trip_time = Some(search.direction.next_trip_time(self.journeys(), now)?);
        self.ask(search, trip_time)
    }

    /// Adds the journeys that aren't in the list yet, and returns how many they were.
    fn add_journeys(&mut self, found_journeys: Vec<Journey>, search: RunningSearch) -> usize {
        let TripState::Journeys(journeys) = &mut self.state else { return 0 };
        let count_before = journeys.len();
        for journey in found_journeys {
            if !journeys.iter().any(|known_journey| known_journey.is_same_trip(&journey)) {
                // Only the first answer has the journey that is best for the chosen time.
                journeys.push(Journey { is_best: false, ..journey });
            }
        }
        let new_journeys = &journeys[count_before..];
        let new_count = new_journeys.len();
        if search.is_for_more && search.found_count == 0 && new_count > 0 {
            self.announced_departure = new_journeys.iter().map(|journey| journey.departs_at).min();
        }
        journeys.sort_by_key(|journey| journey.departs_at);
        match search.direction {
            SearchDirection::Earlier => journeys.truncate(MAX_JOURNEYS),
            SearchDirection::Later => _ = journeys.drain(..journeys.len().saturating_sub(MAX_JOURNEYS)),
        }
        new_count
    }

    /// Returns how the search in this direction is going, or how the latest one ended.
    pub fn more_status(&self, direction: SearchDirection) -> Option<MoreStatus> {
        let running = self.running_search.map(|search| (search.direction, MoreStatus::Searching));
        running
            .or(self.search_problem)
            .filter(|(searched, _)| *searched == direction)
            .map(|(_, status)| status)
    }

    fn journeys(&self) -> &[Journey] {
        if let TripState::Journeys(journeys) = &self.state { journeys } else { &[] }
    }

    /// Returns a key that is the same each time this journey is looked up.
    pub fn journey_key(&self, journey: &Journey) -> String {
        let destination_key = match self.destination.as_ref().map(|destination| &destination.goal) {
            Some(Goal::Stop(id)) => id.clone(),
            Some(Goal::Place { lat, lon }) => format!("{lat},{lon}"),
            None => String::new(),
        };
        format!("trip|{destination_key}|{}", journey.departs_at)
    }

    /// Returns the journeys that hadn't left at the time `since`.
    pub fn journeys_since(&self, since: i64) -> impl Iterator<Item = &Journey> {
        self.journeys().iter().filter(move |journey| journey.departs_at > since - GRACE_MS)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::board::{Leg, Line};

    const NOW_MS: i64 = 1_797_508_800_000;

    fn trip() -> TripPlan {
        let mut trip = TripPlan::default();
        trip.set_destination(Destination { name: "There".into(), goal: Goal::Stop("1".into()) }, NOW_MS);
        trip
    }

    #[test]
    fn only_the_last_question_counts() {
        let mut trip = trip();
        assert_eq!(trip.take_due_question(NOW_MS).map(|question| question.number), Some(1));
        trip.set_time_mode(TimeMode::Leave, NOW_MS);
        trip.handle_result(1, Some(vec![Journey::default()]), NOW_MS);
        assert_eq!(trip.state, TripState::Searching, "an answer about another time");
        assert!(trip.take_due_question(NOW_MS + REQUEST_DELAY_MS - 1).is_none());
        assert!(
            trip.take_due_question(NOW_MS + REQUEST_DELAY_MS)
                .is_some_and(|question| question.number == 2 && question.trip_time.is_some())
        );
        trip.handle_result(2, None, NOW_MS);
        assert_eq!(trip.state, TripState::Failed);
    }

    /// Returns a journey of 20 minutes, in minutes from `NOW_MS`.
    fn journey(minutes: i64) -> Journey {
        let departs_at = NOW_MS + minutes * MINUTE_MS;
        let line = Line { name: "7".into(), ..Line::default() };
        let leg = Leg { line, departs_at, arrives_at: departs_at + 20 * MINUTE_MS, ..Leg::default() };
        Journey { departs_at, arrives_at: leg.arrives_at, legs: vec![leg], ..Journey::default() }
    }

    fn journeys_at(minutes: &[i64]) -> Option<Vec<Journey>> {
        Some(minutes.iter().map(|minutes| journey(*minutes)).collect())
    }

    fn minutes(trip: &TripPlan) -> Vec<i64> {
        trip.journeys().iter().map(|journey| (journey.departs_at - NOW_MS) / MINUTE_MS).collect()
    }

    /// Answers until there are no more questions, and returns how many there were. The planner has a journey
    /// every ten minutes for two hours, and gives at most three for each question, as SL does.
    fn answer_all(trip: &mut TripPlan, mut question: Option<TripQuestion>) -> usize {
        let mut question_count = 0;
        while let Some(TripQuestion { number, trip_time, .. }) = question {
            question_count += 1;
            let all = (0..12).map(|i| journey(i * 10));
            let answer: Vec<_> = match trip_time {
                Some(TripTime { wanted_time, is_arrival: true }) => {
                    let mut last: Vec<_> =
                        all.rev().filter(|journey| journey.arrives_at <= wanted_time).take(3).collect();
                    last.iter_mut().take(1).for_each(|journey| journey.is_best = true);
                    last.reverse();
                    last
                }
                _ => {
                    let wanted_time = trip_time.map_or(NOW_MS, |trip_time| trip_time.wanted_time);
                    all.filter(|journey| journey.departs_at >= wanted_time).take(3).collect()
                }
            };
            question = trip.handle_result(number, Some(answer), NOW_MS);
        }
        question_count
    }

    #[test]
    fn it_asks_until_there_are_enough() {
        use SearchDirection::{Earlier, Later};
        let mut trip = trip();
        assert!(trip.ask_for_more(Later, NOW_MS).is_none(), "there is no list yet");
        let question = trip.take_due_question(NOW_MS);
        assert_eq!((answer_all(&mut trip, question), minutes(&trip)), (2, vec![0, 10, 20, 30, 40, 50]));
        let question = trip.ask_for_more(Later, NOW_MS);
        assert_eq!((answer_all(&mut trip, question), minutes(&trip).len()), (2, 12));
        assert_eq!(trip.announced_departure, Some(NOW_MS + 60 * MINUTE_MS), "the first new one");
        let question = trip.ask_for_more(Later, NOW_MS);
        assert_eq!(
            (answer_all(&mut trip, question), trip.more_status(Later)),
            (1, Some(MoreStatus::NoneFound))
        );
        assert_eq!(trip.more_status(Earlier), None);

        trip.set_time_mode(TimeMode::Arrive, NOW_MS);
        trip.time_minutes = minutes_of_day(NOW_MS) + 100;
        let question = trip.take_due_question(NOW_MS + REQUEST_DELAY_MS);
        assert_eq!((answer_all(&mut trip, question), minutes(&trip)), (2, vec![30, 40, 50, 60, 70, 80]));
        for direction in [Earlier, Later] {
            let question = trip.ask_for_more(direction, NOW_MS);
            answer_all(&mut trip, question);
        }
        assert_eq!(minutes(&trip).len(), 12);
        let best: Vec<_> = trip.journeys().iter().filter(|journey| journey.is_best).collect();
        assert_eq!(
            best,
            [&Journey { is_best: true, ..journey(80) }],
            "only the last one that arrives in time"
        );
    }

    #[test]
    fn one_search_at_a_time() {
        use SearchDirection::{Earlier, Later};
        let mut trip = trip();
        trip.take_due_question(NOW_MS);
        assert_eq!(
            trip.handle_result(1, journeys_at(&[20, 30]), NOW_MS).map(|question| question.trip_time),
            Some(Some(TripTime { wanted_time: NOW_MS + 31 * MINUTE_MS, is_arrival: false }))
        );
        assert_eq!(minutes(&trip), [20, 30], "shown while more are fetched");
        assert_eq!(trip.more_status(Later), Some(MoreStatus::Searching));
        assert!(trip.ask_for_more(Earlier, NOW_MS).is_none());
        assert!(trip.handle_result(2, None, NOW_MS).is_none());
        assert_eq!((minutes(&trip), trip.more_status(Later)), (vec![20, 30], Some(MoreStatus::Failed)));

        // The list is old when the user looks at it again, and gets new times before anything is added to it.
        trip.renew_if_old(NOW_MS + 2 * MAX_AGE_MS);
        assert!(trip.take_due_question(NOW_MS + 2 * MAX_AGE_MS).is_some());
        assert!(trip.ask_for_more(Later, NOW_MS).is_none());
        trip.handle_result(3, journeys_at(&[25, 35, 45, 55, 65, 75]), NOW_MS);
        assert_eq!(minutes(&trip), [25, 35, 45, 55, 65, 75]);

        assert!(trip.ask_for_more(Later, NOW_MS).is_some());
        trip.set_time_mode(TimeMode::Leave, NOW_MS);
        assert!(trip.handle_result(4, journeys_at(&[85]), NOW_MS).is_none(), "nobody waits for it now");
        assert_eq!(trip.state, TripState::Searching);
    }

    #[test]
    fn a_trip_is_there_once_also_when_its_delay_has_changed() {
        let mut trip = trip();
        trip.take_due_question(NOW_MS);
        trip.handle_result(1, journeys_at(&[10, 20]), NOW_MS);
        let mut delayed = journey(23);
        delayed.legs[0].delay_minutes = 3;
        assert!(trip.handle_result(2, Some(vec![delayed]), NOW_MS).is_none(), "nothing new");
        assert_eq!(minutes(&trip), [10, 20]);
        let walk = |minutes| {
            let mut walk = journey(minutes);
            walk.legs[0].is_without_transit = true;
            walk
        };
        assert!(walk(5).is_same_trip(&walk(9)) && !walk(5).is_same_trip(&journey(5)));
    }

    #[test]
    fn the_list_has_a_longest_length() {
        let mut trip = trip();
        trip.take_due_question(NOW_MS);
        let first: Vec<_> = (10..50).map(|i| i * 10).collect();
        trip.handle_result(1, journeys_at(&first), NOW_MS);
        assert!(trip.ask_for_more(SearchDirection::Later, NOW_MS).is_some());
        trip.handle_result(2, journeys_at(&[500, 510, 520, 530, 540, 550]), NOW_MS);
        assert_eq!((minutes(&trip)[0], minutes(&trip).len()), (160, MAX_JOURNEYS));
        assert!(trip.ask_for_more(SearchDirection::Earlier, NOW_MS).is_some());
        trip.handle_result(3, journeys_at(&[100, 110, 120, 130, 140, 150]), NOW_MS);
        assert_eq!((minutes(&trip)[0], minutes(&trip).len()), (100, MAX_JOURNEYS));
    }

    #[test]
    fn a_time_starts_at_the_next_quarter() {
        let mut trip = trip();
        assert_eq!(trip.chosen_time(NOW_MS), None);
        trip.set_time_mode(TimeMode::Arrive, NOW_MS);
        assert_eq!(
            trip.chosen_time(NOW_MS),
            Some(TripTime { wanted_time: NOW_MS + 15 * MINUTE_MS, is_arrival: true })
        );
        trip.is_tomorrow = true;
        assert_eq!(
            trip.chosen_time(NOW_MS).map(|trip_time| trip_time.wanted_time),
            Some(NOW_MS + (15 + 24 * 60) * MINUTE_MS)
        );
        let late_evening = NOW_MS + (23 * 60 + 50 - i64::from(minutes_of_day(NOW_MS))) * MINUTE_MS;
        let mut trip = TripPlan::default();
        trip.set_time_mode(TimeMode::Leave, late_evening);
        assert_eq!((trip.is_tomorrow, trip.time_minutes, trip.due_at), (true, 0, None), "nowhere to go yet");
    }

    #[test]
    fn its_looked_up_again_only_from_now_and_when_old() {
        let mut trip = trip();
        assert!(trip.take_due_question(NOW_MS).is_some());
        let question = trip.handle_result(1, journeys_at(&[-1, 1]), NOW_MS);
        assert!(question.is_some_and(|question| trip.handle_result(question.number, None, NOW_MS).is_none()));
        assert_eq!(trip.journeys_since(NOW_MS).count(), 1);
        trip.renew_if_old(NOW_MS + MAX_AGE_MS);
        assert_eq!(trip.due_at, None);
        trip.renew_if_old(NOW_MS + MAX_AGE_MS + 1);
        assert!(
            trip.due_at.is_some() && trip.journeys_since(NOW_MS).count() == 1,
            "what there was is shown meanwhile"
        );
    }
}
