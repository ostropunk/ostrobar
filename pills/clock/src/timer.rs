//! The timer: how long it is set to, and its state. Times are in milliseconds since 1970. The functions are
//! given the current time, so that the tests don't have to wait.

use serde::{Deserialize, Serialize};

/// The longest time the timer can have, 99:59, in seconds.
pub const MOST: i64 = 99 * 60 + 59;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Timer {
    /// How long the timer is set to, in seconds.
    pub set: i64,
    pub state: State,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    Ready,
    Running {
        ends: i64,
    },
    Paused {
        left: i64,
    },
    /// The time is up, and the user hasn't answered yet.
    Rang,
}

impl Default for Timer {
    fn default() -> Self {
        Self { set: 25 * 60, state: State::Ready }
    }
}

impl Timer {
    /// Prepares a saved timer when the pill starts. If it ended while the pill wasn't running, its systemd
    /// timer has already rung, so it goes back to ready.
    pub fn restored(mut self, now: i64) -> Self {
        self.set = self.set.clamp(0, MOST);
        match &mut self.state {
            State::Running { ends } if *ends > now => {}
            State::Paused { left } => *left = (*left).clamp(0, MOST),
            state => *state = State::Ready,
        }
        self
    }

    /// Returns how many seconds are left.
    pub fn left(&self, now: i64) -> i64 {
        match self.state {
            State::Ready => self.set,
            State::Running { ends } => (ends - now + 999).div_euclid(1000).max(0),
            State::Paused { left } => left,
            State::Rang => 0,
        }
    }

    /// Returns when the timer ends, if it is running.
    pub fn ends(&self) -> Option<i64> {
        if let State::Running { ends } = self.state { Some(ends) } else { None }
    }

    pub fn is_over(&self, now: i64) -> bool {
        self.ends().is_some_and(|ends| ends <= now)
    }

    /// Returns when the number of seconds from [`Timer::left`] changes next, if the timer is running.
    pub fn changes(&self, now: i64) -> Option<i64> {
        self.ends().map(|ends| ends - (self.left(now) - 1).max(0) * 1000)
    }

    /// Sets another time, and stops the timer.
    pub fn set(&mut self, seconds: i64) {
        *self = Self { set: seconds.clamp(0, MOST), state: State::Ready };
    }

    pub fn add(&mut self, seconds: i64, now: i64) {
        match &mut self.state {
            State::Running { ends } => {
                *ends = ends.saturating_add(seconds * 1000).clamp(now + 1000, now + MOST * 1000);
            }
            State::Paused { left } => *left = (*left + seconds).clamp(0, MOST),
            State::Ready | State::Rang => self.set(self.set + seconds),
        }
    }

    /// Starts or pauses the timer. It doesn't start if there is no time left.
    pub fn run(&mut self, on: bool, now: i64) {
        match (on, self.ends()) {
            (true, None) => {
                let left = if self.state == State::Rang { self.set } else { self.left(now) };
                if left > 0 {
                    self.state = State::Running { ends: now + left * 1000 };
                }
            }
            (false, Some(_)) => self.state = State::Paused { left: self.left(now) },
            _ => {}
        }
    }

    pub fn reset(&mut self) {
        self.state = State::Ready;
    }

    pub fn name(&self) -> &'static str {
        match self.state {
            State::Running { .. } => "running",
            State::Paused { .. } => "paused",
            State::Ready | State::Rang => "stopped",
        }
    }
}

/// Writes a length of time, such as "03:05" or "1:02:05".
pub fn said(seconds: i64) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const NOW: i64 = 1_800_000_000_000;

    fn running(seconds: i64) -> Timer {
        let mut timer = Timer::default();
        timer.set(seconds);
        timer.run(true, NOW);
        timer
    }

    #[test]
    fn it_counts_whole_seconds_down_to_its_end() {
        let timer = running(90);
        assert_eq!(
            [0, 1, 999, 1000, 89_001, 90_000, 99_000].map(|ms| timer.left(NOW + ms)),
            [90, 90, 90, 89, 1, 0, 0]
        );
        assert!(!timer.is_over(NOW + 89_999) && timer.is_over(NOW + 90_000));
        // If the timer is read each time it says that it changes, each second is shown once.
        let (mut now, mut seen) = (NOW + 300, vec![]);
        while !timer.is_over(now) {
            seen.push(timer.left(now));
            let next = timer.changes(now).expect("it runs");
            assert!(next > now);
            now = next;
        }
        assert_eq!(seen, (1..=90).rev().collect::<Vec<_>>());
    }

    #[test]
    fn it_pauses_and_goes_on() {
        let mut timer = running(90);
        timer.run(false, NOW + 30_500);
        assert_eq!((timer.name(), timer.left(NOW + 999_999)), ("paused", 60));
        timer.add(-70, NOW);
        assert_eq!(timer.left(NOW), 0);
        timer.run(true, NOW);
        assert_eq!(timer.name(), "paused", "nothing left to run");
        timer.add(20, NOW);
        timer.run(true, NOW);
        assert_eq!(timer.ends(), Some(NOW + 20_000));
        timer.reset();
        assert_eq!((timer.name(), timer.left(NOW)), ("stopped", 90));
    }

    #[test]
    fn it_takes_more_and_less_time() {
        let mut timer = running(60);
        timer.add(300, NOW);
        assert_eq!(timer.left(NOW), 360);
        timer.add(-999, NOW);
        assert_eq!(timer.left(NOW), 1, "it ends in a moment, not in the past");
        timer.add(MOST, NOW);
        timer.add(MOST, NOW);
        assert_eq!(timer.left(NOW), MOST);
        assert_eq!(timer.set, 60, "started again it's as it was set");
        timer.set(0);
        timer.add(-60, NOW);
        assert_eq!(timer.left(NOW), 0);
    }

    #[test]
    fn it_runs_again_once_it_rang() {
        let mut timer = running(60);
        timer.state = State::Rang;
        assert_eq!((timer.left(NOW), timer.name()), (0, "stopped"));
        timer.run(true, NOW);
        assert_eq!(timer.left(NOW), 60);
    }

    #[test]
    fn it_is_kept_over_a_restart() {
        let again = |timer: &Timer, now| {
            let text = serde_json::to_string(timer).expect("json");
            serde_json::from_str::<Timer>(&text).expect("a timer").restored(now)
        };
        let mut timer = running(60);
        assert_eq!(again(&timer, NOW + 59_000), timer);
        assert_eq!(again(&timer, NOW + 60_000).state, State::Ready, "its systemd timer rang it");
        timer.run(false, NOW + 1000);
        assert_eq!(again(&timer, NOW + 999_000), timer);
    }

    #[test]
    fn a_length_is_said_as_on_a_timer() {
        assert_eq!([0, 5, 185, 3725].map(said), ["00:00", "00:05", "03:05", "1:02:05"]);
    }
}
