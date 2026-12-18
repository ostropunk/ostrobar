//! Where a card or a panel goes, and how it gets there. Everything is reckoned as for a bar along the
//! top ([`Rect::x`] along the bar, [`Rect::y`] away from the screen's edge), then [`turned`] to the
//! bar's own edge.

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

    /// On the way to another, `t` from 0 to 1.
    pub fn toward(self, to: Self, t: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Self::new(mix(self.x, to.x), mix(self.y, to.y), mix(self.w, to.w), mix(self.h, to.h))
    }
}

/// Origin a bar along the top to this edge, in a window this big. Its own inverse but for the size.
pub fn turned(r: Rect, edge: Edge, (width, height): (f32, f32)) -> Rect {
    match edge {
        Edge::Top => r,
        Edge::Bottom => Rect { y: height - r.bottom(), ..r },
        Edge::Left => Rect::new(r.y, r.x, r.h, r.w),
        Edge::Right => Rect::new(width - r.bottom(), r.x, r.h, r.w),
    }
}

/// A point of the window, as on a bar along the top.
pub fn straightened((x, y): (f32, f32), edge: Edge, (width, height): (f32, f32)) -> (f32, f32) {
    match edge {
        Edge::Top => (x, y),
        Edge::Bottom => (x, height - y),
        Edge::Left => (y, x),
        Edge::Right => (y, width - x),
    }
}

/// Which way a card grows from its box: away from the screen's edge the box is at.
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
    /// Grown out of the box, its tabs along the top.
    Card,
    /// Under the bar, joined to its pill by a bridge.
    Panel,
    /// A side bar's: beside its pill.
    Beside,
}

/// The theme's sizes that count here.
#[derive(Debug, Clone, Copy, Default)]
pub struct Measures {
    /// How long the bar is, and how far into the screen there's room.
    pub length: f32,
    pub depth: f32,
    /// Kept free at the screen's edges.
    pub margin: f32,
    /// Origin a panel to its box, and from a card beside a bar to that.
    pub gap: f32,
    /// How high a bridge's curves are at most, and a panel's corners' radius.
    pub flare: f32,
    pub radius: f32,
}

/// Where it's opened from: its box, and its pill in that.
#[derive(Debug, Clone, Copy)]
pub struct Origin {
    pub boxed: Rect,
    pub pill: Rect,
    pub grow: Grow,
}

/// The open frame, for a view of this size (a card's without the box's row of tabs).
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
            // (never off its own tabs: at the very edge those may be nearer it than the margin)
            let x = on_screen(left, width, m).min(boxed.x).max(boxed.right() - width);
            Rect::new(x, boxed.y, width, height)
        }
        Kind::Panel => {
            let width = width.min(m.length - 2.0 * m.margin);
            let y = boxed.bottom() + m.gap;
            let x = on_screen((pill.x + (pill.w - width) / 2.0).round(), width, m);
            // (never off its own pill: at the very edge that may be nearer it than the margin)
            let x = beside_neck(x.min(pill.x).max(pill.right() - width), width, from, m);
            Rect::new(x, y, width, height.min(m.depth - m.margin - y))
        }
        Kind::Beside => {
            // (the view's width goes away from the bar, its height along it)
            let y = boxed.bottom() + m.gap;
            let along = height.min(m.length - 2.0 * m.margin);
            let up = grow == Grow::Left;
            let want = if up { pill.right() - along } else { pill.x };
            // its pill may be nearer the screen's end than the margin: level with that all the same
            let fits = if up { want >= m.margin } else { want + along <= m.length - m.margin };
            let x = if fits { want } else { on_screen(want, along, m) };
            Rect::new(x, y, along, width.min(m.depth - m.margin - y))
        }
    }
}

/// How high a view may be at most.
pub fn room(kind: Kind, boxed: Rect, m: Measures) -> f32 {
    match kind {
        Kind::Card => m.depth - m.margin - boxed.bottom(),
        Kind::Panel => m.depth - m.margin - boxed.bottom() - m.gap,
        Kind::Beside => m.length - 2.0 * m.margin,
    }
}

