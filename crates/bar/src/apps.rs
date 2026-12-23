//! Finds the icons of apps in the desktop's icon theme.

use gio_unix::DesktopAppInfo;
use gtk::{gdk, gio, glib, graphene, gsk, prelude::*};
use gtk4 as gtk;
use std::{cell::RefCell, collections::HashMap, path::Path};

thread_local! {
    static FOUND: Found = Found::new();
}

/// The icons that were looked up before. They are kept because a name that fits no app means a search through
/// all the apps.
struct Found {
    icons: RefCell<HashMap<String, Option<gio::Icon>>>,
    /// Tells when apps are installed or removed, and then every icon is looked up again. It only does so for
    /// as long as it is kept.
    monitor: gio::AppInfoMonitor,
}

/// The most icons that are remembered. There is a limit because the names come from the pills.
const KEPT: usize = 500;

impl Found {
    fn new() -> Self {
        let monitor = gio::AppInfoMonitor::get();
        monitor.connect_changed(|_| FOUND.with(|found| found.icons.borrow_mut().clear()));
        Self { icons: RefCell::default(), monitor }
    }
}

/// Returns an app's icon, `size` pixels large. `app` is the app's id, the name of an icon or the path of a
/// picture. Returns None if there is no such icon.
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
    // Check this each time, because the icon theme may have changed.
    let there = match icon.downcast_ref::<gio::FileIcon>() {
        Some(file) => file.file().path().is_some_and(|path| path.is_file()),
        None => gtk::IconTheme::for_display(&gdk::Display::default()?).has_gicon(&icon),
    };
    let image = there.then(|| gtk::Image::from_gicon(&icon))?;
    image.set_pixel_size(size);
    Some(image)
}

/// Returns a picture from a file as a circle, `size` pixels large. The middle of the picture fills the whole
/// circle.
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

/// Makes an icon fainter if `faint` is set, for something that isn't active now.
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

/// Finds an app's desktop entry by its id. If there is none, it ignores the case, and then tries the class of
/// the app's windows.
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
