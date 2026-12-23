//! A line of text that is centred by what is seen: letters by the height of a capital, and an icon by its own
//! ink. GTK centres the font's line box instead, which puts letters too low, and puts icons from another font
//! at another height. An icon is also measured by the width of its ink, because many icons reach outside the
//! room their font gives them on one side.

use gtk::{gdk, glib, graphene, gsk, pango, prelude::*, subclass::prelude::*};
use gtk4 as gtk;
use std::{
    cell::{Cell, RefCell},
    time::{Duration, Instant},
};

/// How a line moves when it is longer than its room. It rests this long at its start, then moves this many
/// pixels each second, with this many pixels between its end and its next start. The pixels are at 100 %
/// scale.
const RESTS: Duration = Duration::from_secs(3);
const SPEED: f32 = 40.0;
const BETWEEN: f32 = 56.0;
/// How wide the faded part is at each end, in pixels at 100 % scale.
const FADES: f32 = 10.0;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Centred {
        pub text: RefCell<String>,
        pub px: Cell<f32>,
        pub icon: Cell<bool>,
        pub color: Cell<Option<gdk::RGBA>>,
        /// Whether this is a line on a card: it starts from the left, and is cut with "…" where the room
        /// ends.
        pub cut: Cell<bool>,
        pub bold: Cell<bool>,
        /// The scale for the speed and the distances when the line rolls, which means that it moves along
        /// when its room is too short. None if it doesn't roll.
        pub rolls: Cell<Option<f32>>,
        /// The most width that a rolling line asks for, in pixels. If it is 0, the line takes the width it
        /// gets.
        pub most: Cell<i32>,
        /// How far the line has rolled, in pixels.
        pub gone: Cell<f32>,
        /// The timer until the next step.
        pub waits: RefCell<Option<glib::SourceId>>,
        /// Runs the next step at the next frame of the screen.
        pub steps: RefCell<Option<gtk::TickCallbackId>>,
        /// The length of the text in pixels and the scale, when the line rolls and is longer than its room.
        /// Otherwise None.
        pub over: Cell<Option<(f32, f32)>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Centred {
        const NAME: &'static str = "OstrobarCentred";
        type Type = super::Centred;
        type ParentType = gtk::Widget;
        fn class_init(class: &mut Self::Class) {
            class.set_accessible_role(gtk::AccessibleRole::Label);
        }
    }
    impl ObjectImpl for Centred {
        fn dispose(&self) {
            self.obj().stand();
        }
    }

    impl Centred {
        fn layout(&self, text: &str) -> pango::Layout {
            let layout = self.obj().create_pango_layout(Some(text));
            let attributes = pango::AttrList::new();
            attributes
                .insert(pango::AttrSize::new_size_absolute((self.px.get() * pango::SCALE as f32) as i32));
            if self.bold.get() {
                attributes.insert(pango::AttrInt::new_weight(pango::Weight::Bold));
            }
            // All digits get the same width, so a running clock doesn't move what is beside it.
            attributes.insert(pango::AttrFontFeatures::new("tnum"));
            layout.set_attributes(Some(&attributes));
            layout
        }
    }

    impl Centred {
        /// Draws the line as far as it has rolled, with its start following after its end, and fades it at
        /// both edges.
        fn draw_rolling(
            &self,
            snapshot: &gtk::Snapshot,
            layout: &pango::Layout,
            color: &gdk::RGBA,
            long: f32,
            scale: f32,
            y: f32,
        ) {
            let (w, h) = (self.obj().width() as f32, self.obj().height() as f32);
            let (gone, fades) = (self.gone.get(), (FADES * scale / w).min(0.5));
            let all = graphene::Rect::new(0.0, -y, w, h);
            let (clear, full) = (gdk::RGBA::new(0.0, 0.0, 0.0, 0.0), gdk::RGBA::BLACK);
            let stops = [
                gsk::ColorStop::new(0.0, if gone > 0.0 { clear } else { full }),
                gsk::ColorStop::new(fades, full),
                gsk::ColorStop::new(1.0 - fades, full),
                gsk::ColorStop::new(1.0, clear),
            ];
            let (from, to) = (graphene::Point::new(0.0, 0.0), graphene::Point::new(w, 0.0));
            snapshot.push_mask(gsk::MaskMode::Alpha);
            snapshot.append_linear_gradient(&all, &from, &to, &stops);
            snapshot.pop();
            snapshot.push_clip(&all);
            for x in [-gone, long + BETWEEN * scale - gone] {
                snapshot.save();
                // On whole pixels, so that the letters stay sharp.
                snapshot.translate(&graphene::Point::new(x.round(), 0.0));
                snapshot.append_layout(layout, color);
                snapshot.restore();
            }
            snapshot.pop();
            snapshot.pop();
        }

        fn over(&self, width: i32) -> Option<(f32, f32)> {
            let scale = self.rolls.get()?;
            let long = self.layout(&self.text.borrow()).pixel_size().0;
            (width > 0 && long > width).then_some((long as f32, scale))
        }
    }

    impl WidgetImpl for Centred {
        fn measure(&self, orientation: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let text = self.text.borrow();
            if text.is_empty() {
                return (0, 0, -1, -1);
            }
            if self.rolls.get().is_some() && orientation == gtk::Orientation::Horizontal {
                return (0, self.layout(&text).pixel_size().0.min(self.most.get()), -1, -1);
            }
            let layout = self.layout(&text);
            if orientation == gtk::Orientation::Vertical {
                // In a tab the widget may be lower than its line of text, because the theme decides a pill's
                // height, whatever the font is.
                let line = layout.pixel_size().1;
                return (if self.cut.get() { line } else { 0 }, line, -1, -1);
            }
            let width =
                if self.icon.get() { layout.pixel_extents().0.width() } else { layout.pixel_size().0 };
            (if self.cut.get() { 0 } else { width }, width, -1, -1)
        }
        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            self.parent_size_allocate(width, height, baseline);
            // A new text or font makes GTK allocate the size again, so this stays up to date.
            self.over.set(self.over(width));
            self.obj().roll();
        }
        fn map(&self) {
            self.parent_map();
            self.obj().roll();
        }
        fn unmap(&self) {
            self.obj().stand();
            self.parent_unmap();
        }
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let layout = self.layout(&self.text.borrow());
            if self.text.borrow().is_empty() {
                return;
            }
            if self.cut.get() {
                layout.set_ellipsize(pango::EllipsizeMode::End);
                layout.set_width(self.obj().width() * pango::SCALE);
            }
            let px = |v: i32| v as f32 / pango::SCALE as f32;
            let middle = self.obj().height() as f32 / 2.0;
            // GTK draws the baseline on a whole pixel, so the code places the baseline and not the top of the
            // layout. When two pixels are equally near, it picks the upper one: text that is too low is
            // easier to notice, and letters have most of their weight low down.
            let baseline = if self.icon.get() {
                let ink = layout.extents().0;
                (middle + px(layout.baseline() - ink.y()) - px(ink.height()) / 2.0 - 0.5).ceil()
            } else {
                // A row of pixels that a capital only partly fills is drawn as a whole row.
                let capital = self.layout("H");
                let rows = px(capital.baseline()).round() - capital.pixel_extents().0.y() as f32;
                (middle + rows / 2.0).floor()
            };
            let y = baseline - px(layout.baseline());
            let ink = if self.icon.get() { layout.pixel_extents().0 } else { layout.pixel_extents().1 };
            let over = self.over.get();
            let x = match self.cut.get()
                || over.is_some()
                || self.rolls.get().is_some() && self.most.get() == 0
            {
                // The layout itself puts text that is read from right to left at the right edge.
                true => 0.0,
                false => (self.obj().width() - ink.width()) as f32 / 2.0 - ink.x() as f32,
            };
            // Restored below, because GTK draws the ring for the keyboard focus afterwards.
            snapshot.save();
            snapshot.translate(&graphene::Point::new(x.floor(), y));
            let color = self.color.get().unwrap_or(self.obj().color());
            match over {
                None => snapshot.append_layout(&layout, &color),
                Some((long, scale)) => self.draw_rolling(snapshot, &layout, &color, long, scale, y),
            }
            snapshot.restore();
        }
    }
}

