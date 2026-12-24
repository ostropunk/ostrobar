//! Tells when one of some files is changed, created or removed, once the writing has settled.

use crate::timer::Timer;
use gtk::{gio, glib, prelude::*};
use gtk4 as gtk;
use std::{
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

/// How long to wait after a change. A program may empty a file before it writes to it, or remove it before it
/// puts a new one there. A file that is read right away may be only half written.
const SETTLE_TIME: Duration = Duration::from_millis(400);

#[derive(Debug, Default)]
pub struct FileWatcher {
    watched_paths: Vec<WatchedPath>,
    monitors: Vec<gio::FileMonitor>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum WatchedPath {
    /// A file whose folder exists. The file itself may be missing.
    File(PathBuf),
    /// The first missing folder on the way to a file. The bar waits for that folder, because GIO would
    /// otherwise look for the file every few seconds.
    Folder(PathBuf),
}

impl WatchedPath {
    fn new(path: &Path) -> Option<Self> {
        if path.parent()?.is_dir() {
            return Some(Self::File(path.into()));
        }
        let first_missing = path.ancestors().find(|p| p.parent().is_some_and(Path::is_dir))?;
        Some(Self::Folder(first_missing.into()))
    }

    fn monitor(&self) -> Result<gio::FileMonitor, glib::Error> {
        let no_cancellable = gio::Cancellable::NONE;
        match self {
            Self::File(path) => {
                gio::File::for_path(path).monitor_file(gio::FileMonitorFlags::WATCH_MOVES, no_cancellable)
            }
            Self::Folder(path) => {
                let parent_folder = path.parent().unwrap_or(path);
                gio::File::for_path(parent_folder)
                    .monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, no_cancellable)
            }
        }
    }
}

impl FileWatcher {
    /// Watches these files from now on, instead of those before. `on_change` is called once for changes that
    /// come close together.
    pub fn watch(&mut self, mut paths: Vec<PathBuf>, on_change: &Rc<dyn Fn()>) {
        // If a file is a link, the file it leads to is watched too, because a change there isn't noticed in
        // the link's own folder.
        paths.extend(paths.clone().iter().filter_map(|p| Path::new(p).canonicalize().ok()));
        let mut watched_paths: Vec<_> = paths.iter().filter_map(|path| WatchedPath::new(path)).collect();
        watched_paths.sort();
        watched_paths.dedup();
        if watched_paths == self.watched_paths {
            return;
        }
        let timer = Timer::default();
        self.monitors = watched_paths
            .iter()
            .filter_map(|watched| {
                let monitor = watched.monitor();
                let monitor = monitor.map_err(|e| log::warn!("{watched:?}: can't be watched: {e}")).ok()?;
                let (timer, on_change, watched) = (timer.clone(), on_change.clone(), watched.clone());
                monitor.connect_changed(move |_, _, _, _| {
                    // Changes to other things in that folder don't matter.
                    if matches!(&watched, WatchedPath::Folder(path) if !path.exists()) {
                        return;
                    }
                    let on_change = on_change.clone();
                    timer.start(SETTLE_TIME, move || on_change());
                });
                Some(monitor)
            })
            .collect();
        self.watched_paths = watched_paths;
    }
}

impl Drop for FileWatcher {
    fn drop(&mut self) {
        for monitor in &self.monitors {
            monitor.cancel();
        }
    }
}
