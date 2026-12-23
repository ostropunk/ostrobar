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

struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Self {
        let home =
            Self(std::env::temp_dir().join(format!("ostrobar-calendar-{name}-{}", std::process::id())));
        _ = fs::remove_dir_all(&home.0);
        fs::create_dir_all(home.0.join("bin")).unwrap();
        let log = home.0.join("asked").display().to_string();
        home.program("khal", "echo Home");
        for name in ["vdirsyncer", "secret-tool", "timeout"] {
            home.program(name, &format!("echo {name} \"$@\" >>'{log}'"));
        }
        home.program("systemctl", &format!("echo systemctl \"$@\" >>'{log}'; [ \"$2\" != is-enabled ]"));
        home
    }

    fn program(&self, name: &str, does: &str) {
        let file = self.0.join("bin").join(name);
        fs::write(&file, format!("#!/bin/sh\n{does}\n")).unwrap();
        fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn text(&self, file: &str) -> String {
        fs::read_to_string(self.0.join(file)).unwrap_or_default()
    }

    /// Runs the set-up with the user's answers. Returns whether it succeeded, and what it printed.
    fn run(&self, given: &[&str], answers: &str) -> (bool, String) {
        let pill = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut program = Command::new(env!("CARGO_BIN_EXE_ostrobar-calendar"));
        program.arg("setup").args(given).current_dir(pill).env_clear();
        program.env("HOME", &self.0).env("PATH", self.0.join("bin"));
        program.env("OSTROBAR_SHIPPED", pill.join("../..")).env("OSTROBAR_LANG", "en");
        program.env("OSTROBAR_SETTINGS", r#"{ "folder": "~/.local/share/calendars" }"#);
        let mut program =
            program.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        // A set-up that stops early doesn't read all the answers, so an error is fine.
        _ = program.stdin.take().unwrap().write_all(answers.as_bytes());
        let said = program.wait_with_output().unwrap();
        (
            said.status.success(),
            String::from_utf8(said.stdout).unwrap() + &String::from_utf8_lossy(&said.stderr),
        )
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_calendar_on_this_computer_alone() {
    let home = Home::new("here");
    assert!(!home.run(&["--status"], "").0);
    let (_, said) = home.run(&["--dry-run"], "3\n\n");
    assert!(said.contains("dry run: not written") && !home.0.join(".config").exists(), "{said}");

    let (well, said) = home.run(&[], "y\n3\nMy days\n");
    assert!(
        well && home.text(".config/khal/config").contains("path = ~/.local/share/calendars/*\n"),
        "{said}"
    );
    assert_eq!(home.text(".local/share/calendars/my-days/displayname"), "My days", "{said}");
    assert_eq!(home.text("asked"), "", "nothing's synced");
    assert!(said.contains("khal sees 1 calendar: Home."), "{said}");
    assert_eq!(home.run(&["--status"], ""), (true, "khal, 1 calendar on this computer\n".into()));
}

#[test]
fn one_on_a_server() {
    let home = Home::new("server");
    // The keyring is empty and accepts what it is given. The server only accepts the right password.
    home.program("busctl", "echo 'aoao 0 0'");
    let asked = home.0.join("curl").display().to_string();
    home.program(
        "curl",
        &format!("told=$(cat); echo \"$told\" >>'{asked}'; case $told in *'me:right'*) printf '\\n207';; *) printf '\\n401';; esac"),
    );
    home.program("cat", "while IFS= read -r line || [ -n \"$line\" ]; do printf '%s\\n' \"$line\"; done");
    let (well, said) = home.run(&[], "y\n1\n5\n\nme\nwrong\nright\ny\ny\ny\n");
    let config = home.text(".config/vdirsyncer/config");
    assert!(well && config.contains("url = \"https://posteo.de:8443/\"\nusername = \"me\"\n"), "{said}");
    assert!(config.contains(r#""lookup","service","ostrobar-calendar","account","me"]"#), "{config}");
    assert!(
        !(config + &said + &home.text("asked")).contains("right"),
        "the password is only told the keyring"
    );
    let mode = fs::metadata(home.0.join(".config/vdirsyncer/config")).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    assert!(said.contains("That didn't work: the answer is 401"), "{said}");
    assert!(home.text("curl").contains("request = \"PROPFIND\""));
    let synced: Vec<_> = home.text("asked").lines().skip(1).map(ToOwned::to_owned).collect();
    let timer = "systemctl --user";
    assert_eq!(
        synced,
        [
            "vdirsyncer discover".to_owned(),
            "vdirsyncer metasync".into(),
            "vdirsyncer sync".into(),
            format!("{timer} is-enabled --quiet vdirsyncer.timer"),
            format!("{timer} enable --now vdirsyncer.timer")
        ]
    );
    // Running the set-up again changes nothing.
    let (_, said) = home.run(&[], "");
    assert!(said.contains("already set up") && said.contains(": calendar)"), "{said}");
    assert_eq!(home.run(&["--status"], "").1, "khal and vdirsyncer (calendar)\n");
}
