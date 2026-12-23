//! Works out where a card or a panel is placed, and how it gets there. Everything is calculated as if the bar
//! were along the top: [`Rect::x`] is along the bar, and [`Rect::y`] is away from the screen's edge. The
//! result is then [`turned`] to the edge that the bar is at.

use crate::layout::Edge;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(self) -> f32 {
        self.y + self.h
    }

    pub fn has(self, x: f32, y: f32) -> bool {
        (self.x..self.right()).contains(&x) && (self.y..self.bottom()).contains(&y)
    }

    /// Returns a rectangle on the way to another one. `t` goes from 0 to 1.
    pub fn toward(self, to: Self, t: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Self::new(mix(self.x, to.x), mix(self.y, to.y), mix(self.w, to.w), mix(self.h, to.h))
    }
}

/// Converts a rectangle from a bar along the top to a bar at `edge`. The last argument is the size of the
/// window.
pub fn turned(r: Rect, edge: Edge, (width, height): (f32, f32)) -> Rect {
    match edge {
        Edge::Top => r,
        Edge::Bottom => Rect { y: height - r.bottom(), ..r },
        Edge::Left => Rect::new(r.y, r.x, r.h, r.w),
        Edge::Right => Rect::new(width - r.bottom(), r.x, r.h, r.w),
    }
}

/// Converts a point in the window to where it would be if the bar were along the top.
pub fn straightened((x, y): (f32, f32), edge: Edge, (width, height): (f32, f32)) -> (f32, f32) {
    match edge {
        Edge::Top => (x, y),
        Edge::Bottom => (x, height - y),
        Edge::Left => (y, x),
        Edge::Right => (y, width - x),
    }
}

/// Which way a card grows from its box. It grows away from the edge of the screen that the box is nearest to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grow {
    Right,
    Left,
    Both,
}

impl Grow {
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "right" => Some(Self::Right),
            "left" => Some(Self::Left),
            "center" => Some(Self::Both),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Grows out of the box. The box's tabs become the card's top row.
    Card,
    /// Is under the bar, and a bridge connects it to its pill.
    Panel,
    /// Is beside its pill, on a bar at the left or right edge.
    Beside,
}

/// The sizes from the theme that are needed here.
#[derive(Debug, Clone, Copy, Default)]
pub struct Measures {
    /// The length of the bar.
    pub length: f32,
    /// How far into the screen a card can reach.
    pub depth: f32,
    /// The space to leave free at the edges of the screen.
    pub margin: f32,
    /// The space between a panel and its box, or between a side bar and the card beside it.
    pub gap: f32,
    /// The greatest height of a bridge's curves.
    pub flare: f32,
    /// The radius of a panel's corners.
    pub radius: f32,
}

/// What a card is opened from: a box, and the pill in it.
#[derive(Debug, Clone, Copy)]
pub struct Origin {
    pub boxed: Rect,
    pub pill: Rect,
    pub grow: Grow,
}

/// Returns the frame of an open card or panel, for a view of a certain size. The size of a `Card` doesn't
/// include the box's row of tabs.
pub fn frame(kind: Kind, from: Origin, (width, height): (f32, f32), m: Measures) -> Rect {
    let Origin { boxed, pill, grow } = from;
    match kind {
        Kind::Card => {
            let width = width.min(m.length - 2.0 * m.margin).max(boxed.w);
            let left = match grow {
                Grow::Right => boxed.x,
                Grow::Left => boxed.right() - width,
                Grow::Both => (boxed.x + (boxed.w - width) / 2.0).round(),
            };
            let height = (boxed.h + height).min(m.depth - m.margin - boxed.y);
            // The card must always cover its own tabs. At the very edge of the screen, they may be closer to
            // it than the margin.
            let x = on_screen(left, width, m).min(boxed.x).max(boxed.right() - width);
            Rect::new(x, boxed.y, width, height)
        }
        Kind::Panel => {
            let width = width.min(m.length - 2.0 * m.margin);
            let y = boxed.bottom() + m.gap;
            let x = on_screen((pill.x + (pill.w - width) / 2.0).round(), width, m);
            // The panel must always reach its own pill. At the very edge of the screen, the pill may be
            // closer to it than the margin.
            let x = beside_neck(x.min(pill.x).max(pill.right() - width), width, from, m);
            Rect::new(x, y, width, height.min(m.depth - m.margin - y))
        }
        Kind::Beside => {
            // On a side bar, the view's width is away from the bar, and its height is along it.
            let y = boxed.bottom() + m.gap;
            let along = height.min(m.length - 2.0 * m.margin);
            let up = grow == Grow::Left;
            let want = if up { pill.right() - along } else { pill.x };
            // The card is lined up with its pill, even if the pill is closer to the end of the screen than
            // the margin.
            let fits = if up { want >= m.margin } else { want + along <= m.length - m.margin };
            let x = if fits { want } else { on_screen(want, along, m) };
            Rect::new(x, y, along, width.min(m.depth - m.margin - y))
        }
    }
}

