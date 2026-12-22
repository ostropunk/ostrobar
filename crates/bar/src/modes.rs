//! Bar modes, config.json's `"modes"`: another bar while something's going on. A mode is on while one of its windows is on
//! a screen (or anywhere, with `"background"`), or by hand.

use gtk::glib;
use gtk4 as gtk;
use ostrobar_compositor::{State, Window};
use ostrobar_core::Object;
use serde_json::Value as Json;
use std::{collections::HashMap, fs};

/// What a game that Steam started has in its environment, whatever its window's app is.
const STEAMS: &[u8] = b"SteamGameId=";

#[derive(Default)]
pub struct Modes {
    all: Vec<Mode>,
    by_hand: Option<ByHand>,
    /// The windows as they are now, once they're known; `steam`: whether Steam started it, by its id and its program.
    state: Option<State>,
    steam: HashMap<(String, u32), bool>,
    /// The one whose windows are there.
    by_windows: Option<String>,
    /// An automation's, while it holds.
    automated: Option<String>,
    /// Started by its key: its window is gone to once it's there.
    awaited: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
enum ByHand {
    Off,
    On(String),
}

struct Mode {
    name: String,
    what: Object,
    apps: Vec<glib::Regex>,
    titles: Vec<glib::Regex>,
    steam: bool,
    background: bool,
}

impl Mode {
    fn new(name: &str, what: &Object) -> Self {
        let when = |key: &str| what.get("when").and_then(|when| when.get(key));
        let is = |key| when(key).and_then(Json::as_bool) == Some(true);
        let of = |key| {
            patterns(name, when(key).and_then(Json::as_array).into_iter().flatten().filter_map(Json::as_str))
        };
        Self {
            name: name.into(),
            what: what.clone(),
            apps: of("apps"),
            titles: of("titles"),
            steam: is("steam"),
            background: is("background"),
        }
    }

    /// Its windows turn it on; else only its key does.
    fn has_windows(&self) -> bool {
        self.steam || !self.apps.is_empty() || !self.titles.is_empty()
    }

    fn open(&self) -> Option<&str> {
        self.what.get("open").and_then(Json::as_str).filter(|open| !open.is_empty())
    }
}

/// For apps and titles, whatever their case. `whose`: for the log, when one isn't a pattern.
pub fn patterns<'a>(whose: &str, all: impl Iterator<Item = &'a str>) -> Vec<glib::Regex> {
    all.filter_map(|pattern| compiled(whose, pattern)).collect()
}

fn compiled(whose: &str, pattern: &str) -> Option<glib::Regex> {
    let flags = (glib::RegexCompileFlags::CASELESS, glib::RegexMatchFlags::DEFAULT);
    match glib::Regex::new(pattern, flags.0, flags.1) {
        Ok(regex) => regex,
        Err(e) => {
            log::warn!("config: \"{whose}\": \"{pattern}\" isn't a pattern: {}", e.message());
            None
        }
    }
}

pub fn is_one(patterns: &[glib::Regex], text: &str) -> bool {
    let text = glib::GString::from(text);
    let flags = glib::RegexMatchFlags::DEFAULT;
    patterns.iter().any(|p| p.match_(text.as_gstr(), flags).is_ok_and(|found| found.matches()))
}

/// What a mode's key asks for.
#[derive(Debug, PartialEq)]
pub enum Go {
    Nowhere,
    /// To a window, by its id.
    To(String),
    /// A command line to start.
    Start(String),
}

impl Modes {
    /// The config's, as it's read now. What's on by hand stays, if it's still there.
    pub fn read(&mut self, data: &Object) {
        let modes = data.get("modes").and_then(Json::as_object).into_iter().flatten();
        self.all = modes.filter_map(|(name, what)| Some(Mode::new(name, what.as_object()?))).collect();
        if let Some(ByHand::On(name)) = &self.by_hand
            && self.named(name).is_none()
        {
            self.by_hand = None;
        }
        self.look();
    }

    /// The windows are to be followed.
    pub fn need_windows(&self) -> bool {
        self.all.iter().any(Mode::has_windows)
    }

    /// The windows changed. Gives the one to go to: a mode's, that its key started.
    pub fn take(&mut self, state: State) -> Option<String> {
        self.state = Some(state);
        self.look();
        let awaited = self.awaited.take_if(|awaited| Some(&*awaited) == self.by_windows.as_ref())?;
        self.window_of(self.named(&awaited)?)
    }

