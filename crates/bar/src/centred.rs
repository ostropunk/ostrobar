//! A line of text that is centred by what is seen: letters by the height of a capital, and an icon by its own
//! ink. GTK centres the font's line box instead, which puts letters too low, and puts icons from another font
//! at another height. An icon is also measured by the width of its ink, because many icons reach outside the
//! room their font gives them on one side.

use crate::timer::Timer;
use gtk::{gdk, glib, graphene, gsk, pango, prelude::*, subclass::prelude::*};
use gtk4 as gtk;
use std::{
    cell::{Cell, RefCell},
    time::{Duration, Instant},
};

/// How a line moves when it is longer than its room. It rests this long at its start, then moves this many
/// pixels each second, with this many pixels between its end and its next start. The pixels are at 100 %
/// scale.
const ROLL_PAUSE: Duration = Duration::from_secs(3);
const ROLL_SPEED: f32 = 40.0;
const ROLL_GAP: f32 = 56.0;
/// How wide the faded part is at each end, in pixels at 100 % scale.
const FADE_WIDTH: f32 = 10.0;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct CenteredText {
        pub text: RefCell<String>,
        pub font_size: Cell<f32>,
        pub is_icon: Cell<bool>,
        pub color: Cell<Option<gdk::RGBA>>,
        /// Whether this is a line on a card: it starts from the left, and is cut with "…" where the room
        /// ends.
        pub is_cut: Cell<bool>,
        pub is_bold: Cell<bool>,
        /// The scale for the speed and the distances when the line rolls, which means that it moves along
        /// when its room is too short. None if it doesn't roll.
        pub roll_scale: Cell<Option<f32>>,
        /// The most width that a rolling line asks for, in pixels. If it is 0, the line takes the width it
        /// gets.
        pub max_width: Cell<i32>,
        /// How far the line has rolled, in pixels.
        pub roll_distance: Cell<f32>,
        /// The timer until the next step.
        pub step_timer: Timer,
        /// Runs the next step at the next frame of the screen.
        pub tick_callback: RefCell<Option<gtk::TickCallbackId>>,
        /// The length of the text in pixels and the scale, when the line rolls and is longer than its room.
        /// Otherwise None.
        pub rolling_length_and_scale: Cell<Option<(f32, f32)>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for CenteredText {
        const NAME: &'static str = "OstrobarCentred";
        type Type = super::CenteredText;
        type ParentType = gtk::Widget;
        fn class_init(class: &mut Self::Class) {
            class.set_accessible_role(gtk::AccessibleRole::Label);
        }
    }
    impl ObjectImpl for CenteredText {
        fn dispose(&self) {
            self.obj().stop_rolling();
        }
    }

    impl CenteredText {
        fn create_layout(&self, text: &str) -> pango::Layout {
            let layout = self.obj().create_pango_layout(Some(text));
            let attributes = pango::AttrList::new();
            attributes.insert(pango::AttrSize::new_size_absolute(
                (self.font_size.get() * pango::SCALE as f32) as i32,
            ));
            if self.is_bold.get() {
                attributes.insert(pango::AttrInt::new_weight(pango::Weight::Bold));
            }
            // All digits get the same width, so a running clock doesn't move what is beside it.
            attributes.insert(pango::AttrFontFeatures::new("tnum"));
            layout.set_attributes(Some(&attributes));
            layout
        }
    }

    impl CenteredText {
        /// Draws the line as far as it has rolled, with its start following after its end, and fades it at
        /// both edges.
        fn draw_rolling(
            &self,
            snapshot: &gtk::Snapshot,
            layout: &pango::Layout,
            color: &gdk::RGBA,
            text_length: f32,
            scale: f32,
            y: f32,
        ) {
            let (w, h) = (self.obj().width() as f32, self.obj().height() as f32);
            let (distance, fade_fraction) = (self.roll_distance.get(), (FADE_WIDTH * scale / w).min(0.5));
            let area = graphene::Rect::new(0.0, -y, w, h);
            let (transparent, opaque) = (gdk::RGBA::new(0.0, 0.0, 0.0, 0.0), gdk::RGBA::BLACK);
            let stops = [
                gsk::ColorStop::new(0.0, if distance > 0.0 { transparent } else { opaque }),
                gsk::ColorStop::new(fade_fraction, opaque),
                gsk::ColorStop::new(1.0 - fade_fraction, opaque),
                gsk::ColorStop::new(1.0, transparent),
            ];
            let (start, end) = (graphene::Point::new(0.0, 0.0), graphene::Point::new(w, 0.0));
            snapshot.push_mask(gsk::MaskMode::Alpha);
            snapshot.append_linear_gradient(&area, &start, &end, &stops);
            snapshot.pop();
            snapshot.push_clip(&area);
            for x in [-distance, text_length + ROLL_GAP * scale - distance] {
                snapshot.save();
                // On whole pixels, so that the letters stay sharp.
                snapshot.translate(&graphene::Point::new(x.round(), 0.0));
                snapshot.append_layout(layout, color);
                snapshot.restore();
            }
            snapshot.pop();
            snapshot.pop();
        }

        fn measure_rolling_text(&self, width: i32) -> Option<(f32, f32)> {
            let scale = self.roll_scale.get()?;
            let text_length = self.create_layout(&self.text.borrow()).pixel_size().0;
            (width > 0 && text_length > width).then_some((text_length as f32, scale))
        }
    }

    impl WidgetImpl for CenteredText {
        fn measure(&self, orientation: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let text = self.text.borrow();
            if text.is_empty() {
                return (0, 0, -1, -1);
            }
            if self.roll_scale.get().is_some() && orientation == gtk::Orientation::Horizontal {
                return (0, self.create_layout(&text).pixel_size().0.min(self.max_width.get()), -1, -1);
            }
            let layout = self.create_layout(&text);
            if orientation == gtk::Orientation::Vertical {
                // In a tab the widget may be lower than its line of text, because the theme decides a pill's
                // height, whatever the font is.
                let line_height = layout.pixel_size().1;
                return (if self.is_cut.get() { line_height } else { 0 }, line_height, -1, -1);
            }
            let width =
                if self.is_icon.get() { layout.pixel_extents().0.width() } else { layout.pixel_size().0 };
            (if self.is_cut.get() { 0 } else { width }, width, -1, -1)
        }
        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            self.parent_size_allocate(width, height, baseline);
            // A new text or font makes GTK allocate the size again, so this stays up to date.
            self.rolling_length_and_scale.set(self.measure_rolling_text(width));
            self.obj().start_rolling();
        }
        fn map(&self) {
            self.parent_map();
            self.obj().start_rolling();
        }
        fn unmap(&self) {
            self.obj().stop_rolling();
            self.parent_unmap();
        }
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let layout = self.create_layout(&self.text.borrow());
            if self.text.borrow().is_empty() {
                return;
            }
            if self.is_cut.get() {
                layout.set_ellipsize(pango::EllipsizeMode::End);
                layout.set_width(self.obj().width() * pango::SCALE);
            }
            let to_pixels = |v: i32| v as f32 / pango::SCALE as f32;
            let middle = self.obj().height() as f32 / 2.0;
            // GTK draws the baseline on a whole pixel, so the code places the baseline and not the top of the
            // layout. When two pixels are equally near, it picks the upper one: text that is too low is
            // easier to notice, and letters have most of their weight low down.
            let baseline = if self.is_icon.get() {
                let ink = layout.extents().0;
                (middle + to_pixels(layout.baseline() - ink.y()) - to_pixels(ink.height()) / 2.0 - 0.5).ceil()
            } else {
                // A row of pixels that a capital only partly fills is drawn as a whole row.
                let capital = self.create_layout("H");
                let capital_height =
                    to_pixels(capital.baseline()).round() - capital.pixel_extents().0.y() as f32;
                (middle + capital_height / 2.0).floor()
            };
            let y = baseline - to_pixels(layout.baseline());
            let extents =
                if self.is_icon.get() { layout.pixel_extents().0 } else { layout.pixel_extents().1 };
            let overflow = self.rolling_length_and_scale.get();
            let x = match self.is_cut.get()
                || overflow.is_some()
                || self.roll_scale.get().is_some() && self.max_width.get() == 0
            {
                // The layout itself puts text that is read from right to left at the right edge.
                true => 0.0,
                false => (self.obj().width() - extents.width()) as f32 / 2.0 - extents.x() as f32,
            };
            // Restored below, because GTK draws the ring for the keyboard focus afterwards.
            snapshot.save();
            snapshot.translate(&graphene::Point::new(x.floor(), y));
            let color = self.color.get().unwrap_or(self.obj().color());
            match overflow {
                None => snapshot.append_layout(&layout, &color),
                Some((text_length, scale)) => {
                    self.draw_rolling(snapshot, &layout, &color, text_length, scale, y)
                }
            }
            snapshot.restore();
        }
    }
}

