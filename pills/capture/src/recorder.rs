//! Runs gpu-screen-recorder for a recording, the replay buffer and a stream. Each is a systemd unit of the
//! user's, so it goes on if the bar restarts.
//!
//! Most of these functions wait for other programs, so they must not run on the pill's own thread.

use crate::screenshot;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    env, fs,
    io::{self, BufRead, BufReader},
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::{Arc, Mutex, PoisonError},
    thread,
    time::{Duration, Instant, UNIX_EPOCH},
};

/// How long a recording gets to write the end of its file.
const RECORDING_END_TIME_LIMIT: Duration = Duration::from_secs(10);
/// How long the replay buffer or a stream gets to end, before it is killed.
const STOP_TIME_LIMIT: Duration = Duration::from_secs(5);
/// The recorder creates its file at most this long before or after the time that is known as the start.
const MAX_CREATION_TIME_DIFFERENCE: Duration = Duration::from_secs(5);
/// How often it is checked whether a recorder has ended.
const CHECK_INTERVAL: Duration = Duration::from_millis(200);
/// How long the screen picker's window takes to fade away once the picture has begun to arrive.
const PICKER_FADE_TIME: Duration = Duration::from_millis(500);
/// How often it is checked whether the user has cancelled, while the screen picker is open.
const PICKING_CHECK_INTERVAL: Duration = Duration::from_millis(300);
/// The recorder logs this when the picture from the picked screen begins to arrive.
const STREAMING_LOG_TEXT: &str = "new state: \"streaming\"";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RecorderKind {
    Recording,
    Replay,
    Stream,
}

pub const ALL_KINDS: [RecorderKind; 3] =
    [RecorderKind::Recording, RecorderKind::Replay, RecorderKind::Stream];

/// A recorder that is running.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RunningRecorder {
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

/// The recorders that the user has stopped before they had started. The threads that start them look here too, so
/// that nothing is started after the user has said no.
#[derive(Debug, Clone, Default)]
pub struct StopRequests(Arc<Mutex<HashSet<RecorderKind>>>);

impl StopRequests {
    pub fn set(&self, kind: RecorderKind, is_stopped: bool) {
        let mut kinds = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if is_stopped {
            kinds.insert(kind);
        } else {
            kinds.remove(&kind);
        }
    }

    pub fn contains(&self, kind: RecorderKind) -> bool {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).contains(&kind)
    }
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
pub struct PreparedRecording {
    file: PathBuf,
    sound: Sound,
    target: PickedTarget,
}

#[derive(Debug, Clone)]
enum PickedTarget {
    /// The recorder's arguments that choose the screen or the area. The recorder isn't running yet.
    Direct(Vec<String>),
    /// The id of the recorder's run. The recorder already gets the picture through the screen picker, but
    /// doesn't save anything yet.
    Portal(String),
}

