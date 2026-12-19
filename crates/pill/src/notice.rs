//! Notifications.

use std::{
    process::{Command, Stdio},
    thread,
};

/// More of a text isn't shown.
const LONGEST: usize = 300;

/// One that only says something. `icon`: one of the desktop's icon theme. `urgent`: it stays until it's closed.
pub fn tell(icon: &str, urgent: bool, title: &str, text: &str) {
    let mut command = command(icon);
    if urgent {
        command.args(["-u", "critical"]);
    }
    command.args(["--", title, &plain(text)]).stdout(Stdio::null());
    thread::spawn(move || {
        if let Err(e) = command.status() {
            eprintln!("no notification: {e}");
        }
    });
}

/// One with buttons, each what it's called here and what it says. It waits until one is used, and gives which; none: it was closed.
/// Not on the pill's own thread.
pub fn ask(icon: &str, title: &str, text: &str, buttons: &[(&str, String)]) -> Option<String> {
    let mut command = command(icon);
    buttons.iter().for_each(|(name, says)| _ = command.args(["-A", &format!("{name}={says}")]));
    let done = command.args(["--", title, &plain(text)]).output();
    let done = done.inspect_err(|e| eprintln!("no notification: {e}")).ok()?;
    let used = String::from_utf8_lossy(&done.stdout).trim().to_owned();
    Some(used).filter(|used| !used.is_empty())
}

/// What shows one, before its title and text.
pub fn command(icon: &str) -> Command {
    let mut command = Command::new("notify-send");
    command.args(["-a", "ostrobar", "-i", icon]).stdin(Stdio::null());
    command
}

/// A notification's text may have markup, and what's shown may come from others.
pub fn plain(text: &str) -> String {
    let text: String = text.chars().take(LONGEST).collect();
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}
