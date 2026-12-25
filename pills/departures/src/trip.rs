//! The trip that is being planned: where to, when, and the journeys that were found.

use crate::{
    board::{Destination, Goal, Journey, TripTime},
    live_board::GRACE_MS,
};
use jiff::{Timestamp, ToSpan, tz::TimeZone};
use ostrobar_pill::minutes_of_day;

const MINUTE_MS: i64 = 60_000;
const DAY_MINUTES: u16 = 24 * 60;
/// The first time that is suggested is the next quarter of an hour. In minutes.
const QUARTER_MINUTES: u16 = 15;
/// How long to wait after a change before the provider is asked, in milliseconds.
const REQUEST_DELAY_MS: i64 = 600;
/// Journeys that start from now are looked up again if they are older than this when the card is opened.
const MAX_AGE_MS: i64 = MINUTE_MS;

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

#[derive(Debug, Default)]
pub struct TripPlan {
    pub destination: Option<Destination>,
    pub time_mode: TimeMode,
    pub is_tomorrow: bool,
    /// The chosen time, in minutes after midnight.
    pub time_minutes: u16,
    pub state: TripState,
    /// When to ask the provider.
    pub due_at: Option<i64>,
    /// When the journeys arrived.
    fetched_at: i64,
    /// The number of the latest question. Answers to earlier ones are ignored.
    request_number: u64,
}

impl TripPlan {
    pub fn set_destination(&mut self, destination: Destination, now: i64) {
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
        if self.time_mode == TimeMode::Now && is_old && self.destination.is_some() {
            self.due_at = Some(now);
        }
    }

    /// Returns what to ask for if it is time, with the number that the answer must have.
    pub fn take_due_request(&mut self, now: i64) -> Option<(u64, Destination, Option<TripTime>)> {
        let destination = self.destination.clone()?;
        self.due_at.take_if(|due_at| *due_at <= now)?;
        self.request_number += 1;
        Some((self.request_number, destination, self.chosen_time(now)))
    }

    pub fn handle_result(&mut self, question_number: u64, journeys: Option<Vec<Journey>>, now: i64) {
        if question_number == self.request_number && self.due_at.is_none() {
            self.fetched_at = now;
            self.state = journeys.map_or(TripState::Failed, TripState::Journeys);
        }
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
        let journeys =
            if let TripState::Journeys(journeys) = &self.state { journeys.as_slice() } else { &[] };
        journeys.iter().filter(move |journey| journey.departs_at > since - GRACE_MS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW_MS: i64 = 1_797_508_800_000;

    fn trip() -> TripPlan {
        let mut trip = TripPlan::default();
        trip.set_destination(Destination { name: "There".into(), goal: Goal::Stop("1".into()) }, NOW_MS);
        trip
    }

    #[test]
    fn only_the_last_question_counts() {
        let mut trip = trip();
        assert_eq!(trip.take_due_request(NOW_MS).map(|(question_number, ..)| question_number), Some(1));
        trip.set_time_mode(TimeMode::Leave, NOW_MS);
        trip.handle_result(1, Some(vec![Journey::default()]), NOW_MS);
        assert_eq!(trip.state, TripState::Searching, "an answer about another time");
        assert!(trip.take_due_request(NOW_MS + REQUEST_DELAY_MS - 1).is_none());
        assert!(
            trip.take_due_request(NOW_MS + REQUEST_DELAY_MS)
                .is_some_and(|(question_number, _, trip_time)| question_number == 2 && trip_time.is_some())
        );
        trip.handle_result(2, None, NOW_MS);
        assert_eq!(trip.state, TripState::Failed);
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
        assert!(trip.take_due_request(NOW_MS).is_some());
        let journey = |departs_at| Journey { departs_at, ..Journey::default() };
        trip.handle_result(1, Some(vec![journey(NOW_MS - MINUTE_MS), journey(NOW_MS + MINUTE_MS)]), NOW_MS);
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
