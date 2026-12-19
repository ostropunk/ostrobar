//! gpu-screen-recorder: a recording, the replay buffer and a stream, each a unit of the user's systemd, so that they go on when
//! the bar starts again. All of it waits: not on the pill's own thread.

use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    io::{self, BufRead, BufReader},
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    thread,
    time::{Duration, Instant},
};

/// So long it has to write the end of its file, and to end at all.
const ENDS: Duration = Duration::from_secs(10);
const GOES: Duration = Duration::from_secs(5);
const LOOKS: Duration = Duration::from_millis(200);
/// From the picture flowing until the screen picker has faded.
const FADES: Duration = Duration::from_millis(500);
/// What it says once the picked screen's picture comes.
const FLOWS: &str = "new state: \"streaming\"";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Recording,
    Replay,
    Stream,
}

pub const ALL: [Kind; 3] = [Kind::Recording, Kind::Replay, Kind::Stream];

/// One that's going.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Going {
    /// Where a recording is written.
    pub file: PathBuf,
    /// When it began, in ms.
    pub started: i64,
    /// It goes through the screen picker.
    pub portal: bool,
    /// systemd's name for this run of it.
    run: String,
}

/// Where its picture comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// The user draws one.
    Area,
    Screen(String),
    /// The desktop's screen picker: what's left out of captures is left out of this.
    Portal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sound {
    None,
    #[default]
    Desktop,
    /// And the microphone.
    Both,
}

/// What a recording is to be, once it's been counted in.
#[derive(Debug, Clone)]
pub struct Ready {
    file: PathBuf,
    sound: Sound,
    from: Picked,
}

#[derive(Debug, Clone)]
enum Picked {
    /// Its arguments.
    Screen(Vec<String>),
    /// It waits with the picture, and keeps nothing.
    Portal(String),
}

impl Kind {
    fn unit(self) -> &'static str {
        match self {
            Self::Recording => "ostrobar-rs-recording",
            Self::Replay => "ostrobar-rs-replay",
            Self::Stream => "ostrobar-rs-stream",
        }
    }

    /// What's known of it while it goes, and where it's told things.
    fn state(self) -> PathBuf {
        runtime().join(format!("{}.json", self.unit()))
    }

    fn socket(self) -> String {
        runtime().join(format!("{}.sock", self.unit())).to_string_lossy().into()
    }

    pub fn is_on(self) -> bool {
        systemctl(&["is-active", "--quiet", self.unit()]).is_ok_and(|done| done.status.success())
    }

    /// One from before the bar started again.
    pub fn going(self) -> Option<Going> {
        let state = fs::read(self.state()).ok()?;
        serde_json::from_slice(&state).ok().filter(|_| self.is_on())
    }

    fn signal(self, signal: &str) {
        let done = systemctl(&["kill", &format!("--signal={signal}"), self.unit()]);
        if let Err(e) = done {
            eprintln!("{} isn't told to end: {e}", self.unit());
        }
    }

    fn ends_within(self, time: Duration) -> bool {
        let end = Instant::now() + time;
        while self.is_on() {
            if Instant::now() > end {
                return false;
            }
            thread::sleep(LOOKS);
        }
        true
    }

    /// Its run, or why it can't.
    fn launch(self, args: &[String]) -> Result<String, String> {
        // (one that failed before holds the name)
        let _ = systemctl(&["reset-failed", self.unit()]);
        let mut run = Command::new("systemd-run");
        run.args(["--user", "--quiet", "--collect", &format!("--unit={}", self.unit())]);
        run.args([&format!("--description={}", self.unit()), "gpu-screen-recorder"]).args(args);
        let done = run.stdin(Stdio::null()).output().map_err(|e| format!("systemd-run: {e}"))?;
        if !done.status.success() {
            return Err(String::from_utf8_lossy(&done.stderr).trim().into());
        }
        let run =
            systemctl(&["show", "-p", "InvocationID", "--value", self.unit()]).map_err(|e| e.to_string())?;
        Ok(String::from_utf8_lossy(&run.stdout).trim().into())
    }

    fn keep(self, going: &Going) {
        let written = serde_json::to_vec(going).map_err(io::Error::from).and_then(|state| {
            fs::DirBuilder::new().recursive(true).mode(0o700).create(runtime())?;
            fs::write(self.state(), state)
        });
        if let Err(e) = written {
            eprintln!("{} won't be found when the bar starts again: {e}", self.unit());
        }
    }

    /// The screen picker is done, and the picture comes; false: it was cancelled.
    fn flows(self, run: &str) -> bool {
        let mut log = Command::new("journalctl");
        log.args(["--user", "-f", "-n", "all", "-o", "cat", &format!("_SYSTEMD_INVOCATION_ID={run}")]);
        let Ok(mut log) = log.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()
        else {
            return false;
        };
        let says = log.stdout.take();
        let (told, hears) = std::sync::mpsc::channel();
        thread::spawn(move || {
            let mut lines =
                says.into_iter().flat_map(|says| BufReader::new(says).lines()).map_while(Result::ok);
            if lines.any(|line| line.contains(FLOWS)) {
                // (nobody may be waiting any more)
                let _ = told.send(());
            }
        });
        // (as long as the user takes; a cancelled one ends)
        let flows = loop {
            if hears.recv_timeout(Duration::from_secs(1)).is_ok() {
                break true;
            }
            if !self.is_on() {
                break false;
            }
        };
        let _ = log.kill();
        let _ = log.wait();
        flows && self.is_on()
    }
}

