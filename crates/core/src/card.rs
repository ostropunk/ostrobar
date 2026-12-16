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
            let x = x.min(pill.x).max(pill.right() - width);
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

/// The bridge from a pill to its panel. At the box's own end the box's side runs on down into the neck.
#[derive(Debug, Clone, Copy)]
pub struct Bridge {
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
    pub at_left_end: bool,
    pub at_right_end: bool,
    /// The box's corners, and the flares into the box and into the panel: at its ends only as far as the panel goes.
    pub radius: f32,
    pub flare_top: f32,
    pub flare_left: f32,
    pub flare_right: f32,
}

impl Bridge {
    pub fn new(from: Origin, panel: Rect, radius: f32, flare_top: f32, flare_bottom: f32) -> Self {
        let Origin { boxed, pill, .. } = from;
        let (left, right) = (pill.x.max(boxed.x + flare_top), pill.right().min(boxed.right() - flare_top));
        // (a short neck has no room for both)
        let flare = flare_bottom.min(panel.y - boxed.bottom() - flare_top).max(0.0);
        Self {
            left,
            right,
            top: boxed.bottom(),
            bottom: panel.y,
            at_left_end: pill.x <= boxed.x + flare_top,
            at_right_end: pill.right() >= boxed.right() - flare_top,
            radius,
            flare_top,
            flare_left: flare.min(left - panel.x).max(0.0),
            flare_right: flare.min(panel.right() - right).max(0.0),
        }
    }

    /// Whether it meets the panel at a corner that's round so far in, left and right: that one's square then.
    pub fn corners(&self, panel: Rect, radius: f32) -> (bool, bool) {
        (
            self.left - self.flare_left < panel.x + radius,
            self.right + self.flare_right > panel.right() - radius,
        )
    }

    /// What's filled, and the panel's border carried on up both flares: SVG paths.
    pub fn paths(&self) -> (String, String) {
        let Self { left: l, right: r, top: t, bottom: b, radius, flare_top: ft, .. } = *self;
        let (fl, fr) = (self.flare_left, self.flare_right);
        // (a quarter of a circle as a curve)
        let k = 0.5523 * ft;
        let s = 0.6 * (radius + ft);
        let up = |end: bool| if end { t - radius } else { t };
        let (lt, rt) = (up(self.at_left_end), up(self.at_right_end));
        let curve = |end: bool, top: f32| if end { (0.0, top + s, s) } else { (k, top, k) };
        let (lx, ly, ln) = curve(self.at_left_end, lt);
        let (rx, ry, rn) = curve(self.at_right_end, rt);
        let fill = format!(
            "M{} {} L{} {lt} C{} {ly} {l} {} {l} {} L{l} {} A{fl} {fl} 0 0 1 {} {b} L{} {} L{} {} L{} {b} \
             A{fr} {fr} 0 0 1 {r} {} L{r} {} C{r} {} {} {ry} {} {rt} L{} {} Z",
            l - ft,
            t - 1.0,
            l - ft,
            l - ft + lx,
            t + ft - ln,
            t + ft,
            b - fl,
            l - fl,
            l - fl,
            b + 1.5,
            r + fr,
            b + 1.5,
            r + fr,
            b - fr,
            t + ft,
            t + ft - rn,
            r + ft - rx,
            r + ft,
            r + ft,
            t - 1.0,
        );
        let (b, l, r, fl, fr) = (b + 0.5, l - 0.5, r + 0.5, fl + 0.5, fr + 0.5);
        let line = format!(
            "M{} {b} A{fl} {fl} 0 0 0 {l} {} M{} {b} A{fr} {fr} 0 0 1 {r} {}",
            l - fl,
            b - fl,
            r + fr,
            b - fr
        );
        (fill, line)
    }
}

/// How far an animation is after this long: quick at first, then slower.
pub fn ease(ms: f32, all: f32) -> f32 {
    if ms >= all { 1.0 } else { 1.0 - (1.0 - (ms / all).max(0.0)).powi(3) }
}
