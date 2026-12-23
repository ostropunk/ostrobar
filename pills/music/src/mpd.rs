//! Talks to MPD in its own protocol about the queue, the playlists and the playback. MPD tells when something
//! changes, through its command `idle`, so the pill never has to ask over and over.

use ostrobar_pill::{Waker, keep};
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
const PATIENCE: Duration = Duration::from_secs(5);
/// The most bytes in a line. If a line is longer, the program at the other end isn't MPD.
const LINE: u64 = 64 * 1024;
/// The kinds of changes that MPD should tell about.
const KINDS: &str = "player playlist options stored_playlist mixer";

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
    pub playing: bool,
    pub shuffle: bool,
    pub repeat: bool,
    pub single: bool,
    /// The place of the current track in the queue, from 0.
    pub at: Option<usize>,
    /// How far into the track MPD is, in seconds.
    pub elapsed: f64,
    pub length: f64,
    /// Samples per second, and bits in each sample.
    pub audio: Option<(u32, u32)>,
    /// The playlist that was last loaded into the queue.
    pub playlist: String,
    /// The version of the queue. MPD changes it each time the queue changes.
    version: String,
}

#[derive(Debug, Clone)]
pub struct Now {
    pub status: Status,
    pub queue: Arc<Vec<Track>>,
    pub playlists: Vec<String>,
    asked: Instant,
}

impl Now {
    /// Returns the position in the track, in seconds.
    pub fn position(&self) -> f64 {
        let gone = if self.status.playing { self.asked.elapsed().as_secs_f64() } else { 0.0 };
        (self.status.elapsed + gone).min(self.status.length)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    /// Plays the track at this place in the queue.
    Play(usize),
    /// Goes to this position in the track, in seconds.
    GoTo(f64),
    Shuffle(bool),
    Repeat(bool),
    Single(bool),
    /// Replaces the queue with this playlist, and plays it from the start.
    Playlist(String),
}

impl Ask {
    fn lines(&self) -> Vec<String> {
        let on = |what: &str, on: bool| vec![format!("{what} {}", u8::from(on))];
        match self {
            Self::Play(at) => vec![format!("play {at}")],
            Self::GoTo(to) => vec![format!("seekcur {to:.1}")],
            Self::Shuffle(is) => on("random", *is),
            Self::Repeat(is) => on("repeat", *is),
            Self::Single(is) => on("single", *is),
            Self::Playlist(name) => vec!["clear".into(), format!("load {}", quoted(name)), "play 0".into()],
        }
    }
}

/// Follows MPD on another thread, for as long as there is an MPD.
#[derive(Debug)]
pub struct Mpd {
    latest: Arc<Mutex<Option<Option<Now>>>>,
    asks: Sender<Vec<Ask>>,
}

impl Mpd {
    pub fn start(waker: Waker) -> Self {
        let latest = Arc::new(Mutex::new(None));
        let its = latest.clone();
        keep("mpd", move |began| {
            let tell = |now: Option<Now>| {
                *its.lock().unwrap_or_else(PoisonError::into_inner) = Some(now);
                waker.wake();
            };
            let done = follow(&tell, began);
            tell(None);
            // If MPD isn't running, that isn't an error.
            match done {
                Err(e) if matches!(e.kind(), io::ErrorKind::ConnectionRefused | io::ErrorKind::NotFound) => {
                    Ok(())
                }
                done => done,
            }
        });
        let (asks, asked) = channel();
        thread::spawn(move || answer(&asked));
        Self { latest, asks }
    }

    /// Returns MPD's state if it has changed since the last call. The inner value is None if MPD isn't
    /// running.
    pub fn take(&self) -> Option<Option<Now>> {
        self.latest.lock().unwrap_or_else(PoisonError::into_inner).take()
    }