    fn look(&mut self) {
        if self.all.iter().any(|mode| mode.steam) {
            let mut before = std::mem::take(&mut self.steam);
            let known = |window: &Window| (window.id.clone(), window.process);
            let windows =
                self.state.iter().flat_map(|state| &state.windows).filter(|window| window.process != 0);
            self.steam = windows
                .map(|window| {
                    let key = known(window);
                    let is = before.remove(&key).unwrap_or_else(|| is_steams(window.process));
                    (key, is)
                })
                .collect();
        }
        let on = |mode: &&Mode| {
            mode.has_windows() && self.windows_of(mode).any(|window| mode.background || self.is_shown(window))
        };
        self.by_windows = self.all.iter().find(on).map(|mode| mode.name.clone());
        // (switched off by its key while its windows were there: once they're gone they decide again)
        if self.by_windows.is_none() && self.by_hand == Some(ByHand::Off) {
            self.by_hand = None;
        }
    }

    fn is_shown(&self, window: &Window) -> bool {
        let here = Some(&window.workspace);
        self.state
            .iter()
            .flat_map(|state| &state.screens)
            .any(|s| Some(&s.shown) == here || s.special.as_ref() == here)
    }

    /// A mode's windows, anywhere: by their app first, then by their title (a game before Big Picture).
    fn windows_of<'a>(&'a self, mode: &'a Mode) -> impl Iterator<Item = &'a Window> {
        let by_app = move |window: &&Window| {
            is_one(&mode.apps, &window.app)
                || mode.steam && self.steam.get(&(window.id.clone(), window.process)) == Some(&true)
        };
        let windows = self.state.iter().flat_map(|state| &state.windows);
        let titled =
            windows.clone().filter(move |window| !by_app(window) && is_one(&mode.titles, &window.title));
        windows.filter(by_app).chain(titled)
    }

    fn window_of(&self, mode: &Mode) -> Option<String> {
        self.windows_of(mode).next().map(|window| window.id.clone())
    }

    fn named(&self, name: &str) -> Option<&Mode> {
        self.all.iter().find(|mode| mode.name == name)
    }

    fn on(&self) -> Option<&Mode> {
        match &self.by_hand {
            Some(ByHand::Off) => None,
            Some(ByHand::On(name)) => self.named(name),
            None => self.named(self.by_windows.as_ref().or(self.automated.as_ref())?),
        }
    }

    /// Every window, once they're known.
    pub fn windows(&self) -> Option<&[Window]> {
        self.state.as_ref().map(|state| state.windows.as_slice())
    }

    /// Those on a screen now.
    pub fn shown(&self) -> impl Iterator<Item = &Window> {
        self.windows().unwrap_or_default().iter().filter(|window| self.is_shown(window))
    }

    pub fn has(&self, name: &str) -> bool {
        self.named(name).is_some()
    }

    /// An automation's starts, or ends: what was set by hand gives way.
    pub fn automate(&mut self, name: Option<String>) {
        (self.automated, self.by_hand) = (name, None);
    }

    /// What the config says of one.
    pub fn what(&self, name: &str) -> Option<&Object> {
        self.named(name).map(|mode| &mode.what)
    }

    /// The name of the one that's on.
    pub fn name(&self) -> Option<&str> {
        self.on().map(|mode| mode.name.as_str())
    }

    /// What the one that's on says.
    pub fn now(&self) -> Option<&Object> {
        self.on().map(|mode| &mode.what)
    }

    /// The bar is over fullscreen windows too.
    pub fn is_over(&self) -> bool {
        self.now().and_then(|what| what.get("overlay")).and_then(Json::as_bool) == Some(true)
    }

    /// For `mode get`.
    pub fn said(&self) -> String {
        let by_hand = if self.by_hand.is_some() { " (by hand)" } else { "" };
        format!("{}{by_hand}", self.name().unwrap_or("none"))
    }

    /// By hand: a mode, "off" (none, whatever the windows), or "auto" (they decide).
    pub fn set(&mut self, name: &str) -> Result<(), String> {
        self.by_hand = match name {
            "auto" => None,
            "off" => Some(ByHand::Off),
            name if self.named(name).is_some() => Some(ByHand::On(name.into())),
            _ => {
                let all: Vec<_> = self.all.iter().map(|mode| mode.name.as_str()).collect();
                return Err(format!("no mode \"{name}\" ({})", all.join(", ")));
            }
        };
        Ok(())
    }

