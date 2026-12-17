//! A systemd timer for each thing that's to ring, so it does with the bar down too. It runs this very program, as
//! `ostrobar-clock fire <which> <due> <seconds> <title> <text> <rang>`: the bar is asked to ring, and only if it can't, this
//! rings by itself, and notes in the file `<rang>` that it did. The units are gone after a logout; the pill makes them
//! again when it starts.
//!
//! `systemctl --user list-timers 'ostrobar-rs-*'` shows them.

use crate::ring::{Ring, Says};
use std::{
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
    process::{Command, ExitCode, Stdio},
    sync::mpsc,
    thread::{self, JoinHandle},
    time::Duration,
};

const UNITS: &str = "ostrobar-rs-";
/// Changes in a row (the wheel) are made as one.
const SETTLED: Duration = Duration::from_millis(300);

/// What's to ring (`timer`, or `alarm-<id>`) and when, in seconds since 1970, for how many seconds, and what's said then.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    pub which: String,
    pub due: i64,
    pub rings: i64,
    pub title: String,
    pub text: String,
}

impl Wanted {
    /// Another time is another unit.
    fn unit(&self) -> String {
        format!("{UNITS}{}-{}", self.which, self.due)
    }
}

/// Keeps the units as they're wanted, on a thread of its own: systemd may be slow.
pub struct Backup {
    wanted: Option<mpsc::Sender<Vec<Wanted>>>,
    works: Option<JoinHandle<()>>,
}

impl Backup {
    /// `rang`: where what rang without the bar is noted.
    pub fn start(rang: PathBuf) -> Self {
        // (shown as a guest on a desktop, beside the bar whose alarms these are)
        if std::env::var_os("OSTROBAR_GUEST").is_some() {
            return Self { wanted: None, works: None };
        }
        let (wanted, come) = mpsc::channel::<Vec<Wanted>>();
        let works = thread::spawn(move || {
            while let Ok(mut wanted) = come.recv() {
                while let Ok(newer) = come.recv_timeout(SETTLED) {
                    wanted = newer;
                }
                set(&wanted, &rang);
            }
        });
        Self { wanted: Some(wanted), works: Some(works) }
    }

    pub fn want(&self, wanted: Vec<Wanted>) {
        if let Some(to) = &self.wanted {
            let _ = to.send(wanted);
        }
    }
}

/// The last change is made before the pill ends.
impl Drop for Backup {
    fn drop(&mut self) {
        self.wanted = None;
        if let Some(works) = self.works.take() {
            let _ = works.join();
        }
    }
}

fn systemctl(args: &[&str]) -> Option<String> {
    let mut command = Command::new("systemctl");
    command.arg("--user").args(args).stdin(Stdio::null()).stderr(Stdio::null());
    command.output().ok().map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn set(wanted: &[Wanted], rang: &Path) {
    let all = format!("{UNITS}*.timer");
    let there = systemctl(&["list-units", "--all", "--plain", "--no-legend", &all]).unwrap_or_default();
    let there: Vec<_> = there.lines().filter_map(|l| l.split_whitespace().next()).collect();
    for unit in &there {
        // (only the timer: what rings now is its service, and rings on)
        if !wanted.iter().any(|w| format!("{}.timer", w.unit()) == *unit) {
            systemctl(&["stop", unit]);
        }
    }
    let Some(program) = own() else { return };
    for one in wanted.iter().filter(|w| !there.contains(&format!("{}.timer", w.unit()).as_str())) {
        let unit = one.unit();
        systemctl(&["reset-failed", &format!("{unit}.service")]);
        let mut command = Command::new("systemd-run");
        command.args(["--user", "--quiet", "--collect", "--timer-property=AccuracySec=1s"]);
        command.arg(format!("--unit={unit}")).arg(format!("--description=ostrobar: {}", one.title));
        command.arg(format!("--on-calendar=@{}", one.due)).arg("--").arg(&program);
        // (systemd reads % and $ in what it runs)
        let plain = |text: &str| text.replace('%', "%%").replace('$', "$$");
        command.args([
            "fire",
            &one.which,
            &one.due.to_string(),
            &one.rings.to_string(),
            &plain(&one.title),
            &plain(&one.text),
        ]);
        command.arg(plain(&rang.display().to_string()));
        match command.stdin(Stdio::null()).status() {
            Ok(status) if status.success() => {}
            Ok(status) => eprintln!("no systemd timer, so it rings only with the bar: {status}"),
            Err(e) => eprintln!("no systemd timer, so it rings only with the bar: {e}"),
        }
    }
}

fn own() -> Option<PathBuf> {
    std::env::current_exe().map_err(|e| eprintln!("where this program is isn't known: {e}")).ok()
}

/// What rang without the bar, "alarm-12 1797000000" a line: read once.
pub fn rang(file: &Path) -> Vec<(String, i64)> {
    let text = fs::read_to_string(file).unwrap_or_default();
    let _ = fs::remove_file(file);
    let line = |line: &str| {
        let (which, due) = line.split_once(' ')?;
        Some((which.to_owned(), due.parse().ok()?))
    };
    text.lines().filter_map(line).collect()
}

/// What a systemd timer runs.
pub fn fire(args: &[String]) -> ExitCode {
    let [which, due, rings, title, text, rang] = args else {
        eprintln!("fire <which> <due> <seconds> <title> <text> <rang>");
        return ExitCode::FAILURE;
    };
    let bar = own().as_deref().and_then(Path::parent).map(|folder| folder.join("ostrobar-rs"));
    let mut ask = Command::new("timeout");
    ask.arg("10").arg(bar.unwrap_or_else(|| "ostrobar-rs".into())).args(["clock", "fire", which, due]);
    if ask.stdin(Stdio::null()).stdout(Stdio::null()).status().is_ok_and(|status| status.success()) {
        return ExitCode::SUCCESS;
    }
    let noted = File::options().append(true).create(true).open(rang);
    if let Err(e) = noted.and_then(|mut file| writeln!(file, "{which} {due}")) {
        eprintln!("{rang}: {e}");
    }
    let says = Says { title: title.clone(), text: text.clone(), again: String::new(), stop: String::new() };
    let ring = Ring::start(0, &says, None);
    thread::sleep(Duration::from_secs(rings.parse().unwrap_or(60)));
    // (nobody answered: what played stays silent. The notification stays too: it's all there is to tell of it)
    ring.leave();
    ExitCode::SUCCESS
}
