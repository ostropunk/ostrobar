//! Runs the program with a script in place of the bar.

#![allow(clippy::unwrap_used)]

use std::{
    fs,
    os::unix::{fs::PermissionsExt, net::UnixListener},
    path::PathBuf,
    process::Command,
};

/// Runs a made-up bar, which does `script` each time it is started. Returns how many times it was started, and
/// what the restarter wrote.
fn run(name: &str, script: &str, has_desktop: bool) -> (usize, String) {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    let bar = folder.join("bar");
    let script = format!("#!/bin/sh\ncd '{}'\necho >>starts\n{script}\n", folder.display());
    fs::write(&bar, script).unwrap();
    fs::set_permissions(&bar, fs::Permissions::from_mode(0o755)).unwrap();
    // A socket's path can be at most about 100 characters long, so it isn't in the same folder.
    let socket = std::env::temp_dir().join(format!("ostrobar-{name}-{}", std::process::id()));
    let desktop = has_desktop.then(|| UnixListener::bind(&socket).unwrap());
    let output = Command::new(env!("CARGO_BIN_EXE_ostrobar-restarter"))
        .arg(&bar)
        .env("WAYLAND_DISPLAY", &socket)
        .output()
        .unwrap();
    drop(desktop);
    _ = fs::remove_file(&socket);
    let starts = fs::read_to_string(folder.join("starts")).unwrap().lines().count();
    (starts, String::from_utf8(output.stderr).unwrap())
}

#[test]
fn a_bar_that_crashes_is_started_again() {
    for (name, crash) in [("signal", "kill -SEGV $$"), ("killed", "kill -KILL $$"), ("error", "exit 101")] {
        let (starts, log) = run(name, &format!("[ $(wc -l <starts) = 1 ] && {crash}\nexit 0"), true);
        assert_eq!(starts, 2, "{name}");
        assert!(log.starts_with("warn: the bar ended (") && log.contains("starts again"), "{log}");
    }
}

#[test]
fn a_bar_that_is_stopped_stays_stopped() {
    for (name, end) in [("quit", "exit 0"), ("asked", "kill -TERM $$")] {
        assert_eq!(run(name, end, true), (1, String::new()), "{name}");
    }
}

#[test]
fn a_bar_isnt_started_again_when_the_desktop_has_closed() {
    assert_eq!(run("logout", "exit 1", false), (1, String::new()));
}

#[test]
fn a_bar_that_always_crashes_stays_stopped() {
    let (starts, log) = run("always", "kill -SEGV $$", true);
    assert_eq!(starts, 5);
    assert!(log.ends_with("5 times in a row: it stays stopped\n"), "{log}");
}
