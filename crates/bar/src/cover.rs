//! A square picture with rounded corners, or an icon if there is no picture. The file is read on another
//! thread than the bar's own, and then kept for the next widget that shows it, since a tab and its cards show
//! the same picture.

use crate::centred::Centred;
use gtk::{gdk, gio, glib, graphene, gsk, prelude::*, subclass::prelude::*};
use gtk4 as gtk;
use ostrobar_core::card::Rect;
use std::{
    cell::{Cell, RefCell},
    fs,
    time::SystemTime,
};

/// How many pictures are kept.
const KEPT: usize = 4;

type Key = (String, Option<SystemTime>);

thread_local! {
    static READ: RefCell<Vec<(Key, gdk::Texture)>> = const { RefCell::new(Vec::new()) };
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Cover {
        pub path: RefCell<String>,
        pub picture: RefCell<Option<gdk::Texture>>,
        pub icon: RefCell<Option<Centred>>,
        pub side: Cell<i32>,
        pub radius: Cell<f32>,
        pub ground: Cell<Option<gdk::RGBA>>,
        /// Whether the bar draws the picture itself, while it moves from one place to another.
        pub away: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Cover {
        const NAME: &'static str = "OstrobarCover";
        type Type = super::Cover;
        type ParentType = gtk::Widget;
        fn class_init(class: &mut Self::Class) {
            class.set_accessible_role(gtk::AccessibleRole::Img);
        }
    }

    impl ObjectImpl for Cover {
        fn dispose(&self) {
            if let Some(icon) = self.icon.take() {
                icon.unparent();
            }
        }
    }

    impl WidgetImpl for Cover {
        fn measure(&self, _: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            (self.side.get(), self.side.get(), -1, -1)
        }
        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            if let Some(icon) = self.icon.borrow().as_ref() {
                icon.measure(gtk::Orientation::Horizontal, -1);
                icon.allocate(width, height, -1, None);
            }
        }
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            if !self.away.get() {
                let (w, h) = (self.obj().width() as f32, self.obj().height() as f32);
                let side = self.side.get() as f32;
                let at = Rect::new(((w - side) / 2.0).floor(), ((h - side) / 2.0).floor(), side, side);
                self.obj().draw(snapshot, at, self.radius.get());
            }
        }
    }
}

glib::wrapper! {
    pub struct Cover(ObjectSubclass<imp::Cover>) @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Cover {
    /// `id` is the name that tells which picture on another card this one takes over from. `icon` is shown in
    /// the middle when there is no picture.
    pub fn new(id: &str, path: &str, icon: Centred, side: i32, radius: f32, ground: gdk::RGBA) -> Self {
        let new: Self = glib::Object::new();
        new.set_widget_name(id);
        let imp = new.imp();
        imp.side.set(side);
        imp.radius.set(radius);
        imp.ground.set(Some(ground));
        icon.set_parent(&new);
        imp.icon.replace(Some(icon));
        new.set_path(path);
        new
    }

    pub fn radius(&self) -> f32 {
        self.imp().radius.get()
    }

    pub fn set_away(&self, away: bool) {
        if self.imp().away.replace(away) != away {
            self.queue_draw();
        }
    }

    /// Changes the picture. The old one stays until the new one is read.
    pub fn set_path(&self, path: &str) {
        let imp = self.imp();
        if *imp.path.borrow() == path && imp.picture.borrow().is_some() {
            return;
        }
        imp.path.replace(path.into());
        if path.is_empty() {
            return self.show(None);
        }
        let time = fs::metadata(path).and_then(|about| about.modified()).ok();
        let key = (path.to_owned(), time);
        let kept =
            READ.with_borrow(|all| all.iter().find(|(k, _)| *k == key).map(|(_, picture)| picture.clone()));
        if kept.is_some() {
            return self.show(kept);
        }
        let cover = self.downgrade();
        glib::spawn_future_local(async move {
            let file = key.0.clone();
            let read = gio::spawn_blocking(move || gdk::Texture::from_filename(file)).await;
            let picture = match read {
                Ok(Ok(picture)) => Some(picture),
                Ok(Err(e)) => {
                    log::info!("a cover can't be read: {e}");
                    None
                }
                Err(_) => None,
            };
            if let Some(picture) = &picture {
                READ.with_borrow_mut(|all| {
                    all.retain(|(k, _)| *k != key);
                    all.insert(0, (key.clone(), picture.clone()));
                    all.truncate(KEPT);
                });
            }
            // The widget may have been given another picture in the meantime.
            if let Some(cover) = cover.upgrade().filter(|cover| *cover.imp().path.borrow() == key.0) {
                cover.show(picture);
            }
        });
    }

    fn show(&self, picture: Option<gdk::Texture>) {
        self.imp().picture.replace(picture);
        self.queue_draw();
    }

    /// Draws the picture in this area, whatever the widget's own size is.
    pub fn draw(&self, snapshot: &gtk::Snapshot, at: Rect, radius: f32) {
        let imp = self.imp();
        let rect = graphene::Rect::new(at.x, at.y, at.w, at.h);
        snapshot.push_rounded_clip(&gsk::RoundedRect::from_rect(rect, radius));
        if let Some(picture) = imp.picture.borrow().as_ref() {
            // The picture fills the whole square, and what is left over on its longer side is cut off.
            let (w, h) = (picture.width() as f32, picture.height() as f32);
            let by = (at.w / w).max(at.h / h);
            let (w, h) = (w * by, h * by);
            let all = graphene::Rect::new(at.x + (at.w - w) / 2.0, at.y + (at.h - h) / 2.0, w, h);
            snapshot.append_scaled_texture(picture, gsk::ScalingFilter::Trilinear, &all);
        } else {
            if let Some(ground) = imp.ground.get() {
                snapshot.append_color(&ground, &rect);
            }
            if let Some(icon) = imp.icon.borrow().as_ref().filter(|icon| icon.width() > 0) {
                // The icon is laid out for the widget's own size, so it is scaled from that.
                let by = at.w / imp.side.get().max(1) as f32;
                let (x, y) = (icon.width() as f32 * by, icon.height() as f32 * by);
                snapshot.save();
                let to = graphene::Point::new(at.x + (at.w - x) / 2.0, at.y + (at.h - y) / 2.0);
                snapshot.translate(&to);
                snapshot.scale(by, by);
                icon.paint(snapshot);
                snapshot.restore();
            }
        }
        snapshot.pop();
    }
}
