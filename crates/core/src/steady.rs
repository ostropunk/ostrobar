//! What keeps a pill that misbehaves from being a burden: how often it's started again, and how much
//! it may say.

use std::time::{Duration, Instant};

/// Crashes in a row, after which a pill stays stopped.
pub const CRASHES: u32 = 5;
/// One that ran this long before it crashed starts afresh: it isn't in a row.
pub const A_WHILE: Duration = Duration::from_secs(60);

/// How long to wait before a pill is started again, after this many crashes in a row; none: it stays stopped.
pub fn pause(crashes: u32) -> Option<Duration> {
    (crashes < CRASHES).then(|| Duration::from_secs(1 << crashes.clamp(1, 6)) / 2)
}

/// A measure that fills by itself: so much at once, and so much a second after that.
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

    /// Takes this much, there or not: how long to wait until it's made up for.
    pub fn take(&mut self, much: f64, now: Instant) -> Duration {
        self.fill(now);
        self.left -= much;
        Duration::from_secs_f64((-self.left / self.each_second).clamp(0.0, 60.0))
    }

    /// Takes one, if it's there.
    pub fn allows(&mut self, now: Instant) -> bool {
        self.fill(now);
        let there = self.left >= 1.0;
        self.left -= f64::from(u8::from(there));
        there
    }
}
