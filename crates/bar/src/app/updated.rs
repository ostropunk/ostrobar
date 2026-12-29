//! Restarts the bar when an update has replaced its program, and then tells the user what is new.

use super::App;
use crate::{
    ask::{escape_text, notification_command},
    watch::FileWatcher,
    window,
};
use gtk::{gio, glib, prelude::*};
use gtk4 as gtk;
use ostrobar_core::{changelog, files, folders::read_file};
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
const UPDATED_VARIABLE: &str = "OSTROBAR_UPDATED";
/// An environment variable for the new bar. It means that what the old bar knew is waiting on stdin.
///
/// Its value is the bar's process id, which stays the same when the new program takes over. A program that
/// the bar starts gets the variable too, but has another process id.
const HANDOVER_VARIABLE: &str = "OSTROBAR_HANDED";
/// pacman's lock file. While it is there, pacman is still working, and the pills' programs come with the same
/// update as the bar's.
const PACMAN_LOCK_FILE: &str = "/var/lib/pacman/db.lck";

/// How often to check whether the keyring has answered.
const KEYRING_CHECK_INTERVAL: Duration = Duration::from_secs(1);

/// The id of the notification's button.
const NEWS_ACTION: &str = "news";
/// The most headlines that the notification lists.
const MAX_HEADLINES: usize = 5;

/// The program that should replace this bar once it has ended.
static REPLACEMENT_BAR: OnceLock<ReplacementBar> = OnceLock::new();

struct ReplacementBar {
    program: PathBuf,
    /// Whether it is a new version, which then tells the user so.
    is_update: bool,
    /// The known places as JSON, so that the bar doesn't have to ask the keyring for them after an update. It
    /// is None when the user restarts the bar: then the places are read again.
    known_locations: Option<String>,
}

impl App {
    pub(super) fn watch_own_program(self: &Rc<Self>) {
        if window::is_secondary_bar() {
            return;
        }
        let news = self.record_news().unwrap_or_else(|e| {
            log::warn!("what's new isn't known: {e}");
            Vec::new()
        });
        if !news.is_empty() || std::env::var_os(UPDATED_VARIABLE).is_some() {
            self.notify_of_update(&news);
        }
        let program = self.loaded_settings.borrow().folders.programs.join("ostrobar");
        let Some(first_version) = program_version(&program) else { return };
        let on_change: Rc<dyn Fn()> = Rc::new({
            let (this, program) = (Rc::downgrade(self), program.clone());
            move || {
                if let Some(this) = this.upgrade() {
                    this.restart_if_updated(&program, first_version);
                }
            }
        });
        let lock_file = PathBuf::from(PACMAN_LOCK_FILE);
        let lock_file = lock_file.parent().is_some_and(Path::is_dir).then_some(lock_file);
        let mut watch = FileWatcher::default();
        watch.watch([program].into_iter().chain(lock_file).collect(), &on_change);
        self.program_watch.replace(watch);
    }

    fn restart_if_updated(self: &Rc<Self>, program: &Path, first_version: (u64, i64, i64)) {
        // When pacman is done, it removes its lock file, and the bar gets to know that too.
        if Path::new(PACMAN_LOCK_FILE).exists()
            || program_version(program).is_none_or(|version| version == first_version)
        {
            return;
        }
        // If the bar restarted now, the keyring's window would stay open with nobody waiting for it, and the
        // user would be asked a second time.
        if self.is_using_keyring() {
            let (this, program) = (Rc::downgrade(self), program.to_owned());
            glib::timeout_add_local_once(KEYRING_CHECK_INTERVAL, move || {
                if let Some(this) = this.upgrade() {
                    this.restart_if_updated(&program, first_version);
                }
            });
            return;
        }
        self.restart_if_allowed();
    }

    /// Restarts the updated bar if the setting `"afterUpdate"` is "restart". With any other value, that is
    /// left to the user.
    fn restart_if_allowed(&self) {
        if self.loaded_settings.borrow().config.text_setting("afterUpdate") != "restart" {
            return;
        }
        log::info!("the bar was updated: it starts again");
        self.quit_and_restart(true);
    }

    /// Quits, so that the bar's program can start again in its place. Answers that are on their way are still
    /// sent.
    pub(super) fn quit_and_restart(&self, is_update: bool) {
        let program = self.loaded_settings.borrow().folders.programs.join("ostrobar");
        let known_locations = is_update.then(|| self.known_locations_as_json());
        if REPLACEMENT_BAR.set(ReplacementBar { program, is_update, known_locations }).is_ok() {
            self.app.quit();
        }
    }

    /// Returns what has been added to the changelog since the last start. At the very first start there is
    /// nothing to compare with, so nothing is new.
    fn record_news(&self) -> io::Result<Vec<String>> {
        let folders = &self.loaded_settings.borrow().folders;
        let [changelog_file, last_file] = folders.changelogs();
        let Some(changelog_text) = read_file(&changelog_file)? else { return Ok(Vec::new()) };
        let last_text = read_file(&last_file)?;
        if last_text.as_ref() == Some(&changelog_text) {
            return Ok(Vec::new());
        }
        let news = last_text
            .map(|last_text| changelog::new_entries(&last_text, &changelog_text))
            .unwrap_or_default();
        if !news.is_empty() {
            files::save(&folders.whats_new_file(), format!("{}\n", news.join("\n\n")))?;
        }
        files::save(&last_file, &changelog_text)?;
        Ok(news)
    }

