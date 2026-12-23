//! The bar's modes, `"modes"` in config.json: another bar while something is going on, such as a game. A mode
//! is on while one of its windows is on a screen, or while one is open anywhere if the mode has
//! `"background"`. An automation or the user can also turn it on.

use gtk::glib;
use gtk4 as gtk;
use ostrobar_compositor::{State, Window};
use ostrobar_core::Object;
use serde_json::Value as Json;
use std::{
    collections::HashMap,
    fs,
    time::{Duration, Instant},
};

/// How long to wait for the window of a program that a mode's key started. If the window comes in that time,
/// it gets the focus.
const STARTS: Duration = Duration::from_secs(30);

/// A game that Steam started has this in its environment, whatever app its window belongs to.
const STEAMS: &[u8] = b"SteamGameId=";

#[derive(Default)]
pub struct Modes {
    all: Vec<Mode>,
    by_hand: Option<ByHand>,
    /// The windows as they are now. None until they are known.
    state: Option<State>,
    /// Whether Steam started a window's program, by the window's id and the program's process id.
    steam: HashMap<(String, u32), bool>,
    /// The mode that is on because of its windows.
    by_windows: Option<String>,
    /// The mode of an automation, for as long as that holds.
    automated: Option<String>,
    /// The mode whose program was started with its key. Its window gets the focus if it is there before
    /// this time.
    awaited: Option<(String, Instant)>,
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

    /// Whether windows can turn the mode on. If not, only its key, a command or an automation does.
    fn has_windows(&self) -> bool {
        self.steam || !self.apps.is_empty() || !self.titles.is_empty()
    }

    fn open(&self) -> Option<&str> {
        self.what.get("open").and_then(Json::as_str).filter(|open| !open.is_empty())
    }
}

/// Compiles patterns for apps or titles, which ignore case. `whose` is for the log, when something isn't a
/// valid pattern.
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

/// What the bar should do when a mode's key is pressed.
#[derive(Debug, PartialEq)]
pub enum Go {
    Nowhere,
    /// Give the focus to the window with this id.
    To(String),
    /// Start this command line.
    Start(String),
}

impl Modes {
    /// Takes the modes from the config. A mode that the user turned on by hand stays on if it is still in the
    /// config.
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

    /// Whether any mode depends on the windows, so that they must be followed.
    pub fn need_windows(&self) -> bool {
        self.all.iter().any(Mode::has_windows)
    }

    /// Takes the new state of the windows. Returns the id of the window that should get the focus, if a
    /// mode's key started a program and its window is there now.
    pub fn take(&mut self, state: State) -> Option<String> {
        self.state = Some(state);
        self.look();
        let (awaited, until) =
            self.awaited.take_if(|(awaited, _)| Some(&*awaited) == self.by_windows.as_ref())?;
        if until < Instant::now() { None } else { self.window_of(self.named(&awaited)?) }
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
        // The user turned the mode off with its key while its windows were there. They are gone now, so
        // windows decide again.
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

    /// Returns a mode's windows on any workspace. Windows that match by their app come before those that
    /// match by their title, so that a game comes before Steam's Big Picture.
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

    /// Returns every window, or None if they aren't known yet.
    pub fn windows(&self) -> Option<&[Window]> {
        self.state.as_ref().map(|state| state.windows.as_slice())
    }

    /// Returns the windows that are on a screen now.
    pub fn shown(&self) -> impl Iterator<Item = &Window> {
        self.windows().unwrap_or_default().iter().filter(|window| self.is_shown(window))
    }

    pub fn has(&self, name: &str) -> bool {
        self.named(name).is_some()
    }

    /// Sets the mode of an automation when it starts, or None when it ends. What the user set by hand gives
    /// way.
    pub fn automate(&mut self, name: Option<String>) {
        (self.automated, self.by_hand) = (name, None);
    }

    /// Returns what the config says about a mode.
    pub fn what(&self, name: &str) -> Option<&Object> {
        self.named(name).map(|mode| &mode.what)
    }

    /// Returns the name of the mode that is on.
    pub fn name(&self) -> Option<&str> {
        self.on().map(|mode| mode.name.as_str())
    }

    /// Returns what the config says about the mode that is on.
    pub fn now(&self) -> Option<&Object> {
        self.on().map(|mode| &mode.what)
    }

    /// Whether the bar should also be on top of fullscreen windows.
    pub fn is_over(&self) -> bool {
        self.now().and_then(|what| what.get("overlay")).and_then(Json::as_bool) == Some(true)
    }

    /// Returns the answer to `ostrobar mode get`.
    pub fn said(&self) -> String {
        let by_hand = if self.by_hand.is_some() { " (by hand)" } else { "" };
        format!("{}{by_hand}", self.name().unwrap_or("none"))
    }

    /// Sets the mode by hand. "off" means no mode, whatever windows there are, and "auto" lets the windows
    /// decide.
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

    /// Does what a mode's key asks for. Without a name, it uses the first mode that opens something.
    ///
    /// If the mode is on, it is turned off until its windows are gone. If it isn't on, its window gets the
    /// focus, or what the mode opens is started.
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
                self.awaited = by_windows.then(|| (name, Instant::now() + STARTS));
                Go::Start(open)
            }
            (None, None) => Go::Nowhere,
        })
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
        modes.take(windows(&[]));
        assert_eq!(modes.toggle(Some("game")), Ok(Go::Start("steam".into())));
        modes.awaited.as_mut().unwrap().1 = Instant::now().checked_sub(STARTS).unwrap();
        assert_eq!(modes.take(windows(&[("steam_app_1", "x", "2")])), None, "too late");
        modes.take(windows(&[("steam", "Big Picture", "2"), ("steam_app_1", "x", "2")]));
        assert_eq!(modes.toggle(Some("game")), Ok(Go::Nowhere));
        assert_eq!(modes.said(), "none (by hand)");
        assert_eq!(modes.toggle(Some("game")), Ok(Go::To("steam_app_1x".into())));
        assert_eq!(modes.said(), "game");
        // A mode without windows.
        assert_eq!(modes.toggle(Some("quiet")), Ok(Go::Nowhere));
        assert_eq!(modes.said(), "quiet (by hand)");
        assert_eq!(modes.toggle(Some("quiet")), Ok(Go::Nowhere));
        assert_eq!(modes.said(), "game");
    }
}
