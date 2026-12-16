//! What happens when time's up: a sound and a notification, and what plays falls silent until it's answered.

use rustix::process::{Pid, Signal, kill_process};
use serde_json::Value as Json;
use std::{
    process::{Child, Command, Stdio},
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

pub struct Ring {
    pub until: i64,
    sound: Option<Child>,
    /// What was playing, once it has been asked.
    music: Option<JoinHandle<Vec<String>>>,
}

impl Ring {
    pub fn start(now: i64, title: &str, text: &str) -> Self {
        notify(title, text);
        Self { until: now + PATIENCE, sound: sound(), music: Some(thread::spawn(silence)) }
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

/// (on a thread of its own: whoever shows notifications may be slow)
fn notify(title: &str, text: &str) {
    let mut command = Command::new("timeout");
    command.args(["5", "notify-send", "-u", "critical", "-a", "ostrobar", "-i", "alarm-symbolic", "--"]);
    command.args([title, text]).stdin(Stdio::null()).stdout(Stdio::null());
    thread::spawn(move || {
        if let Err(e) = command.status() {
            eprintln!("no notification: {e}");
        }
    });
}

/// Pauses all that plays, and says what that was.
fn silence() -> Vec<String> {
    let names = bus(&["call", "org.freedesktop.DBus", "/", "org.freedesktop.DBus", "ListNames"]);
    let names = names.and_then(|n| serde_json::from_value::<[Vec<String>; 1]>(n).ok()).unwrap_or_default();
    let [names] = names;
    let mut playing = names;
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
