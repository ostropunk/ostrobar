//! Makes a systemd timer for the timer and for each alarm, so that they ring even when the bar isn't running.
//! The systemd timer runs this same program, as `ostrobar-clock fire <which> <due> <seconds> <title> <text>
//! <rang>`. It asks the bar to ring. Only if the bar can't, this program rings by itself, and writes in the
//! file `<rang>` that it did. The units are gone after a logout, and the pill makes them again when it
//! starts.
//!
//! `systemctl --user list-timers 'ostrobar-*'` shows them.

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

const UNITS: &str = "ostrobar-";
/// How long to wait for more changes before the units are changed. Turning the mouse wheel makes many changes
/// in a row, and only the last one matters.
const SETTLED: Duration = Duration::from_millis(300);

/// Something that will ring. `which` is `timer` or `alarm-<id>`, `due` is when, in seconds since 1970, and
/// `rings` is for how many seconds. The title and the text are for the notification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    pub which: String,
    pub due: i64,
    pub rings: i64,
    pub title: String,
    pub text: String,
}

impl Wanted {
    /// The name of the unit. It includes the time, so a new time gives a new unit.
    fn unit(&self) -> String {
        format!("{UNITS}{}-{}", self.which, self.due)
    }
}

/// Keeps the systemd units up to date. It uses a thread of its own, because systemd can be slow.
pub struct Backup {
    wanted: Option<mpsc::Sender<Vec<Wanted>>>,
    works: Option<JoinHandle<()>>,
}

impl Backup {
    /// `rang` is the file that lists what rang without the bar.
    pub fn start(rang: PathBuf) -> Self {
        // The pill is being shown as a guest on a desktop, beside the bar that the alarms belong to. That bar
        // takes care of the units.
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

/// Waits until the last change has been made, so that it isn't lost when the pill ends.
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
        // Only the timer unit is stopped. If the alarm is ringing now, that is done by the service unit,
        // which goes on.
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
        // systemd gives % and $ a meaning in a command, so they are doubled.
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

/// Reads what rang without the bar, and deletes the file, so that each is only read once. A line looks like
/// "alarm-12 1797000000".
pub fn rang(file: &Path) -> Vec<(String, i64)> {
    let text = fs::read_to_string(file).unwrap_or_default();
    let _ = fs::remove_file(file);
    let line = |line: &str| {
        let (which, due) = line.split_once(' ')?;
        Some((which.to_owned(), due.parse().ok()?))
    };
    text.lines().filter_map(line).collect()
}

/// Rings for a systemd timer. This is what the unit runs.
pub fn fire(args: &[String]) -> ExitCode {
    let [which, due, rings, title, text, rang] = args else {
        eprintln!("fire <which> <due> <seconds> <title> <text> <rang>");
        return ExitCode::FAILURE;
    };
    let bar = own().as_deref().and_then(Path::parent).map(|folder| folder.join("ostrobar"));
    let mut ask = Command::new("timeout");
    ask.arg("10").arg(bar.unwrap_or_else(|| "ostrobar".into())).args(["clock", "fire", which, due]);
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
    // Nobody answered, so the music that was paused stays paused. The notification stays too, because nothing
    // else tells the user that it rang.
    ring.leave();
    ExitCode::SUCCESS
}
