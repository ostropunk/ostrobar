//! Runs gpu-screen-recorder for a recording, the replay buffer and a stream. Each is a systemd unit of the
//! user's, so it goes on if the bar restarts.
//!
//! Most of these functions wait for other programs, so they must not run on the pill's own thread.

use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    io::{self, BufRead, BufReader},
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    thread,
    time::{Duration, Instant, UNIX_EPOCH},
};

/// How long a recording gets to write the end of its file.
const ENDS: Duration = Duration::from_secs(10);
/// How long the replay buffer or a stream gets to end, before it is killed.
const GOES: Duration = Duration::from_secs(5);
/// The recorder creates its file at most this long before or after the time that is known as the start.
const CREATED: Duration = Duration::from_secs(5);
/// How often it is checked whether a recorder has ended.
const LOOKS: Duration = Duration::from_millis(200);
/// How long the screen picker's window takes to fade away once the picture has begun to arrive.
const FADES: Duration = Duration::from_millis(500);
/// The recorder logs this when the picture from the picked screen begins to arrive.
const FLOWS: &str = "new state: \"streaming\"";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Recording,
    Replay,
    Stream,
}

pub const ALL: [Kind; 3] = [Kind::Recording, Kind::Replay, Kind::Stream];

/// A recorder that is running.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Going {
    /// The file that a recording is written to. Empty for the replay buffer and the stream.
    pub file: PathBuf,
    /// When it started, in milliseconds since 1970.
    pub started: i64,
    /// It captures through the screen picker.
    pub portal: bool,
    /// systemd's id for this run of the unit. It is used to find the right lines in the log.
    run: String,
}

/// Where the picture comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// An area that the user draws.
    Area,
    Screen(String),
    /// The desktop's screen picker. Only this way are the things left out that captures should leave out.
    Portal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sound {
    None,
    #[default]
    Desktop,
    /// The desktop's sound and the microphone.
    Both,
}

/// A recording that is ready to start when the countdown is over.
#[derive(Debug, Clone)]
pub struct Ready {
    file: PathBuf,
    sound: Sound,
    from: Picked,
}

#[derive(Debug, Clone)]
enum Picked {
    /// The recorder's arguments that choose the screen or the area. The recorder isn't running yet.
    Screen(Vec<String>),
    /// The id of the recorder's run. The recorder already gets the picture through the screen picker, but
    /// doesn't save anything yet.
    Portal(String),
}

impl Kind {
    fn unit(self) -> &'static str {
        match self {
            Self::Recording => "ostrobar-recording",
            Self::Replay => "ostrobar-replay",
            Self::Stream => "ostrobar-stream",
        }
    }

    /// The file that describes the recorder while it is running, so that the pill can find it again.
    fn state(self) -> PathBuf {
        runtime().join(format!("{}.json", self.unit()))
    }

    fn socket(self) -> String {
        runtime().join(format!("{}.sock", self.unit())).to_string_lossy().into()
    }

    pub fn is_on(self) -> bool {
        systemctl(&["is-active", "--quiet", self.unit()]).is_ok_and(|done| done.status.success())
    }

    /// Returns the recorder if it is still running since before the bar restarted.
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

    /// Starts the recorder. Returns the id of the run, or why it couldn't start.
    fn launch(self, args: &[String]) -> Result<String, String> {
        // A run that failed earlier keeps the unit's name occupied until it is reset.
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

    /// Waits until the user has used the screen picker and the picture arrives. Returns false if the user
    /// cancelled.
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
                // Sending fails if nobody is waiting any more, and that is fine.
                let _ = told.send(());
            }
        });
        // The user can take as long as they like. If they cancel, the recorder ends.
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

/// Returns the folder for the recorder's sockets and state files. Only the user can read it.
fn runtime() -> PathBuf {
    let runtime = env::var_os("XDG_RUNTIME_DIR").map_or_else(env::temp_dir, PathBuf::from);
    runtime.join("ostrobar").join("capture")
}

/// Returns the last error in the log of a run, or its last line if there is no error.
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
        // The user picks the screen once, and the choice is then used again.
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

/// Lets the user pick what to record. Returns None if they cancelled.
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
            // Start the recorder as a replay buffer, which saves nothing by itself. The real file is begun
            // later, when the screen picker is no longer in the picture.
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

/// Lets the user draw an area. Returns it as "800x600+10+20", or None if they pressed Esc.
fn area() -> Result<Option<String>, String> {
    let drawn = Command::new("slurp").arg("-d").stdin(Stdio::null()).output();
    let drawn = drawn.map_err(|e| format!("slurp: {e}"))?;
    Ok(region(&String::from_utf8_lossy(&drawn.stdout)).filter(|_| drawn.status.success()))
}

