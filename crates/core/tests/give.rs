//! Tests what is made shorter, moved or hidden on a bar that is too short.

use ostrobar_core::{
    give::{Boxed, Fit, Form, Pill, Step, fit, lines, steps},
    place::Room,
};

fn pill(name: &str, full: i32, short: i32) -> Pill {
    Pill { name: name.into(), full, short, optional: false }
}

fn boxed(name: &str, row: usize, pills: Vec<Pill>) -> Boxed {
    Boxed { name: name.into(), row, stays: false, pills }
}

/// Returns six boxes with the lengths 100, 104, 100, 100, 100 and 100. With gaps of 4 and 10 free at each
/// end, they need 644.
fn bar() -> Vec<Boxed> {
    let cava = Pill { optional: true, ..pill("cava", 50, 50) };
    vec![
        boxed("workspaces", 0, vec![pill("workspaces", 100, 100)]),
        boxed("player", 0, vec![cava, pill("music", 50, 20)]),
        boxed("title", 0, vec![pill("title", 100, 100)]),
        boxed("clock", 1, vec![pill("clock", 100, 60)]),
        boxed("weather", 2, vec![pill("weather", 100, 100)]),
        boxed("power", 2, vec![pill("power", 100, 100)]),
    ]
}

fn at(boxes: &[Boxed], length: i32, before: usize) -> Fit {
    let give = ["shrink music", "shrink clock", "hide weather"].map(Into::into);
    let (steps, wrong) = steps(boxes, &give, true);
    assert!(wrong.is_empty());
    fit(boxes, &steps, Room { length, before: 10, after: 10, gap: 4 }, 4, 30, before)
}

#[test]
fn the_steps_are_the_optional_ones_the_users_and_the_rest() {
    let give = ["shrink clock", "hide weather", "hide nothing", "fly away", "shrink"].map(Into::into);
    let (all, wrong) = steps(&bar(), &give, true);
    assert_eq!(wrong, ["fly away", "shrink"]);
    let expected = [
        Step::Yield(1, 0),
        Step::Shrink(vec![(3, 0)]),
        Step::Move(vec![4]),
        Step::MoveToo(2),
        Step::MoveToo(1),
        Step::MoveToo(3),
    ];
    assert_eq!(all, expected, "the outermost stay");
    let (all, _) = steps(&bar(), &give, false);
    assert_eq!(all.len(), 2, "nothing moves when it's to scroll");
}

#[test]
fn just_as_much_gives_way_as_has_to() {
    let boxes = bar();
    let taken = |length| at(&boxes, length, 0).taken;
    assert_eq!([644, 643, 590, 589, 560, 559, 520].map(taken), [0, 1, 1, 2, 2, 3, 3]);
    let fit = at(&boxes, 500, 0);
    assert_eq!(
        (fit.taken, &fit.moved[..], fit.more),
        (4, &[false, false, false, false, true, false][..], Some(2))
    );
    assert_eq!(fit.forms[1], [Form::Away, Form::Short]);
    assert_eq!(fit.scrolls, None);
}

#[test]
fn what_moves_isnt_held_back() {
    let fit = at(&bar(), 330, 0);
    assert!(fit.moved[1] && fit.moved[4]);
    assert_eq!(fit.forms[1], [Form::Full, Form::Short], "there's room in the second row");
}

#[test]
fn at_last_it_scrolls() {
    let fit = at(&bar(), 200, 0);
    assert_eq!((fit.moved.iter().filter(|m| **m).count(), fit.scrolls), (4, Some(258)));
}

#[test]
fn it_comes_back_with_a_little_to_spare() {
    let boxes = bar();
    assert_eq!([644, 667, 668].map(|length| at(&boxes, length, 1).taken), [1, 1, 0]);
    assert_eq!(at(&boxes, 2000, 6).taken, 0, "all at once on a bigger screen");
    assert_eq!(at(&boxes, 560, 1).taken, 2, "and further at once");
}

#[test]
fn one_that_shows_nothing_brings_no_more_button() {
    let mut boxes = bar();
    boxes[4].pills[0].full = 0;
    assert_eq!(at(&boxes, 400, 0).more, Some(0));
    assert_eq!(at(&boxes, 440, 0).more, None);
}

#[test]
fn a_second_row_thats_too_long_goes_on_below() {
    let room = Room { length: 300, before: 10, after: 10, gap: 4 };
    assert_eq!(
        lines(&[100, 100, 0, 100, 400, 50], room),
        [(0, 10), (0, 114), (0, 218), (1, 10), (2, 10), (3, 10)]
    );
}
