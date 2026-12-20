//! The bar's own program replaced while it runs (an update): it starts again as the new one, and says so.

use super::App;
use crate::{
    ask::{notification, plain},
    watch::Watch,
    window,
};
use gtk::{gio, prelude::*};
use gtk4 as gtk;
use std::{
    cell::Cell,
    fs, io,
    os::unix::{fs::MetadataExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    rc::Rc,
    sync::OnceLock,
};

/// Told to the one that takes this one's place.
const UPDATED: &str = "OSTROBAR_UPDATED";
/// While it's there pacman is at work: the pills' programs come with the bar's.
const AT_WORK: &str = "/var/lib/pacman/db.lck";

/// What's to take this one's place once it has ended.
static NEXT: OnceLock<Next> = OnceLock::new();

struct Next {
    program: PathBuf,
    /// It's a new one, and says so.
    updated: bool,
}

impl App {
    pub(super) fn follow_its_own_program(self: &Rc<Self>) {
        if window::guest() {
            return;
        }
        if std::env::var_os(UPDATED).is_some() {
            self.say_its_updated();
        }
        let program = self.setup.borrow().folders.programs.join("ostrobar-rs");
        let Some(first) = which(&program) else { return };
        let changed: Rc<dyn Fn()> = Rc::new({
            let (this, program) = (Rc::downgrade(self), program.clone());
            move || {
                // (once it's done its lock goes, and that's told too)
                if !Path::new(AT_WORK).exists()
                    && which(&program).is_some_and(|now| now != first)
                    && let Some(this) = this.upgrade()
                {
                    this.start_again();
                }
            }
        });
        let lock = PathBuf::from(AT_WORK);
        let lock = lock.parent().is_some_and(Path::is_dir).then_some(lock);
        let mut watch = Watch::default();
        watch.set([program].into_iter().chain(lock).collect(), &changed);
        self.own_program.replace(watch);
    }

    /// (`"reload"`: anything but "restart" leaves it to the user)
    fn start_again(&self) {
        if self.setup.borrow().config.text("reload") != "restart" {
            return;
        }
        log::info!("the bar was updated: it starts again");
        self.give_way(true);
    }

    /// Its answers go out before it ends.
    pub(super) fn give_way(&self, updated: bool) {
        let program = self.setup.borrow().folders.programs.join("ostrobar-rs");
        if NEXT.set(Next { program, updated }).is_ok() {
            self.app.quit();
        }
    }

    /// Once there's something that shows it: that may be a pill of the bar's own, which isn't there yet.
    fn say_its_updated(&self) {
        let title = self.setup.borrow().language.t("ostrobar_was_updated", &[]);
        let mut tell = notification("system-software-update");
        tell.args(["--", &plain(&title)]).stdin(Stdio::null()).stdout(Stdio::null());
        let tell = Cell::new(Some(tell));
        let _ = gio::bus_watch_name(
            gio::BusType::Session,
            "org.freedesktop.Notifications",
            gio::BusNameWatcherFlags::NONE,
            move |_, _, _| match tell.take().map(|mut tell| tell.spawn()) {
                Some(Ok(mut child)) => _ = std::thread::spawn(move || child.wait()),
                Some(Err(e)) => log::warn!("notify-send can't be started: {e}"),
                None => {}
            },
            |_, _| {},
        );
    }
}

/// Which file it is now: a new one has another number or time.
fn which(program: &Path) -> Option<(u64, i64, i64)> {
    let file = fs::metadata(program).ok().filter(|file| file.is_file() && file.len() > 0)?;
    Some((file.ino(), file.mtime(), file.mtime_nsec()))
}

/// Once the bar has ended: the new one in its place, if that's why. Gives why it couldn't.
pub fn go_on() -> Option<io::Error> {
    let Next { program, updated } = NEXT.get()?;
    let mut next = Command::new(program);
    if *updated {
        next.env(UPDATED, "1")
    } else {
        next.env_remove(UPDATED)
    };
    Some(next.exec())
}
