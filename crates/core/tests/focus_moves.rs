//! Tests where the arrow keys move the focus in a card.

#![allow(clippy::unwrap_used)]

use ostrobar_core::{
    card::Rect,
    focus_moves::{Arrangement, CardPart, Direction, nearest_remaining_stop, next_stop},
};

fn focusable_part() -> CardPart {
    CardPart { can_focus: true, ..CardPart::default() }
}

fn part_with(layout: Arrangement, children: Vec<CardPart>) -> CardPart {
    CardPart { layout, children, ..CardPart::default() }
}

fn part_with_stops(layout: Arrangement, count: usize) -> CardPart {
    part_with(layout, vec![focusable_part(); count])
}

fn part_at(x: f32, y: f32, w: f32, mut part: CardPart) -> CardPart {
    part.rect = Rect::new(x, y, w, 20.0);
    part
}

use Direction::{Down, Left, Right, Up};

fn follow_arrows(root: &CardPart, path: &[usize], directions: &[Direction]) -> Vec<usize> {
    directions.iter().fold(path.to_vec(), |from_path, direction| {
        next_stop(root, &from_path, *direction).unwrap_or(from_path)
    })
}

#[test]
fn down_a_list_and_into_a_row_at_its_start() {
    // A row of buttons above a list that scrolls.
    let card = part_with(
        Arrangement::List,
        vec![
            part_with_stops(Arrangement::Row, 3),
            part_with(Arrangement::Plain, vec![part_with_stops(Arrangement::List, 5)]),
        ],
    );
    assert_eq!(follow_arrows(&card, &[0, 2], &[Down]), [1, 0, 0]);
    assert_eq!(follow_arrows(&card, &[1, 0, 0], &[Down, Down]), [1, 0, 2]);
    assert_eq!(follow_arrows(&card, &[1, 0, 0], &[Up]), [0, 0], "not at what's over its middle");
    assert_eq!(follow_arrows(&card, &[0, 0], &[Right, Right]), [0, 2]);
    assert_eq!(next_stop(&card, &[0, 0], Up), None);
    assert_eq!(next_stop(&card, &[0, 2], Right), None);
    assert_eq!(next_stop(&card, &[1, 0, 4], Down), None);
}

#[test]
fn what_has_nothing_to_stop_at_is_passed_by() {
    let row_without_stops = part_with(Arrangement::Row, vec![CardPart::default()]);
    let card = part_with(
        Arrangement::List,
        vec![focusable_part(), row_without_stops, CardPart::default(), part_with_stops(Arrangement::Row, 2)],
    );
    assert_eq!(follow_arrows(&card, &[0], &[Down]), [3, 0]);
    assert_eq!(follow_arrows(&card, &[3, 1], &[Up]), [0]);
}

#[test]
fn rows_that_are_alike_keep_the_column() {
    let card = part_with(
        Arrangement::List,
        vec![
            part_with_stops(Arrangement::Row, 3),
            part_with_stops(Arrangement::Row, 3),
            part_with_stops(Arrangement::Row, 2),
        ],
    );
    assert_eq!(follow_arrows(&card, &[0, 2], &[Down]), [1, 2]);
    assert_eq!(follow_arrows(&card, &[1, 2], &[Down]), [2, 0], "this one isn't");
}

#[test]
fn nothing_is_passed_by_between_lists_that_are_alike() {
    // A list of settings, where each has a field with a note below it.
    let card = part_with(Arrangement::List, vec![part_with_stops(Arrangement::List, 2); 2]);
    assert_eq!(follow_arrows(&card, &[0, 1], &[Down]), [1, 0]);
    assert_eq!(follow_arrows(&card, &[1, 0], &[Up]), [0, 1]);
}

#[test]
fn a_grid_goes_all_four_ways_and_not_round_its_ends() {
    let card = part_with(
        Arrangement::List,
        vec![focusable_part(), part_with_stops(Arrangement::Grid(7), 28), focusable_part()],
    );
    assert_eq!(follow_arrows(&card, &[1, 9], &[Right, Down, Left, Up]), [1, 9]);
    assert_eq!(next_stop(&card, &[1, 6], Right), None);
    assert_eq!(
        (follow_arrows(&card, &[1, 3], &[Up]), follow_arrows(&card, &[1, 24], &[Down])),
        (vec![0], vec![2])
    );
    assert_eq!(follow_arrows(&card, &[2], &[Up]), [1, 21], "its last row, at the start");
}

