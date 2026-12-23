//! Tests how soon a pill is restarted after crashes, and how much it may send.

use ostrobar_core::steady::{Throttle, pause};
use std::time::{Duration, Instant};

#[test]
fn the_pauses_grow_and_then_it_stays_stopped() {
    let pauses: Vec<_> = (1..=6).map(|n| pause(n).map(|p| p.as_secs())).collect();
    assert_eq!(pauses, [Some(1), Some(2), Some(4), Some(8), None, None]);
}

#[test]
fn a_flood_is_held_back_and_a_burst_is_not() {
    let start = Instant::now();
    let mut flood = Throttle::new(10.0, 5.0, start);
    assert!((0..10).all(|_| flood.take(1.0, start).is_zero()), "ten at once");
    assert_eq!(flood.take(1.0, start), Duration::from_millis(200));
    assert_eq!(flood.take(1.0, start), Duration::from_millis(400));
    assert!(flood.take(1.0, start + Duration::from_secs(3)).is_zero(), "made up for");
    assert_eq!(flood.take(1e12, start + Duration::from_secs(9)), Duration::from_secs(60), "never for ever");

    let mut log = Throttle::new(2.0, 1.0, start);
    assert_eq!(
        [0, 0, 0, 1, 1].map(|s| log.allows(start + Duration::from_secs(s))),
        [true, true, false, true, false]
    );
}
