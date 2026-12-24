//! The trip that is being planned: where to, when, and the journeys that were found.

use crate::{
    board::{Destination, Goal, Journey, When},
    timetable::GRACE,
};
use jiff::{Timestamp, ToSpan, tz::TimeZone};
use ostrobar_pill::minutes_of_day;

const MINUTE: i64 = 60_000;
const DAY: u16 = 24 * 60;
/// The first time that is suggested is the next quarter of an hour. In minutes.
const QUARTER: u16 = 15;
/// How long to wait after a change before the provider is asked, in milliseconds.
const PAUSE: i64 = 600;
/// Journeys that start from now are looked up again if they are older than this when the card is opened.
const OLD: i64 = MINUTE;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Now,
    Leave,
    Arrive,
}

#[derive(Debug, Default, PartialEq)]
pub enum Outcome {
    #[default]
    Nothing,
    Coming,
    /// In order of time. If it is empty, there is no trip at that time.
    Journeys(Vec<Journey>),
    Away,
}

#[derive(Debug, Default)]
pub struct Trip {
    pub to: Option<Destination>,
    pub mode: Mode,
    pub tomorrow: bool,
    /// The chosen time, in minutes after midnight.
    pub minutes: u16,
    pub outcome: Outcome,
    /// When to ask the provider.
    pub due: Option<i64>,
    /// When the journeys arrived.
    at: i64,
    /// The number of the latest question. Answers to earlier ones are ignored.
    number: u64,
}

impl Trip {
    pub fn go(&mut self, to: Destination, now: i64) {
        self.to = Some(to);
        self.due = Some(now);
        self.outcome = Outcome::Coming;
    }

    /// Forgets the trip. The numbers go on, so that a late answer isn't taken for a new one.
    pub fn forget(&mut self) {
        *self = Self { number: self.number, ..Self::default() };
    }

    /// Looks up the same trip again, from another stop or at another time.
    pub fn again(&mut self, now: i64) {
        if self.to.is_some() {
            self.due = Some(now + PAUSE);
            self.outcome = Outcome::Coming;
        }
    }

    pub fn set_mode(&mut self, mode: Mode, now: i64) {
        if self.mode == Mode::Now && mode != Mode::Now {
            let next = (minutes_of_day(now) / QUARTER + 1) * QUARTER;
            (self.tomorrow, self.minutes) = (next >= DAY, next % DAY);
        }
        self.mode = mode;
        self.again(now);
    }

    /// Returns the time that the user has chosen. Returns None if the trip starts from now.
    pub fn when(&self, now: i64) -> Option<When> {
        if self.mode == Mode::Now {
            return None;
        }
        let today = Timestamp::from_millisecond(now).ok()?.to_zoned_datetime(TimeZone::system()).date();
        let date = if self.tomorrow { today.tomorrow().ok()? } else { today };
        let at = date.at(0, 0, 0, 0).checked_add(i64::from(self.minutes).minutes()).ok()?;
        let at = at.to_zoned_datetime(TimeZone::system()).ok()?.timestamp().as_millisecond();
        Some(When { at, arrive: self.mode == Mode::Arrive })
    }

    /// Looks the trip up again if it starts from now and the journeys are old. This is called when the user
    /// looks at it.
    pub fn renew(&mut self, now: i64) {
        let old = matches!(self.outcome, Outcome::Journeys(_) | Outcome::Away) && now - self.at > OLD;
        if self.mode == Mode::Now && old && self.to.is_some() {
            self.due = Some(now);
        }
    }

    /// Returns what to ask for if it is time, with the number that the answer must have.
    pub fn start(&mut self, now: i64) -> Option<(u64, Destination, Option<When>)> {
        let to = self.to.clone()?;
        self.due.take_if(|due| *due <= now)?;
        self.number += 1;
        Some((self.number, to, self.when(now)))
    }

    pub fn came(&mut self, number: u64, journeys: Option<Vec<Journey>>, now: i64) {
        if number == self.number && self.due.is_none() {
            self.at = now;
            self.outcome = journeys.map_or(Outcome::Away, Outcome::Journeys);
        }
    }

    /// Returns a key that is the same each time this journey is looked up.
    pub fn key(&self, journey: &Journey) -> String {
        let to = match self.to.as_ref().map(|to| &to.goal) {
            Some(Goal::Stop(id)) => id.clone(),
            Some(Goal::Place { lat, lon }) => format!("{lat},{lon}"),
            None => String::new(),
        };
        format!("trip|{to}|{}", journey.dep)
    }

    /// Returns the journeys that hadn't left at the time `since`.
    pub fn journeys(&self, since: i64) -> impl Iterator<Item = &Journey> {
        let all = if let Outcome::Journeys(all) = &self.outcome { all.as_slice() } else { &[] };
        all.iter().filter(move |journey| journey.dep > since - GRACE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_797_508_800_000;

    fn trip() -> Trip {
        let mut trip = Trip::default();
        trip.go(Destination { name: "There".into(), goal: Goal::Stop("1".into()) }, NOW);
        trip
    }

    #[test]
    fn only_the_last_question_counts() {
        let mut trip = trip();
        assert_eq!(trip.start(NOW).map(|(number, ..)| number), Some(1));
        trip.set_mode(Mode::Leave, NOW);
        trip.came(1, Some(vec![Journey::default()]), NOW);
        assert_eq!(trip.outcome, Outcome::Coming, "an answer about another time");
        assert!(trip.start(NOW + PAUSE - 1).is_none());
        assert!(trip.start(NOW + PAUSE).is_some_and(|(number, _, when)| number == 2 && when.is_some()));
        trip.came(2, None, NOW);
        assert_eq!(trip.outcome, Outcome::Away);
    }

    #[test]
    fn a_time_starts_at_the_next_quarter() {
        let mut trip = trip();
        assert_eq!(trip.when(NOW), None);
        trip.set_mode(Mode::Arrive, NOW);
        assert_eq!(trip.when(NOW), Some(When { at: NOW + 15 * MINUTE, arrive: true }));
        trip.tomorrow = true;
        assert_eq!(trip.when(NOW).map(|when| when.at), Some(NOW + (15 + 24 * 60) * MINUTE));
        let late = NOW + (23 * 60 + 50 - i64::from(minutes_of_day(NOW))) * MINUTE;
        let mut trip = Trip::default();
        trip.set_mode(Mode::Leave, late);
        assert_eq!((trip.tomorrow, trip.minutes, trip.due), (true, 0, None), "nowhere to go yet");
    }

    #[test]
    fn its_looked_up_again_only_from_now_and_when_old() {
        let mut trip = trip();
        assert!(trip.start(NOW).is_some());
        let journey = |dep| Journey { dep, ..Journey::default() };
        trip.came(1, Some(vec![journey(NOW - MINUTE), journey(NOW + MINUTE)]), NOW);
        assert_eq!(trip.journeys(NOW).count(), 1);
        trip.renew(NOW + OLD);
        assert_eq!(trip.due, None);
        trip.renew(NOW + OLD + 1);
        assert!(trip.due.is_some() && trip.journeys(NOW).count() == 1, "what there was is shown meanwhile");
    }
}
