//! Other programs, for the user: they live on without the pill.

use std::{
    process::{Command, Stdio},
    thread,
};

/// Starts one, with its arguments. (In a scope of its own: a pill's ends all that's in it.)
pub fn launch(program: &[&str]) {
    let mut command = Command::new("systemd-run");
    command.args(["--user", "--scope", "--quiet", "--collect", "--"]).args(program);
    match command.stdin(Stdio::null()).stdout(Stdio::null()).spawn() {
        Ok(mut child) => _ = thread::spawn(move || child.wait()),
        Err(e) => eprintln!("{} can't be started: {e}", program.join(" ")),
    }
}
