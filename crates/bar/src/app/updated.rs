//! Restarts the bar when an update has replaced its program, and then tells the user what is new.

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

/// An environment variable for the new bar. It means that the bar was updated.
const UPDATED: &str = "OSTROBAR_UPDATED";
/// An environment variable for the new bar. It means that what the old bar knew is waiting on stdin.
///
/// Its value is the bar's process id, which stays the same when the new program takes over. A program that
/// the bar starts gets the variable too, but has another process id.
const HANDED: &str = "OSTROBAR_HANDED";
/// pacman's lock file. While it is there, pacman is still working, and the pills' programs come with the same
/// update as the bar's.
const AT_WORK: &str = "/var/lib/pacman/db.lck";

/// How often to check whether the keyring has answered.
const ANSWERED: Duration = Duration::from_secs(1);

/// The id of the notification's button.
const NEWS: &str = "news";
/// The most headlines that the notification lists.
const HEADLINES: usize = 5;

/// The program that should replace this bar once it has ended.
static NEXT: OnceLock<Next> = OnceLock::new();

struct Next {
    program: PathBuf,
    /// Whether it is a new version, which then tells the user so.
    updated: bool,
    /// The known places as JSON, so that the bar doesn't have to ask the keyring for them after an update. It
    /// is None when the user restarts the bar: then the places are read again.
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
        // When pacman is done, it removes its lock file, and the bar gets to know that too.
        if Path::new(AT_WORK).exists() || which(program).is_none_or(|now| now == first) {
            return;
        }
        // If the bar restarted now, the keyring's window would stay open with nobody waiting for it, and the
        // user would be asked a second time.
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

    /// Restarts the updated bar if the setting `"reload"` is "restart". With any other value, that is left to
    /// the user.
    fn start_again(&self) {
        if self.setup.borrow().config.text("reload") != "restart" {
            return;
        }
        log::info!("the bar was updated: it starts again");
        self.give_way(true);
    }

    /// Quits, so that the bar's program can start again in its place. Answers that are on their way are still
    /// sent.
    pub(super) fn give_way(&self, updated: bool) {
        let program = self.setup.borrow().folders.programs.join("ostrobar");
        let places = updated.then(|| self.known_places());
        if NEXT.set(Next { program, updated, places }).is_ok() {
            self.app.quit();
        }
    }

    /// Returns what has been added to the changelog since the last start. At the very first start there is
    /// nothing to compare with, so nothing is new.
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

    /// Tells the user that the bar was updated, as soon as something can show notifications. That may be one
    /// of the bar's own pills, which hasn't started yet.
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
                // This is done in a thread, because `notify-send` waits until the user has answered.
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

/// Returns the first few headlines, one on each line.
fn listed(news: &[String]) -> String {
    let mut lines: Vec<_> =
        news.iter().take(HEADLINES).map(|entry| format!("• {}", changelog::headline(entry))).collect();
    if news.len() > HEADLINES {
        lines.push("…".into());
    }
    lines.join("\n")
}

/// Opens a page in the user's program for it, which goes on running without the bar.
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

/// Returns what tells one version of the program's file from another: its inode number and when it was
/// written. Returns None if it is missing or empty.
fn which(program: &Path) -> Option<(u64, i64, i64)> {
    let file = fs::metadata(program).ok().filter(|file| file.is_file() && file.len() > 0)?;
    Some((file.ino(), file.mtime(), file.mtime_nsec()))
}

/// Starts the new program in this one's place after the bar has ended, if that is why it ended. It only
/// returns if there is nothing to start, or with the error if that failed.
pub fn go_on() -> Option<io::Error> {
    let Next { program, updated, places } = NEXT.get()?;
    let mut next = Command::new(program);
    if *updated {
        next.env(UPDATED, "1")
    } else {
        next.env_remove(UPDATED)
    };
    // The places go through a pipe, because other programs can read a program's arguments and environment.
    // Without them, the new bar asks the keyring.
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
    // The text has at most two places, which is far less than a pipe holds. So this doesn't have to wait for
    // a reader.
    to.write_all(places.as_bytes())?;
    Ok(from)
}

/// Returns what the bar before this one knew. Afterwards stdin is empty, so the programs that the bar starts
/// can't read it.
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
