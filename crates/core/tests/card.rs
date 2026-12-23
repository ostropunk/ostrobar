//! Tests where cards and panels are placed.

use ostrobar_core::{
    card::{
        Bridge, Grow, Kind, Measures, Origin, Rect, beside_tabs, closed, ease, frame, straightened, turned,
    },
    layout::Edge,
};

const M: Measures =
    Measures { length: 1000.0, depth: 700.0, margin: 12.0, gap: 14.0, flare: 7.0, radius: 5.0 };

fn from(x: f32, w: f32, grow: Grow) -> Origin {
    Origin { boxed: Rect::new(x, 5.0, w, 24.0), pill: Rect::new(x + 20.0, 5.0, 30.0, 24.0), grow }
}

#[test]
fn a_card_grows_away_from_the_screens_edge() {
    let at = |x, w, grow| frame(Kind::Card, from(x, w, grow), (300.0, 200.0), M);
    assert_eq!(at(100.0, 80.0, Grow::Right), Rect::new(100.0, 5.0, 300.0, 224.0), "the row of tabs is more");
    assert_eq!(at(900.0, 80.0, Grow::Left).x, 680.0);
    assert_eq!(at(460.0, 80.0, Grow::Both).x, 350.0);
    assert_eq!(at(100.0, 400.0, Grow::Right).w, 400.0, "as wide as its box at least");
    assert_eq!(closed(Kind::Card, from(100.0, 80.0, Grow::Right), at(100.0, 80.0, Grow::Right)).w, 80.0);
}

#[test]
fn a_card_stays_on_the_screen_and_on_its_tabs() {
    let at = |x, w, grow, view| frame(Kind::Card, from(x, w, grow), view, M);
    assert_eq!(at(800.0, 80.0, Grow::Right, (300.0, 200.0)).x, 688.0, "against the margin");
    assert_eq!(at(8.0, 80.0, Grow::Right, (300.0, 200.0)).x, 8.0, "a box nearer the edge than the margin");
    let wide = at(500.0, 80.0, Grow::Both, (3000.0, 3000.0));
    assert_eq!((wide.x, wide.w, wide.bottom()), (12.0, 976.0, 688.0), "no bigger than the screen");
}

#[test]
fn a_panel_is_under_its_pill() {
    let at = |x| frame(Kind::Panel, from(x, 80.0, Grow::Right), (300.0, 200.0), M);
    assert_eq!(at(400.0), Rect::new(285.0, 43.0, 300.0, 200.0));
    assert_eq!((at(90.0).x, at(820.0).x), (12.0, 688.0), "kept within the margins");
    assert_eq!(
        (at(5.0).x, at(920.0).x),
        (25.0, 670.0),
        "no room for the bridge's curve there: from its neck"
    );
    let nearest = Origin { pill: Rect::new(5.0, 5.0, 30.0, 24.0), ..from(5.0, 80.0, Grow::Right) };
    assert_eq!(frame(Kind::Panel, nearest, (300.0, 200.0), M).x, 12.0, "its side starts at the neck");
}

#[test]
fn a_side_bars_card_is_level_with_its_pill() {
    let at = |x, grow| frame(Kind::Beside, from(x, 80.0, grow), (300.0, 200.0), M);
    assert_eq!(at(400.0, Grow::Right), Rect::new(420.0, 43.0, 200.0, 300.0), "its height goes along the bar");
    assert_eq!(at(920.0, Grow::Left).right(), 970.0, "at the bar's end it grows back");
    assert_eq!(at(850.0, Grow::Right).x, 788.0);
}

#[test]
fn every_edge_is_the_top_turned() {
    let (r, size) = (Rect::new(10.0, 5.0, 100.0, 24.0), (400.0, 300.0));
    assert_eq!(turned(r, Edge::Bottom, size), Rect::new(10.0, 271.0, 100.0, 24.0));
    assert_eq!(turned(r, Edge::Left, size), Rect::new(5.0, 10.0, 24.0, 100.0));
    assert_eq!(turned(r, Edge::Right, size), Rect::new(371.0, 10.0, 24.0, 100.0));
    for edge in Edge::ALL {
        let t = turned(r, edge, size);
        let (x, y) = straightened((t.x + t.w / 2.0, t.y + t.h / 2.0), edge, size);
        assert!(r.has(x, y) && !r.has(x + 100.0, y), "{edge:?}");
    }
}

