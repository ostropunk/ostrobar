//! Tests where cards and panels are placed.

use ostrobar_core::{
    card::{
        Bridge, CardKind, CardSizes, GrowDirection, Origin, Rect, closed_frame, eased_progress,
        heading_space, open_frame, turn_to_edge, turn_to_top,
    },
    layout::Edge,
};

const SIZES: CardSizes = CardSizes {
    bar_length: 1000.0,
    screen_depth: 700.0,
    screen_margin: 12.0,
    gap: 14.0,
    max_curve_height: 7.0,
    corner_radius: 5.0,
};

fn origin(x: f32, w: f32, grow_direction: GrowDirection) -> Origin {
    Origin {
        box_rect: Rect::new(x, 5.0, w, 24.0),
        pill_rect: Rect::new(x + 20.0, 5.0, 30.0, 24.0),
        grow_direction,
    }
}

#[test]
fn a_card_grows_away_from_the_screens_edge() {
    let card_frame = |x, w, grow| open_frame(CardKind::Card, origin(x, w, grow), (300.0, 200.0), SIZES);
    assert_eq!(
        card_frame(100.0, 80.0, GrowDirection::Right),
        Rect::new(100.0, 5.0, 300.0, 224.0),
        "the row of tabs is more"
    );
    assert_eq!(card_frame(900.0, 80.0, GrowDirection::Left).x, 680.0);
    assert_eq!(card_frame(460.0, 80.0, GrowDirection::Both).x, 350.0);
    assert_eq!(card_frame(100.0, 400.0, GrowDirection::Right).w, 400.0, "as wide as its box at least");
    assert_eq!(
        closed_frame(
            CardKind::Card,
            origin(100.0, 80.0, GrowDirection::Right),
            card_frame(100.0, 80.0, GrowDirection::Right)
        )
        .w,
        80.0
    );
}

#[test]
fn a_card_stays_on_the_screen_and_on_its_tabs() {
    let card_frame = |x, w, grow, view| open_frame(CardKind::Card, origin(x, w, grow), view, SIZES);
    assert_eq!(card_frame(800.0, 80.0, GrowDirection::Right, (300.0, 200.0)).x, 688.0, "against the margin");
    assert_eq!(
        card_frame(8.0, 80.0, GrowDirection::Right, (300.0, 200.0)).x,
        8.0,
        "a box nearer the edge than the margin"
    );
    let wide = card_frame(500.0, 80.0, GrowDirection::Both, (3000.0, 3000.0));
    assert_eq!((wide.x, wide.w, wide.bottom()), (12.0, 976.0, 688.0), "no bigger than the screen");
}

#[test]
fn a_panel_is_under_its_pill() {
    let panel_frame =
        |x| open_frame(CardKind::Panel, origin(x, 80.0, GrowDirection::Right), (300.0, 200.0), SIZES);
    assert_eq!(panel_frame(400.0), Rect::new(285.0, 43.0, 300.0, 200.0));
    assert_eq!((panel_frame(90.0).x, panel_frame(820.0).x), (12.0, 688.0), "kept within the margins");
    assert_eq!(
        (panel_frame(5.0).x, panel_frame(920.0).x),
        (25.0, 670.0),
        "no room for the bridge's curve there: from its neck"
    );
    let corner_origin =
        Origin { pill_rect: Rect::new(5.0, 5.0, 30.0, 24.0), ..origin(5.0, 80.0, GrowDirection::Right) };
    assert_eq!(
        open_frame(CardKind::Panel, corner_origin, (300.0, 200.0), SIZES).x,
        12.0,
        "its side starts at the neck"
    );
}

#[test]
fn a_side_bars_card_is_level_with_its_pill() {
    let side_card_frame =
        |x, grow| open_frame(CardKind::SideCard, origin(x, 80.0, grow), (300.0, 200.0), SIZES);
    assert_eq!(
        side_card_frame(400.0, GrowDirection::Right),
        Rect::new(420.0, 43.0, 200.0, 300.0),
        "its height goes along the bar"
    );
    assert_eq!(side_card_frame(920.0, GrowDirection::Left).right(), 970.0, "at the bar's end it grows back");
    assert_eq!(side_card_frame(850.0, GrowDirection::Right).x, 788.0);
}

#[test]
fn rects_turn_to_every_edge() {
    let (rect, size) = (Rect::new(10.0, 5.0, 100.0, 24.0), (400.0, 300.0));
    assert_eq!(turn_to_edge(rect, Edge::Bottom, size), Rect::new(10.0, 271.0, 100.0, 24.0));
    assert_eq!(turn_to_edge(rect, Edge::Left, size), Rect::new(5.0, 10.0, 24.0, 100.0));
    assert_eq!(turn_to_edge(rect, Edge::Right, size), Rect::new(371.0, 10.0, 24.0, 100.0));
    for edge in Edge::ALL {
        let turned_rect = turn_to_edge(rect, edge, size);
        let (x, y) = turn_to_top(
            (turned_rect.x + turned_rect.w / 2.0, turned_rect.y + turned_rect.h / 2.0),
            edge,
            size,
        );
        assert!(rect.contains(x, y) && !rect.contains(x + 100.0, y), "{edge:?}");
    }
}

