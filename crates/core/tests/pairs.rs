//! Which elements of a container are kept when others come or go.

use ostrobar_core::pairs::{
    Step::{self, Insert, Keep, Remove},
    steps,
};

/// Each letter is the id of an element, and "." is an element without one.
fn from(old: &str, new: &str) -> Vec<Step> {
    let ids = |all: &str| all.chars().map(|c| (c != '.').then(|| c.to_string())).collect::<Vec<_>>();
    let (old, new) = (ids(old), ids(new));
    let old: Vec<_> = old.iter().map(Option::as_deref).collect();
    let new: Vec<_> = new.iter().map(Option::as_deref).collect();
    steps(&old, &new)
}

#[test]
fn others_come_and_go() {
    assert_eq!(from("abc", "abc"), [Keep, Keep, Keep]);
    assert_eq!(from("abc", "ac"), [Keep, Remove, Keep]);
    assert_eq!(from("ac", "abc"), [Keep, Insert, Keep]);
    assert_eq!(from("a.c", "ac"), [Keep, Remove, Keep]);
    assert_eq!(from("ac", "a.c"), [Keep, Insert, Keep]);
    assert_eq!(from("", "ab"), [Insert, Insert]);
    assert_eq!(from("ab", ""), [Remove, Remove]);
}

#[test]
fn matched_by_place() {
    // One is replaced by another.
    assert_eq!(from("abc", "axc"), [Keep, Keep, Keep]);
    assert_eq!(from("...", ".."), [Keep, Keep, Remove]);
    // Two have changed places.
    assert_eq!(from("ab", "ba"), [Keep, Keep]);
}

#[test]
fn every_element_is_used_once() {
    let all = ["", "a", "ab", "ba", "abc", "cab", ".a.b", "b..a", "aab", "xaybz", "zybxa", "abcdef", "fbd."];
    for (old, new) in all.iter().flat_map(|old| all.iter().map(move |new| (old, new))) {
        let steps = from(old, new);
        let without = |step: Step| steps.iter().filter(|s| **s != step).count();
        assert_eq!((without(Insert), without(Remove)), (old.len(), new.len()), "{old} -> {new}");
    }
}
