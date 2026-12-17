//! A line of text centred on what's seen: letters by the height of a capital, an icon by its own ink.
//! GTK centres the font's line box, which leaves letters low, and icons of another font at another height.
//! An icon is as wide as its ink too: many reach past the room their font gives them, on one side.

use gtk::{gdk, glib, graphene, pango, prelude::*, subclass::prelude::*};
use gtk4 as gtk;
use std::cell::{Cell, RefCell};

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
    impl ObjectImpl for Centred {}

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

    impl WidgetImpl for Centred {
        fn measure(&self, orientation: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let text = self.text.borrow();
            if text.is_empty() {
                return (0, 0, -1, -1);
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
            let x = match self.cut.get() {
                // (the layout puts text that's read from the right there itself)
                true => 0.0,
                false => (self.obj().width() - ink.width()) as f32 / 2.0 - ink.x() as f32,
            };
            // (and back: the keyboard's ring is drawn after it, by GTK)
            snapshot.save();
            snapshot.translate(&graphene::Point::new(x.floor(), y));
            snapshot.append_layout(&layout, &self.color.get().unwrap_or(self.obj().color()));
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
            self.queue_resize();
        }
    }
}