#[test]
fn a_group_is_one_stop() {
    let mut month = part_with_stops(Arrangement::Grid(7), 28);
    month.children[9].is_current = true;
    let group =
        CardPart { is_group: true, children: vec![part_at(0.0, 30.0, 200.0, month)], ..CardPart::default() };
    let side = part_at(210.0, 30.0, 100.0, part_with_stops(Arrangement::List, 3));
    let panes = part_with(Arrangement::Panes, vec![part_at(0.0, 30.0, 200.0, group), side]);
    let card = part_with(
        Arrangement::List,
        vec![part_at(0.0, 0.0, 300.0, part_with_stops(Arrangement::Row, 3)), panes, focusable_part()],
    );
    assert_eq!(follow_arrows(&card, &[0, 1], &[Down]), [1, 0, 0, 9], "at the day it stands on");
    assert_eq!(follow_arrows(&card, &[1, 0, 0, 9], &[Right, Down]), [1, 0, 0, 17]);
    assert_eq!(follow_arrows(&card, &[1, 0, 0, 13], &[Right]), [1, 1, 0], "over to the pane beside");
    assert_eq!(follow_arrows(&card, &[1, 1, 1], &[Left]), [1, 0, 0, 9]);
    assert_eq!(follow_arrows(&card, &[1, 0, 0, 25], &[Down]), [2]);
}

#[test]
fn between_panes_it_stays_level() {
    let make_pane = |x: f32| {
        part_with(
            Arrangement::List,
            (0..4).map(|i| part_at(x, 30.0 * i as f32, 90.0, focusable_part())).collect(),
        )
    };
    let panes = part_with(
        Arrangement::Panes,
        vec![
            part_at(0.0, 0.0, 90.0, make_pane(0.0)),
            part_at(100.0, 0.0, 90.0, part_with(Arrangement::List, vec![make_pane(100.0)])),
        ],
    );
    let card = part_with(Arrangement::List, vec![panes, part_at(120.0, 200.0, 50.0, focusable_part())]);
    assert_eq!(follow_arrows(&card, &[0, 0, 2], &[Right]), [0, 1, 0, 2]);
    assert_eq!(follow_arrows(&card, &[1], &[Up]), [0, 1, 0, 3], "up into the one it's under");
}

#[test]
fn chips_over_several_lines() {
    let make_chip = |i: usize| part_at(50.0 * (i % 3) as f32, 25.0 * (i / 3) as f32, 40.0, focusable_part());
    let card = part_with(
        Arrangement::List,
        vec![part_with(Arrangement::Flow, (0..8).map(make_chip).collect()), focusable_part()],
    );
    assert_eq!(follow_arrows(&card, &[0, 1], &[Down]), [0, 4]);
    assert_eq!(follow_arrows(&card, &[0, 5], &[Down]), [0, 7], "the nearest on a shorter line");
    assert_eq!(follow_arrows(&card, &[0, 7], &[Down]), [1]);
    assert_eq!(follow_arrows(&card, &[1], &[Up]), [0, 6], "its last line's start");
}

#[test]
fn what_takes_the_place_of_one_thats_gone() {
    let make_text = CardPart::default;
    let make_card = |buttons: usize| {
        let rows = vec![
            focusable_part(),
            make_text(),
            part_with(Arrangement::Row, (0..buttons).map(|_| focusable_part()).collect()),
            make_text(),
        ];
        part_with(
            Arrangement::List,
            vec![
                part_with(Arrangement::List, vec![focusable_part(), make_text()]),
                part_with(Arrangement::List, rows),
                focusable_part(),
            ],
        )
    };
    assert_eq!(
        nearest_remaining_stop(&make_card(1), &[1, 2, 1], 2),
        Some(vec![1, 2, 0]),
        "the one that's left beside it"
    );
    assert_eq!(nearest_remaining_stop(&make_card(0), &[1, 2, 0], 2), Some(vec![1, 0]), "its row is gone too");
    assert_eq!(
        nearest_remaining_stop(&make_card(2), &[1, 2, 0], 3),
        Some(vec![1, 2, 0]),
        "there, but another"
    );
    assert_eq!(nearest_remaining_stop(&make_card(1), &[1, 2, 1], 0), None, "another card");
    let empty =
        part_with(Arrangement::List, vec![focusable_part(), part_with(Arrangement::List, vec![make_text()])]);
    assert_eq!(nearest_remaining_stop(&empty, &[1, 0], 1), None);
}
