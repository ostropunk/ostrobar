//! Keeps a pill from running without rest when it asks to be woken at a time that has already passed.

/// How many times in a row a pill may be woken for a time that has passed. Some are normal, such as when the time comes
/// just after the pill has looked at the clock, or when it does one thing at a time of several that are due.
const MAX_PAST_WAKES: u32 = 50;
/// How long a pill has to wait after that, in milliseconds.
const PAUSE_MS: i64 = 1_000;

/// Watches the times that a pill asks to be woken at. A time that has passed and never changes is a fault in the
/// pill: it would be woken at once, again and again, and use a whole processor core. It is then woken only once a
/// second, and the fault is written to the log.
#[derive(Debug, Default)]
pub struct WakeLimit {
    past_wakes: u32,
    /// Until when the pill has to wait.
    paused_until: i64,
    is_reported: bool,
}

impl WakeLimit {
    /// Returns when to wake the pill. `wake_at` is the time that it asked for. With `None`, it only waits for messages.
    pub fn limit(&mut self, wake_at: Option<i64>, now: i64) -> Option<i64> {
        let Some(wake_at) = wake_at.filter(|wake_at| *wake_at <= now) else {
            self.past_wakes = 0;
            return wake_at;
        };
        self.past_wakes += 1;
        if self.past_wakes <= MAX_PAST_WAKES {
            return Some(wake_at);
        }
        if !std::mem::replace(&mut self.is_reported, true) {
            eprintln!(
                "it wants to be woken at a time that has already passed, again and again. That is a fault in the pill. \
                 It is now woken once a second"
            );
        }
        // A message may have come during the pause. The pause then goes on. The pause can also be from before the
        // computer's clock was set back.
        if !(now + 1..=now + PAUSE_MS).contains(&self.paused_until) {
            self.paused_until = now + PAUSE_MS;
        }
        Some(self.paused_until)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW_MS: i64 = 1_797_508_800_000;

    #[test]
    fn a_time_that_stays_in_the_past_wakes_the_pill_once_a_second() {
        let mut wake_limit = WakeLimit::default();
        let mut limit = |wake_at, now| wake_limit.limit(Some(wake_at), now).expect("a time");
        for _ in 0..MAX_PAST_WAKES {
            assert_eq!(limit(NOW_MS - 1, NOW_MS), NOW_MS - 1, "some are normal");
        }
        assert_eq!(limit(NOW_MS - 1, NOW_MS), NOW_MS + PAUSE_MS);
        assert_eq!(limit(NOW_MS - 1, NOW_MS + 400), NOW_MS + PAUSE_MS, "a message doesn't make it longer");
        assert_eq!(limit(NOW_MS - 1, NOW_MS + PAUSE_MS + 1), NOW_MS + 2 * PAUSE_MS + 1);
        assert_eq!(limit(NOW_MS - 1, NOW_MS - 60_000), NOW_MS - 1, "the clock was set back");
        assert_eq!(limit(NOW_MS - 1, NOW_MS), NOW_MS - 1, "it is well again");
    }

    #[test]
    fn single_wakes_for_a_passed_time_are_never_late() {
        let mut wake_limit = WakeLimit::default();
        for _ in 0..MAX_PAST_WAKES * 3 {
            assert_eq!(wake_limit.limit(Some(NOW_MS), NOW_MS), Some(NOW_MS));
            assert_eq!(wake_limit.limit(None, NOW_MS), None);
        }
    }
}
