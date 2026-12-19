//! Whether a screen reader runs: Orca, and Cthulhu made from it, have a name on the session's bus for as long as they do.

use gtk::gio::{self, BusNameWatcherFlags, BusType};
use gtk4 as gtk;
use std::{cell::RefCell, collections::BTreeSet, rc::Rc};

/// What each calls itself, and what it does in other versions.
const NAMES: [&str; 4] = [
    "org.gnome.Orca1.Service",
    "org.gnome.Orca.Service",
    "org.stormux.Cthulhu1.Service",
    "org.stormux.Cthulhu.Service",
];

/// Tells when one comes, also if it's there already, and when it goes.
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
        if now != before {
            tell(now);
        }
    });
    for name in NAMES {
        let (comes, goes) = (change.clone(), change.clone());
        // (as long as the bar is there)
        let _ = gio::bus_watch_name(
            BusType::Session,
            name,
            BusNameWatcherFlags::NONE,
            move |_, name, _| comes(name, true),
            move |_, name| goes(name, false),
        );
    }
}
