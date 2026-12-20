//! A line of text centred on what's seen: letters by the height of a capital, an icon by its own ink.
//! GTK centres the font's line box, which leaves letters low, and icons of another font at another height.
//! An icon is as wide as its ink too: many reach past the room their font gives them, on one side.

use gtk::{gdk, glib, graphene, gsk, pango, prelude::*, subclass::prelude::*};
use gtk4 as gtk;
use std::{
    cell::{Cell, RefCell},
    time::{Duration, Instant},
};

/// A line that's longer than its room rests this long at its start, then goes this far each second (in pixels at 100 %),
/// with this much between its end and its start again.
const RESTS: Duration = Duration::from_secs(3);
const SPEED: f32 = 40.0;
const BETWEEN: f32 = 56.0;
/// How far in it fades at its ends.
const FADES: f32 = 10.0;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Centred {
        pub text: RefCell<String>,
        pub px: Cell<f32>,
        pub icon: Cell<bool>,
        pub color: Cell<Option<gdk::RGBA>>,
        /// On a card: from the left, and cut with "…" where there's no more room.
        pub cut: Cell<bool>,
        pub bold: Cell<bool>,
        /// It moves along when there's no room for it all: the scale its way is reckoned in.
        pub rolls: Cell<Option<f32>>,
        /// How wide it wants to be at most; 0: it takes what it gets.
        pub most: Cell<i32>,
        /// How far it has come, and what moves it on.
        pub gone: Cell<f32>,
        pub resting: RefCell<Option<glib::SourceId>>,
        pub moving: RefCell<Option<glib::SourceId>>,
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
            // (all digits as wide: a clock that goes on moves nothing beside it)
            attributes.insert(pango::AttrFontFeatures::new("tnum"));
            layout.set_attributes(Some(&attributes));
            layout
        }
    }

    impl Centred {
        /// Where it has come to, with its start after its end, and soft at both edges.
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
                // (on whole pixels: the letters stay sharp)
                snapshot.translate(&graphene::Point::new(x.round(), 0.0));
                snapshot.append_layout(layout, color);
                snapshot.restore();
            }
            snapshot.pop();
            snapshot.pop();
        }

        pub fn long(&self) -> f32 {
            self.layout(&self.text.borrow()).pixel_size().0 as f32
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
                // (in a tab it may be lower than its line: a pill's height is the theme's, whatever the font)
                let line = layout.pixel_size().1;
                return (if self.cut.get() { line } else { 0 }, line, -1, -1);
            }
            let width =
                if self.icon.get() { layout.pixel_extents().0.width() } else { layout.pixel_size().0 };
            (if self.cut.get() { 0 } else { width }, width, -1, -1)
        }
        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            self.parent_size_allocate(width, height, baseline);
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
            // GTK draws the baseline on a whole pixel: so that's what is placed, not the layout's top. Of two
            // as near, the upper: low is what's noticed, and letters have most of their weight low down.
            let baseline = if self.icon.get() {
                let ink = layout.extents().0;
                (middle + px(layout.baseline() - ink.y()) - px(ink.height()) / 2.0 - 0.5).ceil()
            } else {
                // (a row that a capital only partly fills is drawn whole)
                let capital = self.layout("H");
                let rows = px(capital.baseline()).round() - capital.pixel_extents().0.y() as f32;
                (middle + rows / 2.0).floor()
            };
            let y = baseline - px(layout.baseline());
            let ink = if self.icon.get() { layout.pixel_extents().0 } else { layout.pixel_extents().1 };
            let over = self.obj().over();
            let x = match self.cut.get()
                || over.is_some()
                || self.rolls.get().is_some() && self.most.get() == 0
            {
                // (the layout puts text that's read from the right there itself)
                true => 0.0,
                false => (self.obj().width() - ink.width()) as f32 / 2.0 - ink.x() as f32,
            };
            // (and back: the keyboard's ring is drawn after it, by GTK)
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

    /// A card's line of text.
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

    /// A line that moves along when it's longer than its room. `most`: how wide it wants to be; 0: it takes what it gets.
    /// `still`: it's cut instead.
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

    /// Drawn where the snapshot is, by another that has it.
    pub fn paint(&self, snapshot: &gtk::Snapshot) {
        self.imp().snapshot(snapshot);
    }

    /// How long it is, and its scale, when it's longer than its room and rolls.
    fn over(&self) -> Option<(f32, f32)> {
        let scale = self.imp().rolls.get()?;
        let long = self.imp().long();
        (self.width() > 0 && long > self.width() as f32).then_some((long, scale))
    }

    /// From its start, once it has rested there.
    fn roll(&self) {
        let imp = self.imp();
        if !self.is_mapped() || self.over().is_none() {
            return self.stand();
        }
        if imp.resting.borrow().is_some() || imp.moving.borrow().is_some() {
            return;
        }
        let weak = self.downgrade();
        imp.resting.replace(Some(glib::timeout_add_local_once(RESTS, move || {
            let Some(line) = weak.upgrade() else { return };
            let imp = line.imp();
            imp.resting.take();
            let Some((_, scale)) = line.over() else { return };
            // (a step for each pixel: by the screen's own clock, the bar would wake at every one of its frames)
            let step = Duration::from_secs_f32(1.0 / (SPEED * scale).max(1.0));
            let (weak, began) = (line.downgrade(), Instant::now());
            let moving = glib::timeout_add_local(step, move || {
                let Some(line) = weak.upgrade() else { return glib::ControlFlow::Break };
                let imp = line.imp();
                let Some((long, scale)) = line.over() else {
                    imp.moving.take();
                    imp.gone.set(0.0);
                    return glib::ControlFlow::Break;
                };
                let gone = began.elapsed().as_secs_f32() * SPEED * scale;
                if gone < long + BETWEEN * scale {
                    imp.gone.set(gone);
                    line.queue_draw();
                    return glib::ControlFlow::Continue;
                }
                // (what follows its end is exactly where it began)
                imp.gone.set(0.0);
                imp.moving.take();
                line.queue_draw();
                line.roll();
                glib::ControlFlow::Break
            });
            imp.moving.replace(Some(moving));
        })));
    }

    fn stand(&self) {
        let imp = self.imp();
        if let Some(id) = imp.resting.take() {
            id.remove();
        }
        if let Some(id) = imp.moving.take() {
            id.remove();
        }
        imp.gone.set(0.0);
    }
}
