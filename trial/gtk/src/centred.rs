//! A line of text centred on what's seen: letters by the height of a capital, an icon by its own ink.
//! GTK centres the font's line box, which leaves letters low, and icons of another font at another height.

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
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Centred {
        const NAME: &'static str = "TrialCentred";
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
            layout.set_attributes(Some(&attributes));
            layout
        }
    }

    impl WidgetImpl for Centred {
        fn measure(&self, orientation: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let (w, h) = self.layout(&self.text.borrow()).pixel_size();
            let size = if orientation == gtk::Orientation::Horizontal { w } else { h };
            (size, size, -1, -1)
        }
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let layout = self.layout(&self.text.borrow());
            let seen = if self.icon.get() { layout.extents().0 } else { self.layout("H").extents().0 };
            let px = |v: i32| v as f32 / pango::SCALE as f32;
            // GTK draws the baseline on a whole pixel: so that's what is placed, not the layout's top. Of two
            // as near, the upper: low is what's noticed, and letters have most of their weight low down.
            let h = if self.icon.get() { layout.baseline() } else { self.layout("H").baseline() };
            let under = px(seen.y()) + px(seen.height()) / 2.0 - px(h);
            let up = if self.icon.get() { 0.5 } else { 0.7 };
            let y = (self.obj().height() as f32 / 2.0 - under - up).ceil() - px(layout.baseline());
            snapshot.translate(&graphene::Point::new(0.0, y));
            snapshot.append_layout(&layout, &self.color.get().unwrap_or(self.obj().color()));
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
}
