//! Tests what is made shorter, moved or hidden on a bar that is too short.

use ostrobar_core::{
    box_positions::BarSpace,
    give_way::{
        BoxLengths, Fit, GiveWayStep, PillForm, PillLengths, fit_boxes, read_steps, second_row_places,
    },
};

fn pill(name: &str, full_length: i32, short_length: i32) -> PillLengths {
    PillLengths { name: name.into(), full_length, short_length, hides_first: false }
}

fn bar_box(name: &str, row: usize, pills: Vec<PillLengths>) -> BoxLengths {
    BoxLengths { name: name.into(), row, stays_on_bar: false, pills }
}

/// Returns six boxes with the lengths 100, 104, 100, 100, 100 and 100. With gaps of 4 and 10 free at each
/// end, they need 644.
fn bar() -> Vec<BoxLengths> {
    let cava = PillLengths { hides_first: true, ..pill("cava", 50, 50) };
    vec![
        bar_box("workspaces", 0, vec![pill("workspaces", 100, 100)]),
        bar_box("player", 0, vec![cava, pill("music", 50, 20)]),
        bar_box("title", 0, vec![pill("title", 100, 100)]),
        bar_box("clock", 1, vec![pill("clock", 100, 60)]),
        bar_box("weather", 2, vec![pill("weather", 100, 100)]),
        bar_box("power", 2, vec![pill("power", 100, 100)]),
    ]
}

fn fit_at(boxes: &[BoxLengths], length: i32, steps_before: usize) -> Fit {
    let user_steps = ["shrink music", "shrink clock", "move weather"].map(Into::into);
    let (steps, unreadable) = read_steps(boxes, &user_steps, true);
    assert!(unreadable.is_empty());
    fit_boxes(
        boxes,
        &steps,
        BarSpace { length, space_before: 10, space_after: 10, gap: 4 },
        4,
        30,
        steps_before,
    )
}

#[test]
fn the_steps_are_the_optional_ones_the_users_and_the_rest() {
    let user_steps = ["shrink clock", "move weather", "move nothing", "fly away", "shrink"].map(Into::into);
    let (steps, unreadable) = read_steps(&bar(), &user_steps, true);
    assert_eq!(unreadable, ["fly away", "shrink"]);
    let expected = [
        GiveWayStep::HidePill(1, 0),
        GiveWayStep::ShortenPills(vec![(3, 0)]),
        GiveWayStep::MoveBoxes(vec![4]),
        GiveWayStep::MoveBoxLast(2),
        GiveWayStep::MoveBoxLast(1),
        GiveWayStep::MoveBoxLast(3),
    ];
    assert_eq!(steps, expected, "the outermost stay");
    let (steps, _) = read_steps(&bar(), &user_steps, false);
    assert_eq!(steps.len(), 2, "nothing moves when it's to scroll");
}

#[test]
fn no_more_steps_are_taken_than_needed() {
    let boxes = bar();
    let steps_taken = |length| fit_at(&boxes, length, 0).steps_taken;
    assert_eq!([644, 643, 590, 589, 560, 559, 520].map(steps_taken), [0, 1, 1, 2, 2, 3, 3]);
    let fit = fit_at(&boxes, 500, 0);
    assert_eq!(
        (fit.steps_taken, &fit.is_moved[..], fit.more_row),
        (4, &[false, false, false, false, true, false][..], Some(2))
    );
    assert_eq!(fit.forms[1], [PillForm::Hidden, PillForm::Short]);
    assert_eq!(fit.scroll_length, None);
}

#[test]
fn an_optional_pill_stays_in_a_moved_box() {
    let fit = fit_at(&bar(), 330, 0);
    assert!(fit.is_moved[1] && fit.is_moved[4]);
    assert_eq!(fit.forms[1], [PillForm::Full, PillForm::Short], "there's room in the second row");
}

#[test]
fn the_bar_scrolls_after_the_last_step() {
    let fit = fit_at(&bar(), 200, 0);
    assert_eq!((fit.is_moved.iter().filter(|m| **m).count(), fit.scroll_length), (4, Some(258)));
}

#[test]
fn a_step_is_undone_only_with_spare_room() {
    let boxes = bar();
    assert_eq!([644, 667, 668].map(|length| fit_at(&boxes, length, 1).steps_taken), [1, 1, 0]);
    assert_eq!(fit_at(&boxes, 2000, 6).steps_taken, 0, "all at once on a bigger screen");
    assert_eq!(fit_at(&boxes, 560, 1).steps_taken, 2, "and further at once");
}

#[test]
fn an_empty_pill_brings_no_more_button() {
    let mut boxes = bar();
    boxes[4].pills[0].full_length = 0;
    assert_eq!(fit_at(&boxes, 400, 0).more_row, Some(0));
    assert_eq!(fit_at(&boxes, 440, 0).more_row, None);
}

#[test]
fn a_second_row_thats_too_long_goes_on_below() {
    let room = BarSpace { length: 300, space_before: 10, space_after: 10, gap: 4 };
    assert_eq!(
        second_row_places(&[100, 100, 0, 100, 400, 50], room),
        [(0, 10), (0, 114), (0, 218), (1, 10), (2, 10), (3, 10)]
    );
}