#[test]
fn the_heading_goes_where_theres_room() {
    let tabs = Rect::new(300.0, 5.0, 80.0, 24.0);
    assert_eq!(beside_tabs(Rect::new(300.0, 5.0, 300.0, 200.0), tabs), Rect::new(380.0, 5.0, 220.0, 24.0));
    assert_eq!(beside_tabs(Rect::new(80.0, 5.0, 300.0, 200.0), tabs), Rect::new(80.0, 5.0, 220.0, 24.0));
}

#[test]
fn the_bridge_is_under_its_pill_and_within_its_box() {
    let from = from(100.0, 70.0, Grow::Right);
    let b = Bridge::new(from, Rect::new(50.0, 43.0, 300.0, 100.0), 5.0, 7.0);
    assert_eq!((b.left, b.right, b.at_left_end, b.at_right_end), (120.0, 150.0, false, false));
    let alone = Origin { pill: from.boxed, ..from };
    let b = Bridge::new(alone, Rect::new(50.0, 43.0, 300.0, 100.0), 5.0, 7.0);
    assert_eq!((b.left, b.right), (107.0, 163.0));
    assert!(b.at_left_end && b.at_right_end);
    let (fill, line) = b.paths();
    assert!(fill.contains(" 100 24 "), "the box's side flows into it: {fill}");
    assert!(
        line.contains("L100.5 10 A4.5 4.5 0 0 1 105 5.5 L165 5.5 "),
        "the line goes around the box: {line}"
    );
}

#[test]
fn the_bridge_is_narrowest_halfway() {
    let from = from(100.0, 70.0, Grow::Right);
    for (length, flare, curve) in [(14.0, 7.0, 7.0), (14.0, 20.0, 7.0), (40.0, 7.0, 7.0), (3.0, 7.0, 1.5)] {
        let b = Bridge::new(from, Rect::new(50.0, 29.0 + length, 300.0, 100.0), 5.0, flare);
        assert_eq!(
            (b.flare, b.flare_left, b.flare_right),
            (curve, 2.0 * curve, 2.0 * curve),
            "{length} long"
        );
    }
}

#[test]
fn the_bridge_goes_no_further_than_its_panel() {
    let open = |x: f32| {
        let first = Origin { pill: Rect::new(x, 5.0, 60.0, 24.0), ..from(x, 60.0, Grow::Right) };
        let panel = frame(Kind::Panel, first, (300.0, 200.0), M);
        (panel, Bridge::new(first, panel, 5.0, 7.0))
    };
    // In a corner of the screen, the side of the panel continues straight from the bridge.
    let (panel, b) = open(10.0);
    assert_eq!((panel.x, b.left, b.flare_left, b.flare_right), (17.0, 17.0, 0.0, 14.0));
    assert_eq!(b.corners(panel, 5.0), (true, false), "and no round corner is under it");
    let (panel, b) = open(930.0);
    assert_eq!((panel.right(), b.right, b.flare_left, b.flare_right), (983.0, 983.0, 14.0, 0.0));
    assert_eq!(b.corners(panel, 5.0), (false, true));
    let (panel, b) = open(40.0);
    assert_eq!((panel.x, b.flare_left), (12.0, 14.0), "with room it flares");
    let middle = from(400.0, 80.0, Grow::Right);
    let panel = frame(Kind::Panel, middle, (300.0, 200.0), M);
    assert_eq!(Bridge::new(middle, panel, 5.0, 7.0).corners(panel, 12.0), (false, false));
}

#[test]
fn easing_starts_quick_and_ends() {
    assert_eq!((ease(0.0, 280.0), ease(280.0, 280.0), ease(5.0, 0.0)), (0.0, 1.0, 1.0));
    assert!(ease(140.0, 280.0) > 0.8);
}
