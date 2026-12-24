//! Works out where a card or a panel is placed, and how it gets there. Everything is calculated as if the bar
//! were along the top: [`Rect::border_left`] is along the bar, and [`Rect::border_top`] is away from the screen's edge. The
//! result is then [`turn_to_edge`] to the edge that the bar is at.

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

    pub fn contains(self, x: f32, y: f32) -> bool {
        (self.x..self.right()).contains(&x) && (self.y..self.bottom()).contains(&y)
    }

    /// Returns a rectangle on the way to another one. `progress` goes from 0 to 1.
    pub fn toward(self, target: Self, progress: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * progress;
        Self::new(mix(self.x, target.x), mix(self.y, target.y), mix(self.w, target.w), mix(self.h, target.h))
    }
}

/// Converts a rectangle from a bar along the top to a bar at `edge`. The last argument is the size of the
/// window.
pub fn turn_to_edge(rect: Rect, edge: Edge, (width, height): (f32, f32)) -> Rect {
    match edge {
        Edge::Top => rect,
        Edge::Bottom => Rect { y: height - rect.bottom(), ..rect },
        Edge::Left => Rect::new(rect.y, rect.x, rect.h, rect.w),
        Edge::Right => Rect::new(width - rect.bottom(), rect.x, rect.h, rect.w),
    }
}

/// Converts a point in the window to where it would be if the bar were along the top.
pub fn turn_to_top((x, y): (f32, f32), edge: Edge, (width, height): (f32, f32)) -> (f32, f32) {
    match edge {
        Edge::Top => (x, y),
        Edge::Bottom => (x, height - y),
        Edge::Left => (y, x),
        Edge::Right => (y, width - x),
    }
}

/// Which way a card grows from its box. It grows away from the edge of the screen that the box is nearest to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrowDirection {
    Right,
    Left,
    Both,
}

