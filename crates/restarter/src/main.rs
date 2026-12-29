//! Starts the bar, and starts it again if it crashes. Its only argument is the bar's program.
//!
//! It is a program of its own, so that nothing that makes the bar crash can stop it too. It waits for the bar to
//! end and does nothing else meanwhile. The bar ends if this program does.

use ostrobar_core::{limits, restarter::RESTARTER_VARIABLE};
use std::{
    env, io,
    os::unix::{net::UnixStream, process::ExitStatusExt},
    path::{Path, PathBuf},
    process::{self, Command, ExitCode, ExitStatus},
    thread,
    time::Instant,
};

const SIGHUP: i32 = 1;
const SIGINT: i32 = 2;
const SIGTERM: i32 = 15;

fn main() -> ExitCode {
    let Some(program) = env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("usage: ostrobar-restarter PROGRAM");
        return ExitCode::FAILURE;
    };
    let mut crashes = 0;
    loop {
        let started_at = Instant::now();
        let reason = match run_bar(&program) {
            Ok(status) if status.success() => return ExitCode::SUCCESS,
            Ok(status) if was_stopped(status) => return ExitCode::FAILURE,
            Ok(status) => status.to_string(),
            Err(e) => e.to_string(),
        };
        crashes = limits::crashes_in_a_row(crashes, started_at.elapsed());
        let Some(delay) = limits::restart_delay(crashes) else {
            eprintln!("warn: the bar ended ({reason}) {crashes} times in a row: it stays stopped");
            return ExitCode::FAILURE;
        };
        thread::sleep(delay);
        // When the user logs out, the bar loses its connection to the desktop and ends with an error too. The
        // desktop may need a moment to close, so this is checked after the pause.
        if !is_desktop_running() {
            return ExitCode::FAILURE;
        }
        eprintln!("warn: the bar ended ({reason}): it starts again");
    }
}

fn run_bar(program: &Path) -> io::Result<ExitStatus> {
    Command::new(program).env(RESTARTER_VARIABLE, process::id().to_string()).status()
}

/// Whether a signal that asks a program to stop has ended the bar. That happens if it comes before the bar handles
/// signals itself.
fn was_stopped(status: ExitStatus) -> bool {
    matches!(status.signal(), Some(SIGHUP | SIGINT | SIGTERM))
}

/// Whether the desktop still accepts new windows.
fn is_desktop_running() -> bool {
    // If WAYLAND_DISPLAY is a whole path, `join` returns only that path.
    let folder = PathBuf::from(env::var_os("XDG_RUNTIME_DIR").unwrap_or_default());
    let socket = env::var_os("WAYLAND_DISPLAY").unwrap_or_else(|| "wayland-0".into());
    UnixStream::connect(folder.join(socket)).is_ok()
}
