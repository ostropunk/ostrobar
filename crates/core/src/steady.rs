//! Limits for pills that misbehave: how often a pill is restarted after crashes, and how much it may send.

use std::time::{Duration, Instant};

/// The number of crashes in a row after which a pill isn't restarted any more.
pub const CRASHES: u32 = 5;
/// How long a pill has to run for its next crash not to count as one in a row with the earlier ones.
pub const A_WHILE: Duration = Duration::from_secs(60);

/// Returns how long to wait before a pill is restarted after this many crashes in a row, or None if it
/// shouldn't be restarted.
pub fn pause(crashes: u32) -> Option<Duration> {
    (crashes < CRASHES).then(|| Duration::from_secs(1 << crashes.clamp(1, 6)) / 2)
}

/// A limit on how much may be used. A certain amount can be used at once, and it fills up again by a certain
/// amount each second.
#[derive(Debug, Clone)]
pub struct Throttle {
    room: f64,
    left: f64,
    each_second: f64,
    at: Instant,
}

impl Throttle {
    pub fn new(at_once: f64, each_second: f64, now: Instant) -> Self {
        Self { room: at_once, left: at_once, each_second, at: now }
    }

    fn fill(&mut self, now: Instant) {
        self.left += now.saturating_duration_since(self.at).as_secs_f64() * self.each_second;
        self.left = self.left.min(self.room);
        self.at = now;
    }

    /// Takes this amount, even if there isn't enough left. Returns how long to wait until the missing part
    /// has been filled up again, at most 60 seconds.
    pub fn take(&mut self, much: f64, now: Instant) -> Duration {
        self.fill(now);
        self.left -= much;
        Duration::from_secs_f64((-self.left / self.each_second).clamp(0.0, 60.0))
    }

    /// Takes 1 if there is enough left, and returns whether there was.
    pub fn allows(&mut self, now: Instant) -> bool {
        self.fill(now);
        let there = self.left >= 1.0;
        self.left -= f64::from(u8::from(there));
        there
    }
}
