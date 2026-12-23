//! Tells when one of some files is changed, created or removed, once the writing has settled.

use gtk::{gio, glib, prelude::*};
use gtk4 as gtk;
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

/// How long to wait after a change. A program may empty a file before it writes to it, or remove it before it
/// puts a new one there. A file that is read right away may be only half written.
const SETTLED: Duration = Duration::from_millis(400);

#[derive(Debug, Default)]
pub struct Watch {
    all: Vec<Watched>,
    monitors: Vec<gio::FileMonitor>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Watched {
    /// A file whose folder exists. The file itself may be missing.
    File(PathBuf),
    /// The first missing folder on the way to a file. The bar waits for that folder, because GIO would
    /// otherwise look for the file every few seconds.
    Folder(PathBuf),
}

impl Watched {
    fn new(path: &Path) -> Option<Self> {
        if path.parent()?.is_dir() {
            return Some(Self::File(path.into()));
        }
        let first_missing = path.ancestors().find(|p| p.parent().is_some_and(Path::is_dir))?;
        Some(Self::Folder(first_missing.into()))
    }

    fn monitor(&self) -> Result<gio::FileMonitor, glib::Error> {
        let none = gio::Cancellable::NONE;
        match self {
            Self::File(path) => {
                gio::File::for_path(path).monitor_file(gio::FileMonitorFlags::WATCH_MOVES, none)
            }
            Self::Folder(path) => {
                let within = path.parent().unwrap_or(path);
                gio::File::for_path(within).monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, none)
            }
        }
    }
}

impl Watch {
    /// Watches these files from now on, instead of those before. `changed` is called once for changes that
    /// come close together.
    pub fn set(&mut self, mut paths: Vec<PathBuf>, changed: &Rc<dyn Fn()>) {
        // If a file is a link, the file it leads to is watched too, because a change there isn't noticed in
        // the link's own folder.
        paths.extend(paths.clone().iter().filter_map(|p| Path::new(p).canonicalize().ok()));
        let mut all: Vec<_> = paths.iter().filter_map(|path| Watched::new(path)).collect();
        all.sort();
        all.dedup();
        if all == self.all {
            return;
        }
        let waiting = Rc::new(RefCell::new(None::<glib::SourceId>));
        self.monitors = all
            .iter()
            .filter_map(|watched| {
                let monitor = watched.monitor();
                let monitor = monitor.map_err(|e| log::warn!("{watched:?}: can't be watched: {e}")).ok()?;
                let (waiting, changed, watched) = (waiting.clone(), changed.clone(), watched.clone());
                monitor.connect_changed(move |_, _, _, _| {
                    // Changes to other things in that folder don't matter.
                    if matches!(&watched, Watched::Folder(path) if !path.exists()) {
                        return;
                    }
                    let (done, changed) = (waiting.clone(), changed.clone());
                    let next = glib::timeout_add_local_once(SETTLED, move || {
                        done.take();
                        changed();
                    });
                    if let Some(before) = waiting.replace(Some(next)) {
                        before.remove();
                    }
                });
                Some(monitor)
            })
            .collect();
        self.all = all;
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        for monitor in &self.monitors {
            monitor.cancel();
        }
    }
}