glib::wrapper! {
    pub struct CenteredText(ObjectSubclass<imp::CenteredText>) @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl CenteredText {
    pub fn new(text: &str, font_size: f32, is_icon: bool, color: Option<gdk::RGBA>) -> Self {
        let widget: Self = glib::Object::new();
        let imp = widget.imp();
        imp.text.replace(text.into());
        imp.font_size.set(font_size);
        imp.is_icon.set(is_icon);
        imp.color.set(color);
        if !is_icon {
            widget.update_property(&[gtk::accessible::Property::Label(text)]);
        }
        widget
    }

    /// Creates a line of text for a card.
    pub fn card_line(text: &str, font_size: f32, is_bold: bool, color: gdk::RGBA) -> Self {
        let widget = Self::new(text, font_size, false, Some(color));
        widget.imp().is_cut.set(true);
        widget.imp().is_bold.set(is_bold);
        widget
    }

    pub fn set_text(&self, text: &str) {
        if *self.imp().text.borrow() != text {
            self.imp().text.replace(text.into());
            self.stop_rolling();
            if !self.imp().is_icon.get() {
                self.update_property(&[gtk::accessible::Property::Label(text)]);
            }
            self.queue_resize();
        }
    }

    /// Creates a line that moves along when it is longer than its room. `max_width` is the most width it asks for,
    /// in pixels, or 0 to take the width it gets. If `ignores_input` is true, the line is cut instead of
    /// moving.
    pub fn rolling(
        text: &str,
        font_size: f32,
        is_bold: bool,
        color: gdk::RGBA,
        (scale, max_width, is_still): (f32, i32, bool),
    ) -> Self {
        let widget = Self::new(text, font_size, false, Some(color));
        let imp = widget.imp();
        imp.is_bold.set(is_bold);
        imp.max_width.set(max_width);
        imp.is_cut.set(is_still);
        imp.roll_scale.set((!is_still).then_some(scale));
        widget
    }

    /// Draws the line at the snapshot's current place, for another widget that contains it.
    pub fn paint(&self, snapshot: &gtk::Snapshot) {
        self.imp().snapshot(snapshot);
    }

    /// Starts the rolling from the start of the line, after a rest there.
    fn start_rolling(&self) {
        let imp = self.imp();
        if !self.is_mapped() || imp.rolling_length_and_scale.get().is_none() {
            return self.stop_rolling();
        }
        if !imp.step_timer.is_running() && imp.tick_callback.borrow().is_none() {
            self.run_at_frame_after(ROLL_PAUSE, |line| line.roll_step(Instant::now()));
        }
    }

    /// Moves the line one pixel at a time. Drawing at every frame of the screen would mostly draw the same
    /// picture again.
    fn roll_step(&self, started_at: Instant) {
        let imp = self.imp();
        let Some((text_length, scale)) = imp.rolling_length_and_scale.get() else { return };
        let (elapsed, speed) = (started_at.elapsed().as_secs_f32(), ROLL_SPEED * scale);
        let distance = elapsed * speed;
        self.queue_draw();
        if distance < text_length + ROLL_GAP * scale {
            imp.roll_distance.set(distance);
            let delay = ((distance.floor() + 1.0) / speed - elapsed).max(0.0);
            self.run_at_frame_after(Duration::from_secs_f32(delay), move |line| line.roll_step(started_at));
        } else {
            // The text that follows the end is now exactly where the line began.
            imp.roll_distance.set(0.0);
            self.start_rolling();
        }
    }

    /// Calls `action` at the first frame after this time. While the screen shows no frames, nothing wakes up.
    fn run_at_frame_after(&self, delay: Duration, action: impl Fn(&Self) + 'static) {
        let weak = self.downgrade();
        self.imp().step_timer.start(delay, move || {
            let Some(line) = weak.upgrade() else { return };
            let callback = line.add_tick_callback(move |line, _| {
                line.imp().tick_callback.take();
                action(line);
                glib::ControlFlow::Break
            });
            line.imp().tick_callback.replace(Some(callback));
        });
    }

    fn stop_rolling(&self) {
        let imp = self.imp();
        imp.step_timer.stop();
        if let Some(id) = imp.tick_callback.take() {
            id.remove();
        }
        imp.roll_distance.set(0.0);
    }
}
