//! What happens when the time is up: a sound plays, and a notification appears that the user can answer.
//! Music that is playing is paused until then.

use ostrobar_pill::{Waker, notification};
use rustix::process::{Pid, Signal, kill_process};
use serde_json::Value as Json;
use std::{
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, PoisonError, mpsc::Sender},
    thread::{self, JoinHandle},
};

/// The script that plays the sound. `pw-play` runs in the background, so that stopping the script can stop
/// the sound too.
const SOUND_SCRIPT: &str = "trap 'kill $p 2>/dev/null; exit 0' TERM
    for i in $(seq 40); do
        pw-play /usr/share/sounds/freedesktop/stereo/alarm-clock-elapsed.oga & p=$!
        wait $p || sleep 1.5
    done";

/// How the user answers something that rings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// Starts the timer again, or snoozes the alarm.
    RestartOrSnooze,
    Stop,
}

/// The texts of a notification, and of its two buttons.
pub struct NotificationTexts {
    pub title: String,
    pub text: String,
    pub again_button: String,
    pub stop_button: String,
}

/// Where the answer from a notification is sent, and what wakes the pill to read it.
pub type AnswerSender = (Sender<Answer>, Waker);

pub struct Ring {
    pub ends_at: i64,
    sound_process: Option<Child>,
    /// Pauses the music on a thread, which returns the players that were playing.
    paused_players: Option<JoinHandle<Vec<String>>>,
    notifications: Vec<Notification>,
}

impl Ring {
    /// Starts the sound, pauses the music and shows a notification. `ends_at` is when the ringing ends if
    /// nobody answers.
    pub fn start(ends_at: i64, texts: &NotificationTexts, answer_sender: Option<AnswerSender>) -> Self {
        let paused_players = Some(thread::spawn(pause_players));
        Self {
            ends_at,
            sound_process: start_sound(),
            paused_players,
            notifications: vec![Notification::show(texts, answer_sender)],
        }
    }

    /// Adds something else that rings before the first has been answered. One answer is then for both.
    pub fn add_notification(
        &mut self,
        ends_at: i64,
        texts: &NotificationTexts,
        answer_sender: Option<AnswerSender>,
    ) {
        self.ends_at = ends_at;
        self.notifications.push(Notification::show(texts, answer_sender));
    }

    /// Stops the sound but leaves the notification. The music stays paused.
    pub fn stop_sound(mut self) {
        for notification in &self.notifications {
            notification.0.lock().unwrap_or_else(PoisonError::into_inner).id = None;
        }
        self.paused_players = None;
    }

    /// The user has answered, so the music goes on.
    pub fn resume_music(mut self) {
        if let Some(paused_players) = self.paused_players.take() {
            thread::spawn(move || {
                for player in paused_players.join().unwrap_or_default() {
                    call_player(&player, "Play");
                }
            });
        }
    }
}

impl Drop for Ring {
    fn drop(&mut self) {
        let Some(mut sound_process) = self.sound_process.take() else { return };
        if let Some(pid) = i32::try_from(sound_process.id()).ok().and_then(Pid::from_raw) {
            // The sound may already have ended, so an error is fine.
            let _ = kill_process(pid, Signal::TERM);
        }
        let _ = sound_process.wait();
    }
}

