//! Lets the user choose files in the desktop's own dialog.

use crate::session::{Object, bus};
use gio::{glib, prelude::*};
use glib::{Variant, VariantDict};
use std::{
    ffi::OsStr,
    io::Write,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicU32, Ordering},
    time::Duration,
};

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const DESKTOP: &str = "/org/freedesktop/portal/desktop";
/// How long to wait for the user, who may be interrupted while choosing.
const LONGEST: Duration = Duration::from_secs(3600);
/// How many times the dialog has been opened.
static ASKED: AtomicU32 = AtomicU32::new(0);
/// The portal's codes for how the dialog ended.
const CHOSEN: u32 = 0;
const CANCELLED: u32 = 1;

/// Lets the user choose one or more files. Returns an empty list if the user cancels. This waits for the
/// user, so don't call it on the pill's main thread.
pub fn choose(title: &str) -> Vec<PathBuf> {
    let chosen = by_portal(title).or_else(|e| {
        eprintln!("the portal's file chooser: {e}");
        by_zenity(title)
    });
    let chosen = chosen.unwrap_or_else(|e| {
        eprintln!("no file chooser: {e}");
        Vec::new()
    });
    chosen.into_iter().filter(|path| path.is_file()).collect()
}

/// The argument that starts a program only to choose files for another process. It is needed when the portal
/// refuses to serve that process itself.
const APART: &str = "--choose-files";

/// Lets the user choose files like [`choose`], but in a second process of the same program. This is for a
/// program whose memory is private, because the portal doesn't accept it. The program's `main` has to begin
/// with [`chooses_apart`].
pub fn choose_apart(title: &str) -> Vec<PathBuf> {
    let done = std::env::current_exe()
        .and_then(|this| Command::new(this).args([APART, title]).stderr(Stdio::inherit()).output());
    match done {
        // The paths are separated by a zero byte, which is the only character that a path can't contain.
        Ok(out) => {
            let paths = out.stdout.split(|byte| *byte == 0).filter(|path| !path.is_empty());
            paths.map(|path| OsStr::from_bytes(path).into()).collect()
        }
        Err(e) => {
            eprintln!("no file chooser: {e}");
            Vec::new()
        }
    }
}

/// If the program was started only to choose files, does that and returns true. The program should then end.
pub fn chooses_apart() -> bool {
    let mut words = std::env::args().skip(1);
    if words.next().as_deref() != Some(APART) {
        return false;
    }
    let mut out = std::io::stdout().lock();
    for path in choose(&words.next().unwrap_or_default()) {
        let written = out.write_all(path.as_os_str().as_bytes()).and_then(|()| out.write_all(&[0]));
        if let Err(e) = written {
            eprintln!("the chosen files can't be told: {e}");
            break;
        }
    }
    true
}

/// Returns a path as a link, such as "file:///a%20b.png".
pub fn link(path: &Path) -> String {
    gio::File::for_path(path).uri().into()
}

fn by_portal(title: &str) -> Result<Vec<PathBuf>, String> {
    // The connection has to be kept until the answer comes. The answer is sent to the name of this
    // connection, and a new connection would have another name.
    let bus = bus()?;
    let name = bus.unique_name().ok_or("no name on the bus")?;
    // The token is new each time, because an earlier dialog may still be open.
    let token = format!("ostrobar{}_{}", std::process::id(), ASKED.fetch_add(1, Ordering::Relaxed));
    // The portal answers with a signal from an object that it creates for this request. The path of that
    // object is known in advance, so the signal can be listened for from the start.
    let sender = name.trim_start_matches(':').replace('.', "_");
    let request = format!("{DESKTOP}/request/{sender}/{token}");
    let options = VariantDict::new(None);
    options.insert("handle_token", &token);
    options.insert("multiple", true);
    options.insert("modal", true);
    // The dialog gets no parent window, because a layer surface can't be one.
    let about = Variant::tuple_from_iter(["".to_variant(), title.to_variant(), options.end()]);
    let mut answer = None;
    hear_request(&request, &about, |what| answer = Some(what.clone()))?;
    let answer = answer.ok_or("no answer")?;
    let part = |i| answer.try_child_value(i);
    match part(0).and_then(|code| code.get::<u32>()) {
        Some(CHOSEN) => {
            let uris = part(1)
                .and_then(|all| VariantDict::new(Some(&all)).lookup::<Vec<String>>("uris").ok().flatten());
            Ok(uris.unwrap_or_default().iter().filter_map(|uri| gio::File::for_uri(uri).path()).collect())
        }
        Some(CANCELLED) => Ok(Vec::new()),
        _ => Err("it failed".into()),
    }
}

fn hear_request(request: &str, about: &Variant, mut hear: impl FnMut(&Variant)) -> Result<(), String> {
    let chooser = Object { service: PORTAL, path: DESKTOP, interface: "org.freedesktop.portal.FileChooser" };
    let answers = Object { service: PORTAL, path: request, interface: "org.freedesktop.portal.Request" };
    let end = |name: &str, what: &Variant| {
        (name == "Response").then(|| {
            hear(what);
            Duration::ZERO
        })
    };
    answers.hear_while(|bus| chooser.call_on(bus, "OpenFile", Some(about)), LONGEST, end).map(|_| ())
}

fn by_zenity(title: &str) -> Result<Vec<PathBuf>, String> {
    let how = ["--file-selection", "--multiple", "--separator=\n", "--title", title];
    let out = Command::new("zenity").args(how).output().map_err(|e| format!("zenity: {e}"))?;
    Ok(String::from_utf8_lossy(&out.stdout).lines().map(PathBuf::from).collect())
}
