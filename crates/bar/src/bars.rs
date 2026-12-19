//! Upright bars beside each other, moving many times a second. Beside a card that has grown out of another pill of their box
//! they use the room there: a low card has them taller, a high one has a strip of them down its side, reaching out from it.

use gtk::{gdk, glib, graphene, gsk, prelude::*, subclass::prelude::*};
use gtk4 as gtk;
use ostrobar_core::theme::Theme;
use ostrobar_protocol::node::Grow;
use std::cell::{Cell, RefCell};

/// In pixels: a bar's width, what's between two, and what's left free above and below them.
const WIDE: f64 = 3.0;
const GAP: f64 = 2.0;
const FREE: f64 = 4.0;
/// In bars' widths of all of them: a room this high starts to have the strip, and this high has nothing else.
const STRIP: (f32, f32) = (2.0, 3.0);

/// Beside a card, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Room {
    /// From the bar's edge of the tab to the card's far one.
    pub reach: f32,
    /// The card is to the right of them.
    pub right: bool,
    /// It's on a bar at the bottom: the card is above.
    pub up: bool,
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Bars {
        pub values: RefCell<Vec<f32>>,
        pub colors: RefCell<Vec<gdk::RGBA>>,
        pub grow: Cell<Grow>,
        pub wide: Cell<f32>,
        pub gap: Cell<f32>,
        pub free: Cell<f32>,
        /// How far its tab goes on past it, at both ends.
        pub inset: Cell<f32>,
        /// On a side bar: under each other, from the left.
        pub side: Cell<bool>,
        pub room: Cell<Option<Room>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Bars {
        const NAME: &'static str = "OstrobarBars";
        type Type = super::Bars;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Bars {}

    impl WidgetImpl for Bars {
        fn measure(&self, way: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let along =
                if self.side.get() { gtk::Orientation::Vertical } else { gtk::Orientation::Horizontal };
            let long = if way == along { self.obj().long().ceil() as i32 } else { 0 };
            (long, long, -1, -1)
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
    pub fn new(values: &[f32], grow: Grow, colors: Vec<gdk::RGBA>, theme: &Theme, side: bool) -> Self {
        let new: Self =
            glib::Object::builder().property("accessible-role", gtk::AccessibleRole::Generic).build();
        let imp = new.imp();
        imp.values.replace(values.into());
        imp.colors.replace(colors);
        imp.grow.set(grow);
        imp.wide.set(theme.px(WIDE) as f32);
        imp.gap.set(theme.px(GAP) as f32);
        imp.free.set(theme.px(FREE) as f32);
        imp.inset.set(theme.tab_inset() as f32);
        imp.side.set(side);
        new
    }

    pub fn set_values(&self, values: &[f32]) {
        if *self.imp().values.borrow() != values {
            self.imp().values.replace(values.into());
            self.queue_draw();
        }
    }

    pub fn set_room(&self, room: Option<Room>) {
        if self.imp().room.replace(room) != room {
            self.queue_draw();
        }
    }

    /// All of them, beside each other.
    fn long(&self) -> f32 {
        let imp = self.imp();
        let count = imp.values.borrow().len() as f32;
        (count * (imp.wide.get() + imp.gap.get()) - imp.gap.get()).max(0.0)
    }

    fn draw(&self, snapshot: &gtk::Snapshot) {
        let imp = self.imp();
        let (w, h, free) = (self.width() as f32, self.height() as f32, imp.free.get());
        let (wide, step) = (imp.wide.get(), imp.wide.get() + imp.gap.get());
        let values = imp.values.borrow();
        if imp.side.get() {
            for (i, value) in values.iter().enumerate() {
                let all = graphene::Rect::new(free, i as f32 * step, w - 2.0 * free, wide);
                self.bar(snapshot, &all, *value, imp.grow.get(), Way::Right);
            }
            return;
        }
        let room = imp.room.get();
        let reach = room.map_or(h, |room| room.reach.max(h));
        let strip = room.map_or(0.0, |_| strip(reach, self.long()));
        // (on the bar at the bottom the room is above)
        let top = if room.is_some_and(|room| room.up) { h - reach } else { 0.0 } + free;
        if strip < 1.0 {
            let x = (w - self.long()) / 2.0;
            let high = reach - 2.0 * free;
            snapshot.push_opacity(f64::from(1.0 - strip));
            for (i, value) in values.iter().enumerate() {
                let all = graphene::Rect::new((x + i as f32 * step).round(), top, wide, high);
                self.bar(snapshot, &all, *value, imp.grow.get(), Way::Up);
            }
            snapshot.pop();
        }
        if let Some(room) = room.filter(|_| strip > 0.0) {
            let count = ((reach - 2.0 * free) / step).floor().max(2.0) as usize;
            let way = if room.right { Way::Left } else { Way::Right };
            // (as close to the card as they are to the bar's edge)
            let over = imp.inset.get() - free;
            snapshot.push_opacity(f64::from(strip));
            for i in 0..count {
                // (the first is the one by the pill)
                let at = if room.up { count - 1 - i } else { i };
                let all = graphene::Rect::new(-over, top + i as f32 * step, w + 2.0 * over, wide);
                self.bar(snapshot, &all, between(&values, at, count), Grow::Up, way);
            }
            snapshot.pop();
        }
    }

    /// One: as much of the colours' way as its value is, its tip in the colour that's there. `all` is one at 1.
    fn bar(&self, snapshot: &gtk::Snapshot, all: &graphene::Rect, value: f32, grow: Grow, way: Way) {
        let (x, y, w, h) = (all.x(), all.y(), all.width(), all.height());
        let full = if way == Way::Up { h } else { w };
        let long = (full * value).round().max(1.0);
        let before = match grow {
            Grow::Up => 0.0,
            Grow::Down => full - long,
            Grow::Center => ((full - long) / 2.0).round(),
        };
        let point = |along: f32| match way {
            Way::Up => graphene::Point::new(x, y + h - along),
            Way::Right => graphene::Point::new(x + along, y),
            Way::Left => graphene::Point::new(x + w - along, y),
        };
        let seen = match way {
            Way::Up => graphene::Rect::new(x, y + h - before - long, w, long),
            Way::Right => graphene::Rect::new(x + before, y, long, h),
            Way::Left => graphene::Rect::new(x + w - before - long, y, long, h),
        };
        let colors = self.imp().colors.borrow();
        let stops = stops(&colors, grow);
        match stops.as_slice() {
            [] => {}
            [(_, one)] => snapshot.append_color(one, &seen),
            several => {
                let several: Vec<_> = several.iter().map(|(at, c)| gsk::ColorStop::new(*at, *c)).collect();
                snapshot.append_linear_gradient(&seen, &point(0.0), &point(full), &several);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Way {
    Up,
    Right,
    Left,
}

/// How much of the strip there is in a room that high, beside as many bars as are that wide: 0 to 1.
fn strip(reach: f32, long: f32) -> f32 {
    let (from, to) = (STRIP.0 * long, STRIP.1 * long);
    ((reach - from) / (to - from).max(1.0)).clamp(0.0, 1.0)
}

/// The value at a place of `count`, between those there are.
fn between(values: &[f32], at: usize, count: usize) -> f32 {
    let Some(last) = values.len().checked_sub(1) else { return 0.0 };
    let along = at as f32 * last as f32 / count.saturating_sub(1).max(1) as f32;
    let (before, part) = (along.floor() as usize, along.fract());
    values[before.min(last)] * (1.0 - part) + values[(before + 1).min(last)] * part
}

/// The colours along all of a bar.
fn stops<T: Copy>(colors: &[T], grow: Grow) -> Vec<(f32, T)> {
    let spread = |colors: Vec<T>| {
        let last = colors.len().saturating_sub(1).max(1) as f32;
        colors.into_iter().enumerate().map(|(i, color)| (i as f32 / last, color)).collect()
    };
    match grow {
        Grow::Up => spread(colors.to_vec()),
        Grow::Down => spread(colors.iter().rev().copied().collect()),
        // (out to both tips from the middle)
        Grow::Center => spread(colors.iter().rev().chain(colors.iter().skip(1)).copied().collect()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_longer_strip_has_more_bars_between_them() {
        let values = [0.0, 1.0, 0.5];
        let all: Vec<_> = (0..5).map(|at| between(&values, at, 5)).collect();
        assert_eq!(all, [0.0, 0.5, 1.0, 0.75, 0.5]);
        assert_eq!(between(&[0.4], 7, 9), 0.4);
        assert_eq!(between(&[], 0, 2), 0.0);
    }

    #[test]
    fn colours_go_from_where_the_bars_start() {
        assert_eq!(stops(&['a', 'b', 'c'], Grow::Up), [(0.0, 'a'), (0.5, 'b'), (1.0, 'c')]);
        assert_eq!(stops(&['a', 'b'], Grow::Down), [(0.0, 'b'), (1.0, 'a')]);
        assert_eq!(stops(&['a', 'b'], Grow::Center), [(0.0, 'b'), (0.5, 'a'), (1.0, 'b')]);
    }

    #[test]
    fn a_low_card_has_them_taller_and_a_high_one_down_its_side() {
        assert_eq!((strip(98.0, 58.0), strip(440.0, 58.0)), (0.0, 1.0));
    }
}
