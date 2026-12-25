//! Makes a systemd timer for the timer and for each alarm, so that they ring even when the bar isn't running.
//! The systemd timer runs this same program, as `ostrobar-clock ringFromTimer <which> <due> <seconds> <title>
//! <text> <rang>`. It asks the bar to ring. Only if the bar can't, this program rings by itself, and writes
//! in the file `<rang>` that it did. The units are gone after a logout, and the pill makes them again when it
//! starts.
//!
//! `systemctl --user list-timers 'ostrobar-*'` shows them.

use crate::ring::{NotificationTexts, Ring};
use std::{
    fs::{self, File},
    hash::{DefaultHasher, Hash, Hasher},
    io::Write,
    path::{Path, PathBuf},
    process::{Command, ExitCode, Stdio},
    sync::mpsc,
    thread::{self, JoinHandle},
    time::Duration,
};

const UNIT_PREFIX: &str = "ostrobar-";
/// How long to wait for more changes before the units are changed. Turning the mouse wheel makes many changes
/// in a row, and only the last one matters.
const CHANGE_SETTLE_TIME: Duration = Duration::from_millis(300);

/// Something that will ring. `ring_id` is `timer` or `alarm-<id>`, `due_seconds` is when, in seconds since 1970, and
/// `ring_seconds` is for how many seconds. The title and the text are for the notification.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PlannedRing {
    pub ring_id: String,
    pub due_seconds: i64,
    pub ring_seconds: i64,
    pub title: String,
    pub text: String,
}

impl PlannedRing {
    /// The name of the unit. It includes the time and a number made from everything else that the unit is started with,
    /// so a new time, title, text or length gives a new unit.
    fn unit_name(&self) -> String {
        let mut hasher = DefaultHasher::new();
        self.hash(&mut hasher);
        format!("{UNIT_PREFIX}{}-{}-{:016x}", self.ring_id, self.due_seconds, hasher.finish())
    }
}

/// Keeps the systemd units up to date. It uses a thread of its own, because systemd can be slow.
pub struct SystemdTimers {
    plan_sender: Option<mpsc::Sender<Vec<PlannedRing>>>,
    worker: Option<JoinHandle<()>>,
}

impl SystemdTimers {
    /// `rang_file` is the file that lists what rang without the bar.
    pub fn start(rang_file: PathBuf) -> Self {
        // The pill is being shown as a guest on a desktop, beside the bar that the alarms belong to. That bar
        // takes care of the units. The pill's own tests must not touch them either.
        if cfg!(test) || std::env::var_os("OSTROBAR_GUEST").is_some() {
            return Self { plan_sender: None, worker: None };
        }
        let (plan_sender, plan_receiver) = mpsc::channel::<Vec<PlannedRing>>();
        let worker = thread::spawn(move || {
            while let Ok(mut planned_rings) = plan_receiver.recv() {
                while let Ok(newer_rings) = plan_receiver.recv_timeout(CHANGE_SETTLE_TIME) {
                    planned_rings = newer_rings;
                }
                update_units(&planned_rings, &rang_file);
            }
        });
        Self { plan_sender: Some(plan_sender), worker: Some(worker) }
    }

    pub fn set_rings(&self, planned_rings: Vec<PlannedRing>) {
        if let Some(plan_sender) = &self.plan_sender {
            let _ = plan_sender.send(planned_rings);
        }
    }
}

