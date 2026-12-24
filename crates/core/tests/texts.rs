//! Texts that are put together from parts, and lengths of time.

use ostrobar_core::texts::{first_filled, join_filled, minutes_and_seconds, padded_minutes_and_seconds};

#[test]
fn empty_parts_are_left_out() {
    assert_eq!(join_filled(["", "a", "", "b", ""], ", "), "a, b");
    assert_eq!(join_filled(["", ""], ", "), "");
    assert_eq!(first_filled(["", "a", "b"]), "a");
    assert_eq!(first_filled([""]), "");
}

#[test]
fn lengths_of_time() {
    assert_eq!([-5, 0, 245, 3725].map(minutes_and_seconds), ["0:00", "0:00", "4:05", "1:02:05"]);
    assert_eq!([-5, 0, 245, 3725].map(padded_minutes_and_seconds), ["00:00", "00:00", "04:05", "1:02:05"]);
}