    /// A mode's key; with no name the first that starts something. On: off, until its windows are gone. Not on: to
    /// its window, or what it opens is started.
    pub fn toggle(&mut self, name: Option<&str>) -> Result<Go, String> {
        let first = || self.all.iter().find(|mode| mode.open().is_some()).or(self.all.first());
        let mode = match name {
            Some(name) => self.named(name).ok_or_else(|| format!("no mode \"{name}\""))?,
            None => first().ok_or("no modes in the config")?,
        };
        let (name, by_windows) = (mode.name.clone(), mode.has_windows());
        if self.name() == Some(&name) {
            self.by_hand = by_windows.then_some(ByHand::Off);
            self.awaited = None;
            return Ok(Go::Nowhere);
        }
        let (window, open) = (self.window_of(mode), mode.open().map(str::to_owned));
        self.by_hand = (!by_windows).then(|| ByHand::On(name.clone()));
        Ok(match (window, open) {
            (Some(window), _) => Go::To(window),
            (None, Some(open)) => {
                self.awaited = by_windows.then_some(name);
                Go::Start(open)
            }
            (None, None) => Go::Nowhere,
        })
    }

    /// It took too long: its window isn't gone to any more.
    pub fn give_up(&mut self) {
        self.awaited = None;
    }
}

fn is_steams(process: u32) -> bool {
    let all = fs::read(format!("/proc/{process}/environ")).unwrap_or_default();
    all.split(|byte| *byte == 0).any(|one| one.starts_with(STEAMS))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ostrobar_compositor::Screen;
    use serde_json::json;

    fn modes() -> Modes {
        let data = json!({ "modes": {
            "game": { "when": { "apps": ["^steam_app_"], "titles": ["Big.?Picture"], "background": true }, "open": "steam" },
            "film": { "when": { "apps": ["^mpv$", "("] } },
            "quiet": { "bar": false },
        } });
        let mut modes = Modes::default();
        modes.read(data.as_object().unwrap());
        modes
    }

    fn windows(all: &[(&str, &str, &str)]) -> State {
        let window = |(app, title, workspace): &(&str, &str, &str)| Window {
            id: format!("{app}{title}"),
            app: (*app).into(),
            title: (*title).into(),
            workspace: (*workspace).into(),
            ..Window::default()
        };
        let screen = Screen { shown: "1".into(), ..Screen::default() };
        State { screens: vec![screen], windows: all.iter().map(window).collect(), ..State::default() }
    }

    #[test]
    fn the_windows_decide() {
        let mut modes = modes();
        assert_eq!(modes.name(), None);
        modes.take(windows(&[("mpv", "a", "2")]));
        assert_eq!(modes.name(), None, "on no screen");
        modes.take(windows(&[("MPV", "a", "1")]));
        assert_eq!(modes.name(), Some("film"));
        modes.take(windows(&[("mpv", "a", "1"), ("steam", "Big Picture", "2")]));
        assert_eq!(modes.name(), Some("game"), "the first in the config, wherever its window is");
    }

    #[test]
    fn by_hand() {
        let mut modes = modes();
        assert!(modes.set("nope").is_err());
        assert_eq!(modes.set("quiet"), Ok(()));
        modes.take(windows(&[("mpv", "a", "1")]));
        assert_eq!(modes.said(), "quiet (by hand)");
        assert_eq!(modes.set("off"), Ok(()));
        assert_eq!(modes.said(), "none (by hand)");
        modes.take(windows(&[]));
        assert_eq!(modes.said(), "none", "its windows are gone: they decide again");
    }

    #[test]
    fn its_key() {
        let mut modes = modes();
        assert_eq!(modes.toggle(None), Ok(Go::Start("steam".into())));
        assert_eq!(modes.take(windows(&[])), None);
        let both = windows(&[("steam", "Big Picture", "2"), ("steam_app_1", "x", "2")]);
        assert_eq!(modes.take(both.clone()), Some("steam_app_1x".into()), "the game before Big Picture");
        assert_eq!(modes.take(both), None, "once");
        assert_eq!(modes.toggle(Some("game")), Ok(Go::Nowhere));
        assert_eq!(modes.said(), "none (by hand)");
        assert_eq!(modes.toggle(Some("game")), Ok(Go::To("steam_app_1x".into())));
        assert_eq!(modes.said(), "game");
        // one without windows
        assert_eq!(modes.toggle(Some("quiet")), Ok(Go::Nowhere));
        assert_eq!(modes.said(), "quiet (by hand)");
        assert_eq!(modes.toggle(Some("quiet")), Ok(Go::Nowhere));
        assert_eq!(modes.said(), "game");
    }
}
