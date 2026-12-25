//! A systemd scope for each pill's program. It limits what the pill and everything it starts can use, and it
//! lets all of that be stopped together. Without systemd the pills still run, but without limits.

use ostrobar_core::pills::ResourceLimits;
use std::{
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

/// The systemd slice that holds the scopes of all the pills.
const SLICE: &str = "app-ostrobar.slice";
/// systemd usually answers in a few hundredths of a second. If it hasn't answered after this long, the bar
/// doesn't wait any longer.
const TRY_TIME_LIMIT: Duration = Duration::from_secs(2);

/// The folder of the scopes among the control groups. None if scopes can't be used here.
#[derive(Debug, Clone)]
pub struct Scopes(Option<PathBuf>);

impl Scopes {
    /// Finds out if scopes can be used, and stops the pills that a crashed bar left running.
    pub fn new() -> Self {
        let slice = slice_folder().filter(|_| can_use_scopes());
        if slice.is_none() {
            log::warn!("no systemd for the user: the pills run without limits");
        }
        // The scope that was just tried may still be there, so this bar's own scopes are skipped.
        let own_prefix = format!("ostrobar-{}-", std::process::id());
        for old_scope in slice.iter().filter_map(|s| fs::read_dir(s).ok()).flatten().flatten() {
            let name = old_scope.file_name().to_string_lossy().into_owned();
            if name.ends_with(".scope") && !name.starts_with(&own_prefix) {
                log::info!("{name}: left by an earlier bar, stopped");
                kill_scope(&old_scope.path());
            }
        }
        Self(slice)
    }

    /// Returns the command that runs a program in a scope with this name. systemd-run turns into the program
    /// itself, so the process stays the same.
    pub fn command(&self, scope: &str, program: &Path, limits: ResourceLimits) -> Command {
        if self.0.is_none() {
            return Command::new(program);
        }
        let mut command = scope_command(scope, limits);
        command.arg(program);
        command
    }

    /// Stops everything that is still in the scope. If the scope is gone, there is nothing to do.
    pub fn kill(&self, scope: &str) {
        if let Some(slice) = &self.0 {
            kill_scope(&slice.join(format!("{scope}.scope")));
        }
    }
}

fn kill_scope(scope: &Path) {
    let kill_file = scope.join("cgroup.kill");
    if kill_file.exists()
        && let Err(e) = fs::write(&kill_file, "1")
        // If the scope is gone, it ended in the meantime, and that is no error.
        && scope.exists()
    {
        log::warn!("{}: can't be stopped: {e}", scope.display());
    }
}

fn scope_command(scope: &str, limits: ResourceLimits) -> Command {
    let mut command = Command::new("systemd-run");
    command.args(["--user", "--scope", "--quiet", "--collect"]);
    command.args([format!("--slice={SLICE}"), format!("--unit={scope}.scope")]);
    for property in [
        format!("MemoryMax={}M", limits.memory_mb),
        "MemorySwapMax=0".into(),
        format!("CPUQuota={}%", limits.cpu_percent),
        "TasksMax=256".into(),
    ] {
        command.args(["-p", &property]);
    }
    command.arg("--");
    command
}

/// Returns the pills' slice in the user's own part of the control groups. The bar itself may be outside that
/// part, if it was started from a console.
fn slice_folder() -> Option<PathBuf> {
    let user = fs::metadata("/proc/self").ok()?.uid();
    let path = format!("/sys/fs/cgroup/user.slice/user-{user}.slice/user@{user}.service");
    let path = PathBuf::from(path);
    path.is_dir().then(|| path.join("app.slice").join(SLICE))
}

/// Whether a program can be run in a scope. This is tried once with all the limits, because otherwise a pill
/// that can't start for this reason would look broken itself.
fn can_use_scopes() -> bool {
    let mut command =
        scope_command(&format!("ostrobar-{}-try", std::process::id()), ResourceLimits::default());
    let child = command.arg("true").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    let Ok(mut child) = child else { return false };
    let started_at = Instant::now();
    while started_at.elapsed() < TRY_TIME_LIMIT {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) => thread::sleep(Duration::from_millis(5)),
            Err(_) => break,
        }
    }
    _ = child.kill();
    _ = child.wait();
    false
}