/// Waits until the last change has been made, so that it isn't lost when the pill ends.
impl Drop for SystemdTimers {
    fn drop(&mut self) {
        self.plan_sender = None;
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn systemctl(args: &[&str]) -> Option<String> {
    let mut command = Command::new("systemctl");
    command.arg("--user").args(args).stdin(Stdio::null()).stderr(Stdio::null());
    command.output().ok().map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
}

fn update_units(planned_rings: &[PlannedRing], rang_file: &Path) {
    let unit_pattern = format!("{UNIT_PREFIX}*.timer");
    let unit_list =
        systemctl(&["list-units", "--all", "--plain", "--no-legend", &unit_pattern]).unwrap_or_default();
    let existing_units: Vec<_> =
        unit_list.lines().filter_map(|line| line.split_whitespace().next()).collect();
    for unit in &existing_units {
        // Only the timer unit is stopped. If the alarm is ringing now, that is done by the service unit,
        // which goes on.
        if !planned_rings.iter().any(|ring| format!("{}.timer", ring.unit_name()) == *unit) {
            systemctl(&["stop", unit]);
        }
    }
    let Some(program) = own_program() else { return };
    for ring in planned_rings
        .iter()
        .filter(|ring| !existing_units.contains(&format!("{}.timer", ring.unit_name()).as_str()))
    {
        let unit_name = ring.unit_name();
        systemctl(&["reset-failed", &format!("{unit_name}.service")]);
        let mut command = Command::new("systemd-run");
        command.args(["--user", "--quiet", "--collect", "--timer-property=AccuracySec=1s"]);
        command.arg(format!("--unit={unit_name}")).arg(format!("--description=ostrobar: {}", ring.title));
        command.arg(format!("--on-calendar=@{}", ring.due_seconds)).arg("--").arg(&program);
        // systemd gives % and $ a meaning in a command, so they are doubled.
        let escape = |text: &str| text.replace('%', "%%").replace('$', "$$");
        command.args([
            "ringFromTimer",
            &ring.ring_id,
            &ring.due_seconds.to_string(),
            &ring.ring_seconds.to_string(),
            &escape(&ring.title),
            &escape(&ring.text),
        ]);
        command.arg(escape(&rang_file.display().to_string()));
        match command.stdin(Stdio::null()).status() {
            Ok(status) if status.success() => {}
            Ok(status) => eprintln!("no systemd timer, so it rings only with the bar: {status}"),
            Err(e) => eprintln!("no systemd timer, so it rings only with the bar: {e}"),
        }
    }
}

fn own_program() -> Option<PathBuf> {
    std::env::current_exe().map_err(|e| eprintln!("where this program is isn't known: {e}")).ok()
}

/// Reads what rang without the bar, and deletes the file, so that each is only read once. A line looks like
/// "alarm-12 1797000000".
pub fn take_rang_list(file: &Path) -> Vec<(String, i64)> {
    let text = fs::read_to_string(file).unwrap_or_default();
    let _ = fs::remove_file(file);
    let read_line = |line: &str| {
        let (ring_id, due_seconds) = line.split_once(' ')?;
        Some((ring_id.to_owned(), due_seconds.parse().ok()?))
    };
    text.lines().filter_map(read_line).collect()
}

/// Rings for a systemd timer. This is what the unit runs.
pub fn ring_for_unit(args: &[String]) -> ExitCode {
    let [ring_id, due_seconds, ring_seconds, title, text, rang_file] = args else {
        eprintln!("ringFromTimer <which> <due> <seconds> <title> <text> <rang>");
        return ExitCode::FAILURE;
    };
    let bar_program = own_program().as_deref().and_then(Path::parent).map(|folder| folder.join("ostrobar"));
    let mut command = Command::new("timeout");
    command.arg("10").arg(bar_program.unwrap_or_else(|| "ostrobar".into())).args([
        "clock",
        "ringFromTimer",
        ring_id,
        due_seconds,
    ]);
    if command.stdin(Stdio::null()).stdout(Stdio::null()).status().is_ok_and(|status| status.success()) {
        return ExitCode::SUCCESS;
    }
    let opened_file = File::options().append(true).create(true).open(rang_file);
    if let Err(e) = opened_file.and_then(|mut file| writeln!(file, "{ring_id} {due_seconds}")) {
        eprintln!("{rang_file}: {e}");
    }
    let texts = NotificationTexts {
        title: title.clone(),
        text: text.clone(),
        again_button: String::new(),
        stop_button: String::new(),
    };
    let ring = Ring::start(0, &texts, None);
    thread::sleep(Duration::from_secs(ring_seconds.parse().unwrap_or(60)));
    // Nobody answered, so the music that was paused stays paused. The notification stays too, because nothing
    // else tells the user that it rang.
    ring.stop_sound();
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_of_anything_that_is_shown_gives_a_new_unit() {
        let ring = PlannedRing {
            ring_id: "alarm-1".into(),
            due_seconds: 1_797_000_000,
            ring_seconds: 60,
            title: "Dentist".into(),
            text: "08:00".into(),
        };
        assert!(ring.unit_name().starts_with("ostrobar-alarm-1-1797000000-"));
        assert_eq!(ring.unit_name(), ring.clone().unit_name());
        let other_title = PlannedRing { title: "Bakery".into(), ..ring.clone() };
        let other_text = PlannedRing { text: "8:00".into(), ..ring.clone() };
        let other_length = PlannedRing { ring_seconds: 120, ..ring.clone() };
        for changed_ring in [other_title, other_text, other_length] {
            assert_ne!(changed_ring.unit_name(), ring.unit_name(), "{changed_ring:?}");
        }
    }
}
