//! The window a notification came from: gone to, or answered in.

use crate::note::Note;
use ostrobar_pill::compositor::{self, Command, Compositor, Window};
use std::{
    io::{self, Write},
    process::{self, Stdio},
    thread,
    time::Duration,
};

/// Its app opens the conversation in this time, and takes the keyboard, the paste and Enter (ms).
const OPENS: u64 = 600;
const COMES: u64 = 250;
const COPIED: u64 = 100;
const PASTED: u64 = 150;
const SENT: u64 = 300;
/// What a password manager marks what it copies with.
const SECRET: &str = "x-kde-passwordManagerHint";

/// Goes to it, if there is one.
pub fn focus(note: &Note) {
    let (app, processes) = (note.app_id(), note.live.processes.clone());
    thread::spawn(move || {
        let Some(compositor) = compositor::current() else { return };
        let done = compositor.state().and_then(|state| match find(&state.windows, &app, &processes) {
            Some(window) => compositor.send(Command::FocusWindow(&window.id)),
            None => Ok(()),
        });
        done.unwrap_or_else(|e| eprintln!("the window isn't gone to: {e}"));
    });
}

/// Pastes a text into its conversation and sends it, then puts the keyboard, the special workspace and the clipboard back
/// as they were.
pub fn paste(note: &Note, text: String) {
    let (app, processes) = (note.app_id(), note.live.processes.clone());
    thread::spawn(move || {
        let Some(compositor) = compositor::current() else { return };
        if let Err(e) = answer(compositor.as_ref(), &app, &processes, &text) {
            eprintln!("the answer isn't sent: {e}");
        }
    });
}

/// By its process or one of that one's parents, else by its app.
fn find<'a>(windows: &'a [Window], app: &str, processes: &[u32]) -> Option<&'a Window> {
    let by_process = processes.iter().find_map(|id| windows.iter().find(|w| w.process == *id));
    by_process.or_else(|| {
        windows.iter().find(|window| {
            let its = window.app.to_lowercase();
            !its.is_empty()
                && !app.is_empty()
                && (its == app
                    || app.ends_with(&format!(".{its}"))
                    || its.ends_with(&format!(".{app}"))
                    || app.starts_with(&format!("{its}-")))
        })
    })
}

fn answer(compositor: &dyn Compositor, app: &str, processes: &[u32], text: &str) -> io::Result<()> {
    let wait = |ms| thread::sleep(Duration::from_millis(ms));
    let before = compositor.state()?;
    let window = find(&before.windows, app, processes);
    let window = window.ok_or_else(|| io::Error::other(format!("{app} has no window")))?;
    let clipboard = clipboard();
    wait(OPENS);
    compositor.send(Command::FocusWindow(&window.id))?;
    wait(COMES);
    // (not on a command line, which anyone on the computer can read; and no clipboard history keeps it)
    copy(&["--sensitive"], text.as_bytes())?;
    wait(COPIED);
    let mut done = compositor.send(Command::Press(&window.id, "CTRL", "V"));
    wait(PASTED);
    done = done.and_then(|()| compositor.send(Command::Press(&window.id, "", "Return")));
    wait(SENT);
    let shown = before.screens.iter().any(|s| s.special.as_ref() == Some(&window.workspace));
    let special = before.workspaces.iter().find(|w| w.special && w.id == window.workspace && !shown);
    if let Some(special) = special {
        compositor.send(Command::ShowWorkspace(special))?;
    }
    if let Some(active) = before.active.as_ref().filter(|id| **id != window.id) {
        compositor.send(Command::FocusWindow(active))?;
    }
    match clipboard {
        Some((kind, data, secret)) => {
            let mut args = vec!["--type", &kind];
            args.extend(secret.then_some("--sensitive"));
            copy(&args, &data)?;
        }
        None => copy(&["--clear"], &[])?,
    }
    done
}

/// What's on it: its type, its bytes and whether it's a secret. One type is kept, the one that says most: a picture, else
/// files, else text.
fn clipboard() -> Option<(String, Vec<u8>, bool)> {
    let paste = |args: &[&str]| {
        // (the program it was copied in may not answer)
        let out = process::Command::new("timeout")
            .args(["2", "wl-paste"])
            .args(args)
            .stderr(Stdio::null())
            .output();
        out.ok().filter(|out| out.status.success()).map(|out| out.stdout)
    };
    let types = String::from_utf8(paste(&["--list-types"])?).ok()?;
    let types: Vec<&str> = types.lines().collect();
    let first = |wanted: &[&str]| types.iter().find(|kind| wanted.iter().any(|w| kind.starts_with(w)));
    let kind = first(&["image/"])
        .or_else(|| first(&["text/uri-list"]))
        .or_else(|| first(&["text/plain", "UTF8_STRING"]))
        .or(types.first())?;
    let data = paste(&["--no-newline", "--type", kind]).filter(|data| !data.is_empty())?;
    Some(((*kind).into(), data, types.contains(&SECRET)))
}

fn copy(args: &[&str], data: &[u8]) -> io::Result<()> {
    let mut command = process::Command::new("wl-copy");
    // (it stays, to give what was copied, and would hold on to the pill's own output)
    command.args(args).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut child = command.spawn()?;
    if let Some(mut to) = child.stdin.take() {
        to.write_all(data)?;
    }
    child.wait().map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whose_window() {
        let window = |id: &str, app: &str, process| Window {
            id: id.into(),
            app: app.into(),
            process,
            ..Window::default()
        };
        let all = [window("a", "kitty", 5), window("b", "kitty", 7), window("c", "org.kde.kmail", 9)];
        let of = |app: &str, processes: &[u32]| find(&all, app, processes).map(|w| w.id.as_str());
        assert_eq!(
            (of("notify-send", &[70, 7, 5]), of("kmail", &[]), of("", &[])),
            (Some("b"), Some("c"), None)
        );
        assert_eq!((of("kitty", &[1]), of("kitty-open", &[])), (Some("a"), Some("a")));
    }
}
