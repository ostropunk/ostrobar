//! Asks the user "Where should this go?" in a notification. There is only one question at a time: a newer one
//! replaces it.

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

/// The most receivers that the user can choose from.
const MAX_RECEIVERS: usize = 6;

#[derive(Default)]
pub struct ReceiverQuestion(Rc<RefCell<Option<Child>>>);

impl ReceiverQuestion {
    /// Asks where a parcel should go. `on_chosen` gets the receiver's id if the user chooses one.
    pub fn ask(
        &self,
        parcel: &Parcel,
        receivers: &[Receiver],
        language: &Language,
        on_chosen: impl FnOnce(String) + 'static,
    ) {
        self.stop();
        let mut command = notification_command("document-send");
        for receiver in receivers.iter().take(MAX_RECEIVERS) {
            command.args(["-A", &format!("{}={}", receiver.id, receiver.label)]);
        }
        let body =
            [parcel.label.as_str(), &parcel.data].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>();
        command.args(["--", &language.t("where_should_this_go", &[]), &escape_text(&body.join("\n"))]);
        let child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
        let mut child = match child {
            Ok(child) => child,
            Err(e) => return log::warn!("notify-send can't be started: {e}"),
        };
        let Some(mut stdout) = child.stdout.take() else { return };
        self.0.replace(Some(child));
        let (answer_sender, answer_receiver) = async_channel::bounded(1);
        let thread = std::thread::Builder::new().name("ask".into()).spawn(move || {
            let mut answer = String::new();
            _ = stdout.by_ref().take(4096).read_to_string(&mut answer);
            _ = answer_sender.send_blocking(answer.trim().to_owned());
        });
        if let Err(e) = thread {
            return log::warn!("can't wait for an answer: {e}");
        }
        let ids: Vec<_> = receivers.iter().map(|r| r.id.clone()).collect();
        let (current_child, process_id) = (self.0.clone(), self.0.borrow().as_ref().map(Child::id));
        glib::spawn_future_local(async move {
            let answer = answer_receiver.recv().await;
            // Its output has ended, so the program has too, or does so at once.
            if let Some(mut child) =
                current_child.borrow_mut().take_if(|child| Some(child.id()) == process_id)
            {
                _ = child.wait();
            }
            if let Ok(id) = answer
                && ids.contains(&id)
            {
                on_chosen(id);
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

impl Drop for ReceiverQuestion {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Returns the command for one of the bar's own notifications. The caller adds the text.
pub fn notification_command(icon: &str) -> Command {
    let mut command = Command::new("notify-send");
    command.args(["-a", "ostrobar", "-i", icon]);
    command
}

/// Makes a text safe for a notification. A tag in a name must not become a link or a picture there, and a
/// long text is cut.
pub fn escape_text(text: &str) -> String {
    let mut short_text: String = text.chars().take(300).collect();
    if short_text.len() < text.len() {
        short_text.push('…');
    }
    short_text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}