/// Turns an area from slurp, such as "10,20 800x600", into the form that the recorder reads.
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

    /// Gives up the recording before it has started.
    pub fn drop_it(&self) {
        if matches!(self.from, Picked::Portal(_)) {
            Kind::Recording.signal("KILL");
        }
    }
}

/// Closes the screen picker while the user is still choosing, so that nothing is recorded.
pub fn stop_picking() {
    // At this point the recorder doesn't react to any gentler signal.
    Kind::Recording.signal("KILL");
    let picker = Command::new("pkill").args(["-n", "-f", "^hyprland-share-picker"]).status();
    if let Err(e) = picker {
        eprintln!("the screen picker may still be there: {e}");
    }
}

/// Stops a recording. Returns its file when that is complete, or why there is none.
pub fn stop_recording(going: &Going) -> Result<PathBuf, String> {
    let kind = Kind::Recording;
    let _ = fs::remove_file(kind.state());
    if kind.is_on() {
        if going.portal {
            // The recorder answers when the file has been written. It chooses the name by itself, so the file
            // must be renamed.
            match tell(kind, "stop-replay-recording") {
                Ok(written) => fs::rename(written.trim(), &going.file).map_err(|e| e.to_string())?,
                Err(e) => eprintln!("the recording: {e}"),
            }
        }
        kind.signal("INT");
        kind.ends_within(ENDS);
    }
    // The recorder may have ended by itself, for example because its screen was turned off. Then nobody could
    // ask it for the file's name.
    if going.portal
        && !going.file.exists()
        && let Some(own) = own_file(going)
    {
        fs::rename(own, &going.file).map_err(|e| e.to_string())?;
    }
    let whole = fs::metadata(&going.file).is_ok_and(|file| file.len() > 0);
    if whole { Ok(going.file.clone()) } else { Err(why(&going.run)) }
}

/// Finds the file of a recording by the name that the recorder chose, such as "Video_2026-12-23_14-05-09.mp4".
/// Another program may use the same names, so the file must have been created when the recording started.
fn own_file(going: &Going) -> Option<PathBuf> {
    let began = UNIX_EPOCH + Duration::from_millis(going.started.try_into().ok()?);
    let apart = |file: &fs::DirEntry| {
        let created = file.metadata().and_then(|file| file.created()).ok()?;
        Some(created.duration_since(began).unwrap_or_else(|e| e.duration())).filter(|apart| *apart < CREATED)
    };
    let all = fs::read_dir(going.file.parent()?).ok()?.flatten();
    let named = all.filter(|file| file.file_name().to_string_lossy().starts_with("Video_"));
    let nearest = named.filter_map(|file| Some((apart(&file)?, file.path()))).min();
    nearest.map(|(_, file)| file)
}

/// Starts the replay buffer, which keeps the last seconds in memory. Returns None if the user cancelled the
/// screen picker.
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

/// Starts a stream. `address` includes the stream key. It has to be given as an argument, where other
/// programs can see it, because the recorder can't get it in any other way.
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

/// Stops the replay buffer or the stream. Nothing is saved.
pub fn stop(kind: Kind) {
    let _ = fs::remove_file(kind.state());
    if kind.is_on() {
        kind.signal("INT");
        if !kind.ends_within(GOES) {
            kind.signal("KILL");
        }
    }
}

/// Cleans up after a recorder that ended by itself. Returns why it ended.
pub fn ended(kind: Kind, going: &Going) -> String {
    let _ = fs::remove_file(kind.state());
    why(&going.run)
}

/// Saves the last seconds. Returns the file.
pub fn save_replay() -> Result<PathBuf, String> {
    let written = tell(Kind::Replay, "save-replay")?;
    Ok(PathBuf::from(written.trim().lines().next_back().unwrap_or_default()))
}

/// Sends a command to the recorder. Returns its answer, or its error message.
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

    #[test]
    fn the_file_that_the_recorder_named() {
        let folder = env::temp_dir().join(format!("ostrobar-recorder-{}", std::process::id()));
        fs::create_dir_all(&folder).expect("a folder");
        let own = folder.join("Video_2026-12-23_14-05-09.mp4");
        for file in [&own, &folder.join("Else.mp4")] {
            fs::write(file, "film").expect("a file");
        }
        let now = ostrobar_pill::now();
        let going = |started| Going { file: folder.join("mine.mp4"), started, ..Going::default() };
        assert_eq!(own_file(&going(now)), Some(own));
        assert_eq!(own_file(&going(now - 60_000)), None, "from another recording");
        _ = fs::remove_dir_all(folder);
    }
}
