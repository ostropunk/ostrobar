//! Talks to MPD in its own protocol about the queue, the playlists and the playback. MPD tells when something
//! changes, through its command `idle`, so the pill never has to ask over and over.

use ostrobar_pill::{Waker, keep_running};
use std::{
    env,
    io::{self, BufRead, BufReader, Read, Write},
    net::{TcpStream, ToSocketAddrs},
    os::{
        linux::net::SocketAddrExt,
        unix::net::{SocketAddr, UnixStream},
    },
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{Receiver, Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};

/// How long MPD gets to answer.
const TIME_LIMIT: Duration = Duration::from_secs(5);
/// The most bytes in a line. If a line is longer, the program at the other end isn't MPD.
const MAX_LINE_BYTES: u64 = 64 * 1024;
/// The kinds of changes that MPD should tell about.
const WATCHED_CHANGES: &str = "player playlist options stored_playlist mixer";

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub album: String,
    /// In seconds.
    pub length: f64,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Status {
    pub is_playing: bool,
    pub shuffle: bool,
    pub repeat: bool,
    pub single: bool,
    /// The place of the current track in the queue, from 0.
    pub current_index: Option<usize>,
    /// How far into the track MPD is, in seconds.
    pub elapsed: f64,
    pub length: f64,
    /// Samples per second, and bits in each sample.
    pub audio_format: Option<(u32, u32)>,
    /// The playlist that was last loaded into the queue.
    pub last_loaded_playlist: String,
    /// The version of the queue. MPD changes it each time the queue changes.
    queue_version: String,
}

#[derive(Debug, Clone)]
pub struct MpdState {
    pub status: Status,
    pub queue: Arc<Vec<Track>>,
    pub playlists: Vec<String>,
    read_at: Instant,
}

impl MpdState {
    /// Returns the position in the track, in seconds.
    pub fn position(&self) -> f64 {
        let seconds_since_read =
            if self.status.is_playing { self.read_at.elapsed().as_secs_f64() } else { 0.0 };
        (self.status.elapsed + seconds_since_read).min(self.status.length)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum MpdRequest {
    /// Plays the track at this place in the queue.
    Play(usize),
    /// Goes to this position in the track, in seconds.
    SeekTo(f64),
    Shuffle(bool),
    Repeat(bool),
    Single(bool),
    /// Replaces the queue with this playlist, and plays it from the start.
    PlayPlaylist(String),
}

impl MpdRequest {
    fn command_lines(&self) -> Vec<String> {
        let switch_line =
            |setting_name: &str, is_on: bool| vec![format!("{setting_name} {}", u8::from(is_on))];
        match self {
            Self::Play(index) => vec![format!("play {index}")],
            Self::SeekTo(position) => vec![format!("seekcur {position:.1}")],
            Self::Shuffle(is_on) => switch_line("random", *is_on),
            Self::Repeat(is_on) => switch_line("repeat", *is_on),
            Self::Single(is_on) => switch_line("single", *is_on),
            Self::PlayPlaylist(name) => {
                vec!["clear".into(), format!("load {}", quote(name)), "play 0".into()]
            }
        }
    }
}

/// Follows MPD on another thread, for as long as there is an MPD.
#[derive(Debug)]
pub struct MpdClient {
    latest_state: Arc<Mutex<Option<Option<MpdState>>>>,
    request_sender: Sender<Vec<MpdRequest>>,
}

impl MpdClient {
    pub fn start(waker: Waker) -> Self {
        let latest_state = Arc::new(Mutex::new(None));
        let latest_state_clone = latest_state.clone();
        keep_running("mpd", move |on_connected| {
            let report_state = |state: Option<MpdState>| {
                *latest_state_clone.lock().unwrap_or_else(PoisonError::into_inner) = Some(state);
                waker.wake();
            };
            let result = follow_mpd(&report_state, on_connected);
            report_state(None);
            // If MPD isn't running, that isn't an error.
            match result {
                Err(e) if matches!(e.kind(), io::ErrorKind::ConnectionRefused | io::ErrorKind::NotFound) => {
                    Ok(())
                }
                result => result,
            }
        });
        let (request_sender, request_receiver) = channel();
        thread::spawn(move || send_requests(&request_receiver));
        Self { latest_state, request_sender }
    }

    /// Returns MPD's state if it has changed since the last call. The inner value is None if MPD isn't
    /// running.
    pub fn take_latest(&self) -> Option<Option<MpdState>> {
        self.latest_state.lock().unwrap_or_else(PoisonError::into_inner).take()
    }

    /// Sends the requests to MPD, one after another in this order.
    pub fn send(&self, requests: Vec<MpdRequest>) {
        let _ = self.request_sender.send(requests);
    }
}

fn send_requests(request_receiver: &Receiver<Vec<MpdRequest>>) {
    while let Ok(requests) = request_receiver.recv() {
        let result = Connection::open().and_then(|mut connection| {
            requests
                .iter()
                .flat_map(MpdRequest::command_lines)
                .try_for_each(|line| connection.run_command(&line).map(|_| ()))
        });
        if let Err(e) = result {
            eprintln!("mpd: {e}");
        }
    }
}

/// Follows MPD until the connection ends.
fn follow_mpd(report_state: &dyn Fn(Option<MpdState>), on_connected: &mut dyn FnMut()) -> io::Result<()> {
    let mut connection = Connection::open()?;
    on_connected();
    let (mut queue, mut queue_version) = (Arc::new(Vec::new()), None);
    loop {
        let status = read_status(&connection.run_command("status")?);
        let read_at = Instant::now();
        if queue_version.as_ref() != Some(&status.queue_version) {
            queue = Arc::new(read_tracks(&connection.run_command("playlistinfo")?));
            queue_version = Some(status.queue_version.clone());
        }
        // An MPD that has no folder for playlists answers with an error.
        let playlists = match connection.run_command("listplaylists") {
            Err(e) if e.kind() == io::ErrorKind::Other => Vec::new(),
            answer => read_playlists(&answer?),
        };
        report_state(Some(MpdState { status, queue: queue.clone(), playlists, read_at }));
        connection.wait_for_change()?;
    }
}

type KeyValuePairs = Vec<(String, String)>;

trait Stream: Read + Write {
    fn set_time_limit(&self, time_limit: Option<Duration>) -> io::Result<()>;
}

impl Stream for TcpStream {
    fn set_time_limit(&self, time_limit: Option<Duration>) -> io::Result<()> {
        self.set_read_timeout(time_limit)
    }
}

impl Stream for UnixStream {
    fn set_time_limit(&self, time_limit: Option<Duration>) -> io::Result<()> {
        self.set_read_timeout(time_limit)
    }
}

struct Connection(BufReader<Box<dyn Stream>>);

impl Connection {
    /// Connects to MPD in the same place as MPD's own programs do. That is set by `MPD_HOST` and `MPD_PORT`.
    /// `MPD_HOST` can be a host, "password@host", the path of a socket, or "@name" for an abstract socket.
    fn open() -> io::Result<Self> {
        let variable = |key: &str| env::var(key).ok().filter(|value| !value.is_empty());
        let host = variable("MPD_HOST").unwrap_or_else(|| "localhost".into());
        let port = variable("MPD_PORT").and_then(|port| port.parse().ok()).unwrap_or(6600);
        let (password, host) = split_password_and_host(&host);
        let stream: Box<dyn Stream> = if host.starts_with('/') {
            Box::new(UnixStream::connect(host)?)
        } else if let Some(name) = host.strip_prefix('@') {
            Box::new(UnixStream::connect_addr(&SocketAddr::from_abstract_name(name)?)?)
        } else {
            let mut last_error = io::Error::new(io::ErrorKind::NotFound, "its host isn't known");
            let mut connected_stream = None;
            for address in (host, port).to_socket_addrs()? {
                match TcpStream::connect_timeout(&address, TIME_LIMIT) {
                    Ok(stream) => {
                        connected_stream = Some(stream);
                        break;
                    }
                    Err(e) => last_error = e,
                }
            }
            Box::new(connected_stream.ok_or(last_error)?)
        };
        stream.set_time_limit(Some(TIME_LIMIT))?;
        let mut connection = Self(BufReader::new(stream));
        if !connection.read_line()?.starts_with("OK MPD") {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "what answers isn't MPD"));
        }
        if let Some(password) = password {
            connection.run_command(&format!("password {}", quote(password)))?;
        }
        Ok(connection)
    }

    fn read_line(&mut self) -> io::Result<String> {
        let mut line = Vec::new();
        self.0.by_ref().take(MAX_LINE_BYTES).read_until(b'\n', &mut line)?;
        if line.pop() != Some(b'\n') {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "it's gone"));
        }
        Ok(String::from_utf8_lossy(&line).into_owned())
    }

    fn run_command(&mut self, command: &str) -> io::Result<KeyValuePairs> {
        self.0.get_mut().write_all(format!("{command}\n").as_bytes())?;
        let mut pairs = Vec::new();
        loop {
            let line = self.read_line()?;
            if line == "OK" {
                return Ok(pairs);
            }
            if let Some(problem) = line.strip_prefix("ACK ") {
                return Err(io::Error::other(problem.to_owned()));
            }
            pairs.extend(line.split_once(": ").map(|(key, value)| (key.to_owned(), value.to_owned())));
        }
    }

    /// Waits until something changes, however long it takes.
    fn wait_for_change(&mut self) -> io::Result<()> {
        self.0.get_ref().set_time_limit(None)?;
        self.run_command(&format!("idle {WATCHED_CHANGES}"))?;
        self.0.get_ref().set_time_limit(Some(TIME_LIMIT))
    }
}