    /// Sends the requests to MPD, one after another in this order.
    pub fn ask(&self, what: Vec<Ask>) {
        let _ = self.asks.send(what);
    }
}

fn answer(asked: &Receiver<Vec<Ask>>) {
    while let Ok(all) = asked.recv() {
        let done = Connection::open().and_then(|mut mpd| {
            all.iter().flat_map(Ask::lines).try_for_each(|line| mpd.ask(&line).map(|_| ()))
        });
        if let Err(e) = done {
            eprintln!("mpd: {e}");
        }
    }
}

/// Follows MPD until the connection ends.
fn follow(tell: &dyn Fn(Option<Now>), began: &mut dyn FnMut()) -> io::Result<()> {
    let mut mpd = Connection::open()?;
    began();
    let (mut queue, mut version) = (Arc::new(Vec::new()), None);
    loop {
        let status = status(&mpd.ask("status")?);
        let asked = Instant::now();
        if version.as_ref() != Some(&status.version) {
            queue = Arc::new(tracks(&mpd.ask("playlistinfo")?));
            version = Some(status.version.clone());
        }
        // An MPD that has no folder for playlists answers with an error.
        let playlists = match mpd.ask("listplaylists") {
            Err(e) if e.kind() == io::ErrorKind::Other => Vec::new(),
            answer => playlists(&answer?),
        };
        tell(Some(Now { status, queue: queue.clone(), playlists, asked }));
        mpd.wait()?;
    }
}

type Pairs = Vec<(String, String)>;

trait Stream: Read + Write {
    fn patience(&self, how: Option<Duration>) -> io::Result<()>;
}

impl Stream for TcpStream {
    fn patience(&self, how: Option<Duration>) -> io::Result<()> {
        self.set_read_timeout(how)
    }
}

impl Stream for UnixStream {
    fn patience(&self, how: Option<Duration>) -> io::Result<()> {
        self.set_read_timeout(how)
    }
}

struct Connection(BufReader<Box<dyn Stream>>);

impl Connection {
    /// Connects to MPD in the same place as MPD's own programs do. That is set by `MPD_HOST` and `MPD_PORT`.
    /// `MPD_HOST` can be a host, "password@host", the path of a socket, or "@name" for an abstract socket.
    fn open() -> io::Result<Self> {
        let set = |key: &str| env::var(key).ok().filter(|value| !value.is_empty());
        let host = set("MPD_HOST").unwrap_or_else(|| "localhost".into());
        let port = set("MPD_PORT").and_then(|port| port.parse().ok()).unwrap_or(6600);
        let (password, host) = place(&host);
        let stream: Box<dyn Stream> = if host.starts_with('/') {
            Box::new(UnixStream::connect(host)?)
        } else if let Some(name) = host.strip_prefix('@') {
            Box::new(UnixStream::connect_addr(&SocketAddr::from_abstract_name(name)?)?)
        } else {
            let mut last = io::Error::new(io::ErrorKind::NotFound, "its host isn't known");
            let mut there = None;
            for address in (host, port).to_socket_addrs()? {
                match TcpStream::connect_timeout(&address, PATIENCE) {
                    Ok(stream) => {
                        there = Some(stream);
                        break;
                    }
                    Err(e) => last = e,
                }
            }
            Box::new(there.ok_or(last)?)
        };
        stream.patience(Some(PATIENCE))?;
        let mut mpd = Self(BufReader::new(stream));
        if !mpd.line()?.starts_with("OK MPD") {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "what answers isn't MPD"));
        }
        if let Some(password) = password {
            mpd.ask(&format!("password {}", quoted(password)))?;
        }
        Ok(mpd)
    }

    fn line(&mut self) -> io::Result<String> {
        let mut line = Vec::new();
        self.0.by_ref().take(LINE).read_until(b'\n', &mut line)?;
        if line.pop() != Some(b'\n') {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "it's gone"));
        }
        Ok(String::from_utf8_lossy(&line).into_owned())
    }

    fn ask(&mut self, what: &str) -> io::Result<Pairs> {
        self.0.get_mut().write_all(format!("{what}\n").as_bytes())?;
        let mut all = Vec::new();
        loop {
            let line = self.line()?;
            if line == "OK" {
                return Ok(all);
            }
            if let Some(why) = line.strip_prefix("ACK ") {
                return Err(io::Error::other(why.to_owned()));
            }
            all.extend(line.split_once(": ").map(|(key, value)| (key.to_owned(), value.to_owned())));
        }
    }

    /// Waits until something changes, however long it takes.
    fn wait(&mut self) -> io::Result<()> {
        self.0.get_ref().patience(None)?;
        self.ask(&format!("idle {KINDS}"))?;
        self.0.get_ref().patience(Some(PATIENCE))
    }
}

/// Splits `MPD_HOST` into the password and the host.
fn place(host: &str) -> (Option<&str>, &str) {
    match host.split_once('@') {
        Some((password, host)) if !password.is_empty() => (Some(password), host),
        _ => (None, host),
    }
}

