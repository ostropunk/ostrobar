//! Tests how soon a pill is restarted after crashes, and how much it may send.

use ostrobar_core::limits::{Throttle, crashes_in_a_row, restart_delay};
use std::time::{Duration, Instant};

#[test]
fn the_pauses_grow_and_then_it_stays_stopped() {
    let pauses: Vec<_> = (1..=6).map(|crashes| restart_delay(crashes).map(|pause| pause.as_secs())).collect();
    assert_eq!(pauses, [Some(1), Some(2), Some(4), Some(8), None, None]);
}

#[test]
fn only_a_crash_soon_after_the_start_is_one_in_a_row() {
    assert_eq!(crashes_in_a_row(3, Duration::from_secs(5)), 4);
    assert_eq!(crashes_in_a_row(3, Duration::from_secs(61)), 1);
}

#[test]
fn a_flood_is_held_back_and_a_burst_is_not() {
    let start = Instant::now();
    let mut throttle = Throttle::new(10.0, 5.0, start);
    assert!((0..10).all(|_| throttle.take_amount(1.0, start).is_zero()), "ten at once");
    assert_eq!(throttle.take_amount(1.0, start), Duration::from_millis(200));
    assert_eq!(throttle.take_amount(1.0, start), Duration::from_millis(400));
    assert!(throttle.take_amount(1.0, start + Duration::from_secs(3)).is_zero(), "made up for");
    assert_eq!(
        throttle.take_amount(1e12, start + Duration::from_secs(9)),
        Duration::from_secs(60),
        "never for ever"
    );

    let mut slow_throttle = Throttle::new(2.0, 1.0, start);
    assert_eq!(
        [0, 0, 0, 1, 1]
            .map(|seconds| slow_throttle.take_one_if_available(start + Duration::from_secs(seconds))),
        [true, true, false, true, false]
    );
}
