//! Upright bars beside each other that move many times a second, such as a sound level. When a card has grown
//! out of another pill in the same box, the bars use the room beside it: next to a low card they get taller,
//! and next to a high card they become a strip of lying bars down its side, reaching out from the card.

use gtk::{gdk, glib, graphene, gsk, prelude::*, subclass::prelude::*};
use gtk4 as gtk;
use ostrobar_core::theme::Theme;
use ostrobar_protocol::node::BarsDirection;
use std::cell::{Cell, RefCell};

/// In pixels: the width of a bar, the gap between two bars, and the space left free above and below them.
const BAR_WIDTH: f64 = 3.0;
const BAR_GAP: f64 = 2.0;
const FREE_SPACE: f64 = 4.0;
/// When the strip replaces the upright bars, as multiples of the width of all the bars together. The strip
/// starts to show when the room is higher than the first number, and at the second number only the strip is
/// left.
const STRIP_LIMITS: (f32, f32) = (2.0, 3.0);

/// The room beside a card, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CardRoom {
    /// The distance from the bar's edge of the tab to the far edge of the card.
    pub reach: f32,
    /// Whether the card is to the right of the bars.
    pub is_card_right: bool,
    /// Whether the bar is at the bottom of the screen, so that the card is above it.
    pub is_card_above: bool,
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Bars {
        pub values: RefCell<Vec<f32>>,
        pub colors: RefCell<Vec<gdk::RGBA>>,
        pub growth: Cell<BarsDirection>,
        pub bar_width: Cell<f32>,
        pub bar_gap: Cell<f32>,
        pub free_space: Cell<f32>,
        /// How far the tab continues past this widget at each end.
        pub tab_inset: Cell<f32>,
        /// Whether they are on a side bar. There the bars lie under each other and grow from the left.
        pub is_on_side_bar: Cell<bool>,
        pub room: Cell<Option<CardRoom>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Bars {
        const NAME: &'static str = "OstrobarBars";
        type Type = super::Bars;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Bars {}

    impl WidgetImpl for Bars {
        fn measure(&self, orientation: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let bars_orientation = if self.is_on_side_bar.get() {
                gtk::Orientation::Vertical
            } else {
                gtk::Orientation::Horizontal
            };
            let length =
                if orientation == bars_orientation { self.obj().total_length().ceil() as i32 } else { 0 };
            (length, length, -1, -1)
        }
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            self.obj().draw(snapshot);
        }
    }
}

