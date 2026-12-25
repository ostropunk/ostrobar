//! Runs the bar's own helper programs and reads their answers.

use super::App;
use gtk::{gio, glib};
use gtk4 as gtk;
use serde_json::{Value as Json, json};
use std::{ffi::OsString, path::Path, rc::Rc};

impl App {
    /// Tells a pill that manages the bar what has been set up, of the things that the set-up program can do
    /// by itself, and the command that starts that program.
    pub(super) fn send_setup_status(self: &Rc<Self>, answer: impl FnOnce(Result<Json, String>) + 'static) {
        let programs = self.loaded_settings.borrow().folders.programs.clone();
        glib::spawn_future_local(async move {
            let output =
                run_program(&[programs.join("ostrobar-setup").into(), "--status".into()], None).await;
            answer(output.and_then(|output| {
                let mut status: Json = serde_json::from_str(&output).map_err(|e| e.to_string())?;
                status["command"] = json!([programs.join("ostrobar"), "setup"]);
                Ok(status)
            }));
        });
    }
}

/// Runs one of the bar's programs and returns what it prints. What it writes on stderr goes to the log.
pub(super) async fn run_program(command: &[OsString], input: Option<String>) -> Result<String, String> {
    let command: Vec<_> = command.iter().map(OsString::as_os_str).collect();
    let mut flags = gio::SubprocessFlags::STDOUT_PIPE | gio::SubprocessFlags::STDERR_PIPE;
    flags.set(gio::SubprocessFlags::STDIN_PIPE, input.is_some());
    let result = match gio::Subprocess::newv(&command, flags) {
        Ok(program) => program.communicate_utf8_future(input).await,
        Err(e) => Err(e),
    };
    let (output, errors) = result.map_err(|e| e.message().to_owned())?;
    let name = Path::new(command[0]).file_name().unwrap_or_default().display();
    errors.iter().flat_map(|text| text.lines()).for_each(|line| log::warn!("{name}: {line}"));
    Ok(output.map(Into::into).unwrap_or_default())
}