/// Where it is closed, and grows from.
pub fn closed(kind: Kind, from: Origin, open: Rect) -> Rect {
    match kind {
        Kind::Card => from.boxed,
        // (it fades)
        Kind::Panel => open,
        Kind::Beside => Rect::new(from.pill.x, open.y, from.pill.w, 0.0),
    }
}

/// Within the margins, or in the middle when it's longer than that.
fn on_screen(left: f32, width: f32, m: Measures) -> f32 {
    let last = m.length - m.margin - width;
    if last < m.margin { ((m.length - width) / 2.0).round() } else { left.clamp(m.margin, last) }
}

/// The free part of a card's top row, beside the tabs: the wider side of them. For its heading.
pub fn beside_tabs(card: Rect, tabs: Rect) -> Rect {
    let (left, right) = (tabs.x - card.x, card.right() - tabs.right());
    let (x, w) = if left > right { (card.x, left) } else { (tabs.right(), right) };
    Rect::new(x, card.y, w, tabs.h)
}

/// At a screen's corner a panel may have no room for the bridge's curve on one side: there its side starts at the neck, which
/// goes straight on down into it.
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

/// How high a bridge's curves are, and its sides where it's narrowest.
fn neck(Origin { boxed, pill, .. }: Origin, length: f32, flare: f32) -> (f32, f32, f32) {
    // (no more than there's room for: half its length each, and a neck left between them)
    let flare = flare.min(length / 2.0).min(boxed.w / 3.0).max(0.0);
    (flare, pill.x.max(boxed.x + flare), pill.right().min(boxed.right() - flare))
}

/// How far a bridge's curve reaches along its panel, for how high it is.
const REACH: f32 = 2.0;

/// The bridge from a pill to its panel: curves as high at both, so it's narrowest halfway. Those at
/// the panel reach further out and flow into its edge.
#[derive(Debug, Clone, Copy)]
pub struct Bridge {
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
    /// The box it comes from, and its corners' radius.
    pub boxed: Rect,
    pub radius: f32,
    /// Where a curve starts at the box's corner: the side flows into it.
    pub at_left_end: bool,
    pub at_right_end: bool,
    /// How high the curves are, and how far out they reach on the panel: at its ends only as far as that goes.
    pub flare: f32,
    pub flare_left: f32,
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

    /// Whether it meets the panel at a corner that's round so far in, left and right: that one's square then.
    pub fn corners(&self, panel: Rect, radius: f32) -> (bool, bool) {
        (
            self.left - self.flare_left < panel.x + radius,
            self.right + self.flare_right > panel.right() - radius,
        )
    }

    /// What's filled, and the panel's border carried on up the bridge and around the box: SVG paths.
    pub fn paths(&self) -> (String, String) {
        let Self { left, right, top, bottom, boxed, radius, flare, .. } = *self;
        let (out_left, out_right) = (left - self.flare_left, right + self.flare_right);
        // (a bit into the panel and the box, so there's no gap)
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
        // (inside the edge, as the panel's)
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

    /// Its left side, so far inside its edge, from the panel up to the box.
    fn left_side(&self, inside: f32) -> String {
        let (x, b, f) = (self.left + inside, self.bottom + inside, self.flare);
        // (from flat on the panel to upright at the neck, softer the further out)
        let out = self.flare_left + inside;
        // (with none the panel's side starts here: straight on into it)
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

    /// And its right, from the box down to the panel.
    fn right_side(&self, inside: f32) -> String {
        let (x, b, f) = (self.right - inside, self.bottom + inside, self.flare);
        let out = self.flare_right + inside;
        // (with none the panel's side starts here: straight on into it)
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

/// How far an animation is after this long: quick at first, then slower.
pub fn ease(ms: f32, all: f32) -> f32 {
    if ms >= all { 1.0 } else { 1.0 - (1.0 - (ms / all).max(0.0)).powi(3) }
}
