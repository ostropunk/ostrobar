//! Which elements of a container are kept when others come or go.

use ostrobar_core::element_diff::{
    DiffStep::{self, Insert, Keep, Remove},
    steps_between,
};

/// Each letter is the id of an element, and "." is an element without one.
fn steps_from(old: &str, new: &str) -> Vec<DiffStep> {
    let ids_in =
        |letters: &str| letters.chars().map(|c| (c != '.').then(|| c.to_string())).collect::<Vec<_>>();
    let (old, new) = (ids_in(old), ids_in(new));
    let old: Vec<_> = old.iter().map(Option::as_deref).collect();
    let new: Vec<_> = new.iter().map(Option::as_deref).collect();
    steps_between(&old, &new)
}

#[test]
fn others_come_and_go() {
    assert_eq!(steps_from("abc", "abc"), [Keep, Keep, Keep]);
    assert_eq!(steps_from("abc", "ac"), [Keep, Remove, Keep]);
    assert_eq!(steps_from("ac", "abc"), [Keep, Insert, Keep]);
    assert_eq!(steps_from("a.c", "ac"), [Keep, Remove, Keep]);
    assert_eq!(steps_from("ac", "a.c"), [Keep, Insert, Keep]);
    assert_eq!(steps_from("", "ab"), [Insert, Insert]);
    assert_eq!(steps_from("ab", ""), [Remove, Remove]);
}

#[test]
fn matched_by_place() {
    // One is replaced by another.
    assert_eq!(steps_from("abc", "axc"), [Keep, Keep, Keep]);
    assert_eq!(steps_from("...", ".."), [Keep, Keep, Remove]);
    // Two have changed places.
    assert_eq!(steps_from("ab", "ba"), [Keep, Keep]);
}

#[test]
fn every_element_is_used_once() {
    let id_lists =
        ["", "a", "ab", "ba", "abc", "cab", ".a.b", "b..a", "aab", "xaybz", "zybxa", "abcdef", "fbd."];
    for (old, new) in id_lists.iter().flat_map(|old| id_lists.iter().map(move |new| (old, new))) {
        let steps = steps_from(old, new);
        let count_without = |step: DiffStep| steps.iter().filter(|other| **other != step).count();
        assert_eq!((count_without(Insert), count_without(Remove)), (old.len(), new.len()), "{old} -> {new}");
    }
}
