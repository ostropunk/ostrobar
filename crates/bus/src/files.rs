//! Lets the user choose files in the desktop's own dialog.

use crate::session::{RemoteObject, session_bus};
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

const PORTAL_SERVICE: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
/// How long to wait for the user, who may be interrupted while choosing.
const CHOOSING_TIME_LIMIT: Duration = Duration::from_secs(3600);
/// How many times the dialog has been opened.
static DIALOG_COUNT: AtomicU32 = AtomicU32::new(0);
/// The portal's codes for how the dialog ended.
const RESPONSE_CHOSEN: u32 = 0;
const RESPONSE_CANCELLED: u32 = 1;

/// Lets the user choose one or more files. Returns an empty list if the user cancels. This waits for the
/// user, so don't call it on the pill's main thread.
pub fn choose(title: &str) -> Vec<PathBuf> {
    let chosen = choose_with_portal(title).or_else(|e| {
        eprintln!("the portal's file chooser: {e}");
        choose_with_zenity(title)
    });
    let chosen = chosen.unwrap_or_else(|e| {
        eprintln!("no file chooser: {e}");
        Vec::new()
    });
    chosen.into_iter().filter(|path| path.is_file()).collect()
}

/// The argument that starts a program only to choose files for another process. It is needed when the portal
/// refuses to serve that process itself.
const CHOOSE_FILES_OPTION: &str = "--choose-files";

/// Lets the user choose files like [`choose`], but in a second process of the same program. This is for a
/// program whose memory is private, because the portal doesn't accept it. The program's `main` has to begin
/// with [`run_if_file_chooser`].
pub fn choose_in_own_process(title: &str) -> Vec<PathBuf> {
    let result = std::env::current_exe().and_then(|program| {
        Command::new(program).args([CHOOSE_FILES_OPTION, title]).stderr(Stdio::inherit()).output()
    });
    match result {
        // The paths are separated by a zero byte, which is the only character that a path can't contain.
        Ok(output) => {
            let paths = output.stdout.split(|byte| *byte == 0).filter(|path| !path.is_empty());
            paths.map(|path| OsStr::from_bytes(path).into()).collect()
        }
        Err(e) => {
            eprintln!("no file chooser: {e}");
            Vec::new()
        }
    }
}

/// If the program was started only to choose files, does that and returns true. The program should then end.
pub fn run_if_file_chooser() -> bool {
    let mut arguments = std::env::args().skip(1);
    if arguments.next().as_deref() != Some(CHOOSE_FILES_OPTION) {
        return false;
    }
    let mut output = std::io::stdout().lock();
    for path in choose(&arguments.next().unwrap_or_default()) {
        let result = output.write_all(path.as_os_str().as_bytes()).and_then(|()| output.write_all(&[0]));
        if let Err(e) = result {
            eprintln!("the chosen files can't be told: {e}");
            break;
        }
    }
    true
}

/// Returns a path as a link, such as "file:///a%20b.png".
pub fn file_uri(path: &Path) -> String {
    gio::File::for_path(path).uri().into()
}

fn choose_with_portal(title: &str) -> Result<Vec<PathBuf>, String> {
    // The connection has to be kept until the answer comes. The answer is sent to the name of this
    // connection, and a new connection would have another name.
    let bus = session_bus()?;
    let bus_name = bus.unique_name().ok_or("no name on the bus")?;
    // The token is new each time, because an earlier dialog may still be open.
    let request_token =
        format!("ostrobar{}_{}", std::process::id(), DIALOG_COUNT.fetch_add(1, Ordering::Relaxed));
    // The portal answers with a signal from an object that it creates for this request. The path of that
    // object is known in advance, so the signal can be listened for from the start.
    let sender_part = bus_name.trim_start_matches(':').replace('.', "_");
    let request_path = format!("{PORTAL_PATH}/request/{sender_part}/{request_token}");
    let options = VariantDict::new(None);
    options.insert("handle_token", &request_token);
    options.insert("multiple", true);
    options.insert("modal", true);
    // The dialog gets no parent window, because a layer surface can't be one.
    let parameters = Variant::tuple_from_iter(["".to_variant(), title.to_variant(), options.end()]);
    let mut answer = None;
    wait_for_answer(&request_path, &parameters, |signal_parameters| {
        answer = Some(signal_parameters.clone())
    })?;
    let answer = answer.ok_or("no answer")?;
    let part = |i| answer.try_child_value(i);
    match part(0).and_then(|code| code.get::<u32>()) {
        Some(RESPONSE_CHOSEN) => {
            let uris = part(1).and_then(|results| {
                VariantDict::new(Some(&results)).lookup::<Vec<String>>("uris").ok().flatten()
            });
            Ok(uris.unwrap_or_default().iter().filter_map(|uri| gio::File::for_uri(uri).path()).collect())
        }
        Some(RESPONSE_CANCELLED) => Ok(Vec::new()),
        _ => Err("it failed".into()),
    }
}

fn wait_for_answer(
    request_path: &str,
    parameters: &Variant,
    mut on_answer: impl FnMut(&Variant),
) -> Result<(), String> {
    let chooser_object = RemoteObject {
        service: PORTAL_SERVICE,
        path: PORTAL_PATH,
        interface: "org.freedesktop.portal.FileChooser",
    };
    let request_object = RemoteObject {
        service: PORTAL_SERVICE,
        path: request_path,
        interface: "org.freedesktop.portal.Request",
    };
    let handle_signal = |signal_name: &str, answer: &Variant| {
        (signal_name == "Response").then(|| {
            on_answer(answer);
            Duration::ZERO
        })
    };
    request_object
        .listen_while(
            |bus| chooser_object.call_on(bus, "OpenFile", Some(parameters)),
            CHOOSING_TIME_LIMIT,
            handle_signal,
        )
        .map(|_| ())
}

fn choose_with_zenity(title: &str) -> Result<Vec<PathBuf>, String> {
    let arguments = ["--file-selection", "--multiple", "--separator=\n", "--title", title];
    let output = Command::new("zenity").args(arguments).output().map_err(|e| format!("zenity: {e}"))?;
    Ok(String::from_utf8_lossy(&output.stdout).lines().map(PathBuf::from).collect())
}
