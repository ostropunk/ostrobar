//! What happens when the time is up: a sound plays, and a notification appears that the user can answer.
//! Music that is playing is paused until then.

use ostrobar_pill::{Waker, notice};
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
const SOUND: &str = "trap 'kill $p 2>/dev/null; exit 0' TERM
    for i in $(seq 40); do
        pw-play /usr/share/sounds/freedesktop/stereo/alarm-clock-elapsed.oga & p=$!
        wait $p || sleep 1.5
    done";

/// How the user answers something that rings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// Starts the timer again, or snoozes the alarm.
    Again,
    Stop,
}

/// The texts of a notification, and of its two buttons.
pub struct Says {
    pub title: String,
    pub text: String,
    pub again: String,
    pub stop: String,
}

/// Where the answer from a notification is sent, and what wakes the pill to read it.
pub type To = (Sender<Answer>, Waker);

pub struct Ring {
    pub until: i64,
    sound: Option<Child>,
    /// Pauses the music on a thread, which returns the players that were playing.
    music: Option<JoinHandle<Vec<String>>>,
    notices: Vec<Notice>,
}

impl Ring {
    /// Starts the sound, pauses the music and shows a notification. `until` is when the ringing ends if
    /// nobody answers.
    pub fn start(until: i64, says: &Says, to: Option<To>) -> Self {
        let music = Some(thread::spawn(silence));
        Self { until, sound: sound(), music, notices: vec![Notice::show(says, to)] }
    }

    /// Adds something else that rings before the first has been answered. One answer is then for both.
    pub fn also(&mut self, until: i64, says: &Says, to: Option<To>) {
        self.until = until;
        self.notices.push(Notice::show(says, to));
    }

    /// Stops the sound but leaves the notification. The music stays paused.
    pub fn leave(mut self) {
        for notice in &self.notices {
            notice.0.lock().unwrap_or_else(PoisonError::into_inner).id = None;
        }
        self.music = None;
    }

    /// The user has answered, so the music goes on.
    pub fn answered(mut self) {
        if let Some(music) = self.music.take() {
            thread::spawn(move || {
                for player in music.join().unwrap_or_default() {
                    player_call(&player, "Play");
                }
            });
        }
    }
}

impl Drop for Ring {
    fn drop(&mut self) {
        let Some(mut sound) = self.sound.take() else { return };
        if let Some(pid) = i32::try_from(sound.id()).ok().and_then(Pid::from_raw) {
            // The sound may already have ended, so an error is fine.
            let _ = kill_process(pid, Signal::TERM);
        }
        let _ = sound.wait();
    }
}

fn sound() -> Option<Child> {
    let mut command = Command::new("sh");
    command.args(["-c", SOUND]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    command.spawn().map_err(|e| eprintln!("the sound can't be played: {e}")).ok()
}

const ICON: &str = "alarm-symbolic";

/// Shows a notification without buttons.
pub fn tell(title: &str, text: &str) {
    notice::show(ICON, false, title, text);
}

/// A notification with buttons. It is removed when this is dropped.
struct Notice(Arc<Mutex<Shown>>);

#[derive(Default)]
struct Shown {
    id: Option<u32>,
    over: bool,
}

impl Notice {
    /// `to` is `None` when there is nobody to receive an answer.
    fn show(says: &Says, to: Option<To>) -> Self {
        let shown = Arc::new(Mutex::new(Shown::default()));
        let mut command = notice::command(ICON);
        command.args(["-u", "critical", "-p"]);
        if to.is_some() {
            command.args(["-A", &format!("again={}", says.again), "-A", &format!("stop={}", says.stop)]);
        }
        command.args(["--", &says.title, &notice::escape(&says.text)]).stdout(Stdio::piped());
        let own = shown.clone();
        // It waits for the answer, so it needs a thread of its own.
        thread::spawn(move || follow(command, &own, to));
        Self(shown)
    }
}

impl Drop for Notice {
    fn drop(&mut self) {
        let mut shown = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        shown.over = true;
        if let Some(id) = shown.id.take() {
            thread::spawn(move || close(id));
        }
    }
}

fn follow(mut command: Command, shown: &Mutex<Shown>, to: Option<To>) {
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(e) => return eprintln!("no notification: {e}"),
    };
    let mut answer = None;
    for line in
        child.stdout.take().into_iter().flat_map(|out| BufReader::new(out).lines()).map_while(Result::ok)
    {
        match line.trim() {
            "again" => answer = Some(Answer::Again),
            "stop" => answer = Some(Answer::Stop),
            line => {
                let Ok(id) = line.parse() else { continue };
                let mut shown = shown.lock().unwrap_or_else(PoisonError::into_inner);
                if shown.over {
                    // The ringing was answered before the notification appeared.
                    thread::spawn(move || close(id));
                } else {
                    shown.id = Some(id);
                }
            }
        }
    }
    let _ = child.wait();
    let mut shown = shown.lock().unwrap_or_else(PoisonError::into_inner);
    // Closing the notification counts as Stop. If it never appeared, or was closed by the pill, there is no
    // answer.
    let was = shown.id.take().is_some() && !shown.over;
    if let Some((to, waker)) = to.filter(|_| was) {
        let _ = to.send(answer.unwrap_or(Answer::Stop));
        waker.wake();
    }
}

fn close(id: u32) {
    let name = "org.freedesktop.Notifications";
    let object = "/org/freedesktop/Notifications";
    let mut command = Command::new("busctl");
    command.args(["--user", "--timeout=2", "--quiet", "call", name, object, name, "CloseNotification", "u"]);
    let _ = command.arg(id.to_string()).stdin(Stdio::null()).stdout(Stdio::null()).status();
}

/// Pauses everything that is playing, and returns the players that were paused.
fn silence() -> Vec<String> {
    let names = bus(&["call", "org.freedesktop.DBus", "/", "org.freedesktop.DBus", "ListNames"]);
    let names = names.and_then(|n| serde_json::from_value::<[Vec<String>; 1]>(n).ok()).unwrap_or_default();
    let [mut playing] = names;
    // playerctld only repeats what another player says, so it is skipped.
    playing.retain(|n| n.starts_with(PLAYER) && !n.ends_with(".playerctld"));
    playing.retain(|name| {
        let now = bus(&["get-property", name, OBJECT, INTERFACE, "PlaybackStatus"]);
        now.is_some_and(|now| now == "Playing") && player_call(name, "Pause")
    });
    playing
}

const PLAYER: &str = "org.mpris.MediaPlayer2.";
const OBJECT: &str = "/org/mpris/MediaPlayer2";
const INTERFACE: &str = "org.mpris.MediaPlayer2.Player";

fn player_call(player: &str, what: &str) -> bool {
    let mut command = Command::new("busctl");
    command.args(["--user", "--timeout=2", "--quiet", "call", player, OBJECT, INTERFACE, what]);
    command.stdin(Stdio::null()).stdout(Stdio::null()).status().is_ok_and(|status| status.success())
}

/// Calls the session bus, and returns the data of its answer. Returns `None` if it doesn't answer.
fn bus(args: &[&str]) -> Option<Json> {
    let mut command = Command::new("busctl");
    command.args(["--user", "--timeout=2", "--json=short"]).args(args).stdin(Stdio::null());
    let out = command.output().map_err(|e| eprintln!("busctl can't be started: {e}")).ok()?;
    serde_json::from_slice::<Json>(&out.stdout).ok()?.get_mut("data").map(Json::take)
}