fn start_sound() -> Option<Child> {
    let mut command = Command::new("sh");
    command.args(["-c", SOUND_SCRIPT]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    command.spawn().map_err(|e| eprintln!("the sound can't be played: {e}")).ok()
}

const NOTIFICATION_ICON: &str = "alarm-symbolic";

/// Shows a notification without buttons.
pub fn notify(title: &str, text: &str) {
    notification::show(NOTIFICATION_ICON, false, title, text);
}

/// A notification with buttons. It is removed when this is dropped.
struct Notification(Arc<Mutex<NotificationState>>);

#[derive(Default)]
struct NotificationState {
    id: Option<u32>,
    is_closed: bool,
}

impl Notification {
    /// `answer_sender` is `None` when there is nobody to receive an answer.
    fn show(texts: &NotificationTexts, answer_sender: Option<AnswerSender>) -> Self {
        let state = Arc::new(Mutex::new(NotificationState::default()));
        let mut command = notification::command(NOTIFICATION_ICON);
        command.args(["-u", "critical", "-p"]);
        if answer_sender.is_some() {
            command.args([
                "-A",
                &format!("again={}", texts.again_button),
                "-A",
                &format!("stop={}", texts.stop_button),
            ]);
        }
        command
            .args(["--", &texts.title, &notification::escape_and_shorten(&texts.text)])
            .stdout(Stdio::piped());
        let state_clone = state.clone();
        // It waits for the answer, so it needs a thread of its own.
        thread::spawn(move || wait_for_answer(command, &state_clone, answer_sender));
        Self(state)
    }
}

impl Drop for Notification {
    fn drop(&mut self) {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        state.is_closed = true;
        if let Some(id) = state.id.take() {
            thread::spawn(move || close_notification(id));
        }
    }
}

fn wait_for_answer(
    mut command: Command,
    state: &Mutex<NotificationState>,
    answer_sender: Option<AnswerSender>,
) {
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(e) => return eprintln!("no notification: {e}"),
    };
    let mut answer = None;
    for line in child
        .stdout
        .take()
        .into_iter()
        .flat_map(|stdout| BufReader::new(stdout).lines())
        .map_while(Result::ok)
    {
        match line.trim() {
            "again" => answer = Some(Answer::RestartOrSnooze),
            "stop" => answer = Some(Answer::Stop),
            line => {
                let Ok(id) = line.parse() else { continue };
                let mut notification_state = state.lock().unwrap_or_else(PoisonError::into_inner);
                if notification_state.is_closed {
                    // The ringing was answered before the notification appeared.
                    thread::spawn(move || close_notification(id));
                } else {
                    notification_state.id = Some(id);
                }
            }
        }
    }
    let _ = child.wait();
    let mut notification_state = state.lock().unwrap_or_else(PoisonError::into_inner);
    // Closing the notification counts as Stop. If it never appeared, or was closed by the pill, there is no
    // answer.
    let was_closed_by_user = notification_state.id.take().is_some() && !notification_state.is_closed;
    if let Some((sender, waker)) = answer_sender.filter(|_| was_closed_by_user) {
        let _ = sender.send(answer.unwrap_or(Answer::Stop));
        waker.wake();
    }
}

fn close_notification(id: u32) {
    let service = "org.freedesktop.Notifications";
    let object_path = "/org/freedesktop/Notifications";
    let id = id.to_string();
    let args = ["call", service, object_path, service, "CloseNotification", "u", &id];
    if let Err(e) = change_on_bus(&args) {
        eprintln!("the notification can't be removed: {e}");
    }
}

/// Pauses everything that is playing, and returns the players that were paused.
fn pause_players() -> Vec<String> {
    let reply = call_bus(&["call", "org.freedesktop.DBus", "/", "org.freedesktop.DBus", "ListNames"]);
    let names =
        reply.and_then(|data| serde_json::from_value::<[Vec<String>; 1]>(data).ok()).unwrap_or_default();
    let [mut players] = names;
    // playerctld only repeats what another player says, so it is skipped.
    players.retain(|name| name.starts_with(PLAYER_PREFIX) && !name.ends_with(".playerctld"));
    players.retain(|name| {
        let status =
            call_bus(&["get-property", name, PLAYER_OBJECT_PATH, PLAYER_INTERFACE, "PlaybackStatus"]);
        status.is_some_and(|status| status == "Playing") && call_player(name, "Pause")
    });
    players
}

const PLAYER_PREFIX: &str = "org.mpris.MediaPlayer2.";
const PLAYER_OBJECT_PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER_INTERFACE: &str = "org.mpris.MediaPlayer2.Player";

fn call_player(player: &str, method: &str) -> bool {
    let result = change_on_bus(&["call", player, PLAYER_OBJECT_PATH, PLAYER_INTERFACE, method]);
    result.inspect_err(|e| eprintln!("{player}: {method}: {e}")).is_ok()
}

/// Calls the session bus when there is no answer to read. The error is what `busctl` says, which doesn't tell
/// what was called, so the caller has to add that.
fn change_on_bus(args: &[&str]) -> Result<(), String> {
    let mut command = Command::new("busctl");
    command.args(["--user", "--timeout=2", "--quiet"]).args(args).stdin(Stdio::null());
    let output = command.output().map_err(|e| format!("busctl: {e}"))?;
    if output.status.success() {
        return Ok(());
    }
    let message = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    Err(if message.is_empty() { format!("busctl: {}", output.status) } else { message })
}

/// Calls the session bus, and returns the data of its answer. Returns `None` if it doesn't answer.
fn call_bus(args: &[&str]) -> Option<Json> {
    let mut command = Command::new("busctl");
    command.args(["--user", "--timeout=2", "--json=short"]).args(args).stdin(Stdio::null());
    let output = command.output().map_err(|e| eprintln!("busctl can't be started: {e}")).ok()?;
    serde_json::from_slice::<Json>(&output.stdout).ok()?.get_mut("data").map(Json::take)
}