glib::wrapper! {
    pub struct Centred(ObjectSubclass<imp::Centred>) @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Centred {
    pub fn new(text: &str, px: f32, icon: bool, color: Option<gdk::RGBA>) -> Self {
        let new: Self = glib::Object::new();
        let imp = new.imp();
        imp.text.replace(text.into());
        imp.px.set(px);
        imp.icon.set(icon);
        imp.color.set(color);
        if !icon {
            new.update_property(&[gtk::accessible::Property::Label(text)]);
        }
        new
    }

    /// Creates a line of text for a card.
    pub fn line(text: &str, px: f32, bold: bool, color: gdk::RGBA) -> Self {
        let new = Self::new(text, px, false, Some(color));
        new.imp().cut.set(true);
        new.imp().bold.set(bold);
        new
    }

    pub fn set_text(&self, text: &str) {
        if *self.imp().text.borrow() != text {
            self.imp().text.replace(text.into());
            self.stand();
            if !self.imp().icon.get() {
                self.update_property(&[gtk::accessible::Property::Label(text)]);
            }
            self.queue_resize();
        }
    }

    /// Creates a line that moves along when it is longer than its room. `most` is the most width it asks for,
    /// in pixels, or 0 to take the width it gets. If `still` is true, the line is cut instead of moving.
    pub fn rolling(
        text: &str,
        px: f32,
        bold: bool,
        color: gdk::RGBA,
        (scale, most, still): (f32, i32, bool),
    ) -> Self {
        let new = Self::new(text, px, false, Some(color));
        let imp = new.imp();
        imp.bold.set(bold);
        imp.most.set(most);
        imp.cut.set(still);
        imp.rolls.set((!still).then_some(scale));
        new
    }

    /// Draws the line at the snapshot's current place, for another widget that contains it.
    pub fn paint(&self, snapshot: &gtk::Snapshot) {
        self.imp().snapshot(snapshot);
    }

    /// Starts the rolling from the start of the line, after a rest there.
    fn roll(&self) {
        let imp = self.imp();
        if !self.is_mapped() || imp.over.get().is_none() {
            return self.stand();
        }
        if imp.waits.borrow().is_none() && imp.steps.borrow().is_none() {
            self.after(RESTS, |line| line.step(Instant::now()));
        }
    }

    /// Moves the line one pixel at a time. Drawing at every frame of the screen would mostly draw the same
    /// picture again.
    fn step(&self, began: Instant) {
        let imp = self.imp();
        let Some((long, scale)) = imp.over.get() else { return };
        let (since, speed) = (began.elapsed().as_secs_f32(), SPEED * scale);
        let gone = since * speed;
        self.queue_draw();
        if gone < long + BETWEEN * scale {
            imp.gone.set(gone);
            let next = ((gone.floor() + 1.0) / speed - since).max(0.0);
            self.after(Duration::from_secs_f32(next), move |line| line.step(began));
        } else {
            // The text that follows the end is now exactly where the line began.
            imp.gone.set(0.0);
            self.roll();
        }
    }

    /// Calls `does` at the first frame after this time. While the screen shows no frames, nothing wakes up.
    fn after(&self, long: Duration, does: impl Fn(&Self) + 'static) {
        let weak = self.downgrade();
        self.imp().waits.replace(Some(glib::timeout_add_local_once(long, move || {
            let Some(line) = weak.upgrade() else { return };
            line.imp().waits.take();
            let steps = line.add_tick_callback(move |line, _| {
                line.imp().steps.take();
                does(line);
                glib::ControlFlow::Break
            });
            line.imp().steps.replace(Some(steps));
        })));
    }

    fn stand(&self) {
        let imp = self.imp();
        if let Some(id) = imp.waits.take() {
            id.remove();
        }
        if let Some(id) = imp.steps.take() {
            id.remove();
        }
        imp.gone.set(0.0);
    }
}
