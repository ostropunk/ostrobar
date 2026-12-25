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
fn places_open_in_the_map_until_the_setup_is_undone() {
    let home = std::env::temp_dir().join(format!("ostrobar-atlas-{}", std::process::id()));
    _ = fs::remove_dir_all(&home);
    fs::create_dir_all(home.join("bin")).unwrap();
    let handler_file = home.join("handler");
    fs::write(&handler_file, "other.desktop\n").unwrap();
    let make_program = |name: &str, script: &str| {
        let file = home.join("bin").join(name);
        fs::write(&file, format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
    };
    let handler_path = handler_file.display();
    make_program(
        "xdg-mime",
        &format!(
            "if [ $1 = query ]; then read -r it <'{handler_path}'; echo \"$it\"; else echo \"$2\" >'{handler_path}'; fi"
        ),
    );
    make_program("sudo", "exit 1");
    symlink("/usr/bin/timeout", home.join("bin/timeout")).unwrap();
    let run_setup = |arguments: &[&str], answers: &str| {
        let pill_folder = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut command = Command::new(env!("CARGO_BIN_EXE_ostrobar-atlas"));
        command.arg("setup").args(arguments).current_dir(pill_folder).env_clear();
        command.env("HOME", &home).env("PATH", home.join("bin"));
        command.env("OSTROBAR_SHIPPED", pill_folder.join("../..")).env("OSTROBAR_LANG", "en");
        let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        _ = child.stdin.take().unwrap().write_all(answers.as_bytes());
        let output = child.wait_with_output().unwrap();
        (output.status.success(), String::from_utf8(output.stdout).unwrap())
    };
    let desktop_file = home.join(".local/share/applications/ostrobar-atlas.desktop");

    assert!(!run_setup(&["--status"], "").0);
    run_setup(&["--dry-run"], "y\nn\n");
    assert!(!desktop_file.exists() && fs::read_to_string(&handler_file).unwrap() == "other.desktop\n");
    let (_, output) = run_setup(&[], "y\nn\n");
    assert!(output.contains("now open in other.desktop"), "{output}");
    assert!(
        fs::read_to_string(&desktop_file)
            .unwrap()
            .contains("ostrobar\" atlas open %u\nMimeType=x-scheme-handler/geo;")
    );
    assert_eq!(run_setup(&["--status"], ""), (true, "links to places open in the map\n".into()));
    run_setup(&["--undo"], "");
    assert!(!desktop_file.exists() && fs::read_to_string(&handler_file).unwrap() == "other.desktop\n");
    fs::remove_dir_all(&home).unwrap();
}
