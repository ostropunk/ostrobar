//! The bar's own program replaced while it runs (an update): it starts again as the new one, and says so.

use super::{App, write_whole};
use crate::{
    ask::{notification, plain},
    watch::Watch,
    window,
};
use gtk::{gio, glib, prelude::*};
use gtk4 as gtk;
use ostrobar_core::{changelog, folders::read};
use std::{
    cell::Cell,
    fs,
    io::{self, Read, Write},
    os::unix::{fs::MetadataExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{self, Command, Stdio},
    rc::Rc,
    sync::OnceLock,
    time::Duration,
};

/// Told to the one that takes this one's place.
const UPDATED: &str = "OSTROBAR_UPDATED";
/// Told to it too: what the bar knew is on its input. It's the bar's own process number, which stays the same: a program
/// started from the bar has the word as well, but another number.
const HANDED: &str = "OSTROBAR_HANDED";
/// While it's there pacman is at work: the pills' programs come with the bar's.
const AT_WORK: &str = "/var/lib/pacman/db.lck";

/// How often it's looked whether the keyring has answered.
const ANSWERED: Duration = Duration::from_secs(1);

/// The notification's button.
const NEWS: &str = "news";
/// The most that it lists.
const HEADLINES: usize = 5;

/// What's to take this one's place once it has ended.
static NEXT: OnceLock<Next> = OnceLock::new();

struct Next {
    program: PathBuf,
    /// It's a new one, and says so.
    updated: bool,
    /// What an update needn't ask the keyring for. (The user's own restart reads it anew.)
    places: Option<String>,
}

impl App {
    pub(super) fn follow_its_own_program(self: &Rc<Self>) {
        if window::guest() {
            return;
        }
        let news = self.whats_new().unwrap_or_else(|e| {
            log::warn!("what's new isn't known: {e}");
            Vec::new()
        });
        if !news.is_empty() || std::env::var_os(UPDATED).is_some() {
            self.say_its_updated(&news);
        }
        let program = self.setup.borrow().folders.programs.join("ostrobar");
        let Some(first) = which(&program) else { return };
        let changed: Rc<dyn Fn()> = Rc::new({
            let (this, program) = (Rc::downgrade(self), program.clone());
            move || {
                if let Some(this) = this.upgrade() {
                    this.look_at_its_program(&program, first);
                }
            }
        });
        let lock = PathBuf::from(AT_WORK);
        let lock = lock.parent().is_some_and(Path::is_dir).then_some(lock);
        let mut watch = Watch::default();
        watch.set([program].into_iter().chain(lock).collect(), &changed);
        self.own_program.replace(watch);
    }

    fn look_at_its_program(self: &Rc<Self>, program: &Path, first: (u64, i64, i64)) {
        // (once pacman's done its lock goes, and that's told too)
        if Path::new(AT_WORK).exists() || which(program).is_none_or(|now| now == first) {
            return;
        }
        // (the user would be left with a window that unlocks the keyring for nobody, and be asked once more)
        if self.asks_the_keyring() {
            let (this, program) = (Rc::downgrade(self), program.to_owned());
            glib::timeout_add_local_once(ANSWERED, move || {
                if let Some(this) = this.upgrade() {
                    this.look_at_its_program(&program, first);
                }
            });
            return;
        }
        self.start_again();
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
        let program = self.setup.borrow().folders.programs.join("ostrobar");
        let places = updated.then(|| self.known_places());
        if NEXT.set(Next { program, updated, places }).is_ok() {
            self.app.quit();
        }
    }

    /// What the changelog has that it hadn't at the last start. The first time nothing's new: there's nothing to compare with.
    fn whats_new(&self) -> io::Result<Vec<String>> {
        let folders = &self.setup.borrow().folders;
        let [changelog, last] = folders.changelog();
        let Some(now) = read(&changelog)? else { return Ok(Vec::new()) };
        let before = read(&last)?;
        if before.as_ref() == Some(&now) {
            return Ok(Vec::new());
        }
        let news = before.map(|before| changelog::news(&before, &now)).unwrap_or_default();
        if !news.is_empty() {
            write_whole(&folders.whats_new(), &format!("{}\n", news.join("\n\n")))?;
        }
        write_whole(&last, &now)?;
        Ok(news)
    }

    /// Once there's something that shows it: that may be a pill of the bar's own, which isn't there yet.
    fn say_its_updated(&self, news: &[String]) {
        let setup = self.setup.borrow();
        let mut tell = notification("system-software-update");
        if !news.is_empty() {
            tell.args(["-A", &format!("{NEWS}={}", setup.language.t("what_s_new", &[]))]);
        }
        tell.args(["--", &plain(&setup.language.t("ostrobar_was_updated", &[])), &plain(&listed(news))]);
        tell.stdin(Stdio::null()).stdout(Stdio::piped());
        let tell = Cell::new(Some((tell, setup.folders.whats_new())));
        let _ = gio::bus_watch_name(
            gio::BusType::Session,
            "org.freedesktop.Notifications",
            gio::BusNameWatcherFlags::NONE,
            move |_, _, _| {
                let Some((mut tell, page)) = tell.take() else { return };
                // (it waits for the answer)
                std::thread::spawn(move || match tell.output() {
                    Ok(said) if said.stdout.trim_ascii() == NEWS.as_bytes() => open(&page),
                    Ok(_) => {}
                    Err(e) => log::warn!("notify-send can't be started: {e}"),
                });
            },
            |_, _| {},
        );
    }
}

/// The first few headlines, one a line.
fn listed(news: &[String]) -> String {
    let mut lines: Vec<_> =
        news.iter().take(HEADLINES).map(|entry| format!("• {}", changelog::headline(entry))).collect();
    if news.len() > HEADLINES {
        lines.push("…".into());
    }
    lines.join("\n")
}

/// In the user's own program for it, which lives on without the bar.
fn open(page: &Path) {
    let opened = Command::new("systemd-run")
        .args(["--user", "--scope", "--quiet", "--collect", "--", "xdg-open"])
        .arg(page)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .status();
    if let Err(e) = opened {
        log::warn!("what's new can't be opened: {e}");
    }
}

/// Which file it is now: a new one has another number or time.
fn which(program: &Path) -> Option<(u64, i64, i64)> {
    let file = fs::metadata(program).ok().filter(|file| file.is_file() && file.len() > 0)?;
    Some((file.ino(), file.mtime(), file.mtime_nsec()))
}

/// Once the bar has ended: the new one in its place, if that's why. Gives why it couldn't.
pub fn go_on() -> Option<io::Error> {
    let Next { program, updated, places } = NEXT.get()?;
    let mut next = Command::new(program);
    if *updated {
        next.env(UPDATED, "1")
    } else {
        next.env_remove(UPDATED)
    };
    // (through a pipe: others can read what a program is started with. Without it the new one asks the keyring)
    match places.as_deref().map(handed) {
        Some(Ok(input)) => next.env(HANDED, process::id().to_string()).stdin(input),
        None => next.env_remove(HANDED),
        Some(Err(e)) => {
            log::warn!("the new bar can't be told what this one knew: {e}");
            next.env_remove(HANDED)
        }
    };
    Some(next.exec())
}

fn handed(places: &str) -> io::Result<io::PipeReader> {
    let (from, mut to) = io::pipe()?;
    // (two places: far less than a pipe holds, so it doesn't wait for a reader)
    to.write_all(places.as_bytes())?;
    Ok(from)
}

/// What the bar whose place this one took knew. Nothing's left of it for the programs started from here.
pub(super) fn handed_over() -> Option<String> {
    if std::env::var(HANDED).ok()? != process::id().to_string() {
        return None;
    }
    let mut places = String::new();
    let read = io::stdin().read_to_string(&mut places);
    let emptied = fs::File::open("/dev/null").and_then(|null| Ok(rustix::stdio::dup2_stdin(null)?));
    if let Err(e) = read.and(emptied) {
        log::warn!("what the last bar knew can't be read: {e}");
    }
    Some(places)
}
