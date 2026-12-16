//! Tells when one of some files changes, is made or goes away, once the writing has settled.

use gtk::{gio, glib, prelude::*};
use gtk4 as gtk;
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

/// A program that writes in place empties the file first, and one that replaces it takes it away: what's
/// read the moment it changes may be half of it.
const SETTLED: Duration = Duration::from_millis(400);

#[derive(Debug, Default)]
pub struct Watch {
    paths: Vec<PathBuf>,
    monitors: Vec<gio::FileMonitor>,
}

impl Watch {
    /// These files from now on. `changed` is called once for all that changes together.
    pub fn set(&mut self, mut paths: Vec<PathBuf>, changed: &Rc<dyn Fn()>) {
        // (a link's own folder doesn't tell when what it leads to changes)
        paths.extend(paths.clone().iter().filter_map(|p| Path::new(p).canonicalize().ok()));
        paths.sort();
        paths.dedup();
        if paths == self.paths {
            return;
        }
        let waiting = Rc::new(RefCell::new(None::<glib::SourceId>));
        self.monitors = paths
            .iter()
            .filter_map(|path| {
                let file = gio::File::for_path(path);
                let monitor = file.monitor_file(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE);
                let monitor =
                    monitor.map_err(|e| log::warn!("{}: can't be watched: {e}", path.display())).ok()?;
                let (waiting, changed) = (waiting.clone(), changed.clone());
                monitor.connect_changed(move |_, _, _, _| {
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
        self.paths = paths;
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        for monitor in &self.monitors {
            monitor.cancel();
        }
    }
}
