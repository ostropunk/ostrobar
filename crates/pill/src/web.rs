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

const PROJECT_PAGE: &str = "https://github.com/ostropunk/ostrobar";
/// The time limit for a whole request, in seconds.
const TIME_LIMIT_SECONDS: u32 = 20;
/// The most that is read of an answer, in bytes.
const MAX_ANSWER_BYTES: u32 = 16 * 1024 * 1024;

/// Says who is asking, such as "ostrobar-weather/0.1.0 (+https://…)". `OSTROBAR_CONTACT` can replace the
/// address of the page.
pub fn user_agent(pill: &str) -> String {
    let page = std::env::var("OSTROBAR_CONTACT").ok().filter(|page| !page.is_empty());
    format!("ostrobar-{pill}/{} (+{})", env!("CARGO_PKG_VERSION"), page.as_deref().unwrap_or(PROJECT_PAGE))
}

/// Opens a page in the user's browser. The browser stays open when the pill ends.
pub fn open_in_browser(page: &str) {
    launch(&["xdg-open", page]);
}

/// Escapes a text so that it can be part of an address.
pub fn percent_encode(text: &str) -> String {
    let encode_byte = |b: u8| match b {
        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'-' | b',' => char::from(b).to_string(),
        _ => format!("%{b:02X}"),
    };
    text.bytes().map(encode_byte).collect()
}

#[derive(Debug)]
pub enum RequestError {
    /// `curl` couldn't be started.
    CurlFailed(io::Error),
    /// There was no answer. The text is curl's explanation.
    NoAnswer(String),
    /// The service answered with an error. `text` is what it sent.
    ErrorStatus { status: u16, text: String },
}

/// The address is left out, since it may say where the user is.
impl fmt::Display for RequestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CurlFailed(e) => write!(f, "curl can't be started: {e}"),
            Self::NoAnswer(reason) => f.write_str(reason),
            Self::ErrorStatus { status, .. } => write!(f, "the answer is {status}"),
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

pub fn get(address: &str, user_agent: &str) -> Result<String, RequestError> {
    send(&Request { address: address.into(), ..Request::default() }, user_agent)
}

/// Saves what is at an address, such as a picture, to a file. It takes a while, as `send` does.
pub fn download(address: &str, user_agent: &str, file: &Path) -> Result<(), RequestError> {
    let request = Request { address: address.into(), ..Request::default() };
    let config = curl_config(&request, user_agent);
    let result = run_curl(format!("{config}output = {}\n", quote_for_curl(&file.to_string_lossy())));
    if result.is_err() {
        // Otherwise the server's error page would be left in the file. There may be no file.
        let _ = std::fs::remove_file(file);
    }
    result.map(drop)
}

/// Saves several things from one server, over a single connection. Some of them may fail, so the caller must
/// check which files exist.
pub fn download_all(downloads: &[(String, PathBuf)], user_agent: &str) -> Result<(), RequestError> {
    let Some(((first_address, first_file), other_downloads)) = downloads.split_first() else { return Ok(()) };
    let request = Request { address: first_address.clone(), ..Request::default() };
    let output_option = |file: &Path| format!("output = {}\n", quote_for_curl(&file.to_string_lossy()));
    // Don't save an error page as a picture.
    let mut config =
        format!("{}fail\nremove-on-error\n{}", curl_config(&request, user_agent), output_option(first_file));
    for (address, file) in other_downloads {
        config += &format!("url = {}\n{}", quote_for_curl(address), output_option(file));
    }
    run_curl(config).map(|_| ())
}

/// Sends a request and returns the answer. It takes a while, so don't call it on the pill's main thread.
pub fn send(request: &Request, user_agent: &str) -> Result<String, RequestError> {
    run_curl(curl_config(request, user_agent))
}

fn run_curl(config: String) -> Result<String, RequestError> {
    let mut curl = Command::new("curl");
    // The request is written to curl's stdin, because every program on the computer can read a command line.
    curl.args(["--disable", "--config", "-"]);
    curl.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = curl.spawn().map_err(RequestError::CurlFailed)?;
    let write_result = child.stdin.take().map_or(Ok(()), |mut stdin| stdin.write_all(config.as_bytes()));
    // If curl ended before it had read everything, its own message says why.
    if let Err(e) =
        write_result.or_else(|e| if e.kind() == io::ErrorKind::BrokenPipe { Ok(()) } else { Err(e) })
    {
        let _ = child.kill();
        let _ = child.wait();
        return Err(RequestError::CurlFailed(e));
    }
    let output = child.wait_with_output().map_err(RequestError::CurlFailed)?;
    if !output.status.success() {
        let reason = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(RequestError::NoAnswer(if reason.is_empty() {
            format!("curl: {}", output.status)
        } else {
            reason
        }));
    }
    split_status(&String::from_utf8_lossy(&output.stdout))
}

fn curl_config(request: &Request, user_agent: &str) -> String {
    let mut options: String =
        request.headers.iter().map(|h| format!("header = {}\n", quote_for_curl(h))).collect();
    if let Some(body) = &request.body {
        if !request.headers.iter().any(|h| h.starts_with("Content-Type:")) {
            options += "header = \"Content-Type: application/json\"\n";
        }
        options += &format!("data-raw = {}\n", quote_for_curl(body));
    }
    if !request.method.is_empty() {
        options += &format!("request = {}\n", quote_for_curl(&request.method));
    }
    if let Some((name, password)) = &request.login {
        options += &format!("user = {}\n", quote_for_curl(&format!("{name}:{password}")));
    }
    format!(
        "url = {}\nuser-agent = {}\nproto = \"=https\"\nmax-time = {TIME_LIMIT_SECONDS}\nmax-filesize = {MAX_ANSWER_BYTES}\n\
         silent\nshow-error\ncompressed\ngloboff\nwrite-out = \"\\n%{{http_code}}\"\n{options}",
        quote_for_curl(&request.address),
        quote_for_curl(user_agent)
    )
}

/// Writes a text as curl's config needs it, on a single line whatever it contains.
fn quote_for_curl(text: &str) -> String {
    let printable_text: String = text.chars().filter(|c| !c.is_control()).collect();
    format!("\"{}\"", printable_text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Splits what curl printed. The status is on a line of its own after the answer.
fn split_status(output: &str) -> Result<String, RequestError> {
    let (text, status) = output.rsplit_once('\n').unwrap_or_default();
    match status.trim().parse().unwrap_or(0) {
        200..=299 => Ok(text.into()),
        status => Err(RequestError::ErrorStatus { status, text: text.into() }),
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
        let config = curl_config(&request, "me \\ \"you\"\nurl = \"https://y\"");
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
    fn a_text_is_encoded_for_an_address() {
        assert_eq!(percent_encode("å b&c"), "%C3%A5%20b%26c");
    }

    #[test]
    fn a_failed_download_leaves_no_file() {
        let file = std::env::temp_dir().join(format!("ostrobar-download-{}", std::process::id()));
        std::fs::write(&file, "half a picture").expect("written");
        // curl may only use https, so this never leaves the computer.
        assert!(download("http://127.0.0.1/picture", "test", &file).is_err());
        assert!(!file.exists());
    }

    #[test]
    fn the_status_is_read_apart_from_the_answer() {
        assert_eq!(split_status("{\n}\n200").ok().as_deref(), Some("{\n}"));
        assert!(
            matches!(split_status("gone\n404"), Err(RequestError::ErrorStatus { status: 404, text }) if text == "gone")
        );
        assert!(matches!(split_status(""), Err(RequestError::ErrorStatus { status: 0, .. })));
    }
}
