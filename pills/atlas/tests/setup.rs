//! Runs the map's setup as a user would, in a made-up home folder. The PATH holds nothing but the stand-in
//! programs that are made here, and `timeout`, which stops a program that doesn't answer.

#![allow(clippy::unwrap_used)]

use std::{
    fs,
    io::Write,
    os::unix::fs::{PermissionsExt, symlink},
    path::Path,
    process::{Command, Stdio},
};

#[test]
fn places_open_in_the_map_until_thats_taken_back() {
    let home = std::env::temp_dir().join(format!("ostrobar-atlas-{}", std::process::id()));
    _ = fs::remove_dir_all(&home);
    fs::create_dir_all(home.join("bin")).unwrap();
    let handler = home.join("handler");
    fs::write(&handler, "other.desktop\n").unwrap();
    let program = |name: &str, does: &str| {
        let file = home.join("bin").join(name);
        fs::write(&file, format!("#!/bin/sh\n{does}\n")).unwrap();
        fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
    };
    let at = handler.display();
    program(
        "xdg-mime",
        &format!("if [ $1 = query ]; then read -r it <'{at}'; echo \"$it\"; else echo \"$2\" >'{at}'; fi"),
    );
    program("sudo", "exit 1");
    symlink("/usr/bin/timeout", home.join("bin/timeout")).unwrap();
    let run = |given: &[&str], answers: &str| {
        let pill = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut program = Command::new(env!("CARGO_BIN_EXE_ostrobar-atlas"));
        program.arg("setup").args(given).current_dir(pill).env_clear();
        program.env("HOME", &home).env("PATH", home.join("bin"));
        program.env("OSTROBAR_SHIPPED", pill.join("../..")).env("OSTROBAR_LANG", "en");
        let mut program = program.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        _ = program.stdin.take().unwrap().write_all(answers.as_bytes());
        let said = program.wait_with_output().unwrap();
        (said.status.success(), String::from_utf8(said.stdout).unwrap())
    };
    let file = home.join(".local/share/applications/ostrobar-atlas.desktop");

    assert!(!run(&["--status"], "").0);
    run(&["--dry-run"], "y\nn\n");
    assert!(!file.exists() && fs::read_to_string(&handler).unwrap() == "other.desktop\n");
    let (_, said) = run(&[], "y\nn\n");
    assert!(said.contains("now open in other.desktop"), "{said}");
    assert!(
        fs::read_to_string(&file)
            .unwrap()
            .contains("ostrobar\" atlas open %u\nMimeType=x-scheme-handler/geo;")
    );
    assert_eq!(run(&["--status"], ""), (true, "links to places open in the map\n".into()));
    run(&["--undo"], "");
    assert!(!file.exists() && fs::read_to_string(&handler).unwrap() == "other.desktop\n");
    fs::remove_dir_all(&home).unwrap();
}
