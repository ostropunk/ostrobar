//! The apps' own icons, from the desktop's icon theme.

use gio_unix::DesktopAppInfo;
use gtk::{gdk, gio, glib, graphene, gsk, prelude::*};
use gtk4 as gtk;
use std::{cell::RefCell, collections::HashMap, path::Path};

thread_local! {
    static FOUND: Found = Found::new();
}

/// What was looked up before: a name that fits no app is looked for in every app's entry.
struct Found {
    icons: RefCell<HashMap<String, Option<gio::Icon>>>,
    /// Apps were installed or removed: all is looked up again. (It tells only as long as it's kept.)
    monitor: gio::AppInfoMonitor,
}

/// At most this many are remembered: the names are a pill's word.
const KEPT: usize = 500;

impl Found {
    fn new() -> Self {
        let monitor = gio::AppInfoMonitor::get();
        monitor.connect_changed(|_| FOUND.with(|found| found.icons.borrow_mut().clear()));
        Self { icons: RefCell::default(), monitor }
    }
}

/// An app's icon, `size` pixels: by the app's id, an icon's name or a picture's path. None when there's none.
pub fn icon(app: &str, size: i32) -> Option<gtk::Image> {
    let icon = FOUND.with(|found| {
        let _ = &found.monitor;
        if let Some(icon) = found.icons.borrow().get(app) {
            return icon.clone();
        }
        let icon = find(app);
        let mut icons = found.icons.borrow_mut();
        if icons.len() >= KEPT {
            icons.clear();
        }
        icons.insert(app.into(), icon.clone());
        icon
    })?;
    // (asked each time: the icon theme may be another now)
    let there = match icon.downcast_ref::<gio::FileIcon>() {
        Some(file) => file.file().path().is_some_and(|path| path.is_file()),
        None => gtk::IconTheme::for_display(&gdk::Display::default()?).has_gicon(&icon),
    };
    let image = there.then(|| gtk::Image::from_gicon(&icon))?;
    image.set_pixel_size(size);
    Some(image)
}

/// A picture's file as a round one, `size` pixels: its middle, all of the circle filled.
pub fn round(path: &str, size: i32) -> Option<gtk::Image> {
    let texture = gdk::Texture::from_filename(path).ok()?;
    let (size, width, height) = (size as f32, texture.width() as f32, texture.height() as f32);
    let scale = size / width.min(height);
    let (wide, high) = (width * scale, height * scale);
    let circle = graphene::Rect::new(0.0, 0.0, size, size);
    let snapshot = gtk::Snapshot::new();
    snapshot.push_rounded_clip(&gsk::RoundedRect::from_rect(circle, size / 2.0));
    let all = graphene::Rect::new((size - wide) / 2.0, (size - high) / 2.0, wide, high);
    snapshot.append_scaled_texture(&texture, gsk::ScalingFilter::Trilinear, &all);
    snapshot.pop();
    let image =
        gtk::Image::from_paintable(snapshot.to_paintable(Some(&graphene::Size::new(size, size))).as_ref());
    image.set_pixel_size(size as i32);
    Some(image)
}

/// Less of it, when there's nothing about it now.
pub fn faint(icon: gtk::Widget, faint: bool) -> gtk::Widget {
    if faint {
        icon.set_opacity(0.6);
    }
    icon
}

fn find(app: &str) -> Option<gio::Icon> {
    if app.is_empty() {
        return None;
    }
    if Path::new(app).is_absolute() {
        return Some(gio::FileIcon::new(&gio::File::for_path(app)).upcast());
    }
    entry(app).and_then(|entry| entry.icon()).or_else(|| Some(gio::ThemedIcon::new(app).upcast()))
}

/// Its desktop entry: by its id, else in any case, else by the class its windows have.
fn entry(app: &str) -> Option<DesktopAppInfo> {
    if let Some(entry) = DesktopAppInfo::new(&format!("{app}.desktop")) {
        return Some(entry);
    }
    let all: Vec<DesktopAppInfo> =
        gio::AppInfo::all().into_iter().filter_map(|one| one.downcast().ok()).collect();
    let same = |name: Option<glib::GString>| {
        name.is_some_and(|name| name.trim_end_matches(".desktop").to_lowercase() == app.to_lowercase())
    };
    let by_id = all.iter().find(|one| same(one.id()));
    by_id.or_else(|| all.iter().find(|one| same(one.startup_wm_class()))).cloned()
}
