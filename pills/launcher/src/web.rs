//! Opens websites and web searches in the user's browser.

use ostrobar_pill::{
    compositor::{self, Command, Window},
    launch,
};
use std::{process, thread, time::Duration};

/// How long the browser gets to open the tab, before its window is brought to the front.
const OPENS: Duration = Duration::from_millis(500);
/// Used for searches when neither a search address nor a browser is set.
const SEARCH: &str = "https://duckduckgo.com/?q=%s";

/// Returns the full address, if the text is one.
pub fn address(typed: &str) -> Option<String> {
    let typed = typed.trim();
    if typed.is_empty() || typed.contains(char::is_whitespace) {
        return None;
    }
    let low = typed.to_lowercase();
    if ["http://", "https://", "file://"]
        .iter()
        .any(|start| low.len() > start.len() && low.starts_with(start))
    {
        return Some(typed.into());
    }
    let (host, _) = low.split_at(low.find(['/', '?', '#']).unwrap_or(low.len()));
    let (host, port) = host.split_once(':').map_or((host, None), |(host, port)| (host, Some(port)));
    if port.is_some_and(|port| port.is_empty() || !port.bytes().all(|c| c.is_ascii_digit())) {
        return None;
    }
    if host == "localhost" {
        return Some(format!("http://{typed}"));
    }
    // The last part of the name must be letters, so "1.5" isn't an address.
    let parts: Vec<&str> = host.split('.').collect();
    let part = |part: &&str| !part.is_empty() && part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-');
    let last =
        parts.last().is_some_and(|last| last.len() >= 2 && last.bytes().all(|c| c.is_ascii_alphabetic()));
    (parts.len() > 1 && last && parts.iter().all(part)).then(|| format!("https://{typed}"))
}

/// Opens the address in a new tab. `browser` is a command, or empty for the user's default browser.
pub fn open(address: &str, browser: &str) {
    launch(&[if browser.is_empty() { "xdg-open" } else { browser }, address]);
    come_forward(browser);
}

/// Searches the web. `place` is an address with `%s` where the words go. If it is empty, the browser's own
/// search is used, or DuckDuckGo if `browser` is empty too.
pub fn search(words: &str, browser: &str, place: &str) {
    let words = words.trim();
    if place.is_empty() && !browser.is_empty() {
        launch(&[browser, "--search", words]);
        return come_forward(browser);
    }
    let place = if place.is_empty() { SEARCH } else { place };
    open(&place.replacen("%s", &encoded(words), 1), browser);
}

fn encoded(text: &str) -> String {
    let one = |byte: u8| match byte {
        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => char::from(byte).to_string(),
        _ => format!("%{byte:02X}"),
    };
    text.bytes().map(one).collect()
}

/// Brings the browser's window to the front. The tab opens in a window that is already there, and that window
/// doesn't come forward by itself.
fn come_forward(browser: &str) {
    let browser = browser.to_owned();
    thread::spawn(move || {
        thread::sleep(OPENS);
        let browser = if browser.is_empty() { default().unwrap_or_default() } else { browser };
        let Some(compositor) = compositor::current() else { return };
        let done = compositor.state().and_then(|state| match its_window(&state.windows, &browser) {
            Some(window) => compositor.send(Command::FocusWindow(&window.id)),
            None => Ok(()),
        });
        done.unwrap_or_else(|e| eprintln!("the browser isn't gone to: {e}"));
    });
}

/// Returns the name of the default browser's desktop file, such as "zen". It is used to find the browser's
/// window.
fn default() -> Option<String> {
    let out = process::Command::new("xdg-settings").args(["get", "default-web-browser"]).output().ok()?;
    Some(String::from_utf8(out.stdout).ok()?.trim().trim_end_matches(".desktop").into())
}

/// Finds the browser's window. The name of the window's app may be part of the browser's command, or the
/// other way round, as "zen" is part of "zen-browser".
fn its_window<'a>(windows: &'a [Window], browser: &str) -> Option<&'a Window> {
    let name = browser.rsplit('/').next().unwrap_or_default().to_lowercase();
    windows.iter().find(|window| {
        let app = window.app.to_lowercase();
        !name.is_empty() && !app.is_empty() && (name.contains(&app) || app.contains(&name))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_an_address() {
        let is = |typed: &str| address(typed).unwrap_or_default();
        assert_eq!(is("svt.se"), "https://svt.se");
        assert_eq!(is(" www.a-b.co.uk/x?y=1#z "), "https://www.a-b.co.uk/x?y=1#z");
        assert_eq!(is("HTTPS://Svt.se/A"), "HTTPS://Svt.se/A");
        assert_eq!(is("localhost:8080/a"), "http://localhost:8080/a");
        assert_eq!(is("example.com:81"), "https://example.com:81");
        for not in
            ["", "firefox", "1.5", "a b.se", "svt.", ".se", "a..se", "x.y", "a.se:b", "https://", "me@a.se"]
        {
            assert_eq!(is(not), "", "{not}");
        }
    }

    #[test]
    fn words_in_an_address() {
        assert_eq!(encoded("å b&c"), "%C3%A5%20b%26c");
    }

    #[test]
    fn whose_window() {
        let window = |app: &str| Window { app: app.into(), ..Window::default() };
        let all = [window("kitty"), window("zen"), window("org.mozilla.firefox")];
        let of = |browser| its_window(&all, browser).map(|w| w.app.as_str());
        assert_eq!(
            (of("zen-browser"), of("/usr/bin/firefox"), of("")),
            (Some("zen"), Some("org.mozilla.firefox"), None)
        );
    }
}