#[test]
fn the_heading_goes_where_theres_room() {
    let tabs = Rect::new(300.0, 5.0, 80.0, 24.0);
    assert_eq!(heading_space(Rect::new(300.0, 5.0, 300.0, 200.0), tabs), Rect::new(380.0, 5.0, 220.0, 24.0));
    assert_eq!(heading_space(Rect::new(80.0, 5.0, 300.0, 200.0), tabs), Rect::new(80.0, 5.0, 220.0, 24.0));
}

#[test]
fn the_bridge_is_under_its_pill_and_within_its_box() {
    let origin = origin(100.0, 70.0, GrowDirection::Right);
    let bridge = Bridge::new(origin, Rect::new(50.0, 43.0, 300.0, 100.0), 5.0, 7.0);
    assert_eq!(
        (bridge.left, bridge.right, bridge.is_at_left_end, bridge.is_at_right_end),
        (120.0, 150.0, false, false)
    );
    let only_pill = Origin { pill_rect: origin.box_rect, ..origin };
    let bridge = Bridge::new(only_pill, Rect::new(50.0, 43.0, 300.0, 100.0), 5.0, 7.0);
    assert_eq!((bridge.left, bridge.right), (107.0, 163.0));
    assert!(bridge.is_at_left_end && bridge.is_at_right_end);
    let (fill_path, border_path) = bridge.svg_paths();
    assert!(fill_path.contains(" 100 24 "), "the box's side flows into it: {fill_path}");
    assert!(
        border_path.contains("L100.5 10 A4.5 4.5 0 0 1 105 5.5 L165 5.5 "),
        "the line goes around the box: {border_path}"
    );
}

#[test]
fn the_bridge_is_narrowest_halfway() {
    let origin = origin(100.0, 70.0, GrowDirection::Right);
    for (length, max_curve_height, expected_height) in
        [(14.0, 7.0, 7.0), (14.0, 20.0, 7.0), (40.0, 7.0, 7.0), (3.0, 7.0, 1.5)]
    {
        let bridge = Bridge::new(origin, Rect::new(50.0, 29.0 + length, 300.0, 100.0), 5.0, max_curve_height);
        assert_eq!(
            (bridge.curve_height, bridge.left_curve_reach, bridge.right_curve_reach),
            (expected_height, 2.0 * expected_height, 2.0 * expected_height),
            "{length} long"
        );
    }
}

#[test]
fn the_bridge_goes_no_further_than_its_panel() {
    let open_panel = |x: f32| {
        let origin =
            Origin { pill_rect: Rect::new(x, 5.0, 60.0, 24.0), ..origin(x, 60.0, GrowDirection::Right) };
        let panel = open_frame(CardKind::Panel, origin, (300.0, 200.0), SIZES);
        (panel, Bridge::new(origin, panel, 5.0, 7.0))
    };
    // In a corner of the screen, the side of the panel continues straight from the bridge.
    let (panel, bridge) = open_panel(10.0);
    assert_eq!(
        (panel.x, bridge.left, bridge.left_curve_reach, bridge.right_curve_reach),
        (17.0, 17.0, 0.0, 14.0)
    );
    assert_eq!(bridge.square_corners(panel, 5.0), (true, false), "and no round corner is under it");
    let (panel, bridge) = open_panel(930.0);
    assert_eq!(
        (panel.right(), bridge.right, bridge.left_curve_reach, bridge.right_curve_reach),
        (983.0, 983.0, 14.0, 0.0)
    );
    assert_eq!(bridge.square_corners(panel, 5.0), (false, true));
    let (panel, bridge) = open_panel(40.0);
    assert_eq!((panel.x, bridge.left_curve_reach), (12.0, 14.0), "with room it flares");
    let middle_origin = origin(400.0, 80.0, GrowDirection::Right);
    let panel = open_frame(CardKind::Panel, middle_origin, (300.0, 200.0), SIZES);
    assert_eq!(Bridge::new(middle_origin, panel, 5.0, 7.0).square_corners(panel, 12.0), (false, false));
}

#[test]
fn easing_starts_quick_and_ends() {
    assert_eq!(
        (eased_progress(0.0, 280.0), eased_progress(280.0, 280.0), eased_progress(5.0, 0.0)),
        (0.0, 1.0, 1.0)
    );
    assert!(eased_progress(140.0, 280.0) > 0.8);
}
