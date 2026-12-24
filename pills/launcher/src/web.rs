//! Opens websites and web searches in the user's browser.

use ostrobar_pill::{
    compositor::{self, Command, Window},
    launch, output_of,
    web::percent_encode,
};
use std::{thread, time::Duration};

/// How long the browser gets to open the tab, before its window is brought to the front.
const TAB_OPENING_TIME: Duration = Duration::from_millis(500);
/// Used for searches when neither a search address nor a browser is set.
const DEFAULT_SEARCH_ADDRESS: &str = "https://duckduckgo.com/?q=%s";

/// Returns the full address, if the text is one.
pub fn full_address(typed_text: &str) -> Option<String> {
    let typed_text = typed_text.trim();
    if typed_text.is_empty() || typed_text.contains(char::is_whitespace) {
        return None;
    }
    let lowercase = typed_text.to_lowercase();
    if ["http://", "https://", "file://"]
        .iter()
        .any(|prefix| lowercase.len() > prefix.len() && lowercase.starts_with(prefix))
    {
        return Some(typed_text.into());
    }
    let (host, _) = lowercase.split_at(lowercase.find(['/', '?', '#']).unwrap_or(lowercase.len()));
    let (host, port) = host.split_once(':').map_or((host, None), |(host, port)| (host, Some(port)));
    if port.is_some_and(|port| port.is_empty() || !port.bytes().all(|c| c.is_ascii_digit())) {
        return None;
    }
    if host == "localhost" {
        return Some(format!("http://{typed_text}"));
    }
    // The last part of the name must be letters, so "1.5" isn't an address.
    let parts: Vec<&str> = host.split('.').collect();
    let is_valid_part =
        |part: &&str| !part.is_empty() && part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-');
    let has_valid_ending =
        parts.last().is_some_and(|last| last.len() >= 2 && last.bytes().all(|c| c.is_ascii_alphabetic()));
    (parts.len() > 1 && has_valid_ending && parts.iter().all(is_valid_part))
        .then(|| format!("https://{typed_text}"))
}

/// Opens the address in a new tab. `browser` is a command, or empty for the user's default browser.
pub fn open_address(address: &str, browser: &str) {
    launch(&[if browser.is_empty() { "xdg-open" } else { browser }, address]);
    focus_browser_window(browser);
}

/// Searches the web. `search_address` is an address with `%s` where the words go. If it is empty, the browser's own
/// search is used, or DuckDuckGo if `browser` is empty too.
pub fn search_web(query: &str, browser: &str, search_address: &str) {
    let query = query.trim();
    if search_address.is_empty() && !browser.is_empty() {
        launch(&[browser, "--search", query]);
        return focus_browser_window(browser);
    }
    let search_address = if search_address.is_empty() { DEFAULT_SEARCH_ADDRESS } else { search_address };
    open_address(&search_address.replacen("%s", &percent_encode(query), 1), browser);
}

/// Brings the browser's window to the front. The tab opens in a window that is already there, and that window
/// doesn't come forward by itself.
fn focus_browser_window(browser: &str) {
    let browser = browser.to_owned();
    thread::spawn(move || {
        thread::sleep(TAB_OPENING_TIME);
        let browser = if browser.is_empty() { default_browser().unwrap_or_default() } else { browser };
        let Some(compositor) = compositor::current() else { return };
        let result =
            compositor.state().and_then(|state| match find_browser_window(&state.windows, &browser) {
                Some(window) => compositor.send(Command::FocusWindow(&window.id)),
                None => Ok(()),
            });
        result.unwrap_or_else(|e| eprintln!("the browser isn't gone to: {e}"));
    });
}

/// Returns the name of the default browser's desktop file, such as "zen". It is used to find the browser's
/// window.
fn default_browser() -> Option<String> {
    let desktop_file = output_of(&["xdg-settings", "get", "default-web-browser"])?;
    Some(desktop_file.trim_end_matches(".desktop").into())
}

/// Finds the browser's window. The name of the window's app may be part of the browser's command, or the
/// other way round, as "zen" is part of "zen-browser".
fn find_browser_window<'a>(windows: &'a [Window], browser: &str) -> Option<&'a Window> {
    let browser_name = browser.rsplit('/').next().unwrap_or_default().to_lowercase();
    windows.iter().find(|window| {
        let app_id = window.app_id.to_lowercase();
        !browser_name.is_empty()
            && !app_id.is_empty()
            && (browser_name.contains(&app_id) || app_id.contains(&browser_name))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_recognized() {
        let address_of = |typed_text: &str| full_address(typed_text).unwrap_or_default();
        assert_eq!(address_of("svt.se"), "https://svt.se");
        assert_eq!(address_of(" www.a-b.co.uk/x?y=1#z "), "https://www.a-b.co.uk/x?y=1#z");
        assert_eq!(address_of("HTTPS://Svt.se/A"), "HTTPS://Svt.se/A");
        assert_eq!(address_of("localhost:8080/a"), "http://localhost:8080/a");
        assert_eq!(address_of("example.com:81"), "https://example.com:81");
        for text in
            ["", "firefox", "1.5", "a b.se", "svt.", ".se", "a..se", "x.y", "a.se:b", "https://", "me@a.se"]
        {
            assert_eq!(address_of(text), "", "{text}");
        }
    }

    #[test]
    fn queries_are_percent_encoded() {
        assert_eq!(percent_encode("å b&c"), "%C3%A5%20b%26c");
    }

    #[test]
    fn the_browser_window_is_found() {
        let new_window = |app_id: &str| Window { app_id: app_id.into(), ..Window::default() };
        let windows = [new_window("kitty"), new_window("zen"), new_window("org.mozilla.firefox")];
        let find_app_id =
            |browser| find_browser_window(&windows, browser).map(|window| window.app_id.as_str());
        assert_eq!(
            (find_app_id("zen-browser"), find_app_id("/usr/bin/firefox"), find_app_id("")),
            (Some("zen"), Some("org.mozilla.firefox"), None)
        );
    }
}
