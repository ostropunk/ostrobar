//! "Where should this go?": one question at a time, in one notification. A newer one takes its place.

use gtk::glib;
use gtk4 as gtk;
use ostrobar_core::language::Language;
use ostrobar_protocol::message::{Parcel, Receiver};
use std::{
    cell::RefCell,
    io::Read,
    process::{Child, Command, Stdio},
    rc::Rc,
};

/// The most that can be chosen from.
const CHOICES: usize = 6;

#[derive(Default)]
pub struct Asking(Rc<RefCell<Option<Child>>>);

impl Asking {
    /// `chosen` gets the receiver's id, if one's chosen.
    pub fn ask(
        &self,
        parcel: &Parcel,
        who: &[Receiver],
        words: &Language,
        chosen: impl FnOnce(String) + 'static,
    ) {
        self.stop();
        let mut command = notification("document-send");
        for receiver in who.iter().take(CHOICES) {
            command.args(["-A", &format!("{}={}", receiver.id, receiver.label)]);
        }
        let body =
            [parcel.label.as_str(), &parcel.data].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>();
        command.args(["--", &words.t("where_should_this_go", &[]), &plain(&body.join("\n"))]);
        let child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
        let mut child = match child {
            Ok(child) => child,
            Err(e) => return log::warn!("notify-send can't be started: {e}"),
        };
        let Some(mut out) = child.stdout.take() else { return };
        self.0.replace(Some(child));
        let (tell, told) = async_channel::bounded(1);
        let thread = std::thread::Builder::new().name("ask".into()).spawn(move || {
            let mut answer = String::new();
            _ = out.by_ref().take(4096).read_to_string(&mut answer);
            _ = tell.send_blocking(answer.trim().to_owned());
        });
        if let Err(e) = thread {
            return log::warn!("can't wait for an answer: {e}");
        }
        let ids: Vec<_> = who.iter().map(|r| r.id.clone()).collect();
        glib::spawn_future_local(async move {
            if let Ok(id) = told.recv().await
                && ids.contains(&id)
            {
                chosen(id);
            }
        });
    }

    fn stop(&self) {
        if let Some(mut child) = self.0.take() {
            _ = child.kill();
            _ = child.wait();
        }
    }
}

impl Drop for Asking {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The bar's own, to be given its text.
pub fn notification(icon: &str) -> Command {
    let mut command = Command::new("notify-send");
    command.args(["-a", "ostrobar", "-i", icon]);
    command
}

/// Text for a notification: a tag in a name mustn't become a link or a picture there. And not too long.
pub fn plain(text: &str) -> String {
    let mut cut: String = text.chars().take(300).collect();
    if cut.len() < text.len() {
        cut.push('…');
    }
    cut.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}
