//! The timer: how long it is set to, and its state. Times are in milliseconds since 1970. The functions are
//! given the current time, so that the tests don't have to wait.

use serde::{Deserialize, Serialize};

/// The longest time the timer can have, 99:59, in seconds.
pub const MAX_SECONDS: i64 = 99 * 60 + 59;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Timer {
    /// How long the timer is set to, in seconds.
    pub set_seconds: i64,
    pub state: TimerState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum TimerState {
    Ready,
    Running {
        ends_at_ms: i64,
    },
    Paused {
        seconds_left: i64,
    },
    /// The time is up, and the user hasn't answered yet.
    Rang,
}

impl Default for Timer {
    fn default() -> Self {
        Self { set_seconds: 25 * 60, state: TimerState::Ready }
    }
}

impl Timer {
    /// Prepares a saved timer when the pill starts. If it ended while the pill wasn't running, its systemd
    /// timer has already rung, so it goes back to ready.
    pub fn restored(mut self, now: i64) -> Self {
        self.set_seconds = self.set_seconds.clamp(0, MAX_SECONDS);
        match &mut self.state {
            TimerState::Running { ends_at_ms } if *ends_at_ms > now => {}
            TimerState::Paused { seconds_left } => *seconds_left = (*seconds_left).clamp(0, MAX_SECONDS),
            state => *state = TimerState::Ready,
        }
        self
    }

    /// Returns how many seconds are left.
    pub fn seconds_left(&self, now: i64) -> i64 {
        match self.state {
            TimerState::Ready => self.set_seconds,
            TimerState::Running { ends_at_ms } => (ends_at_ms - now + 999).div_euclid(1000).max(0),
            TimerState::Paused { seconds_left } => seconds_left,
            TimerState::Rang => 0,
        }
    }

    /// Returns when the timer ends, if it is running.
    pub fn ends_at(&self) -> Option<i64> {
        if let TimerState::Running { ends_at_ms } = self.state { Some(ends_at_ms) } else { None }
    }

    pub fn is_over(&self, now: i64) -> bool {
        self.ends_at().is_some_and(|ends_at| ends_at <= now)
    }

    /// Returns when the number of seconds from [`Timer::seconds_left`] changes next, if the timer is running.
    pub fn next_change(&self, now: i64) -> Option<i64> {
        self.ends_at().map(|ends_at| ends_at - (self.seconds_left(now) - 1).max(0) * 1000)
    }

    /// Sets another time, and stops the timer.
    pub fn set_duration(&mut self, seconds: i64) {
        *self = Self { set_seconds: seconds.clamp(0, MAX_SECONDS), state: TimerState::Ready };
    }

    pub fn add_seconds(&mut self, seconds: i64, now: i64) {
        match &mut self.state {
            TimerState::Running { ends_at_ms } => {
                *ends_at_ms =
                    ends_at_ms.saturating_add(seconds * 1000).clamp(now + 1000, now + MAX_SECONDS * 1000);
            }
            TimerState::Paused { seconds_left } => {
                *seconds_left = (*seconds_left + seconds).clamp(0, MAX_SECONDS)
            }
            TimerState::Ready | TimerState::Rang => self.set_duration(self.set_seconds + seconds),
        }
    }

    /// Starts or pauses the timer. It doesn't start if there is no time left.
    pub fn set_running(&mut self, should_run: bool, now: i64) {
        match (should_run, self.ends_at()) {
            (true, None) => {
                let seconds_left =
                    if self.state == TimerState::Rang { self.set_seconds } else { self.seconds_left(now) };
                if seconds_left > 0 {
                    self.state = TimerState::Running { ends_at_ms: now + seconds_left * 1000 };
                }
            }
            (false, Some(_)) => self.state = TimerState::Paused { seconds_left: self.seconds_left(now) },
            _ => {}
        }
    }

    pub fn reset(&mut self) {
        self.state = TimerState::Ready;
    }

    pub fn state_name(&self) -> &'static str {
        match self.state {
            TimerState::Running { .. } => "running",
            TimerState::Paused { .. } => "paused",
            TimerState::Ready | TimerState::Rang => "stopped",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const NOW_MS: i64 = 1_800_000_000_000;

    fn running_timer(seconds: i64) -> Timer {
        let mut timer = Timer::default();
        timer.set_duration(seconds);
        timer.set_running(true, NOW_MS);
        timer
    }

    #[test]
    fn it_counts_whole_seconds_down_to_its_end() {
        let timer = running_timer(90);
        assert_eq!(
            [0, 1, 999, 1000, 89_001, 90_000, 99_000].map(|ms| timer.seconds_left(NOW_MS + ms)),
            [90, 90, 90, 89, 1, 0, 0]
        );
        assert!(!timer.is_over(NOW_MS + 89_999) && timer.is_over(NOW_MS + 90_000));
        // If the timer is read each time it says that it changes, each second is shown once.
        let (mut now, mut shown_seconds) = (NOW_MS + 300, vec![]);
        while !timer.is_over(now) {
            shown_seconds.push(timer.seconds_left(now));
            let next_change = timer.next_change(now).expect("it runs");
            assert!(next_change > now);
            now = next_change;
        }
        assert_eq!(shown_seconds, (1..=90).rev().collect::<Vec<_>>());
    }

    #[test]
    fn it_pauses_and_goes_on() {
        let mut timer = running_timer(90);
        timer.set_running(false, NOW_MS + 30_500);
        assert_eq!((timer.state_name(), timer.seconds_left(NOW_MS + 999_999)), ("paused", 60));
        timer.add_seconds(-70, NOW_MS);
        assert_eq!(timer.seconds_left(NOW_MS), 0);
        timer.set_running(true, NOW_MS);
        assert_eq!(timer.state_name(), "paused", "nothing left to run");
        timer.add_seconds(20, NOW_MS);
        timer.set_running(true, NOW_MS);
        assert_eq!(timer.ends_at(), Some(NOW_MS + 20_000));
        timer.reset();
        assert_eq!((timer.state_name(), timer.seconds_left(NOW_MS)), ("stopped", 90));
    }

    #[test]
    fn it_takes_more_and_less_time() {
        let mut timer = running_timer(60);
        timer.add_seconds(300, NOW_MS);
        assert_eq!(timer.seconds_left(NOW_MS), 360);
        timer.add_seconds(-999, NOW_MS);
        assert_eq!(timer.seconds_left(NOW_MS), 1, "it ends in a moment, not in the past");
        timer.add_seconds(MAX_SECONDS, NOW_MS);
        timer.add_seconds(MAX_SECONDS, NOW_MS);
        assert_eq!(timer.seconds_left(NOW_MS), MAX_SECONDS);
        assert_eq!(timer.set_seconds, 60, "started again it's as it was set");
        timer.set_duration(0);
        timer.add_seconds(-60, NOW_MS);
        assert_eq!(timer.seconds_left(NOW_MS), 0);
    }

    #[test]
    fn it_runs_again_once_it_rang() {
        let mut timer = running_timer(60);
        timer.state = TimerState::Rang;
        assert_eq!((timer.seconds_left(NOW_MS), timer.state_name()), (0, "stopped"));
        timer.set_running(true, NOW_MS);
        assert_eq!(timer.seconds_left(NOW_MS), 60);
    }

    #[test]
    fn it_is_kept_over_a_restart() {
        let save_and_restore = |timer: &Timer, now| {
            let json_text = serde_json::to_string(timer).expect("json");
            serde_json::from_str::<Timer>(&json_text).expect("a timer").restored(now)
        };
        let mut timer = running_timer(60);
        assert_eq!(save_and_restore(&timer, NOW_MS + 59_000), timer);
        assert_eq!(
            save_and_restore(&timer, NOW_MS + 60_000).state,
            TimerState::Ready,
            "its systemd timer rang it"
        );
        timer.set_running(false, NOW_MS + 1000);
        assert_eq!(save_and_restore(&timer, NOW_MS + 999_000), timer);
    }
}
