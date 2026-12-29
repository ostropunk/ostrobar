//! Limits for programs that misbehave: how often the bar or a pill is restarted after crashes, and how much a pill
//! may send.

use std::time::{Duration, Instant};

/// The number of crashes in a row after which the bar or a pill isn't restarted any more.
pub const MAX_CRASHES: u32 = 5;
/// How long the bar or a pill has to run for its next crash not to count as one in a row with the earlier ones.
const STABLE_RUN_TIME: Duration = Duration::from_secs(60);

/// Returns how many times in a row the bar or a pill has crashed, now that it has done so again. `earlier_crashes` is
/// the number before this one, and `ran_for` is how long it ran this time.
pub fn crashes_in_a_row(earlier_crashes: u32, ran_for: Duration) -> u32 {
    if ran_for > STABLE_RUN_TIME { 1 } else { earlier_crashes + 1 }
}

/// Returns how long to wait before the bar or a pill is restarted after this many crashes in a row, or None
/// if it shouldn't be restarted.
pub fn restart_delay(crashes: u32) -> Option<Duration> {
    (crashes < MAX_CRASHES).then(|| Duration::from_secs(1 << crashes.clamp(1, 6)) / 2)
}

/// A limit on how much may be used. A certain amount can be used at once, and it fills up again by a certain
/// amount each second.
#[derive(Debug, Clone)]
pub struct Throttle {
    capacity: f64,
    available: f64,
    refill_per_second: f64,
    refilled_at: Instant,
}

impl Throttle {
    pub fn new(capacity: f64, refill_per_second: f64, now: Instant) -> Self {
        Self { capacity, available: capacity, refill_per_second, refilled_at: now }
    }

    fn refill(&mut self, now: Instant) {
        self.available +=
            now.saturating_duration_since(self.refilled_at).as_secs_f64() * self.refill_per_second;
        self.available = self.available.min(self.capacity);
        self.refilled_at = now;
    }

    /// Takes this amount, even if there isn't enough left. Returns how long to wait until the missing part
    /// has been filled up again, at most 60 seconds.
    pub fn take_amount(&mut self, amount: f64, now: Instant) -> Duration {
        self.refill(now);
        self.available -= amount;
        Duration::from_secs_f64((-self.available / self.refill_per_second).clamp(0.0, 60.0))
    }

    /// Takes 1 if there is enough left, and returns whether there was.
    pub fn take_one_if_available(&mut self, now: Instant) -> bool {
        self.refill(now);
        let is_available = self.available >= 1.0;
        self.available -= f64::from(u8::from(is_available));
        is_available
    }
}
