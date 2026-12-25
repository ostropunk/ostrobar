//! The window that a notification came from. It can get the focus, or have an answer pasted into it.

use crate::notification::Notification;
use ostrobar_pill::{
    clipboard,
    compositor::{self, Command, Compositor, Window},
};
use std::{
    io,
    process::{self, Stdio},
    thread,
    time::Duration,
};

/// How long the app gets to open the conversation, in milliseconds.
const OPENING_TIME_MS: u64 = 600;
/// How long the window gets to take the focus, in milliseconds.
const FOCUS_TIME_MS: u64 = 250;
/// How long to wait after the text was copied, in milliseconds.
const COPYING_TIME_MS: u64 = 100;
/// How long the app gets to paste the text, in milliseconds.
const PASTING_TIME_MS: u64 = 150;
/// How long the app gets to send it before everything is put back, in milliseconds.
const SENDING_TIME_MS: u64 = 300;
/// A password manager adds this type to what it copies, to mark it as secret.
const SECRET_TYPE: &str = "x-kde-passwordManagerHint";

/// Moves the focus to the notification's window, if there is one.
pub fn focus_window(notification: &Notification) {
    let (app, process_ids) = (notification.app_id(), notification.live.process_ids.clone());
    thread::spawn(move || {
        let Some(compositor) = compositor::current() else { return };
        let result =
            compositor.state().and_then(|state| match find_window(&state.windows, &app, &process_ids) {
                Some(window) => compositor.send(Command::FocusWindow(&window.id)),
                None => Ok(()),
            });
        result.unwrap_or_else(|e| eprintln!("the window isn't gone to: {e}"));
    });
}

/// Pastes a text into the app's conversation and sends it. Afterwards, the focus, the special workspace and
/// the clipboard are put back as they were.
pub fn paste_reply(notification: &Notification, text: String) {
    let (app, process_ids) = (notification.app_id(), notification.live.process_ids.clone());
    thread::spawn(move || {
        let Some(compositor) = compositor::current() else { return };
        if let Err(e) = paste_and_send(compositor.as_ref(), &app, &process_ids, &text) {
            eprintln!("the answer isn't sent: {e}");
        }
    });
}

/// Finds the window by the process or one of its parents. If there is none, it is found by the name of the
/// app.
fn find_window<'a>(windows: &'a [Window], app: &str, process_ids: &[u32]) -> Option<&'a Window> {
    let by_process = process_ids.iter().find_map(|id| windows.iter().find(|window| window.process_id == *id));
    by_process.or_else(|| {
        windows.iter().find(|window| {
            let window_app = window.app_id.to_lowercase();
            !window_app.is_empty()
                && !app.is_empty()
                && (window_app == app
                    || app.ends_with(&format!(".{window_app}"))
                    || window_app.ends_with(&format!(".{app}"))
                    || app.starts_with(&format!("{window_app}-")))
        })
    })
}

fn paste_and_send(compositor: &dyn Compositor, app: &str, process_ids: &[u32], text: &str) -> io::Result<()> {
    let wait_ms = |ms| thread::sleep(Duration::from_millis(ms));
    let old_state = compositor.state()?;
    let window = find_window(&old_state.windows, app, process_ids);
    let window = window.ok_or_else(|| io::Error::other(format!("{app} has no window")))?;
    let old_content = clipboard_content();
    wait_ms(OPENING_TIME_MS);
    compositor.send(Command::FocusWindow(&window.id))?;
    wait_ms(FOCUS_TIME_MS);
    // The text isn't put on a command line, because everyone on the computer can read that. `--sensitive`
    // keeps it out of the clipboard's history.
    clipboard::copy(&["--sensitive"], text.as_bytes())?;
    wait_ms(COPYING_TIME_MS);
    let mut result = compositor.send(Command::PressKey { window: &window.id, modifiers: "CTRL", key: "V" });
    wait_ms(PASTING_TIME_MS);
    result = result.and_then(|()| {
        compositor.send(Command::PressKey { window: &window.id, modifiers: "", key: "Return" })
    });
    wait_ms(SENDING_TIME_MS);
    let was_shown = old_state
        .screens
        .iter()
        .any(|screen| screen.special_workspace.as_ref() == Some(&window.workspace_id));
    let special_workspace = old_state
        .workspaces
        .iter()
        .find(|workspace| workspace.is_special && workspace.id == window.workspace_id && !was_shown);
    if let Some(special_workspace) = special_workspace {
        compositor.send(Command::ShowWorkspace(special_workspace))?;
    }
    if let Some(active_window_id) = old_state.active_window_id.as_ref().filter(|id| **id != window.id) {
        compositor.send(Command::FocusWindow(active_window_id))?;
    }
    match old_content {
        Some((content_type, data, is_secret)) => {
            let mut args = vec!["--type", &content_type];
            args.extend(is_secret.then_some("--sensitive"));
            clipboard::copy(&args, &data)?;
        }
        None => clipboard::copy(&["--clear"], &[])?,
    }
    result
}

/// Returns what is on the clipboard: its type, its bytes and whether it is a secret. Only one type can be put
/// back, so the most useful one is chosen: a picture, then files, then text.
fn clipboard_content() -> Option<(String, Vec<u8>, bool)> {
    let run_wl_paste = |args: &[&str]| {
        // The program that the text was copied in may not answer.
        let output = process::Command::new("timeout")
            .args(["2", "wl-paste"])
            .args(args)
            .stderr(Stdio::null())
            .output();
        output.ok().filter(|output| output.status.success()).map(|output| output.stdout)
    };
    let types = String::from_utf8(run_wl_paste(&["--list-types"])?).ok()?;
    let types: Vec<&str> = types.lines().collect();
    let find_type = |prefixes: &[&str]| {
        types.iter().find(|content_type| prefixes.iter().any(|prefix| content_type.starts_with(prefix)))
    };
    let content_type = find_type(&["image/"])
        .or_else(|| find_type(&["text/uri-list"]))
        .or_else(|| find_type(&["text/plain", "UTF8_STRING"]))
        .or(types.first())?;
    let data = run_wl_paste(&["--no-newline", "--type", content_type]).filter(|data| !data.is_empty())?;
    Some(((*content_type).into(), data, types.contains(&SECRET_TYPE)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_notifications_window_is_found() {
        let new_window = |id: &str, app_id: &str, process_id| Window {
            id: id.into(),
            app_id: app_id.into(),
            process_id,
            ..Window::default()
        };
        let windows =
            [new_window("a", "kitty", 5), new_window("b", "kitty", 7), new_window("c", "org.kde.kmail", 9)];
        let find_window_id = |app: &str, process_ids: &[u32]| {
            find_window(&windows, app, process_ids).map(|window| window.id.as_str())
        };
        assert_eq!(
            (
                find_window_id("notify-send", &[70, 7, 5]),
                find_window_id("kmail", &[]),
                find_window_id("", &[])
            ),
            (Some("b"), Some("c"), None)
        );
        assert_eq!(
            (find_window_id("kitty", &[1]), find_window_id("kitty-open", &[])),
            (Some("a"), Some("a"))
        );
    }
}
