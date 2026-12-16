//! A systemd timer for the same end, so it rings with the bar down too. It runs this very program, as
//! `ostrobar-clock fire <which> <due> <title> <text>`: the bar is asked to ring, and only if it can't, this rings by
//! itself. The unit is gone after a logout; the pill makes it again when it starts.
//!
//! `systemctl --user list-timers 'ostrobar-rs-*'` shows it.

use crate::ring::{PATIENCE, Ring};
use std::{
    path::{Path, PathBuf},
    process::{Command, ExitCode, Stdio},
    sync::mpsc,
    thread::{self, JoinHandle},
    time::Duration,
};

const UNIT: &str = "ostrobar-rs-timer";
/// Changes in a row (the wheel) make one unit.
const SETTLED: Duration = Duration::from_millis(300);

/// When to ring, in seconds since 1970, and what's said then.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    pub due: i64,
    pub title: String,
    pub text: String,
}

/// Keeps the unit as it's wanted, on a thread of its own: systemd may be slow.
pub struct Backup {
    wanted: Option<mpsc::Sender<Option<Wanted>>>,
    works: Option<JoinHandle<()>>,
}

impl Backup {
    pub fn start() -> Self {
        let (wanted, come) = mpsc::channel::<Option<Wanted>>();
        let works = thread::spawn(move || {
            while let Ok(mut wanted) = come.recv() {
                while let Ok(newer) = come.recv_timeout(SETTLED) {
                    wanted = newer;
                }
                set(wanted.as_ref());
            }
        });
        Self { wanted: Some(wanted), works: Some(works) }
    }

    pub fn want(&self, wanted: Option<Wanted>) {
        if let Some(to) = &self.wanted {
            let _ = to.send(wanted);
        }
    }
}

/// The last one is set before the pill ends.
impl Drop for Backup {
    fn drop(&mut self) {
        self.wanted = None;
        if let Some(works) = self.works.take() {
            let _ = works.join();
        }
    }
}

fn set(wanted: Option<&Wanted>) {
    // (none there: nothing to say. One that rings now is the service, and rings on)
    let quiet = |args: &[&str]| {
        let mut command = Command::new("systemctl");
        command.arg("--user").args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        let _ = command.status();
    };
    quiet(&["stop", &format!("{UNIT}.timer")]);
    let Some(Wanted { due, title, text }) = wanted else { return };
    quiet(&["reset-failed", &format!("{UNIT}.service")]);
    let Some(program) = own() else { return };
    let mut command = Command::new("systemd-run");
    command.args(["--user", "--quiet", "--collect", "--timer-property=AccuracySec=1s"]);
    command.arg(format!("--unit={UNIT}")).arg(format!("--description=ostrobar: {title}"));
    command.arg(format!("--on-calendar=@{due}")).arg("--").arg(program);
    // (systemd reads % and $ in what it runs)
    let plain = |text: &str| text.replace('%', "%%").replace('$', "$$");
    command.args(["fire", "timer", &due.to_string(), &plain(title), &plain(text)]);
    match command.stdin(Stdio::null()).status() {
        Ok(status) if status.success() => {}
        Ok(status) => eprintln!("no systemd timer, so it rings only with the bar: {status}"),
        Err(e) => eprintln!("no systemd timer, so it rings only with the bar: {e}"),
    }
}

fn own() -> Option<PathBuf> {
    std::env::current_exe().map_err(|e| eprintln!("where this program is isn't known: {e}")).ok()
}

/// What the systemd timer runs.
pub fn fire(args: &[String]) -> ExitCode {
    let [which, due, title, text] = args else {
        eprintln!("fire <which> <due> <title> <text>");
        return ExitCode::FAILURE;
    };
    let bar = own().as_deref().and_then(Path::parent).map(|folder| folder.join("ostrobar-rs"));
    let mut ask = Command::new("timeout");
    ask.arg("10").arg(bar.unwrap_or_else(|| "ostrobar-rs".into())).args(["clock", "fire", which, due]);
    if ask.stdin(Stdio::null()).stdout(Stdio::null()).status().is_ok_and(|status| status.success()) {
        return ExitCode::SUCCESS;
    }
    let ring = Ring::start(0, title, text);
    thread::sleep(Duration::from_millis(PATIENCE.unsigned_abs()));
    // (nobody answered: what played stays silent)
    drop(ring);
    ExitCode::SUCCESS
}
