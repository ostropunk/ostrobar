//! Shows notifications.

use std::{
    process::{Command, Stdio},
    thread,
};

/// The most characters of a text that are shown.
const MAX_TEXT_CHARACTERS: usize = 300;

/// Shows a notification without buttons. `icon` is the name of an icon in the desktop's icon theme. An
/// urgent one stays until the user closes it.
pub fn show(icon: &str, is_urgent: bool, title: &str, text: &str) {
    let mut command = command(icon);
    if is_urgent {
        command.args(["-u", "critical"]);
    }
    command.args(["--", title, &escape_and_shorten(text)]).stdout(Stdio::null());
    thread::spawn(move || {
        if let Err(e) = command.status() {
            eprintln!("no notification: {e}");
        }
    });
}

/// Shows a notification with buttons, and waits for the user. Each button has a name and the text on it.
/// Returns the name of the one that was pressed, or `None` if the notification was closed. Don't call it on
/// the pill's main thread.
pub fn show_with_buttons(icon: &str, title: &str, text: &str, buttons: &[(&str, String)]) -> Option<String> {
    let mut command = command(icon);
    buttons.iter().for_each(|(name, label)| _ = command.args(["-A", &format!("{name}={label}")]));
    let result = command.args(["--", title, &escape_and_shorten(text)]).output();
    let finished = result.inspect_err(|e| eprintln!("no notification: {e}")).ok()?;
    let button_name = String::from_utf8_lossy(&finished.stdout).trim().to_owned();
    Some(button_name).filter(|name| !name.is_empty())
}

/// Returns the command that shows a notification, without its title and text.
pub fn command(icon: &str) -> Command {
    let mut command = Command::new("notify-send");
    command.args(["-a", "ostrobar", "-i", icon]).stdin(Stdio::null());
    command
}

/// Escapes a text for a notification. The text may come from somewhere else, and would otherwise be read as
/// markup.
pub fn escape_and_shorten(text: &str) -> String {
    let text: String = text.chars().take(MAX_TEXT_CHARACTERS).collect();
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}