impl GrowDirection {
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "right" => Some(Self::Right),
            "left" => Some(Self::Left),
            "center" => Some(Self::Both),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardKind {
    /// Grows out of the box. The box's tabs become the card's top row.
    Card,
    /// Is under the bar, and a bridge connects it to its pill.
    Panel,
    /// Is beside its pill, on a bar at the left or right edge.
    SideCard,
}

/// The sizes from the theme that are needed here.
#[derive(Debug, Clone, Copy, Default)]
pub struct CardSizes {
    /// The length of the bar.
    pub bar_length: f32,
    /// How far into the screen a card can reach.
    pub screen_depth: f32,
    /// The space to leave free at the edges of the screen.
    pub screen_margin: f32,
    /// The space between a panel and its box, or between a side bar and the card beside it.
    pub gap: f32,
    /// The greatest height of a bridge's curves.
    pub max_curve_height: f32,
    /// The radius of a panel's corners.
    pub corner_radius: f32,
}

/// What a card is opened from: a box, and the pill in it.
#[derive(Debug, Clone, Copy)]
pub struct Origin {
    pub box_rect: Rect,
    pub pill_rect: Rect,
    pub grow_direction: GrowDirection,
}

/// Returns the frame of an open card or panel, for a view of a certain size. The size of a `Card` doesn't
/// include the box's row of tabs.
pub fn open_frame(kind: CardKind, origin: Origin, (width, height): (f32, f32), sizes: CardSizes) -> Rect {
    let Origin { box_rect, pill_rect, grow_direction } = origin;
    match kind {
        CardKind::Card => {
            let width = width.min(sizes.bar_length - 2.0 * sizes.screen_margin).max(box_rect.w);
            let left = match grow_direction {
                GrowDirection::Right => box_rect.x,
                GrowDirection::Left => box_rect.right() - width,
                GrowDirection::Both => (box_rect.x + (box_rect.w - width) / 2.0).round(),
            };
            let height = (box_rect.h + height).min(sizes.screen_depth - sizes.screen_margin - box_rect.y);
            // The card must always cover its own tabs. At the very edge of the screen, they may be closer to
            // it than the margin.
            let x = keep_on_screen(left, width, sizes).min(box_rect.x).max(box_rect.right() - width);
            Rect::new(x, box_rect.y, width, height)
        }
        CardKind::Panel => {
            let width = width.min(sizes.bar_length - 2.0 * sizes.screen_margin);
            let y = box_rect.bottom() + sizes.gap;
            let x = keep_on_screen((pill_rect.x + (pill_rect.w - width) / 2.0).round(), width, sizes);
            // The panel must always reach its own pill. At the very edge of the screen, the pill may be
            // closer to it than the margin.
            let x = align_to_neck(x.min(pill_rect.x).max(pill_rect.right() - width), width, origin, sizes);
            Rect::new(x, y, width, height.min(sizes.screen_depth - sizes.screen_margin - y))
        }
        CardKind::SideCard => {
            // On a side bar, the view's width is away from the bar, and its height is along it.
            let y = box_rect.bottom() + sizes.gap;
            let card_length = height.min(sizes.bar_length - 2.0 * sizes.screen_margin);
            let grows_back = grow_direction == GrowDirection::Left;
            let wanted_start = if grows_back { pill_rect.right() - card_length } else { pill_rect.x };
            // The card is lined up with its pill, even if the pill is closer to the end of the screen than
            // the margin.
            let is_on_screen = if grows_back {
                wanted_start >= sizes.screen_margin
            } else {
                wanted_start + card_length <= sizes.bar_length - sizes.screen_margin
            };
            let x =
                if is_on_screen { wanted_start } else { keep_on_screen(wanted_start, card_length, sizes) };
            Rect::new(x, y, card_length, width.min(sizes.screen_depth - sizes.screen_margin - y))
        }
    }
}

/// Returns the greatest height that a view can have.
pub fn max_view_height(kind: CardKind, box_rect: Rect, sizes: CardSizes) -> f32 {
    match kind {
        CardKind::Card => sizes.screen_depth - sizes.screen_margin - box_rect.bottom(),
        CardKind::Panel => sizes.screen_depth - sizes.screen_margin - box_rect.bottom() - sizes.gap,
        CardKind::SideCard => sizes.bar_length - 2.0 * sizes.screen_margin,
    }
}

/// Returns the frame when the card is closed, which is what it grows from.
pub fn closed_frame(kind: CardKind, origin: Origin, open_frame: Rect) -> Rect {
    match kind {
        CardKind::Card => origin.box_rect,
        // A panel fades in, so its frame doesn't change.
        CardKind::Panel => open_frame,
        CardKind::SideCard => Rect::new(origin.pill_rect.x, open_frame.y, origin.pill_rect.w, 0.0),
    }
}

/// Keeps a card within the margins. If it is too long for that, it is centred.
fn keep_on_screen(left: f32, width: f32, sizes: CardSizes) -> f32 {
    let max_left = sizes.bar_length - sizes.screen_margin - width;
    if max_left < sizes.screen_margin {
        ((sizes.bar_length - width) / 2.0).round()
    } else {
        left.clamp(sizes.screen_margin, max_left)
    }
}

/// Returns the free part of a card's top row, for the card's heading. It is on the side of the tabs that has
/// more room.
pub fn heading_space(card: Rect, tabs: Rect) -> Rect {
    let (left_space, right_space) = (tabs.x - card.x, card.right() - tabs.right());
    let (x, w) = if left_space > right_space { (card.x, left_space) } else { (tabs.right(), right_space) };
    Rect::new(x, card.y, w, tabs.h)
}

/// Moves a panel so that its side starts at the bridge's neck, if there is no room for the bridge's curve on
/// that side. This happens in the corners of the screen. The neck then continues straight down into the side
/// of the panel.
fn align_to_neck(x: f32, width: f32, origin: Origin, sizes: CardSizes) -> f32 {
    let (curve_height, neck_left, neck_right) = neck_sides(origin, sizes.gap, sizes.max_curve_height);
    let needed_space = CURVE_REACH * curve_height + sizes.corner_radius;
    if neck_left - x < needed_space
        && neck_left + width <= sizes.bar_length - sizes.screen_margin
        && neck_left + width - neck_right >= needed_space
    {
        neck_left
    } else if x + width - neck_right < needed_space
        && neck_right - width >= sizes.screen_margin
        && neck_left - (neck_right - width) >= needed_space
    {
        neck_right - width
    } else {
        x
    }
}

/// Returns the height of a bridge's curves, and the positions of its left and right sides where it is
/// narrowest.
fn neck_sides(
    Origin { box_rect, pill_rect, .. }: Origin,
    bridge_length: f32,
    max_curve_height: f32,
) -> (f32, f32, f32) {
    // Two curves have to fit in the length of the bridge, and there has to be a neck left between the sides.
    let curve_height = max_curve_height.min(bridge_length / 2.0).min(box_rect.w / 3.0).max(0.0);
    (
        curve_height,
        pill_rect.x.max(box_rect.x + curve_height),
        pill_rect.right().min(box_rect.right() - curve_height),
    )
}

/// How far a bridge's curve reaches along the panel, as a multiple of its height.
const CURVE_REACH: f32 = 2.0;

/// The bridge from a pill to its panel. The curves are equally high at both ends, so the bridge is narrowest
/// halfway. The curves at the panel reach further out, and flow into its edge.
#[derive(Debug, Clone, Copy)]
pub struct Bridge {
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
    /// The box that the bridge comes from.
    pub box_rect: Rect,
    /// The radius of the box's corners.
    pub box_radius: f32,
    /// Whether the left curve would start at the box's rounded corner. The side of the bridge then flows into
    /// the side of the box instead.
    pub is_at_left_end: bool,
    /// The same for the right curve.
    pub is_at_right_end: bool,
    /// The height of the curves.
    pub curve_height: f32,
    /// How far the left curve reaches out along the panel. It never reaches past the panel's end.
    pub left_curve_reach: f32,
    /// The same for the right curve.
    pub right_curve_reach: f32,
}

impl Bridge {
    pub fn new(origin: Origin, panel: Rect, box_radius: f32, max_curve_height: f32) -> Self {
        let box_rect = origin.box_rect;
        let (top, bottom) = (box_rect.bottom(), panel.y);
        let (curve_height, left, right) = neck_sides(origin, bottom - top, max_curve_height);
        Self {
            left,
            right,
            top,
            bottom,
            box_rect,
            box_radius,
            is_at_left_end: left - curve_height < box_rect.x + box_radius,
            is_at_right_end: right + curve_height > box_rect.right() - box_radius,
            curve_height,
            left_curve_reach: (CURVE_REACH * curve_height).min(left - panel.x).max(0.0),
            right_curve_reach: (CURVE_REACH * curve_height).min(panel.right() - right).max(0.0),
        }
    }