/// Returns the greatest height that a view can have.
pub fn room(kind: Kind, boxed: Rect, m: Measures) -> f32 {
    match kind {
        Kind::Card => m.depth - m.margin - boxed.bottom(),
        Kind::Panel => m.depth - m.margin - boxed.bottom() - m.gap,
        Kind::Beside => m.length - 2.0 * m.margin,
    }
}

/// Returns the frame when the card is closed, which is what it grows from.
pub fn closed(kind: Kind, from: Origin, open: Rect) -> Rect {
    match kind {
        Kind::Card => from.boxed,
        // A panel fades in, so its frame doesn't change.
        Kind::Panel => open,
        Kind::Beside => Rect::new(from.pill.x, open.y, from.pill.w, 0.0),
    }
}

/// Keeps a card within the margins. If it is too long for that, it is centred.
fn on_screen(left: f32, width: f32, m: Measures) -> f32 {
    let last = m.length - m.margin - width;
    if last < m.margin { ((m.length - width) / 2.0).round() } else { left.clamp(m.margin, last) }
}

/// Returns the free part of a card's top row, for the card's heading. It is on the side of the tabs that has
/// more room.
pub fn beside_tabs(card: Rect, tabs: Rect) -> Rect {
    let (left, right) = (tabs.x - card.x, card.right() - tabs.right());
    let (x, w) = if left > right { (card.x, left) } else { (tabs.right(), right) };
    Rect::new(x, card.y, w, tabs.h)
}

/// Moves a panel so that its side starts at the bridge's neck, if there is no room for the bridge's curve on
/// that side. This happens in the corners of the screen. The neck then continues straight down into the side
/// of the panel.
fn beside_neck(x: f32, width: f32, from: Origin, m: Measures) -> f32 {
    let (flare, left, right) = neck(from, m.gap, m.flare);
    let room = REACH * flare + m.radius;
    if left - x < room && left + width <= m.length - m.margin && left + width - right >= room {
        left
    } else if x + width - right < room && right - width >= m.margin && left - (right - width) >= room {
        right - width
    } else {
        x
    }
}

/// Returns the height of a bridge's curves, and the positions of its left and right sides where it is
/// narrowest.
fn neck(Origin { boxed, pill, .. }: Origin, length: f32, flare: f32) -> (f32, f32, f32) {
    // Two curves have to fit in the length of the bridge, and there has to be a neck left between the sides.
    let flare = flare.min(length / 2.0).min(boxed.w / 3.0).max(0.0);
    (flare, pill.x.max(boxed.x + flare), pill.right().min(boxed.right() - flare))
}

/// How far a bridge's curve reaches along the panel, as a multiple of its height.
const REACH: f32 = 2.0;

/// The bridge from a pill to its panel. The curves are equally high at both ends, so the bridge is narrowest
/// halfway. The curves at the panel reach further out, and flow into its edge.
#[derive(Debug, Clone, Copy)]
pub struct Bridge {
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
    /// The box that the bridge comes from.
    pub boxed: Rect,
    /// The radius of the box's corners.
    pub radius: f32,
    /// Whether the left curve would start at the box's rounded corner. The side of the bridge then flows into
    /// the side of the box instead.
    pub at_left_end: bool,
    /// The same for the right curve.
    pub at_right_end: bool,
    /// The height of the curves.
    pub flare: f32,
    /// How far the left curve reaches out along the panel. It never reaches past the panel's end.
    pub flare_left: f32,
    /// The same for the right curve.
    pub flare_right: f32,
}

impl Bridge {
    pub fn new(from: Origin, panel: Rect, radius: f32, flare: f32) -> Self {
        let boxed = from.boxed;
        let (top, bottom) = (boxed.bottom(), panel.y);
        let (flare, left, right) = neck(from, bottom - top, flare);
        Self {
            left,
            right,
            top,
            bottom,
            boxed,
            radius,
            at_left_end: left - flare < boxed.x + radius,
            at_right_end: right + flare > boxed.right() - radius,
            flare,
            flare_left: (REACH * flare).min(left - panel.x).max(0.0),
            flare_right: (REACH * flare).min(panel.right() - right).max(0.0),
        }
    }

