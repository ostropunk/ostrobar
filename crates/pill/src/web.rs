//! Asks services on the web, in the same way for every pill. As the services' terms require, each request
//! says who is asking and how to reach the authors. Every request has a time limit.
//!
//! It uses the `curl` program, which has the system's own certificates and security updates, so that the
//! pills need no network code.

use crate::launch;
use std::{
    fmt,
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const PAGE: &str = "https://github.com/ostropunk/ostrobar";
/// The time limit for a whole request, in seconds.
const PATIENCE: u32 = 20;
/// The most that is read of an answer, in bytes.
const MOST: u32 = 16 * 1024 * 1024;

/// Says who is asking, such as "ostrobar-weather/0.1.0 (+https://…)". `OSTROBAR_CONTACT` can replace the
/// address of the page.
pub fn agent(part: &str) -> String {
    let page = std::env::var("OSTROBAR_CONTACT").ok().filter(|page| !page.is_empty());
    format!("ostrobar-{part}/{} (+{})", env!("CARGO_PKG_VERSION"), page.as_deref().unwrap_or(PAGE))
}

/// Opens a page in the user's browser. The browser stays open when the pill ends.
pub fn open(page: &str) {
    launch(&["xdg-open", page]);
}

/// Escapes a text so that it can be part of an address.
pub fn escaped(text: &str) -> String {
    let one = |b: u8| match b {
        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'-' | b',' => char::from(b).to_string(),
        _ => format!("%{b:02X}"),
    };
    text.bytes().map(one).collect()
}

#[derive(Debug)]
pub enum Trouble {
    /// `curl` couldn't be started.
    Tool(io::Error),
    /// There was no answer. The text is curl's explanation.
    Away(String),
    /// The service answered with an error. `text` is what it sent.
    Refused { status: u16, text: String },
}

/// The address is left out, since it may say where the user is.
impl fmt::Display for Trouble {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Tool(e) => write!(f, "curl can't be started: {e}"),
            Self::Away(why) => f.write_str(why),
            Self::Refused { status, .. } => write!(f, "the answer is {status}"),
        }
    }
}

/// A request to an https address.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Request {
    pub address: String,
    /// Extra headers, such as "ET-Client-Name: ostrobar-departures".
    pub headers: Vec<String>,
    /// What to send. It is sent as JSON unless a header says otherwise. With `None`, nothing is sent.
    pub body: Option<String>,
    /// The HTTP method. If it is empty, it is GET, or POST when there is a body.
    pub method: String,
    /// A user name and a password.
    pub login: Option<(String, String)>,
}

pub fn get(address: &str, agent: &str) -> Result<String, Trouble> {
    ask(&Request { address: address.into(), ..Request::default() }, agent)
}

/// Saves what is at an address, such as a picture, to a file. It takes a while, as `ask` does.
pub fn save(address: &str, agent: &str, file: &Path) -> Result<(), Trouble> {
    let request = Request { address: address.into(), ..Request::default() };
    run(format!("{}output = {}\n", config(&request, agent), quoted(&file.to_string_lossy()))).map(|_| ())
}

/// Saves several things from one server, over a single connection. Some of them may fail, so the caller must
/// check which files exist.
pub fn save_all(all: &[(String, PathBuf)], agent: &str) -> Result<(), Trouble> {
    let Some(((first, file), more)) = all.split_first() else { return Ok(()) };
    let request = Request { address: first.clone(), ..Request::default() };
    let output = |file: &Path| format!("output = {}\n", quoted(&file.to_string_lossy()));
    // Don't save an error page as a picture.
    let mut config = format!("{}fail\nremove-on-error\n{}", config(&request, agent), output(file));
    for (address, file) in more {
        config += &format!("url = {}\n{}", quoted(address), output(file));
    }
    run(config).map(|_| ())
}

/// Sends a request and returns the answer. It takes a while, so don't call it on the pill's main thread.
pub fn ask(request: &Request, agent: &str) -> Result<String, Trouble> {
    run(config(request, agent))
}

fn run(config: String) -> Result<String, Trouble> {
    let mut curl = Command::new("curl");
    // The request is written to curl's stdin, because every program on the computer can read a command line.
    curl.args(["--disable", "--config", "-"]);
    curl.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = curl.spawn().map_err(Trouble::Tool)?;
    let asked = child.stdin.take().map_or(Ok(()), |mut to| to.write_all(config.as_bytes()));
    // If curl ended before it had read everything, its own message says why.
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

/// Writes a text as curl's config needs it, on a single line whatever it contains.
fn quoted(text: &str) -> String {
    let inside: String = text.chars().filter(|c| !c.is_control()).collect();
    format!("\"{}\"", inside.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Splits what curl printed. The status is on a line of its own after the answer.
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