    /// Whether the bridge meets the panel at its left and right corners, which are rounded with `corner_radius`.
    /// Such a corner must be drawn square.
    pub fn square_corners(&self, panel: Rect, corner_radius: f32) -> (bool, bool) {
        (
            self.left - self.left_curve_reach < panel.x + corner_radius,
            self.right + self.right_curve_reach > panel.right() - corner_radius,
        )
    }

    /// Returns two SVG paths. The first is the area to fill. The second is the border, which continues from
    /// the panel up along the bridge and around the box.
    pub fn svg_paths(&self) -> (String, String) {
        let Self { left, right, top, bottom, box_rect, box_radius, curve_height, .. } = *self;
        let (outer_left, outer_right) = (left - self.left_curve_reach, right + self.right_curve_reach);
        // The area reaches a little into the panel and the box, so that no gap is visible.
        let (fill_bottom, fill_top) = (bottom + 1.5, top - 1.0);
        let top_edge = match (self.is_at_left_end, self.is_at_right_end) {
            (true, true) => String::new(),
            (true, false) => format!("L{} {fill_top}", right + curve_height),
            (false, true) => format!("L{} {fill_top}", left - curve_height),
            (false, false) => {
                format!("L{} {fill_top} L{} {fill_top}", left - curve_height, right + curve_height)
            }
        };
        let fill_path = format!(
            "M{outer_left} {fill_bottom} L{} {top_edge} L{} L{outer_right} {fill_bottom} Z",
            self.left_side(0.0),
            self.right_side(0.0)
        );
        // The line is drawn just inside the edge, like the panel's border.
        let inset = 0.5;
        let (border_left, border_top, border_right, corner_bottom) =
            (box_rect.x + inset, box_rect.y + inset, box_rect.right() - inset, top - box_radius);
        let (top_line_start, top_line_end, corner_radius) =
            (box_rect.x + box_radius, box_rect.right() - box_radius, box_radius - inset);
        let corner_arc = format!("A{corner_radius} {corner_radius} 0 0 1");
        let left_corner = if self.is_at_left_end {
            String::new()
        } else {
            format!("L{top_line_start} {} {corner_arc} {border_left} {corner_bottom}", top - inset)
        };
        let right_corner = if self.is_at_right_end {
            String::new()
        } else {
            format!("L{border_right} {corner_bottom} {corner_arc} {top_line_end} {}", top - inset)
        };
        let upper_corner_bottom = box_rect.y + box_radius;
        let border_path = format!(
            "M{} {left_corner} L{border_left} {upper_corner_bottom} {corner_arc} {top_line_start} {border_top} L{top_line_end} {border_top} {corner_arc} {border_right} {upper_corner_bottom} {right_corner} L{}",
            self.left_side(inset),
            self.right_side(inset)
        );
        (fill_path, border_path)
    }

