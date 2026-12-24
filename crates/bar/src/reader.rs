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
const NAMES: [&str; 4] = [
    "org.gnome.Orca1.Service",
    "org.gnome.Orca.Service",
    "org.stormux.Cthulhu1.Service",
    "org.stormux.Cthulhu.Service",
];

thread_local! {
    static RUNS: Cell<bool> = const { Cell::new(false) };
}

/// Whether a screen reader is running now.
pub fn runs() -> bool {
    RUNS.get()
}

/// Calls `tell` when a screen reader starts, or if one is running already, and when the last one ends.
pub fn follow(tell: impl Fn(bool) + 'static) {
    let there = RefCell::new(BTreeSet::new());
    let change = Rc::new(move |name: &str, runs: bool| {
        let (before, now) = {
            let mut there = there.borrow_mut();
            let before = there.is_empty();
            if runs {
                there.insert(name.to_owned())
            } else {
                there.remove(name)
            };
            (!before, !there.is_empty())
        };
        RUNS.set(now);
        if now != before {
            tell(now);
        }
    });
    for name in NAMES {
        let (comes, goes) = (change.clone(), change.clone());
        // The names are watched for as long as the bar runs.
        let _ = gio::bus_watch_name(
            BusType::Session,
            name,
            BusNameWatcherFlags::NONE,
            move |_, name, _| comes(name, true),
            move |_, name| goes(name, false),
        );
    }
}
