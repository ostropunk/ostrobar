//! What happens when time's up: a sound, a notification that can be answered, and what plays falls silent until it is.

use ostrobar_pill::Waker;
use rustix::process::{Pid, Signal, kill_process};
use serde_json::Value as Json;
use std::{
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, PoisonError, mpsc::Sender},
    thread::{self, JoinHandle},
};

/// It rings this long when nobody answers.
pub const PATIENCE: i64 = 60_000;

/// (what plays the clip runs beside the loop, so ending the loop ends the clip too)
const SOUND: &str = "trap 'kill $p 2>/dev/null; exit 0' TERM
    for i in $(seq 40); do
        pw-play /usr/share/sounds/freedesktop/stereo/alarm-clock-elapsed.oga & p=$!
        wait $p || sleep 1.5
    done";

/// How what rings is answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// The timer runs again, an alarm is snoozed.
    Again,
    Stop,
}

/// What's said, and what the two answers are called.
pub struct Says {
    pub title: String,
    pub text: String,
    pub again: String,
    pub stop: String,
}

/// Where an answer in the notification goes.
pub type To = (Sender<Answer>, Waker);

pub struct Ring {
    pub until: i64,
    sound: Option<Child>,
    /// What was playing, once it has been asked.
    music: Option<JoinHandle<Vec<String>>>,
    notices: Vec<Notice>,
}

impl Ring {
    pub fn start(now: i64, says: &Says, to: Option<To>) -> Self {
        let music = Some(thread::spawn(silence));
        Self { until: now + PATIENCE, sound: sound(), music, notices: vec![Notice::show(says, to)] }
    }

    /// Something else rings too, before this is answered: one answer is for both.
    pub fn also(&mut self, now: i64, says: &Says, to: Option<To>) {
        self.until = now + PATIENCE;
        self.notices.push(Notice::show(says, to));
    }

    /// Silent, and its notification stays.
    pub fn leave(mut self) {
        for notice in &self.notices {
            notice.0.lock().unwrap_or_else(PoisonError::into_inner).id = None;
        }
        self.music = None;
    }

    /// Somebody answered: what played goes on.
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
            // (it may have ended by itself)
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

/// A notification that only says something.
pub fn tell(title: &str, text: &str) {
    let mut command = notify();
    command.args(["--", title, &plain(text)]).stdout(Stdio::null());
    thread::spawn(move || {
        if let Err(e) = command.status() {
            eprintln!("no notification: {e}");
        }
    });
}

fn notify() -> Command {
    let mut command = Command::new("notify-send");
    command.args(["-a", "ostrobar", "-i", "alarm-symbolic"]).stdin(Stdio::null());
    command
}

/// A notification's text may have markup, and what's shown here comes from others.
fn plain(text: &str) -> String {
    let text: String = text.chars().take(300).collect();
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// One on the screen, with its answers. It goes with what rings.
struct Notice(Arc<Mutex<Shown>>);

#[derive(Default)]
struct Shown {
    id: Option<u32>,
    over: bool,
}

impl Notice {
    /// `to`: none when there's nobody to answer to.
    fn show(says: &Says, to: Option<To>) -> Self {
        let shown = Arc::new(Mutex::new(Shown::default()));
        let mut command = notify();
        command.args(["-u", "critical", "-p"]);
        if to.is_some() {
            command.args(["-A", &format!("again={}", says.again), "-A", &format!("stop={}", says.stop)]);
        }
        command.args(["--", &says.title, &plain(&says.text)]).stdout(Stdio::piped());
        let own = shown.clone();
        // (on a thread of its own: it waits for an answer)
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
                    // (answered before it was there)
                    thread::spawn(move || close(id));
                } else {
                    shown.id = Some(id);
                }
            }
        }
    }
    let _ = child.wait();
    let mut shown = shown.lock().unwrap_or_else(PoisonError::into_inner);
    // (put away by hand: that's Stop. One that never was there is no answer)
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

/// Pauses all that plays, and says what that was.
fn silence() -> Vec<String> {
    let names = bus(&["call", "org.freedesktop.DBus", "/", "org.freedesktop.DBus", "ListNames"]);
    let names = names.and_then(|n| serde_json::from_value::<[Vec<String>; 1]>(n).ok()).unwrap_or_default();
    let [mut playing] = names;
    // (playerctld only speaks for another)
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

/// What the session bus answers, when it does.
fn bus(args: &[&str]) -> Option<Json> {
    let mut command = Command::new("busctl");
    command.args(["--user", "--timeout=2", "--json=short"]).args(args).stdin(Stdio::null());
    let out = command.output().map_err(|e| eprintln!("busctl can't be started: {e}")).ok()?;
    serde_json::from_slice::<Json>(&out.stdout).ok()?.get_mut("data").map(Json::take)
}
