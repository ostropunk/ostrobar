//! A systemd scope for each pill's program: limits for all it starts, and all of it stopped with it.
//! Without systemd a pill runs all the same, unlimited.

use ostrobar_core::pills::Limits;
use std::{
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

/// What all the pills' scopes are in.
const SLICE: &str = "app-ostrobarrs.slice";
/// systemd answers in a few hundredths of a second; one that hasn't by now isn't waited for.
const PATIENCE: Duration = Duration::from_secs(2);

/// Where the scopes are among the control groups; none: there are no scopes here.
#[derive(Debug, Clone)]
pub struct Scopes(Option<PathBuf>);

impl Scopes {
    /// And ends what a bar that crashed left running.
    pub fn new() -> Self {
        let slice = slice().filter(|_| works());
        if slice.is_none() {
            log::warn!("no systemd for the user: the pills run without limits");
        }
        // (the one that was just tried may still be there)
        let own = format!("ostrobar-rs-{}-", std::process::id());
        for left in slice.iter().filter_map(|s| fs::read_dir(s).ok()).flatten().flatten() {
            let name = left.file_name().to_string_lossy().into_owned();
            if name.ends_with(".scope") && !name.starts_with(&own) {
                log::info!("{name}: left by an earlier bar, stopped");
                end(&left.path());
            }
        }
        Self(slice)
    }

    /// The command that runs a program in a scope of this name. (systemd-run becomes the program: it's the
    /// same process.)
    pub fn command(&self, scope: &str, program: &Path, limits: Limits) -> Command {
        if self.0.is_none() {
            return Command::new(program);
        }
        let mut command = run(scope, limits);
        command.arg(program);
        command
    }

    /// Stops all that's still in it. (Nothing there: it's gone already.)
    pub fn end(&self, scope: &str) {
        if let Some(slice) = &self.0 {
            end(&slice.join(format!("{scope}.scope")));
        }
    }
}

fn end(scope: &Path) {
    let all = scope.join("cgroup.kill");
    if all.exists()
        && let Err(e) = fs::write(&all, "1")
        // (it went meanwhile)
        && scope.exists()
    {
        log::warn!("{}: can't be stopped: {e}", scope.display());
    }
}

fn run(scope: &str, limits: Limits) -> Command {
    let mut command = Command::new("systemd-run");
    command.args(["--user", "--scope", "--quiet", "--collect"]);
    command.args([format!("--slice={SLICE}"), format!("--unit={scope}.scope")]);
    for property in [
        format!("MemoryMax={}M", limits.memory),
        "MemorySwapMax=0".into(),
        format!("CPUQuota={}%", limits.cpu),
        "TasksMax=256".into(),
    ] {
        command.args(["-p", &property]);
    }
    command.arg("--");
    command
}

/// The user's own part of the control groups. (The bar itself may be outside it: started from a console's
/// session.)
fn slice() -> Option<PathBuf> {
    let user = fs::metadata("/proc/self").ok()?.uid();
    let path = format!("/sys/fs/cgroup/user.slice/user-{user}.slice/user@{user}.service");
    let path = PathBuf::from(path);
    path.is_dir().then(|| path.join("app.slice").join(SLICE))
}

/// Tried once, with all that's asked of it: a pill that can't start for it would look broken itself.
fn works() -> bool {
    let mut command = run(&format!("ostrobar-rs-{}-try", std::process::id()), Limits::default());
    let child = command.arg("true").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    let Ok(mut child) = child else { return false };
    let since = Instant::now();
    while since.elapsed() < PATIENCE {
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
