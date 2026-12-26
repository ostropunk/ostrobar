//! Programs that take the place of the real ones in the tests, so that nothing is recorded and the user's own
//! recorders are left alone. A running unit is a file, and the signals to it are written in a log.

use std::{env, fs, os::unix::fs::PermissionsExt, path::PathBuf, process::Command};

/// The folder with the programs and what they write. It is only set in the process that uses them.
const FOLDER_VARIABLE: &str = "OSTROBAR_CAPTURE_STAND_INS";

const PROGRAMS: [(&str, &str); 7] = [
    (
        "systemctl",
        r#"case "$2" in
is-active) test -e "$FOLDER/$4.running" ;;
show) echo run-1 ;;
kill)
    test -e "$FOLDER/$4.running" || exit 1
    echo "${3#--signal=} $4" >> "$FOLDER/signals"
    # A recorder that is told to end first writes the end of its file.
    test "$3" = --signal=KILL || sleep 0.5
    rm -f "$FOLDER/$4.running" ;;
esac"#,
    ),
    (
        "systemd-run",
        r#"for argument in "$@"; do
    case "$argument" in --unit=*) unit=${argument#--unit=} ;; esac
done
test ! -e "$FOLDER/$unit.running" && : > "$FOLDER/$unit.running""#,
    ),
    ("gsr-cli", r#"echo "$FOLDER/Video_1.mp4""#),
    ("journalctl", ""),
    ("notify-send", ""),
    ("pkill", ""),
    ("pw-dump", ""),
];

/// Runs one of the ignored tests in a process that only finds these programs.
pub fn run_test(name: &str) {
    let folder =
        env::temp_dir().join(format!("ostrobar-capture-{}-{}", std::process::id(), name.replace("::", "-")));
    let programs = folder.join("programs");
    fs::create_dir_all(&programs).expect("a folder");
    for (program_name, script) in PROGRAMS {
        let program = programs.join(program_name);
        let script = format!("#!/bin/sh\nPATH=/usr/bin:/bin\nFOLDER='{}'\n{script}\n", folder.display());
        fs::write(&program, script).expect("a program");
        fs::set_permissions(&program, fs::Permissions::from_mode(0o700)).expect("a program");
    }
    let mut command = Command::new(env::current_exe().expect("the tests"));
    command.args(["--exact", name, "--ignored"]).env(FOLDER_VARIABLE, &folder);
    command.env("PATH", &programs).env("XDG_RUNTIME_DIR", &folder);
    command.env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent");
    let output = command.output().expect("it runs");
    let printed_text = String::from_utf8_lossy(&output.stdout);
    let is_passed = output.status.success() && printed_text.contains("1 passed");
    _ = fs::remove_dir_all(&folder);
    assert!(is_passed, "{printed_text}{}", String::from_utf8_lossy(&output.stderr));
}

/// Returns the folder. It is `None` if the test wasn't started by [`run_test`], and then the test must not go on.
pub fn folder() -> Option<PathBuf> {
    env::var_os(FOLDER_VARIABLE).map(PathBuf::from)
}