    /// Tells the user that the bar was updated, as soon as something can show notifications. That may be one
    /// of the bar's own pills, which hasn't started yet.
    fn notify_of_update(&self, news: &[String]) {
        let loaded_settings = self.loaded_settings.borrow();
        let mut command = notification_command("system-software-update");
        if !news.is_empty() {
            command.args(["-A", &format!("{NEWS_ACTION}={}", loaded_settings.language.t("what_s_new", &[]))]);
        }
        command.args([
            "--",
            &escape_text(&loaded_settings.language.t("ostrobar_was_updated", &[])),
            &escape_text(&headlines_text(news)),
        ]);
        command.stdin(Stdio::null()).stdout(Stdio::piped());
        let pending_command = Cell::new(Some((command, loaded_settings.folders.whats_new_file())));
        let _ = gio::bus_watch_name(
            gio::BusType::Session,
            "org.freedesktop.Notifications",
            gio::BusNameWatcherFlags::NONE,
            move |_, _, _| {
                let Some((mut command, page)) = pending_command.take() else { return };
                // This is done in a thread, because `notify-send` waits until the user has answered.
                std::thread::spawn(move || match command.output() {
                    Ok(output) if output.stdout.trim_ascii() == NEWS_ACTION.as_bytes() => open_page(&page),
                    Ok(_) => {}
                    Err(e) => log::warn!("notify-send can't be started: {e}"),
                });
            },
            |_, _| {},
        );
    }
}

/// Returns the first few headlines, one on each line.
fn headlines_text(news: &[String]) -> String {
    let mut lines: Vec<_> =
        news.iter().take(MAX_HEADLINES).map(|entry| format!("• {}", changelog::headline(entry))).collect();
    if news.len() > MAX_HEADLINES {
        lines.push("…".into());
    }
    lines.join("\n")
}

/// Opens a page in the user's program for it, which goes on running without the bar.
fn open_page(page: &Path) {
    let result = Command::new("systemd-run")
        .args(["--user", "--scope", "--quiet", "--collect", "--", "xdg-open"])
        .arg(page)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .status();
    if let Err(e) = result {
        log::warn!("what's new can't be opened: {e}");
    }
}

/// Returns what tells one version of the program's file from another: its inode number and when it was
/// written. Returns None if it is missing or empty.
fn program_version(program: &Path) -> Option<(u64, i64, i64)> {
    let metadata = fs::metadata(program).ok().filter(|metadata| metadata.is_file() && metadata.len() > 0)?;
    Some((metadata.ino(), metadata.mtime(), metadata.mtime_nsec()))
}

/// Starts the new program in this one's place after the bar has ended, if that is why it ended. It only
/// returns if there is nothing to start, or with the error if that failed.
pub fn start_replacement_bar() -> Option<io::Error> {
    let ReplacementBar { program, is_update, known_locations } = REPLACEMENT_BAR.get()?;
    let mut command = Command::new(program);
    if *is_update {
        command.env(UPDATED_VARIABLE, "1")
    } else {
        command.env_remove(UPDATED_VARIABLE)
    };
    // The places go through a pipe, because other programs can read a program's arguments and environment.
    // Without them, the new bar asks the keyring.
    match known_locations.as_deref().map(handover_pipe) {
        Some(Ok(input)) => command.env(HANDOVER_VARIABLE, process::id().to_string()).stdin(input),
        None => command.env_remove(HANDOVER_VARIABLE),
        Some(Err(e)) => {
            log::warn!("the new bar can't be told what this one knew: {e}");
            command.env_remove(HANDOVER_VARIABLE)
        }
    };
    Some(command.exec())
}

fn handover_pipe(known_locations: &str) -> io::Result<io::PipeReader> {
    let (reader, mut writer) = io::pipe()?;
    // The text has at most two places, which is far less than a pipe holds. So this doesn't have to wait for
    // a reader.
    writer.write_all(known_locations.as_bytes())?;
    Ok(reader)
}

/// Whether the bar before this one has left what it knew for this process.
pub fn has_handover() -> bool {
    std::env::var(HANDOVER_VARIABLE).is_ok_and(|process_id| process_id == process::id().to_string())
}

/// Returns what the bar before this one knew. Afterwards stdin is empty, so the programs that the bar starts
/// can't read it.
pub(super) fn read_handover() -> Option<String> {
    if !has_handover() {
        return None;
    }
    let mut known_locations = String::new();
    let read_result = io::stdin().read_to_string(&mut known_locations);
    let empty_result = fs::File::open("/dev/null").and_then(|null| Ok(rustix::stdio::dup2_stdin(null)?));
    if let Err(e) = read_result.and(empty_result) {
        log::warn!("what the last bar knew can't be read: {e}");
    }
    Some(known_locations)
}
