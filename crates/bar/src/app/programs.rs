//! The bar's own programs, asked something.

use super::App;
use gtk::{gio, glib};
use gtk4 as gtk;
use serde_json::{Value as Json, json};
use std::{ffi::OsString, path::Path, rc::Rc};

impl App {
    /// What's set up of what the set-up can do by itself, and how that's started, for who manages the bar.
    pub(super) fn tell_set_up(self: &Rc<Self>, answer: impl FnOnce(Result<Json, String>) + 'static) {
        let programs = self.setup.borrow().folders.programs.clone();
        glib::spawn_future_local(async move {
            let said = run(&[programs.join("ostrobar-setup").into(), "--status".into()], None).await;
            answer(said.and_then(|said| {
                let mut its: Json = serde_json::from_str(&said).map_err(|e| e.to_string())?;
                its["command"] = json!([programs.join("ostrobar-rs"), "setup"]);
                Ok(its)
            }));
        });
    }
}

/// What one of the bar's programs answers; what went wrong in it is in the log.
pub(super) async fn run(command: &[OsString], input: Option<String>) -> Result<String, String> {
    let command: Vec<_> = command.iter().map(OsString::as_os_str).collect();
    let mut flags = gio::SubprocessFlags::STDOUT_PIPE | gio::SubprocessFlags::STDERR_PIPE;
    flags.set(gio::SubprocessFlags::STDIN_PIPE, input.is_some());
    let said = match gio::Subprocess::newv(&command, flags) {
        Ok(program) => program.communicate_utf8_future(input).await,
        Err(e) => Err(e),
    };
    let (done, wrong) = said.map_err(|e| e.message().to_owned())?;
    let name = Path::new(command[0]).file_name().unwrap_or_default().display();
    wrong.iter().flat_map(|all| all.lines()).for_each(|line| log::warn!("{name}: {line}"));
    Ok(done.map(Into::into).unwrap_or_default())
}