fn systemctl(args: &[&str]) -> io::Result<Output> {
    Command::new("systemctl").arg("--user").args(args).stdin(Stdio::null()).output()
}

/// Only the user's own to read.
fn runtime() -> PathBuf {
    let runtime = env::var_os("XDG_RUNTIME_DIR").map_or_else(env::temp_dir, PathBuf::from);
    runtime.join("ostrobar-rs").join("capture")
}

/// What it said went wrong, or the last it said.
fn why(run: &str) -> String {
    let log = Command::new("journalctl")
        .args(["--user", "-o", "cat", &format!("_SYSTEMD_INVOCATION_ID={run}")])
        .stdin(Stdio::null())
        .output();
    let log = log.map(|log| String::from_utf8_lossy(&log.stdout).into_owned()).unwrap_or_default();
    let error = log.lines().rev().find(|line| line.to_lowercase().contains("error"));
    error.or_else(|| log.lines().next_back()).unwrap_or_default().trim().to_owned()
}

fn words(all: &[&str]) -> Vec<String> {
    all.iter().map(|&one| one.into()).collect()
}

fn source(from: &Source) -> Vec<String> {
    match from {
        Source::Screen(screen) => words(&["-w", screen]),
        // (asked once, and reused)
        _ => words(&["-w", "portal", "-restore-portal-session", "yes"]),
    }
}

fn sound(sound: Sound) -> Vec<String> {
    match sound {
        Sound::None => Vec::new(),
        Sound::Desktop => words(&["-a", "default_output"]),
        Sound::Both => words(&["-a", "default_output|default_input"]),
    }
}

/// The user picks what's recorded. None: they cancelled.
pub fn pick(from: &Source, with: Sound, file: PathBuf) -> Result<Option<Ready>, String> {
    let from = match from {
        Source::Area => match area()? {
            Some(area) => Picked::Screen(words(&["-w", "region", "-region", &area])),
            None => return Ok(None),
        },
        Source::Screen(_) => Picked::Screen(source(from)),
        Source::Portal => {
            let folder = file.parent().unwrap_or(Path::new("/")).to_string_lossy().into_owned();
            let mut args = source(from);
            // (as a replay buffer, which keeps nothing: the file is begun later, without the picker in it)
            args.extend(words(&["-r", "5", "-ro", &folder, "-c", "mp4", "-ipc", &Kind::Recording.socket()]));
            args.extend(sound(with));
            args.extend(words(&["-f", "60", "-o", &folder]));
            let run = Kind::Recording.launch(&args)?;
            if !Kind::Recording.flows(&run) {
                return Ok(None);
            }
            Picked::Portal(run)
        }
    };
    Ok(Some(Ready { file, sound: with, from }))
}

/// "800x600+10+20"; none: Esc.
fn area() -> Result<Option<String>, String> {
    let drawn = Command::new("slurp").arg("-d").stdin(Stdio::null()).output();
    let drawn = drawn.map_err(|e| format!("slurp: {e}"))?;
    Ok(region(&String::from_utf8_lossy(&drawn.stdout)).filter(|_| drawn.status.success()))
}

/// slurp's "10,20 800x600" as the recorder has it.
fn region(drawn: &str) -> Option<String> {
    let (at, size) = drawn.trim().split_once(' ')?;
    let (x, y) = at.split_once(',')?;
    Some(format!("{size}+{x}+{y}"))
}

impl Ready {
    pub fn start(self) -> Result<Going, String> {
        let file = self.file.to_string_lossy().into_owned();
        let going = match self.from {
            Picked::Screen(mut args) => {
                args.extend(sound(self.sound));
                args.extend(words(&["-f", "60", "-o", &file]));
                let started = ostrobar_pill::now();
                Going { run: Kind::Recording.launch(&args)?, started, portal: false, file: self.file }
            }
            Picked::Portal(run) => {
                thread::sleep(FADES);
                if let Err(e) = tell(Kind::Recording, "start-replay-recording") {
                    Kind::Recording.signal("INT");
                    return Err(Some(why(&run)).filter(|why| !why.is_empty()).unwrap_or(e));
                }
                Going { run, started: ostrobar_pill::now(), portal: true, file: self.file }
            }
        };
        Kind::Recording.keep(&going);
        Ok(going)
    }

