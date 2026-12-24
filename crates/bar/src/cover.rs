//! A square picture with rounded corners, or an icon if there is no picture. The file is read on another
//! thread than the bar's own, and then kept for the next widget that shows it, since a tab and its cards show
//! the same picture.

use crate::centred::CenteredText;
use gtk::{gdk, gio, glib, graphene, gsk, prelude::*, subclass::prelude::*};
use gtk4 as gtk;
use ostrobar_core::card::Rect;
use std::{
    cell::{Cell, RefCell},
    fs,
    time::SystemTime,
};

/// How many pictures are kept.
const MAX_CACHED_PICTURES: usize = 4;

type PictureKey = (String, Option<SystemTime>);

thread_local! {
    static PICTURE_CACHE: RefCell<Vec<(PictureKey, gdk::Texture)>> = const { RefCell::new(Vec::new()) };
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Cover {
        pub path: RefCell<String>,
        pub picture: RefCell<Option<gdk::Texture>>,
        pub icon: RefCell<Option<CenteredText>>,
        pub side: Cell<i32>,
        pub radius: Cell<f32>,
        pub background_color: Cell<Option<gdk::RGBA>>,
        /// Whether the bar draws the picture itself, while it moves from one place to another.
        pub is_drawn_by_bar: Cell<bool>,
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
            if !self.is_drawn_by_bar.get() {
                let (w, h) = (self.obj().width() as f32, self.obj().height() as f32);
                let side = self.side.get() as f32;
                let area = Rect::new(((w - side) / 2.0).floor(), ((h - side) / 2.0).floor(), side, side);
                self.obj().draw(snapshot, area, self.radius.get());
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
    pub fn new(
        id: &str,
        path: &str,
        icon: CenteredText,
        side: i32,
        radius: f32,
        background_color: gdk::RGBA,
    ) -> Self {
        let cover: Self = glib::Object::new();
        cover.set_widget_name(id);
        let imp = cover.imp();
        imp.side.set(side);
        imp.radius.set(radius);
        imp.background_color.set(Some(background_color));
        icon.set_parent(&cover);
        imp.icon.replace(Some(icon));
        cover.set_path(path);
        cover
    }

    pub fn radius(&self) -> f32 {
        self.imp().radius.get()
    }

    pub fn set_drawn_by_bar(&self, is_drawn_by_bar: bool) {
        if self.imp().is_drawn_by_bar.replace(is_drawn_by_bar) != is_drawn_by_bar {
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
            return self.set_picture(None);
        }
        let modified_at = fs::metadata(path).and_then(|metadata| metadata.modified()).ok();
        let key = (path.to_owned(), modified_at);
        let cached_picture = PICTURE_CACHE
            .with_borrow(|cache| cache.iter().find(|(k, _)| *k == key).map(|(_, picture)| picture.clone()));
        if cached_picture.is_some() {
            return self.set_picture(cached_picture);
        }
        let cover = self.downgrade();
        glib::spawn_future_local(async move {
            let file = key.0.clone();
            let result = gio::spawn_blocking(move || gdk::Texture::from_filename(file)).await;
            let picture = match result {
                Ok(Ok(picture)) => Some(picture),
                Ok(Err(e)) => {
                    log::info!("a cover can't be read: {e}");
                    None
                }
                Err(_) => None,
            };
            if let Some(picture) = &picture {
                PICTURE_CACHE.with_borrow_mut(|cache| {
                    cache.retain(|(k, _)| *k != key);
                    cache.insert(0, (key.clone(), picture.clone()));
                    cache.truncate(MAX_CACHED_PICTURES);
                });
            }
            // The widget may have been given another picture in the meantime.
            if let Some(cover) = cover.upgrade().filter(|cover| *cover.imp().path.borrow() == key.0) {
                cover.set_picture(picture);
            }
        });
    }

    fn set_picture(&self, picture: Option<gdk::Texture>) {
        self.imp().picture.replace(picture);
        self.queue_draw();
    }

    /// Draws the picture in this area, whatever the widget's own size is.
    pub fn draw(&self, snapshot: &gtk::Snapshot, area: Rect, radius: f32) {
        let imp = self.imp();
        let rect = graphene::Rect::new(area.x, area.y, area.w, area.h);
        snapshot.push_rounded_clip(&gsk::RoundedRect::from_rect(rect, radius));
        if let Some(picture) = imp.picture.borrow().as_ref() {
            // The picture fills the whole square, and what is left over on its longer side is cut off.
            let (w, h) = (picture.width() as f32, picture.height() as f32);
            let scale = (area.w / w).max(area.h / h);
            let (w, h) = (w * scale, h * scale);
            let picture_area =
                graphene::Rect::new(area.x + (area.w - w) / 2.0, area.y + (area.h - h) / 2.0, w, h);
            snapshot.append_scaled_texture(picture, gsk::ScalingFilter::Trilinear, &picture_area);
        } else {
            if let Some(background_color) = imp.background_color.get() {
                snapshot.append_color(&background_color, &rect);
            }
            if let Some(icon) = imp.icon.borrow().as_ref().filter(|icon| icon.width() > 0) {
                // The icon is laid out for the widget's own size, so it is scaled from that.
                let scale = area.w / imp.side.get().max(1) as f32;
                let (icon_width, icon_height) = (icon.width() as f32 * scale, icon.height() as f32 * scale);
                snapshot.save();
                let icon_corner = graphene::Point::new(
                    area.x + (area.w - icon_width) / 2.0,
                    area.y + (area.h - icon_height) / 2.0,
                );
                snapshot.translate(&icon_corner);
                snapshot.scale(scale, scale);
                icon.paint(snapshot);
                snapshot.restore();
            }
        }
        snapshot.pop();
    }
}