impl RecorderKind {
    fn unit_name(self) -> &'static str {
        match self {
            Self::Recording => "ostrobar-recording",
            Self::Replay => "ostrobar-replay",
            Self::Stream => "ostrobar-stream",
        }
    }

    /// The file that describes the recorder while it is running, so that the pill can find it again.
    fn state_file(self) -> PathBuf {
        runtime_folder().join(format!("{}.json", self.unit_name()))
    }

    fn socket_path(self) -> String {
        runtime_folder().join(format!("{}.sock", self.unit_name())).to_string_lossy().into()
    }

    pub fn is_running(self) -> bool {
        systemctl(&["is-active", "--quiet", self.unit_name()]).is_ok_and(|output| output.status.success())
    }

    /// Returns the recorder if it is still running since before the bar restarted. If the bar restarted while the
    /// recorder was starting, it is stopped: nobody would know that it captures the screen.
    pub fn find_recorder(self) -> Option<RunningRecorder> {
        let json = fs::read(self.state_file()).ok();
        let recorder = json.and_then(|json| serde_json::from_slice(&json).ok());
        // A guest on a desktop that already has a bar must leave that bar's recorders alone.
        if recorder.is_none() && env::var_os("OSTROBAR_GUEST").is_none() {
            self.send_signal("KILL");
        }
        recorder.filter(|_| self.is_running())
    }

    fn send_signal(self, signal: &str) {
        // If the unit isn't running, systemctl says so, and nothing has to be done.
        let result = systemctl(&["kill", &format!("--signal={signal}"), self.unit_name()]);
        if let Err(e) = result {
            eprintln!("{} isn't told to end: {e}", self.unit_name());
        }
    }

    fn wait_until_ended(self, time_limit: Duration) -> bool {
        let deadline = Instant::now() + time_limit;
        while self.is_running() {
            if Instant::now() > deadline {
                return false;
            }
            thread::sleep(CHECK_INTERVAL);
        }
        true
    }

    /// Starts the recorder. Returns the id of the run, or why it couldn't start.
    fn launch(self, args: &[String]) -> Result<String, String> {
        // A run that failed earlier keeps the unit's name occupied until it is reset.
        let _ = systemctl(&["reset-failed", self.unit_name()]);
        let mut command = Command::new("systemd-run");
        command.args(["--user", "--quiet", "--collect", &format!("--unit={}", self.unit_name())]);
        command.args([&format!("--description={}", self.unit_name()), "gpu-screen-recorder"]).args(args);
        let output = command.stdin(Stdio::null()).output().map_err(|e| format!("systemd-run: {e}"))?;
        if !output.status.success() {
            return Err(String::from_utf8_lossy(&output.stderr).trim().into());
        }
        let id_output = systemctl(&["show", "-p", "InvocationID", "--value", self.unit_name()])
            .map_err(|e| e.to_string())?;
        Ok(String::from_utf8_lossy(&id_output.stdout).trim().into())
    }

    fn save_state(self, recorder: &RunningRecorder) {
        let result = serde_json::to_vec(recorder).map_err(io::Error::from).and_then(|json| {
            fs::DirBuilder::new().recursive(true).mode(0o700).create(runtime_folder())?;
            fs::write(self.state_file(), json)
        });
        if let Err(e) = result {
            eprintln!("{} won't be found when the bar starts again: {e}", self.unit_name());
        }
    }

    /// Waits until the user has used the screen picker and the picture arrives. Returns false if the user
    /// cancelled, or stopped the recorder in the meantime.
    fn wait_for_picture(self, run_id: &str, stop_requests: &StopRequests) -> bool {
        let mut journal = Command::new("journalctl");
        journal.args(["--user", "-f", "-n", "all", "-o", "cat", &format!("_SYSTEMD_INVOCATION_ID={run_id}")]);
        let Ok(mut journal) =
            journal.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()
        else {
            return false;
        };
        let output = journal.stdout.take();
        let (sender, receiver) = std::sync::mpsc::channel();
        thread::spawn(move || {
            let mut lines =
                output.into_iter().flat_map(|output| BufReader::new(output).lines()).map_while(Result::ok);
            if lines.any(|line| line.contains(STREAMING_LOG_TEXT)) {
                // Sending fails if nobody is waiting any more, and that is fine.
                let _ = sender.send(());
            }
        });
        // The user can take as long as they like. If they cancel, the recorder ends.
        let has_picture = loop {
            if receiver.recv_timeout(PICKING_CHECK_INTERVAL).is_ok() {
                break true;
            }
            if stop_requests.contains(self) {
                stop_picking(self);
                break false;
            }
            if !self.is_running() {
                break false;
            }
        };
        let _ = journal.kill();
        let _ = journal.wait();
        has_picture && self.is_running()
    }
}

fn systemctl(args: &[&str]) -> io::Result<Output> {
    Command::new("systemctl").arg("--user").args(args).stdin(Stdio::null()).output()
}

/// Returns the folder for the recorder's sockets and state files. Only the user can read it.
fn runtime_folder() -> PathBuf {
    let folder = env::var_os("XDG_RUNTIME_DIR").map_or_else(env::temp_dir, PathBuf::from);
    folder.join("ostrobar").join("capture")
}

/// Returns the last error in the log of a run, or its last line if there is no error.
fn failure_reason(run_id: &str) -> String {
    let log = Command::new("journalctl")
        .args(["--user", "-o", "cat", &format!("_SYSTEMD_INVOCATION_ID={run_id}")])
        .stdin(Stdio::null())
        .output();
    let log = log.map(|log| String::from_utf8_lossy(&log.stdout).into_owned()).unwrap_or_default();
    let error = log.lines().rev().find(|line| line.to_lowercase().contains("error"));
    error.or_else(|| log.lines().next_back()).unwrap_or_default().trim().to_owned()
}