fn quoted(text: &str) -> String {
    // A line break would begin another command.
    let text: String = text.chars().filter(|c| !matches!(c, '\n' | '\r')).collect();
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

fn status(said: &[(String, String)]) -> Status {
    let get = |key: &str| said.iter().find(|(k, _)| k == key).map(|(_, value)| value.as_str());
    let seconds = |key: &str| get(key).and_then(|value| value.parse().ok()).unwrap_or(0.0);
    let on = |key: &str| get(key).is_some_and(|value| value != "0");
    let audio = get("audio").and_then(|audio| {
        let mut parts = audio.split(':');
        // The bits can be "f" instead of a number, and DSD has another format, such as "dsd64:2". Then the
        // audio format isn't shown.
        Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
    });
    Status {
        playing: get("state") == Some("play"),
        shuffle: on("random"),
        repeat: on("repeat"),
        single: on("single"),
        at: get("song").and_then(|at| at.parse().ok()),
        elapsed: seconds("elapsed"),
        length: seconds("duration"),
        audio,
        playlist: get("lastloadedplaylist").unwrap_or_default().into(),
        version: get("playlist").unwrap_or_default().into(),
    }
}

fn tracks(said: &[(String, String)]) -> Vec<Track> {
    let mut all: Vec<Track> = Vec::new();
    for (key, value) in said {
        if key == "file" {
            // The file name is used unless a title follows.
            let title = value.rsplit('/').next().unwrap_or(value).to_owned();
            all.push(Track { title, ..Track::default() });
            continue;
        }
        let Some(track) = all.last_mut() else { continue };
        match key.as_str() {
            "Title" => track.title.clone_from(value),
            "Artist" if track.artist.is_empty() => track.artist.clone_from(value),
            "Artist" => track.artist = format!("{}, {value}", track.artist),
            "Album" => track.album.clone_from(value),
            "duration" => track.length = value.parse().unwrap_or(0.0),
            _ => {}
        }
    }
    all
}

fn playlists(said: &[(String, String)]) -> Vec<String> {
    let mut all: Vec<_> =
        said.iter().filter(|(key, _)| key == "playlist").map(|(_, name)| name.clone()).collect();
    all.sort_by_key(|name| name.to_lowercase());
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(text: &str) -> Pairs {
        text.lines().filter_map(|l| l.split_once(": ")).map(|(k, v)| (k.into(), v.into())).collect()
    }

    #[test]
    fn how_it_plays() {
        let status = status(&said(
            "repeat: 1\nrandom: 0\nsingle: oneshot\nplaylist: 12\nstate: play\nlastloadedplaylist: Evening\n\
             song: 3\nelapsed: 12.345\nduration: 200.5\naudio: 44100:16:2",
        ));
        assert_eq!((status.playing, status.repeat, status.shuffle, status.single), (true, true, false, true));
        assert_eq!((status.at, status.elapsed, status.length), (Some(3), 12.345, 200.5));
        assert_eq!((status.audio, status.playlist.as_str()), (Some((44_100, 16)), "Evening"));
        assert_eq!(super::status(&said("audio: 48000:f:2\nstate: stop")).audio, None);
    }

    #[test]
    fn the_queue() {
        let all = tracks(&said(
            "file: a/one.flac\nTitle: One: more\nArtist: A\nArtist: B\nAlbum: X\nduration: 61.2\nPos: 0\n\
             file: b/two.mp3\nPos: 1",
        ));
        let one = Track { title: "One: more".into(), artist: "A, B".into(), album: "X".into(), length: 61.2 };
        assert_eq!(all, [one, Track { title: "two.mp3".into(), ..Track::default() }]);
    }

    #[test]
    fn names_stay_names() {
        let lines = Ask::Playlist("a \"b\" \\ c\nkill".into()).lines();
        assert_eq!(lines, ["clear", r#"load "a \"b\" \\ ckill""#, "play 0"]);
    }

    #[test]
    fn where_it_is() {
        assert_eq!(place("secret@box"), (Some("secret"), "box"));
        assert_eq!(place("/run/mpd/socket"), (None, "/run/mpd/socket"));
        assert_eq!(place("@mpd"), (None, "@mpd"));
        assert_eq!(place("secret@/run/mpd"), (Some("secret"), "/run/mpd"));
    }
}
