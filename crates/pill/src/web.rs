//! Asking an outside service, one way for every pill: it's told who asks and where its makers can be reached, as the
//! services' terms want, and it has only so long to answer. Through the `curl` program: the system's own certificates
//! and fixes, and nothing of it in the pills.

use crate::launch;
use std::{
    fmt,
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const PAGE: &str = "https://github.com/ostropunk/ostrobar";
/// In seconds, all of it.
const PATIENCE: u32 = 20;
/// In bytes.
const MOST: u32 = 16 * 1024 * 1024;

/// Who asks: "ostrobar-weather/0.1.0 (+https://…)". `OSTROBAR_CONTACT` stands in for the page.
pub fn agent(part: &str) -> String {
    let page = std::env::var("OSTROBAR_CONTACT").ok().filter(|page| !page.is_empty());
    format!("ostrobar-{part}/{} (+{})", env!("CARGO_PKG_VERSION"), page.as_deref().unwrap_or(PAGE))
}

/// Opens a page in the user's browser, which lives on without the pill.
pub fn open(page: &str) {
    launch(&["xdg-open", page]);
}

/// A text as a part of an address.
pub fn escaped(text: &str) -> String {
    let one = |b: u8| match b {
        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'-' | b',' => char::from(b).to_string(),
        _ => format!("%{b:02X}"),
    };
    text.bytes().map(one).collect()
}

#[derive(Debug)]
pub enum Trouble {
    /// There's no `curl`.
    Tool(io::Error),
    /// Nobody answered, in curl's words.
    Away(String),
    /// Another status than it should be, and what came with it.
    Refused { status: u16, text: String },
}

/// (Without the address: it may say where the user is.)
impl fmt::Display for Trouble {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Tool(e) => write!(f, "curl can't be started: {e}"),
            Self::Away(why) => f.write_str(why),
            Self::Refused { status, .. } => write!(f, "the answer is {status}"),
        }
    }
}

/// What's asked for, at an https address.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Request {
    pub address: String,
    /// More of them: "ET-Client-Name: ostrobar-departures".
    pub headers: Vec<String>,
    /// Sent as JSON, if no header says otherwise; none: it only asks.
    pub body: Option<String>,
    /// Another than GET, or POST with a body.
    pub method: String,
    /// A name and a password.
    pub login: Option<(String, String)>,
}

pub fn get(address: &str, agent: &str) -> Result<String, Trouble> {
    ask(&Request { address: address.into(), ..Request::default() }, agent)
}

/// What's there (a picture), into a file. It takes a while, as `ask`.
pub fn save(address: &str, agent: &str, file: &Path) -> Result<(), Trouble> {
    let request = Request { address: address.into(), ..Request::default() };
    run(format!("{}output = {}\n", config(&request, agent), quoted(&file.to_string_lossy()))).map(|_| ())
}

/// Several of them from one server, over one connection: which of the files are there now is for the caller to see.
pub fn save_all(all: &[(String, PathBuf)], agent: &str) -> Result<(), Trouble> {
    let Some(((first, file), more)) = all.split_first() else { return Ok(()) };
    let request = Request { address: first.clone(), ..Request::default() };
    let output = |file: &Path| format!("output = {}\n", quoted(&file.to_string_lossy()));
    // (an answer that says no isn't a picture)
    let mut config = format!("{}fail\nremove-on-error\n{}", config(&request, agent), output(file));
    for (address, file) in more {
        config += &format!("url = {}\n{}", quoted(address), output(file));
    }
    run(config).map(|_| ())
}

/// It takes a while: not for the pill's own thread.
pub fn ask(request: &Request, agent: &str) -> Result<String, Trouble> {
    run(config(request, agent))
}

fn run(config: String) -> Result<String, Trouble> {
    let mut curl = Command::new("curl");
    // (what it asks for comes on its input: what's on its command line, every program here can read)
    curl.args(["--disable", "--config", "-"]);
    curl.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = curl.spawn().map_err(Trouble::Tool)?;
    let asked = child.stdin.take().map_or(Ok(()), |mut to| to.write_all(config.as_bytes()));
    // (one that ended before it read all says why itself)
    if let Err(e) = asked.or_else(|e| if e.kind() == io::ErrorKind::BrokenPipe { Ok(()) } else { Err(e) }) {
        let _ = child.kill();
        let _ = child.wait();
        return Err(Trouble::Tool(e));
    }
    let given = child.wait_with_output().map_err(Trouble::Tool)?;
    if !given.status.success() {
        let why = String::from_utf8_lossy(&given.stderr).trim().to_owned();
        return Err(Trouble::Away(if why.is_empty() { format!("curl: {}", given.status) } else { why }));
    }
    read(&String::from_utf8_lossy(&given.stdout))
}

fn config(request: &Request, agent: &str) -> String {
    let mut more: String = request.headers.iter().map(|h| format!("header = {}\n", quoted(h))).collect();
    if let Some(body) = &request.body {
        if !request.headers.iter().any(|h| h.starts_with("Content-Type:")) {
            more += "header = \"Content-Type: application/json\"\n";
        }
        more += &format!("data-raw = {}\n", quoted(body));
    }
    if !request.method.is_empty() {
        more += &format!("request = {}\n", quoted(&request.method));
    }
    if let Some((name, password)) = &request.login {
        more += &format!("user = {}\n", quoted(&format!("{name}:{password}")));
    }
    format!(
        "url = {}\nuser-agent = {}\nproto = \"=https\"\nmax-time = {PATIENCE}\nmax-filesize = {MOST}\n\
         silent\nshow-error\ncompressed\ngloboff\nwrite-out = \"\\n%{{http_code}}\"\n{more}",
        quoted(&request.address),
        quoted(agent)
    )
}

/// As curl's config has a text: on one line, whatever's in it.
fn quoted(text: &str) -> String {
    let inside: String = text.chars().filter(|c| !c.is_control()).collect();
    format!("\"{}\"", inside.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The status is on a line of its own after the answer.
fn read(given: &str) -> Result<String, Trouble> {
    let (text, status) = given.rsplit_once('\n').unwrap_or_default();
    match status.trim().parse().unwrap_or(0) {
        200..=299 => Ok(text.into()),
        status => Err(Trouble::Refused { status, text: text.into() }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_in_a_text_becomes_another_setting() {
        let request = Request {
            address: "https://x/?a=\"b\"".into(),
            headers: vec!["A: b\nurl = c".into()],
            body: Some("{\"a\": \"@b\"}".into()),
            ..Request::default()
        };
        let config = config(&request, "me \\ \"you\"\nurl = \"https://y\"");
        let lines: Vec<_> = config.lines().collect();
        assert_eq!(lines[0], r#"url = "https://x/?a=\"b\"""#);
        assert_eq!(lines[1], r#"user-agent = "me \\ \"you\"url = \"https://y\"""#);
        assert!(
            lines.contains(&r#"header = "A: burl = c""#)
                && lines.contains(&r#"data-raw = "{\"a\": \"@b\"}""#)
        );
        assert_eq!(lines.iter().filter(|line| line.starts_with("url")).count(), 1);
    }

    #[test]
    fn the_status_is_read_apart_from_the_answer() {
        assert_eq!(read("{\n}\n200").ok().as_deref(), Some("{\n}"));
        assert!(matches!(read("gone\n404"), Err(Trouble::Refused { status: 404, text }) if text == "gone"));
        assert!(matches!(read(""), Err(Trouble::Refused { status: 0, .. })));
    }
}