fn to_strings(texts: &[&str]) -> Vec<String> {
    texts.iter().map(|&text| text.into()).collect()
}

fn source_arguments(source: &Source) -> Vec<String> {
    match source {
        Source::Screen(screen) => to_strings(&["-w", screen]),
        // The user picks the screen once, and the choice is then used again.
        _ => to_strings(&["-w", "portal", "-restore-portal-session", "yes"]),
    }
}

fn sound_arguments(sound: Sound) -> Vec<String> {
    match sound {
        Sound::None => Vec::new(),
        Sound::Desktop => to_strings(&["-a", "default_output"]),
        Sound::Both => to_strings(&["-a", "default_output|default_input"]),
    }
}

/// Lets the user pick what to record. Returns None if they cancelled.
pub fn prepare_recording(
    source: &Source,
    sound: Sound,
    file: PathBuf,
    stop_requests: &StopRequests,
) -> Result<Option<PreparedRecording>, String> {
    let target = match source {
        Source::Area => match draw_area()? {
            Some(area) => PickedTarget::Direct(to_strings(&["-w", "region", "-region", &area])),
            None => return Ok(None),
        },
        Source::Screen(_) => PickedTarget::Direct(source_arguments(source)),
        Source::Portal => {
            let folder = file.parent().unwrap_or(Path::new("/")).to_string_lossy().into_owned();
            let mut args = source_arguments(source);
            // Start the recorder as a replay buffer, which saves nothing by itself. The real file is begun
            // later, when the screen picker is no longer in the picture.
            args.extend(to_strings(&[
                "-r",
                "5",
                "-ro",
                &folder,
                "-c",
                "mp4",
                "-ipc",
                &RecorderKind::Recording.socket_path(),
            ]));
            args.extend(sound_arguments(sound));
            args.extend(to_strings(&["-f", "60", "-o", &folder]));
            let run_id = RecorderKind::Recording.launch(&args)?;
            if !RecorderKind::Recording.wait_for_picture(&run_id, stop_requests) {
                return Ok(None);
            }
            PickedTarget::Portal(run_id)
        }
    };
    Ok(Some(PreparedRecording { file, sound, target }))
}

/// Lets the user draw an area. Returns it as "800x600+10+20", or None if they pressed Esc.
fn draw_area() -> Result<Option<String>, String> {
    Ok(screenshot::select_area(&["-d"], "")?.as_deref().and_then(recorder_region))
}

/// Turns an area from slurp, such as "10,20 800x600", into the form that the recorder reads.
fn recorder_region(area: &str) -> Option<String> {
    let (position, size) = area.trim().split_once(' ')?;
    let (x, y) = position.split_once(',')?;
    Some(format!("{size}+{x}+{y}"))
}

impl PreparedRecording {
    #[cfg(test)]
    pub fn for_test(file: PathBuf) -> Self {
        Self { file, sound: Sound::None, target: PickedTarget::Direct(Vec::new()) }
    }

    pub fn start(self) -> Result<RunningRecorder, String> {
        let file = self.file.to_string_lossy().into_owned();
        let recorder = match self.target {
            PickedTarget::Direct(mut arguments) => {
                arguments.extend(sound_arguments(self.sound));
                arguments.extend(to_strings(&["-f", "60", "-o", &file]));
                let started_at = ostrobar_pill::now();
                RunningRecorder {
                    run: RecorderKind::Recording.launch(&arguments)?,
                    started: started_at,
                    portal: false,
                    file: self.file,
                }
            }
            PickedTarget::Portal(run_id) => {
                thread::sleep(PICKER_FADE_TIME);
                if let Err(e) = send_command(RecorderKind::Recording, "start-replay-recording") {
                    RecorderKind::Recording.send_signal("INT");
                    return Err(Some(failure_reason(&run_id))
                        .filter(|reason| !reason.is_empty())
                        .unwrap_or(e));
                }
                RunningRecorder { run: run_id, started: ostrobar_pill::now(), portal: true, file: self.file }
            }
        };
        RecorderKind::Recording.save_state(&recorder);
        Ok(recorder)
    }

