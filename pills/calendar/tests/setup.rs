//! Tests the calendar's set-up the way a user runs it, in a temporary home folder. Only the fake programs
//! that are made here are on the PATH.

#![allow(clippy::unwrap_used)]

use std::{
    fs,
    io::Write,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

struct TestHome(PathBuf);

impl TestHome {
    fn new(name: &str) -> Self {
        let home =
            Self(std::env::temp_dir().join(format!("ostrobar-calendar-{name}-{}", std::process::id())));
        _ = fs::remove_dir_all(&home.0);
        fs::create_dir_all(home.0.join("bin")).unwrap();
        let log = home.0.join("asked").display().to_string();
        home.write_program("khal", "echo Home");
        for name in ["vdirsyncer", "secret-tool", "timeout"] {
            home.write_program(name, &format!("echo {name} \"$@\" >>'{log}'"));
        }
        home.write_program(
            "systemctl",
            &format!("echo systemctl \"$@\" >>'{log}'; [ \"$2\" != is-enabled ]"),
        );
        home
    }

    fn write_program(&self, name: &str, script: &str) {
        let file = self.0.join("bin").join(name);
        fs::write(&file, format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn read_text(&self, file: &str) -> String {
        fs::read_to_string(self.0.join(file)).unwrap_or_default()
    }

    /// Runs the set-up with the user's answers. Returns whether it succeeded, and what it printed.
    fn run(&self, arguments: &[&str], answers: &str) -> (bool, String) {
        self.run_with_folder("~/.local/share/calendars", arguments, answers)
    }

    /// Like `run`, with this folder for the calendars in the settings.
    fn run_with_folder(&self, folder: &str, arguments: &[&str], answers: &str) -> (bool, String) {
        let pill_folder = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut command = Command::new(env!("CARGO_BIN_EXE_ostrobar-calendar"));
        command.arg("setup").args(arguments).current_dir(pill_folder).env_clear();
        command.env("HOME", &self.0).env("PATH", self.0.join("bin"));
        command.env("OSTROBAR_SHIPPED", pill_folder.join("../..")).env("OSTROBAR_LANG", "en");
        command.env("OSTROBAR_SETTINGS", format!(r#"{{ "folder": "{folder}" }}"#));
        let mut child =
            command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        // A set-up that stops early doesn't read all the answers, so an error is fine.
        _ = child.stdin.take().unwrap().write_all(answers.as_bytes());
        let output = child.wait_with_output().unwrap();
        (
            output.status.success(),
            String::from_utf8(output.stdout).unwrap() + &String::from_utf8_lossy(&output.stderr),
        )
    }
}

impl Drop for TestHome {
    fn drop(&mut self) {
        _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_calendar_on_this_computer_alone() {
    let home = TestHome::new("here");
    assert!(!home.run(&["--status"], "").0);
    let (_, output) = home.run(&["--dry-run"], "3\n\n");
    assert!(output.contains("dry run: not written") && !home.0.join(".config").exists(), "{output}");
    let (_, output) = home.run_with_folder("~/Days", &["--dry-run"], "3\n\n");
    assert!(output.contains("every calendar in ~/Days."), "{output}");

    let (has_succeeded, output) = home.run(&[], "y\n3\nMy days\n");
    assert!(
        has_succeeded
            && home.read_text(".config/khal/config").contains("path = ~/.local/share/calendars/*\n"),
        "{output}"
    );
    assert_eq!(home.read_text(".local/share/calendars/my-days/displayname"), "My days", "{output}");
    assert_eq!(home.read_text("asked"), "", "nothing's synced");
    assert!(output.contains("khal sees 1 calendar: Home."), "{output}");
    assert_eq!(home.run(&["--status"], ""), (true, "khal, 1 calendar on this computer\n".into()));
}

#[test]
fn a_calendar_on_a_server() {
    let home = TestHome::new("server");
    // The keyring is empty and accepts what it is given. The server only accepts the right password.
    home.write_program("busctl", "echo 'aoao 0 0'");
    let curl_log = home.0.join("curl").display().to_string();
    home.write_program(
        "curl",
        &format!("told=$(cat); echo \"$told\" >>'{curl_log}'; case $told in *'me:right'*) printf '\\n207';; *) printf '\\n401';; esac"),
    );
    home.write_program(
        "cat",
        "while IFS= read -r line || [ -n \"$line\" ]; do printf '%s\\n' \"$line\"; done",
    );
    let (has_succeeded, output) = home.run(&[], "y\n1\n5\n\nme\nwrong\nright\ny\ny\ny\n");
    let config = home.read_text(".config/vdirsyncer/config");
    assert!(
        has_succeeded && config.contains("url = \"https://posteo.de:8443/\"\nusername = \"me\"\n"),
        "{output}"
    );
    assert!(config.contains(r#""lookup","service","ostrobar-calendar","account","me"]"#), "{config}");
    assert!(
        !(config + &output + &home.read_text("asked")).contains("right"),
        "the password is only told the keyring"
    );
    let mode = fs::metadata(home.0.join(".config/vdirsyncer/config")).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    assert!(output.contains("That didn't work: the answer is 401"), "{output}");
    assert!(home.read_text("curl").contains("request = \"PROPFIND\""));
    let sync_commands: Vec<_> = home.read_text("asked").lines().skip(1).map(ToOwned::to_owned).collect();
    let systemctl_user = "systemctl --user";
    assert_eq!(
        sync_commands,
        [
            "vdirsyncer discover".to_owned(),
            "vdirsyncer metasync".into(),
            "vdirsyncer sync".into(),
            format!("{systemctl_user} is-enabled --quiet vdirsyncer.timer"),
            format!("{systemctl_user} enable --now vdirsyncer.timer")
        ]
    );
    // Running the set-up again changes nothing.
    let (_, output) = home.run(&[], "");
    assert!(output.contains("already set up") && output.contains(": calendar)"), "{output}");
    assert_eq!(home.run(&["--status"], "").1, "khal and vdirsyncer (calendar)\n");
}