    /// Returns the path of the left side, from the panel up to the box. `inset` is how far inside the edge
    /// it is.
    fn left_side(&self, inset: f32) -> String {
        let (x, bottom, curve_height) = (self.left + inset, self.bottom + inset, self.curve_height);
        // The curve is flat at the panel and upright at the neck. It is softer the further out it reaches.
        let curve_reach = self.left_curve_reach + inset;
        // Without a curve, the panel's side starts here, and the bridge goes straight into it.
        let (bottom, curve_reach) =
            if self.left_curve_reach > 0.0 { (bottom, curve_reach) } else { (bottom + 1.0, 0.0) };
        let panel_curve = format!(
            "{} {bottom} C{} {bottom} {x} {} {x} {}",
            x - curve_reach,
            x - 0.35 * curve_reach,
            bottom - 0.25 * curve_height,
            self.bottom - curve_height
        );
        let (neck_top, arc_radius) = (self.top + curve_height, curve_height + inset);
        if !self.is_at_left_end {
            return format!(
                "{panel_curve} L{x} {neck_top} A{arc_radius} {arc_radius} 0 0 0 {} {}",
                self.left - curve_height,
                self.top - inset
            );
        }
        let (box_side, box_corner_top, bend_length) =
            (self.box_rect.x + inset, self.top - self.box_radius, 0.4 * (self.box_radius + curve_height));
        format!(
            "{panel_curve} L{x} {neck_top} C{x} {} {box_side} {} {box_side} {box_corner_top}",
            neck_top - bend_length,
            box_corner_top + bend_length
        )
    }

    /// Returns the path of the right side, from the box down to the panel.
    fn right_side(&self, inset: f32) -> String {
        let (x, bottom, curve_height) = (self.right - inset, self.bottom + inset, self.curve_height);
        let curve_reach = self.right_curve_reach + inset;
        // Without a curve, the panel's side starts here, and the bridge goes straight into it.
        let (bottom, curve_reach) =
            if self.right_curve_reach > 0.0 { (bottom, curve_reach) } else { (bottom + 1.0, 0.0) };
        let panel_curve = format!(
            "{x} {} C{x} {} {} {bottom} {} {bottom}",
            self.bottom - curve_height,
            bottom - 0.25 * curve_height,
            x + 0.35 * curve_reach,
            x + curve_reach
        );
        let (neck_top, arc_radius) = (self.top + curve_height, curve_height + inset);
        if !self.is_at_right_end {
            return format!(
                "{} {} A{arc_radius} {arc_radius} 0 0 0 {x} {neck_top} L{panel_curve}",
                self.right + curve_height,
                self.top - inset
            );
        }
        let (box_side, box_corner_top, bend_length) = (
            self.box_rect.right() - inset,
            self.top - self.box_radius,
            0.4 * (self.box_radius + curve_height),
        );
        format!(
            "{box_side} {box_corner_top} C{box_side} {} {x} {} {x} {neck_top} L{panel_curve}",
            box_corner_top + bend_length,
            neck_top - bend_length
        )
    }
}

/// Returns how far an animation of `duration_ms` milliseconds has come after `elapsed_ms`, from 0 to 1. It is quick at first,
/// and then slower.
pub fn eased_progress(elapsed_ms: f32, duration_ms: f32) -> f32 {
    if elapsed_ms >= duration_ms { 1.0 } else { 1.0 - (1.0 - (elapsed_ms / duration_ms).max(0.0)).powi(3) }
}