glib::wrapper! {
    pub struct Bars(ObjectSubclass<imp::Bars>) @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Bars {
    pub fn new(
        values: &[f32],
        growth: BarsDirection,
        colors: Vec<gdk::RGBA>,
        theme: &Theme,
        is_on_side_bar: bool,
    ) -> Self {
        let bars: Self =
            glib::Object::builder().property("accessible-role", gtk::AccessibleRole::Generic).build();
        let imp = bars.imp();
        imp.values.replace(values.into());
        imp.colors.replace(colors);
        imp.growth.set(growth);
        imp.bar_width.set(theme.scaled_px(BAR_WIDTH) as f32);
        imp.bar_gap.set(theme.scaled_px(BAR_GAP) as f32);
        imp.free_space.set(theme.scaled_px(FREE_SPACE) as f32);
        imp.tab_inset.set(theme.tab_padding() as f32);
        imp.is_on_side_bar.set(is_on_side_bar);
        bars
    }

    pub fn set_values(&self, values: &[f32]) {
        if *self.imp().values.borrow() != values {
            self.imp().values.replace(values.into());
            self.queue_draw();
        }
    }

    pub fn set_room(&self, room: Option<CardRoom>) {
        if self.imp().room.replace(room) != room {
            self.queue_draw();
        }
    }

    /// Returns the length of all the bars beside each other, with the gaps between them.
    fn total_length(&self) -> f32 {
        let imp = self.imp();
        let count = imp.values.borrow().len() as f32;
        (count * (imp.bar_width.get() + imp.bar_gap.get()) - imp.bar_gap.get()).max(0.0)
    }

    fn draw(&self, snapshot: &gtk::Snapshot) {
        let imp = self.imp();
        let (w, h, free_space) = (self.width() as f32, self.height() as f32, imp.free_space.get());
        let (bar_width, bar_distance) = (imp.bar_width.get(), imp.bar_width.get() + imp.bar_gap.get());
        let values = imp.values.borrow();
        if imp.is_on_side_bar.get() {
            for (i, value) in values.iter().enumerate() {
                let area =
                    graphene::Rect::new(free_space, i as f32 * bar_distance, w - 2.0 * free_space, bar_width);
                self.draw_bar(snapshot, &area, *value, imp.growth.get(), Direction::Right);
            }
            return;
        }
        let room = imp.room.get();
        let reach = room.map_or(h, |room| room.reach.max(h));
        let strip_opacity = room.map_or(0.0, |_| strip_opacity(reach, self.total_length()));
        // On a bar at the bottom of the screen, the room is above.
        let top = if room.is_some_and(|room| room.is_card_above) { h - reach } else { 0.0 } + free_space;
        if strip_opacity < 1.0 {
            let x = (w - self.total_length()) / 2.0;
            let full_length = reach - 2.0 * free_space;
            snapshot.push_opacity(f64::from(1.0 - strip_opacity));
            for (i, value) in values.iter().enumerate() {
                let area =
                    graphene::Rect::new((x + i as f32 * bar_distance).round(), top, bar_width, full_length);
                self.draw_bar(snapshot, &area, *value, imp.growth.get(), Direction::Up);
            }
            snapshot.pop();
        }
        if let Some(room) = room.filter(|_| strip_opacity > 0.0) {
            let count = ((reach - 2.0 * free_space) / bar_distance).floor().max(2.0) as usize;
            let direction = if room.is_card_right { Direction::Left } else { Direction::Right };
            // The strip ends as close to the card as the bars are to the bar's edge.
            let extra_width = imp.tab_inset.get() - free_space;
            snapshot.push_opacity(f64::from(strip_opacity));
            for i in 0..count {
                // The first value goes to the bar nearest the pill.
                let value_index = if room.is_card_above { count - 1 - i } else { i };
                let area = graphene::Rect::new(
                    -extra_width,
                    top + i as f32 * bar_distance,
                    w + 2.0 * extra_width,
                    bar_width,
                );
                self.draw_bar(
                    snapshot,
                    &area,
                    value_between(&values, value_index, count),
                    BarsDirection::Up,
                    direction,
                );
            }
            snapshot.pop();
        }
    }

    /// Draws one bar. `area` is its area at the value 1, and the colours are spread over that whole area. The
    /// bar covers as much of it as its value, so its tip has the colour that belongs to that height.
    fn draw_bar(
        &self,
        snapshot: &gtk::Snapshot,
        area: &graphene::Rect,
        value: f32,
        growth: BarsDirection,
        direction: Direction,
    ) {
        let (x, y, w, h) = (area.x(), area.y(), area.width(), area.height());
        let full_length = if direction == Direction::Up { h } else { w };
        let bar_length = (full_length * value).round().max(1.0);
        let start = match growth {
            BarsDirection::Up => 0.0,
            BarsDirection::Down => full_length - bar_length,
            BarsDirection::Center => ((full_length - bar_length) / 2.0).round(),
        };
        let point = |distance: f32| match direction {
            Direction::Up => graphene::Point::new(x, y + h - distance),
            Direction::Right => graphene::Point::new(x + distance, y),
            Direction::Left => graphene::Point::new(x + w - distance, y),
        };
        let bar_area = match direction {
            Direction::Up => graphene::Rect::new(x, y + h - start - bar_length, w, bar_length),
            Direction::Right => graphene::Rect::new(x + start, y, bar_length, h),
            Direction::Left => graphene::Rect::new(x + w - start - bar_length, y, bar_length, h),
        };
        let colors = self.imp().colors.borrow();
        let stops = color_stops(&colors, growth);
        match stops.as_slice() {
            [] => {}
            [(_, color)] => snapshot.append_color(color, &bar_area),
            color_stops => {
                let gradient_stops: Vec<_> =
                    color_stops.iter().map(|(position, c)| gsk::ColorStop::new(*position, *c)).collect();
                snapshot.append_linear_gradient(&bar_area, &point(0.0), &point(full_length), &gradient_stops);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Direction {
    Up,
    Right,
    Left,
}

/// Returns how much of the strip shows, from 0 to 1, in a room `reach` high beside upright bars that are
/// `bars_length` wide together.
fn strip_opacity(reach: f32, bars_length: f32) -> f32 {
    let (start_reach, full_reach) = (STRIP_LIMITS.0 * bars_length, STRIP_LIMITS.1 * bars_length);
    ((reach - start_reach) / (full_reach - start_reach).max(1.0)).clamp(0.0, 1.0)
}

/// Returns the value for bar number `position` of `count`, worked out between the nearest values there are.
fn value_between(values: &[f32], index: usize, count: usize) -> f32 {
    let Some(last) = values.len().checked_sub(1) else { return 0.0 };
    let position = index as f32 * last as f32 / count.saturating_sub(1).max(1) as f32;
    let (lower_index, fraction) = (position.floor() as usize, position.fract());
    values[lower_index.min(last)] * (1.0 - fraction) + values[(lower_index + 1).min(last)] * fraction
}

/// Returns the colours with their positions along a whole bar, from 0 to 1.
fn color_stops<T: Copy>(colors: &[T], growth: BarsDirection) -> Vec<(f32, T)> {
    let spread_out = |colors: Vec<T>| {
        let last_index = colors.len().saturating_sub(1).max(1) as f32;
        colors.into_iter().enumerate().map(|(i, color)| (i as f32 / last_index, color)).collect()
    };
    match growth {
        BarsDirection::Up => spread_out(colors.to_vec()),
        BarsDirection::Down => spread_out(colors.iter().rev().copied().collect()),
        // From the middle out to both tips.
        BarsDirection::Center => {
            spread_out(colors.iter().rev().chain(colors.iter().skip(1)).copied().collect())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_longer_strip_has_more_bars_between_them() {
        let values = [0.0, 1.0, 0.5];
        let bar_values: Vec<_> = (0..5).map(|index| value_between(&values, index, 5)).collect();
        assert_eq!(bar_values, [0.0, 0.5, 1.0, 0.75, 0.5]);
        assert_eq!(value_between(&[0.4], 7, 9), 0.4);
        assert_eq!(value_between(&[], 0, 2), 0.0);
    }

    #[test]
    fn colors_go_from_where_the_bars_start() {
        assert_eq!(color_stops(&['a', 'b', 'c'], BarsDirection::Up), [(0.0, 'a'), (0.5, 'b'), (1.0, 'c')]);
        assert_eq!(color_stops(&['a', 'b'], BarsDirection::Down), [(0.0, 'b'), (1.0, 'a')]);
        assert_eq!(color_stops(&['a', 'b'], BarsDirection::Center), [(0.0, 'b'), (0.5, 'a'), (1.0, 'b')]);
    }

    #[test]
    fn a_low_card_has_them_taller_and_a_high_one_down_its_side() {
        assert_eq!((strip_opacity(98.0, 58.0), strip_opacity(440.0, 58.0)), (0.0, 1.0));
    }
}