    /// Gives up the recording before it has started.
    pub fn cancel(&self) {
        if matches!(self.target, PickedTarget::Portal(_)) {
            RecorderKind::Recording.send_signal("KILL");
        }
    }
}

/// Closes the screen picker while the user is still choosing, so that nothing is captured.
fn stop_picking(kind: RecorderKind) {
    // At this point the recorder doesn't react to any gentler signal.
    kind.send_signal("KILL");
    let result = Command::new("pkill").args(["-n", "-f", "^hyprland-share-picker"]).status();
    if let Err(e) = result {
        eprintln!("the screen picker may still be there: {e}");
    }
}

/// Stops a recording. Returns its file when that is complete, or why there is none.
pub fn stop_recording(recorder: &RunningRecorder) -> Result<PathBuf, String> {
    let kind = RecorderKind::Recording;
    let _ = fs::remove_file(kind.state_file());
    let mut rename_problem = None;
    if kind.is_running() {
        if recorder.portal {
            // The recorder answers when the file has been written. It chooses the name by itself, so the file
            // must be renamed.
            match send_command(kind, "stop-replay-recording") {
                Ok(path) => rename_problem = fs::rename(path.trim(), &recorder.file).err(),
                Err(e) => eprintln!("the recording: {e}"),
            }
        }
        kind.send_signal("INT");
        kind.wait_until_ended(RECORDING_END_TIME_LIMIT);
    }
    // The recorder may have ended by itself, for example because its screen was turned off. Then nobody could
    // ask it for the file's name.
    if recorder.portal
        && !recorder.file.exists()
        && let Some(recorded_file) = find_recorded_file(recorder)
    {
        fs::rename(recorded_file, &recorder.file).map_err(|e| e.to_string())?;
    }
    let has_content = fs::metadata(&recorder.file).is_ok_and(|metadata| metadata.len() > 0);
    if has_content {
        return Ok(recorder.file.clone());
    }
    Err(rename_problem.map_or_else(|| failure_reason(&recorder.run), |e| e.to_string()))
}

/// Finds the file of a recording by the name that the recorder chose, such as "Video_2026-12-23_14-05-09.mp4".
/// Another program may use the same names, so the file must have been created when the recording started.
fn find_recorded_file(recorder: &RunningRecorder) -> Option<PathBuf> {
    let started_at = UNIX_EPOCH + Duration::from_millis(recorder.started.try_into().ok()?);
    let creation_difference = |metadata: &fs::DirEntry| {
        let created = metadata.metadata().and_then(|metadata| metadata.created()).ok()?;
        Some(created.duration_since(started_at).unwrap_or_else(|e| e.duration()))
            .filter(|difference| *difference < MAX_CREATION_TIME_DIFFERENCE)
    };
    let files = fs::read_dir(recorder.file.parent()?).ok()?.flatten();
    let videos = files.filter(|file| file.file_name().to_string_lossy().starts_with("Video_"));
    let nearest = videos.filter_map(|file| Some((creation_difference(&file)?, file.path()))).min();
    nearest.map(|(_, file)| file)
}

/// Starts the replay buffer, which keeps the last seconds in memory. Returns None if the user cancelled the
/// screen picker.
pub fn start_replay(
    source: &Source,
    sound: Sound,
    folder: &Path,
    seconds: i64,
    stop_requests: &StopRequests,
) -> Result<Option<RunningRecorder>, String> {
    let folder = folder.to_string_lossy();
    let arguments = ["-r", &seconds.to_string(), "-replay-storage", "ram", "-c", "mp4", "-o", &folder];
    start_recorder(
        RecorderKind::Replay,
        source,
        sound,
        &[&arguments[..], &["-ipc", &RecorderKind::Replay.socket_path()]].concat(),
        stop_requests,
    )
}

