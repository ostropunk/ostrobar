//! Tests where the arrow keys move the focus in a card.

#![allow(clippy::unwrap_used)]

use ostrobar_core::{
    card::Rect,
    steps::{Layout, Spot, Way, left, step},
};

fn stop() -> Spot {
    Spot { stop: true, ..Spot::default() }
}

fn of(layout: Layout, children: Vec<Spot>) -> Spot {
    Spot { layout, children, ..Spot::default() }
}

fn many(layout: Layout, n: usize) -> Spot {
    of(layout, vec![stop(); n])
}

fn at(x: f32, y: f32, w: f32, mut spot: Spot) -> Spot {
    spot.at = Rect::new(x, y, w, 20.0);
    spot
}

use Way::{Down, Left, Right, Up};

fn go(root: &Spot, from: &[usize], ways: &[Way]) -> Vec<usize> {
    ways.iter().fold(from.to_vec(), |from, way| step(root, &from, *way).unwrap_or(from))
}

#[test]
fn down_a_list_and_into_a_row_at_its_start() {
    // A row of buttons above a list that scrolls.
    let card = of(Layout::List, vec![many(Layout::Row, 3), of(Layout::Plain, vec![many(Layout::List, 5)])]);
    assert_eq!(go(&card, &[0, 2], &[Down]), [1, 0, 0]);
    assert_eq!(go(&card, &[1, 0, 0], &[Down, Down]), [1, 0, 2]);
    assert_eq!(go(&card, &[1, 0, 0], &[Up]), [0, 0], "not at what's over its middle");
    assert_eq!(go(&card, &[0, 0], &[Right, Right]), [0, 2]);
    assert_eq!(step(&card, &[0, 0], Up), None);
    assert_eq!(step(&card, &[0, 2], Right), None);
    assert_eq!(step(&card, &[1, 0, 4], Down), None);
}

#[test]
fn what_has_nothing_to_stop_at_is_passed_by() {
    let nothing = of(Layout::Row, vec![Spot::default()]);
    let card = of(Layout::List, vec![stop(), nothing, Spot::default(), many(Layout::Row, 2)]);
    assert_eq!(go(&card, &[0], &[Down]), [3, 0]);
    assert_eq!(go(&card, &[3, 1], &[Up]), [0]);
}

#[test]
fn rows_that_are_alike_keep_the_column() {
    let card = of(Layout::List, vec![many(Layout::Row, 3), many(Layout::Row, 3), many(Layout::Row, 2)]);
    assert_eq!(go(&card, &[0, 2], &[Down]), [1, 2]);
    assert_eq!(go(&card, &[1, 2], &[Down]), [2, 0], "this one isn't");
}

#[test]
fn nothing_is_passed_by_between_lists_that_are_alike() {
    // A list of settings, where each has a field with a note below it.
    let card = of(Layout::List, vec![many(Layout::List, 2); 2]);
    assert_eq!(go(&card, &[0, 1], &[Down]), [1, 0]);
    assert_eq!(go(&card, &[1, 0], &[Up]), [0, 1]);
}

#[test]
fn a_grid_goes_all_four_ways_and_not_round_its_ends() {
    let card = of(Layout::List, vec![stop(), many(Layout::Grid(7), 28), stop()]);
    assert_eq!(go(&card, &[1, 9], &[Right, Down, Left, Up]), [1, 9]);
    assert_eq!(step(&card, &[1, 6], Right), None);
    assert_eq!((go(&card, &[1, 3], &[Up]), go(&card, &[1, 24], &[Down])), (vec![0], vec![2]));
    assert_eq!(go(&card, &[2], &[Up]), [1, 21], "its last row, at the start");
}

#[test]
fn a_group_is_one_stop() {
    let mut month = many(Layout::Grid(7), 28);
    month.children[9].here = true;
    let group = Spot { group: true, children: vec![at(0.0, 30.0, 200.0, month)], ..Spot::default() };
    let side = at(210.0, 30.0, 100.0, many(Layout::List, 3));
    let panes = of(Layout::Panes, vec![at(0.0, 30.0, 200.0, group), side]);
    let card = of(Layout::List, vec![at(0.0, 0.0, 300.0, many(Layout::Row, 3)), panes, stop()]);
    assert_eq!(go(&card, &[0, 1], &[Down]), [1, 0, 0, 9], "at the day it stands on");
    assert_eq!(go(&card, &[1, 0, 0, 9], &[Right, Down]), [1, 0, 0, 17]);
    assert_eq!(go(&card, &[1, 0, 0, 13], &[Right]), [1, 1, 0], "over to the pane beside");
    assert_eq!(go(&card, &[1, 1, 1], &[Left]), [1, 0, 0, 9]);
    assert_eq!(go(&card, &[1, 0, 0, 25], &[Down]), [2]);
}

#[test]
fn between_panes_it_stays_level() {
    let pane = |x: f32| of(Layout::List, (0..4).map(|i| at(x, 30.0 * i as f32, 90.0, stop())).collect());
    let panes = of(
        Layout::Panes,
        vec![at(0.0, 0.0, 90.0, pane(0.0)), at(100.0, 0.0, 90.0, of(Layout::List, vec![pane(100.0)]))],
    );
    let card = of(Layout::List, vec![panes, at(120.0, 200.0, 50.0, stop())]);
    assert_eq!(go(&card, &[0, 0, 2], &[Right]), [0, 1, 0, 2]);
    assert_eq!(go(&card, &[1], &[Up]), [0, 1, 0, 3], "up into the one it's under");
}

#[test]
fn chips_over_several_lines() {
    let chip = |i: usize| at(50.0 * (i % 3) as f32, 25.0 * (i / 3) as f32, 40.0, stop());
    let card = of(Layout::List, vec![of(Layout::Flow, (0..8).map(chip).collect()), stop()]);
    assert_eq!(go(&card, &[0, 1], &[Down]), [0, 4]);
    assert_eq!(go(&card, &[0, 5], &[Down]), [0, 7], "the nearest on a shorter line");
    assert_eq!(go(&card, &[0, 7], &[Down]), [1]);
    assert_eq!(go(&card, &[1], &[Up]), [0, 6], "its last line's start");
}

#[test]
fn what_takes_the_place_of_one_thats_gone() {
    let text = Spot::default;
    let card = |buttons: usize| {
        let rows = vec![stop(), text(), of(Layout::Row, (0..buttons).map(|_| stop()).collect()), text()];
        of(Layout::List, vec![of(Layout::List, vec![stop(), text()]), of(Layout::List, rows), stop()])
    };
    assert_eq!(left(&card(1), &[1, 2, 1], 2), Some(vec![1, 2, 0]), "the one that's left beside it");
    assert_eq!(left(&card(0), &[1, 2, 0], 2), Some(vec![1, 0]), "its row is gone too");
    assert_eq!(left(&card(2), &[1, 2, 0], 3), Some(vec![1, 2, 0]), "there, but another");
    assert_eq!(left(&card(1), &[1, 2, 1], 0), None, "another card");
    let empty = of(Layout::List, vec![stop(), of(Layout::List, vec![text()])]);
    assert_eq!(left(&empty, &[1, 0], 1), None);
}