/// Splits `MPD_HOST` into the password and the host.
fn split_password_and_host(host: &str) -> (Option<&str>, &str) {
    match host.split_once('@') {
        Some((password, host)) if !password.is_empty() => (Some(password), host),
        _ => (None, host),
    }
}

fn quote(text: &str) -> String {
    // A line break would begin another command.
    let text: String = text.chars().filter(|c| !matches!(c, '\n' | '\r')).collect();
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

fn read_status(pairs: &[(String, String)]) -> Status {
    let value_of = |key: &str| pairs.iter().find(|(k, _)| k == key).map(|(_, value)| value.as_str());
    let seconds = |key: &str| value_of(key).and_then(|value| value.parse().ok()).unwrap_or(0.0);
    let is_on = |key: &str| value_of(key).is_some_and(|value| value != "0");
    let audio_format = value_of("audio").and_then(|audio| {
        let mut parts = audio.split(':');
        // The bits can be "f" instead of a number, and DSD has another format, such as "dsd64:2". Then the
        // audio format isn't shown.
        Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
    });
    Status {
        is_playing: value_of("state") == Some("play"),
        shuffle: is_on("random"),
        repeat: is_on("repeat"),
        single: is_on("single"),
        current_index: value_of("song").and_then(|index| index.parse().ok()),
        elapsed: seconds("elapsed"),
        length: seconds("duration"),
        audio_format,
        last_loaded_playlist: value_of("lastloadedplaylist").unwrap_or_default().into(),
        queue_version: value_of("playlist").unwrap_or_default().into(),
    }
}

fn read_tracks(pairs: &[(String, String)]) -> Vec<Track> {
    let mut tracks: Vec<Track> = Vec::new();
    for (key, value) in pairs {
        if key == "file" {
            // The file name is used unless a title follows.
            let title = value.rsplit('/').next().unwrap_or(value).to_owned();
            tracks.push(Track { title, ..Track::default() });
            continue;
        }
        let Some(track) = tracks.last_mut() else { continue };
        match key.as_str() {
            "Title" => track.title.clone_from(value),
            "Artist" if track.artist.is_empty() => track.artist.clone_from(value),
            "Artist" => track.artist = format!("{}, {value}", track.artist),
            "Album" => track.album.clone_from(value),
            "duration" => track.length = value.parse().unwrap_or(0.0),
            _ => {}
        }
    }
    tracks
}

fn read_playlists(pairs: &[(String, String)]) -> Vec<String> {
    let mut names: Vec<_> =
        pairs.iter().filter(|(key, _)| key == "playlist").map(|(_, name)| name.clone()).collect();
    names.sort_by_key(|name| name.to_lowercase());
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to_pairs(text: &str) -> KeyValuePairs {
        text.lines().filter_map(|line| line.split_once(": ")).map(|(k, v)| (k.into(), v.into())).collect()
    }

    #[test]
    fn the_status_is_read() {
        let status = read_status(&to_pairs(
            "repeat: 1\nrandom: 0\nsingle: oneshot\nplaylist: 12\nstate: play\nlastloadedplaylist: Evening\n\
             song: 3\nelapsed: 12.345\nduration: 200.5\naudio: 44100:16:2",
        ));
        assert_eq!(
            (status.is_playing, status.repeat, status.shuffle, status.single),
            (true, true, false, true)
        );
        assert_eq!((status.current_index, status.elapsed, status.length), (Some(3), 12.345, 200.5));
        assert_eq!(
            (status.audio_format, status.last_loaded_playlist.as_str()),
            (Some((44_100, 16)), "Evening")
        );
        assert_eq!(super::read_status(&to_pairs("audio: 48000:f:2\nstate: stop")).audio_format, None);
    }

    #[test]
    fn the_queue_is_read() {
        let tracks = read_tracks(&to_pairs(
            "file: a/one.flac\nTitle: One: more\nArtist: A\nArtist: B\nAlbum: X\nduration: 61.2\nPos: 0\n\
             file: b/two.mp3\nPos: 1",
        ));
        let first_track =
            Track { title: "One: more".into(), artist: "A, B".into(), album: "X".into(), length: 61.2 };
        assert_eq!(tracks, [first_track, Track { title: "two.mp3".into(), ..Track::default() }]);
    }

    #[test]
    fn a_playlist_name_cannot_add_a_command() {
        let lines = MpdRequest::PlayPlaylist("a \"b\" \\ c\nkill".into()).command_lines();
        assert_eq!(lines, ["clear", r#"load "a \"b\" \\ ckill""#, "play 0"]);
    }

    #[test]
    fn the_password_is_split_from_the_host() {
        assert_eq!(split_password_and_host("secret@box"), (Some("secret"), "box"));
        assert_eq!(split_password_and_host("/run/mpd/socket"), (None, "/run/mpd/socket"));
        assert_eq!(split_password_and_host("@mpd"), (None, "@mpd"));
        assert_eq!(split_password_and_host("secret@/run/mpd"), (Some("secret"), "/run/mpd"));
    }
}