/// Starts a stream, or returns None if the user stopped it or cancelled the screen picker. The address includes the
/// stream key. It has to be given as an argument, where other programs can see it, because the recorder can't get it
/// in any other way.
pub fn start_stream(
    source: &Source,
    sound: Sound,
    read_address: impl FnOnce() -> Option<String>,
    bitrate: i64,
    stop_requests: &StopRequests,
) -> Result<Option<RunningRecorder>, String> {
    let address = read_address();
    // The user may have been asked to unlock the keyring, and may have stopped the stream meanwhile.
    if stop_requests.contains(RecorderKind::Stream) {
        return Ok(None);
    }
    let address = address.ok_or_else(String::new)?;
    let bitrate = bitrate.to_string();
    start_recorder(
        RecorderKind::Stream,
        source,
        sound,
        &["-c", "flv", "-bm", "cbr", "-q", &bitrate, "-o", &address],
        stop_requests,
    )
}

fn start_recorder(
    kind: RecorderKind,
    source: &Source,
    sound: Sound,
    arguments: &[&str],
    stop_requests: &StopRequests,
) -> Result<Option<RunningRecorder>, String> {
    let mut all_arguments = source_arguments(source);
    all_arguments.extend(to_strings(arguments));
    all_arguments.extend(sound_arguments(sound));
    all_arguments.extend(to_strings(&["-f", "60", "-fallback-cpu-encoding", "yes"]));
    let run_id = kind.launch(&all_arguments)?;
    let uses_portal = *source == Source::Portal;
    if uses_portal && !kind.wait_for_picture(&run_id, stop_requests) {
        return Ok(None);
    }
    let recorder = RunningRecorder {
        file: PathBuf::new(),
        started: ostrobar_pill::now(),
        portal: uses_portal,
        run: run_id,
    };
    kind.save_state(&recorder);
    Ok(Some(recorder))
}

/// Stops the replay buffer or the stream. Nothing is saved.
pub fn stop_recorder(kind: RecorderKind) {
    let _ = fs::remove_file(kind.state_file());
    if kind.is_running() {
        kind.send_signal("INT");
        if !kind.wait_until_ended(STOP_TIME_LIMIT) {
            kind.send_signal("KILL");
        }
    }
}

/// Cleans up after a recorder that ended by itself. Returns why it ended.
pub fn clean_up_ended(kind: RecorderKind, recorder: &RunningRecorder) -> String {
    let _ = fs::remove_file(kind.state_file());
    failure_reason(&recorder.run)
}

/// Saves the last seconds. Returns the file.
pub fn save_replay() -> Result<PathBuf, String> {
    let answer = send_command(RecorderKind::Replay, "save-replay")?;
    Ok(PathBuf::from(answer.trim().lines().next_back().unwrap_or_default()))
}

/// Sends a command to the recorder. Returns its answer, or its error message.
fn send_command(kind: RecorderKind, command: &str) -> Result<String, String> {
    let output =
        Command::new("gsr-cli").args(["-ipc", &kind.socket_path(), command]).stdin(Stdio::null()).output();
    let output = output.map_err(|e| format!("gsr-cli: {e}"))?;
    let to_text = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim().to_owned();
    if output.status.success() { Ok(to_text(&output.stdout)) } else { Err(to_text(&output.stderr)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_drawn_area_is_converted() {
        assert_eq!(recorder_region("10,20 800x600\n").as_deref(), Some("800x600+10+20"));
        assert_eq!(recorder_region("-1280,0 5x5").as_deref(), Some("5x5+-1280+0"));
        assert_eq!(recorder_region(""), None);
    }

    #[test]
    fn the_file_that_the_recorder_named() {
        let folder = env::temp_dir().join(format!("ostrobar-recorder-{}", std::process::id()));
        fs::create_dir_all(&folder).expect("a folder");
        let recorded_file = folder.join("Video_2026-12-23_14-05-09.mp4");
        for file in [&recorded_file, &folder.join("Else.mp4")] {
            fs::write(file, "film").expect("a file");
        }
        let now = ostrobar_pill::now();
        let recorder_at = |started| RunningRecorder {
            file: folder.join("mine.mp4"),
            started,
            ..RunningRecorder::default()
        };
        assert_eq!(find_recorded_file(&recorder_at(now)), Some(recorded_file));
        assert_eq!(find_recorded_file(&recorder_at(now - 60_000)), None, "from another recording");
        _ = fs::remove_dir_all(folder);
    }
}
