//! The trip that's planned: where to, when, and the journeys there are.

use crate::{
    board::{Destination, Goal, Journey, When},
    timetable::GRACE,
};
use jiff::{Timestamp, ToSpan, tz::TimeZone};
use ostrobar_pill::minutes;

const MINUTE: i64 = 60_000;
const DAY: u16 = 24 * 60;
/// A quarter: the first time that's suggested.
const QUARTER: u16 = 15;
/// What's changed rests this long before the provider is asked.
const PAUSE: i64 = 600;
/// Journeys from now on are looked up again when the card is opened and they're older than this.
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
    /// In order of time; none: there's no trip then.
    Journeys(Vec<Journey>),
    Away,
}

#[derive(Debug, Default)]
pub struct Trip {
    pub to: Option<Destination>,
    pub mode: Mode,
    pub tomorrow: bool,
    /// After midnight.
    pub minutes: u16,
    pub outcome: Outcome,
    /// When to ask.
    pub due: Option<i64>,
    /// When the journeys came.
    at: i64,
    /// An answer to an earlier one is passed by.
    number: u64,
}

impl Trip {
    pub fn go(&mut self, to: Destination, now: i64) {
        self.to = Some(to);
        self.due = Some(now);
        self.outcome = Outcome::Coming;
    }

    /// The same trip, from another stop or at another time.
    pub fn again(&mut self, now: i64) {
        if self.to.is_some() {
            self.due = Some(now + PAUSE);
            self.outcome = Outcome::Coming;
        }
    }

    pub fn set_mode(&mut self, mode: Mode, now: i64) {
        if self.mode == Mode::Now && mode != Mode::Now {
            let next = (minutes(now) / QUARTER + 1) * QUARTER;
            (self.tomorrow, self.minutes) = (next >= DAY, next % DAY);
        }
        self.mode = mode;
        self.again(now);
    }

    /// The time that's asked for; none: from now on.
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

    /// Somebody looks at it.
    pub fn renew(&mut self, now: i64) {
        let old = matches!(self.outcome, Outcome::Journeys(_) | Outcome::Away) && now - self.at > OLD;
        if self.mode == Mode::Now && old && self.to.is_some() {
            self.due = Some(now);
        }
    }

    /// What to ask for, when it's time, and the number its answer has to have.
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

    /// The same for the same journey each time it's looked up.
    pub fn key(&self, journey: &Journey) -> String {
        let to = match self.to.as_ref().map(|to| &to.goal) {
            Some(Goal::Stop(id)) => id.clone(),
            Some(Goal::Place { lat, lon }) => format!("{lat},{lon}"),
            None => String::new(),
        };
        format!("trip|{to}|{}", journey.dep)
    }

    /// Those that hadn't left then.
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
        let late = NOW + (23 * 60 + 50 - i64::from(minutes(NOW))) * MINUTE;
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
