//! Shows notifications.

use std::{
    process::{Command, Stdio},
    thread,
};

/// The most characters of a text that are shown.
const LONGEST: usize = 300;

/// Shows a notification without buttons. `icon` is the name of an icon in the desktop's icon theme. An
/// `urgent` one stays until the user closes it.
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

/// Shows a notification with buttons, and waits for the user. Each button has a name and the text on it.
/// Returns the name of the one that was pressed, or `None` if the notification was closed. Don't call it on
/// the pill's main thread.
pub fn ask(icon: &str, title: &str, text: &str, buttons: &[(&str, String)]) -> Option<String> {
    let mut command = command(icon);
    buttons.iter().for_each(|(name, says)| _ = command.args(["-A", &format!("{name}={says}")]));
    let done = command.args(["--", title, &plain(text)]).output();
    let done = done.inspect_err(|e| eprintln!("no notification: {e}")).ok()?;
    let used = String::from_utf8_lossy(&done.stdout).trim().to_owned();
    Some(used).filter(|used| !used.is_empty())
}

/// Returns the command that shows a notification, without its title and text.
pub fn command(icon: &str) -> Command {
    let mut command = Command::new("notify-send");
    command.args(["-a", "ostrobar", "-i", icon]).stdin(Stdio::null());
    command
}

/// Escapes a text for a notification. The text may come from somewhere else, and would otherwise be read as
/// markup.
pub fn plain(text: &str) -> String {
    let text: String = text.chars().take(LONGEST).collect();
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}
