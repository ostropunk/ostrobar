//! Follows whether a screen reader is running. Orca, and Cthulhu which is made from it, have a name on the
//! session bus for as long as they run.

use gtk::gio::{self, BusNameWatcherFlags, BusType};
use gtk4 as gtk;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    rc::Rc,
};

/// The names that the two use, in different versions.
const BUS_NAMES: [&str; 4] = [
    "org.gnome.Orca1.Service",
    "org.gnome.Orca.Service",
    "org.stormux.Cthulhu1.Service",
    "org.stormux.Cthulhu.Service",
];

thread_local! {
    static IS_RUNNING: Cell<bool> = const { Cell::new(false) };
}

/// Whether a screen reader is running now.
pub fn is_running() -> bool {
    IS_RUNNING.get()
}

/// Calls `on_change` when a screen reader starts, or if one is running already, and when the last one ends.
pub fn watch(on_change: impl Fn(bool) + 'static) {
    let running_names = RefCell::new(BTreeSet::new());
    let update = Rc::new(move |name: &str, has_started: bool| {
        let (was_running, is_running_now) = {
            let mut running_names = running_names.borrow_mut();
            let was_empty = running_names.is_empty();
            if has_started {
                running_names.insert(name.to_owned())
            } else {
                running_names.remove(name)
            };
            (!was_empty, !running_names.is_empty())
        };
        IS_RUNNING.set(is_running_now);
        if is_running_now != was_running {
            on_change(is_running_now);
        }
    });
    for name in BUS_NAMES {
        let (on_appeared, on_vanished) = (update.clone(), update.clone());
        // The names are watched for as long as the bar runs.
        let _ = gio::bus_watch_name(
            BusType::Session,
            name,
            BusNameWatcherFlags::NONE,
            move |_, name, _| on_appeared(name, true),
            move |_, name| on_vanished(name, false),
        );
    }
}