    /// It isn't to be, after all.
    pub fn drop_it(&self) {
        if matches!(self.from, Picked::Portal(_)) {
            Kind::Recording.signal("KILL");
        }
    }
}

/// The screen picker is still there: it goes, and nothing's recorded.
pub fn stop_picking() {
    // (it doesn't hear anything gentler then)
    Kind::Recording.signal("KILL");
    let picker = Command::new("pkill").args(["-n", "-f", "^hyprland-share-picker"]).status();
    if let Err(e) = picker {
        eprintln!("the screen picker may still be there: {e}");
    }
}

/// A recording's file, when it's whole.
pub fn stop_recording(going: &Going) -> Result<PathBuf, String> {
    let kind = Kind::Recording;
    let _ = fs::remove_file(kind.state());
    if kind.is_on() {
        if going.portal {
            // (it waits until it's written, under a name of its own)
            match tell(kind, "stop-replay-recording") {
                Ok(written) => fs::rename(written.trim(), &going.file).map_err(|e| e.to_string())?,
                Err(e) => eprintln!("the recording: {e}"),
            }
        }
        kind.signal("INT");
        kind.ends_within(ENDS);
    }
    let whole = fs::metadata(&going.file).is_ok_and(|file| file.len() > 0);
    if whole { Ok(going.file.clone()) } else { Err(why(&going.run)) }
}

/// The replay buffer: the last seconds, in memory. None: the user picked nothing.
pub fn start_replay(
    from: &Source,
    with: Sound,
    folder: &Path,
    seconds: i64,
) -> Result<Option<Going>, String> {
    let folder = folder.to_string_lossy();
    let kept = ["-r", &seconds.to_string(), "-replay-storage", "ram", "-c", "mp4", "-o", &folder];
    start(Kind::Replay, from, with, &[&kept[..], &["-ipc", &Kind::Replay.socket()]].concat())
}

/// `address`: with the stream's key. (It's among the recorder's arguments, as it has no other way to be told.)
pub fn start_stream(
    from: &Source,
    with: Sound,
    address: &str,
    bitrate: i64,
) -> Result<Option<Going>, String> {
    let bitrate = bitrate.to_string();
    start(Kind::Stream, from, with, &["-c", "flv", "-bm", "cbr", "-q", &bitrate, "-o", address])
}

fn start(kind: Kind, from: &Source, with: Sound, how: &[&str]) -> Result<Option<Going>, String> {
    let mut args = source(from);
    args.extend(words(how));
    args.extend(sound(with));
    args.extend(words(&["-f", "60", "-fallback-cpu-encoding", "yes"]));
    let run = kind.launch(&args)?;
    let portal = *from == Source::Portal;
    if portal && !kind.flows(&run) {
        return Ok(None);
    }
    let going = Going { file: PathBuf::new(), started: ostrobar_pill::now(), portal, run };
    kind.keep(&going);
    Ok(Some(going))
}

/// The replay buffer or the stream ends; nothing's saved.
pub fn stop(kind: Kind) {
    let _ = fs::remove_file(kind.state());
    if kind.is_on() {
        kind.signal("INT");
        if !kind.ends_within(GOES) {
            kind.signal("KILL");
        }
    }
}

/// It has ended by itself.
pub fn ended(kind: Kind, going: &Going) -> String {
    let _ = fs::remove_file(kind.state());
    why(&going.run)
}

/// The last seconds, in a file.
pub fn save_replay() -> Result<PathBuf, String> {
    let written = tell(Kind::Replay, "save-replay")?;
    Ok(PathBuf::from(written.trim().lines().next_back().unwrap_or_default()))
}

/// What it answers.
fn tell(kind: Kind, what: &str) -> Result<String, String> {
    let told = Command::new("gsr-cli").args(["-ipc", &kind.socket(), what]).stdin(Stdio::null()).output();
    let told = told.map_err(|e| format!("gsr-cli: {e}"))?;
    let said = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim().to_owned();
    if told.status.success() { Ok(said(&told.stdout)) } else { Err(said(&told.stderr)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_drawn() {
        assert_eq!(region("10,20 800x600\n").as_deref(), Some("800x600+10+20"));
        assert_eq!(region("-1280,0 5x5").as_deref(), Some("5x5+-1280+0"));
        assert_eq!(region(""), None);
    }
}