    /// Whether the bridge meets the panel at its left and right corners, which are rounded with `radius`.
    /// Such a corner must be drawn square.
    pub fn corners(&self, panel: Rect, radius: f32) -> (bool, bool) {
        (
            self.left - self.flare_left < panel.x + radius,
            self.right + self.flare_right > panel.right() - radius,
        )
    }

    /// Returns two SVG paths. The first is the area to fill. The second is the border, which continues from
    /// the panel up along the bridge and around the box.
    pub fn paths(&self) -> (String, String) {
        let Self { left, right, top, bottom, boxed, radius, flare, .. } = *self;
        let (out_left, out_right) = (left - self.flare_left, right + self.flare_right);
        // The area reaches a little into the panel and the box, so that no gap is visible.
        let (into, over) = (bottom + 1.5, top - 1.0);
        let across = match (self.at_left_end, self.at_right_end) {
            (true, true) => String::new(),
            (true, false) => format!("L{} {over}", right + flare),
            (false, true) => format!("L{} {over}", left - flare),
            (false, false) => format!("L{} {over} L{} {over}", left - flare, right + flare),
        };
        let fill = format!(
            "M{out_left} {into} L{} {across} L{} L{out_right} {into} Z",
            self.left_side(0.0),
            self.right_side(0.0)
        );
        // The line is drawn just inside the edge, like the panel's border.
        let i = 0.5;
        let (x, y, end, low) = (boxed.x + i, boxed.y + i, boxed.right() - i, top - radius);
        let (near, far, r) = (boxed.x + radius, boxed.right() - radius, radius - i);
        let corner = format!("A{r} {r} 0 0 1");
        let from =
            if self.at_left_end { String::new() } else { format!("L{near} {} {corner} {x} {low}", top - i) };
        let to = if self.at_right_end {
            String::new()
        } else {
            format!("L{end} {low} {corner} {far} {}", top - i)
        };
        let high = boxed.y + radius;
        let line = format!(
            "M{} {from} L{x} {high} {corner} {near} {y} L{far} {y} {corner} {end} {high} {to} L{}",
            self.left_side(i),
            self.right_side(i)
        );
        (fill, line)
    }

    /// Returns the path of the left side, from the panel up to the box. `inside` is how far inside the edge
    /// it is.
    fn left_side(&self, inside: f32) -> String {
        let (x, b, f) = (self.left + inside, self.bottom + inside, self.flare);
        // The curve is flat at the panel and upright at the neck. It is softer the further out it reaches.
        let out = self.flare_left + inside;
        // Without a curve, the panel's side starts here, and the bridge goes straight into it.
        let (b, out) = if self.flare_left > 0.0 { (b, out) } else { (b + 1.0, 0.0) };
        let low =
            format!("{} {b} C{} {b} {x} {} {x} {}", x - out, x - 0.35 * out, b - 0.25 * f, self.bottom - f);
        let (neck, r) = (self.top + f, f + inside);
        if !self.at_left_end {
            return format!("{low} L{x} {neck} A{r} {r} 0 0 0 {} {}", self.left - f, self.top - inside);
        }
        let (side, end, bend) = (self.boxed.x + inside, self.top - self.radius, 0.4 * (self.radius + f));
        format!("{low} L{x} {neck} C{x} {} {side} {} {side} {end}", neck - bend, end + bend)
    }

    /// Returns the path of the right side, from the box down to the panel.
    fn right_side(&self, inside: f32) -> String {
        let (x, b, f) = (self.right - inside, self.bottom + inside, self.flare);
        let out = self.flare_right + inside;
        // Without a curve, the panel's side starts here, and the bridge goes straight into it.
        let (b, out) = if self.flare_right > 0.0 { (b, out) } else { (b + 1.0, 0.0) };
        let low =
            format!("{x} {} C{x} {} {} {b} {} {b}", self.bottom - f, b - 0.25 * f, x + 0.35 * out, x + out);
        let (neck, r) = (self.top + f, f + inside);
        if !self.at_right_end {
            return format!("{} {} A{r} {r} 0 0 0 {x} {neck} L{low}", self.right + f, self.top - inside);
        }
        let (side, end, bend) =
            (self.boxed.right() - inside, self.top - self.radius, 0.4 * (self.radius + f));
        format!("{side} {end} C{side} {} {x} {} {x} {neck} L{low}", end + bend, neck - bend)
    }
}

/// Returns how far an animation of `all` milliseconds has come after `ms`, from 0 to 1. It is quick at first,
/// and then slower.
pub fn ease(ms: f32, all: f32) -> f32 {
    if ms >= all { 1.0 } else { 1.0 - (1.0 - (ms / all).max(0.0)).powi(3) }
}
