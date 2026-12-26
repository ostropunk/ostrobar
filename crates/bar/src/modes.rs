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
const WINDOW_TIME_LIMIT: Duration = Duration::from_secs(30);

/// A game that Steam started has this in its environment, whatever app its window belongs to.
const STEAM_GAME_VARIABLE: &[u8] = b"SteamGameId=";

#[derive(Default)]
pub struct Modes {
    modes: Vec<Mode>,
    user_choice: Option<UserChoice>,
    /// The windows as they are now. None until they are known.
    window_state: Option<State>,
    /// Whether Steam started a window's program, by the window's id and the program's process id.
    steam_windows: HashMap<(String, u32), bool>,
    /// The mode that is on because of its windows.
    window_mode: Option<String>,
    /// The mode of an automation, for as long as that holds.
    automation_mode: Option<String>,
    /// Whether the user has turned the automation's mode off. It stays off until an automation starts or ends.
    is_automation_mode_off: bool,
    /// The mode whose program was started with its key. Its window gets the focus if it is there before
    /// this time.
    awaited_mode: Option<(String, Instant)>,
}

#[derive(Debug, Clone, PartialEq)]
enum UserChoice {
    Off,
    On(String),
}

struct Mode {
    name: String,
    settings: Object,
    app_patterns: Vec<glib::Regex>,
    title_patterns: Vec<glib::Regex>,
    matches_steam: bool,
    counts_in_background: bool,
}

impl Mode {
    fn new(name: &str, settings: &Object) -> Self {
        let condition = |key: &str| settings.get("when").and_then(|when| when.get(key));
        let is_true = |key| condition(key).and_then(Json::as_bool) == Some(true);
        let patterns_of = |key| {
            compile_patterns(
                name,
                condition(key).and_then(Json::as_array).into_iter().flatten().filter_map(Json::as_str),
            )
        };
        Self {
            name: name.into(),
            settings: settings.clone(),
            app_patterns: patterns_of("apps"),
            title_patterns: patterns_of("titles"),
            matches_steam: is_true("steam"),
            counts_in_background: is_true("background"),
        }
    }

    /// Whether windows can turn the mode on. If not, only its key, a command or an automation does.
    fn has_window_rules(&self) -> bool {
        self.matches_steam || !self.app_patterns.is_empty() || !self.title_patterns.is_empty()
    }

    fn open_command(&self) -> Option<&str> {
        self.settings.get("startCommand").and_then(Json::as_str).filter(|command| !command.is_empty())
    }
}

/// Compiles patterns for apps or titles, which ignore case. `owner` is for the log, when something isn't a
/// valid pattern.
pub fn compile_patterns<'a>(owner: &str, patterns: impl Iterator<Item = &'a str>) -> Vec<glib::Regex> {
    patterns.filter_map(|pattern| compile_pattern(owner, pattern)).collect()
}

fn compile_pattern(owner: &str, pattern: &str) -> Option<glib::Regex> {
    let flags = (glib::RegexCompileFlags::CASELESS, glib::RegexMatchFlags::DEFAULT);
    match glib::Regex::new(pattern, flags.0, flags.1) {
        Ok(regex) => regex,
        Err(e) => {
            log::warn!("config: \"{owner}\": \"{pattern}\" isn't a pattern: {}", e.message());
            None
        }
    }
}

pub fn matches_any(patterns: &[glib::Regex], text: &str) -> bool {
    let text = glib::GString::from(text);
    let flags = glib::RegexMatchFlags::DEFAULT;
    patterns.iter().any(|p| p.match_(text.as_gstr(), flags).is_ok_and(|found| found.matches()))
}

/// What the bar should do when a mode's key is pressed.
#[derive(Debug, PartialEq)]
pub enum KeyAction {
    Nothing,
    /// Give the focus to the window with this id.
    FocusWindow(String),
    /// Start this command line.
    StartCommand(String),
}

impl Modes {
    /// Takes the modes from the config. A mode that the user turned on by hand stays on if it is still in the
    /// config.
    pub fn read_config(&mut self, config: &Object) {
        let modes = config.get("modes").and_then(Json::as_object).into_iter().flatten();
        self.modes =
            modes.filter_map(|(name, settings)| Some(Mode::new(name, settings.as_object()?))).collect();
        if let Some(UserChoice::On(name)) = &self.user_choice
            && self.find_mode(name).is_none()
        {
            self.user_choice = None;
        }
        self.update_window_mode();
    }

    /// Whether any mode depends on the windows, so that they must be followed.
    pub fn needs_windows(&self) -> bool {
        self.modes.iter().any(Mode::has_window_rules)
    }

    /// Takes the new state of the windows. Returns the id of the window that should get the focus, if a
    /// mode's key started a program and its window is there now.
    pub fn update_windows(&mut self, state: State) -> Option<String> {
        self.window_state = Some(state);
        self.update_window_mode();
        let (mode_name, deadline) =
            self.awaited_mode.take_if(|(name, _)| Some(&*name) == self.window_mode.as_ref())?;
        if deadline < Instant::now() { None } else { self.window_id_of(self.find_mode(&mode_name)?) }
    }

    fn update_window_mode(&mut self) {
        if self.modes.iter().any(|mode| mode.matches_steam) {
            let mut old_steam_windows = std::mem::take(&mut self.steam_windows);
            let window_key = |window: &Window| (window.id.clone(), window.process_id);
            let windows = self
                .window_state
                .iter()
                .flat_map(|state| &state.windows)
                .filter(|window| window.process_id != 0);
            self.steam_windows = windows
                .map(|window| {
                    let key = window_key(window);
                    let is_steam = old_steam_windows
                        .remove(&key)
                        .unwrap_or_else(|| is_started_by_steam(window.process_id));
                    (key, is_steam)
                })
                .collect();
        }
        let is_on = |mode: &&Mode| {
            mode.has_window_rules()
                && self.windows_of(mode).any(|window| mode.counts_in_background || self.is_on_screen(window))
        };
        self.window_mode = self.modes.iter().find(is_on).map(|mode| mode.name.clone());
        // The user turned the mode off with its key while its windows were there. They are gone now, so
        // windows decide again.
        if self.window_mode.is_none() && self.user_choice == Some(UserChoice::Off) {
            self.user_choice = None;
        }
    }

    fn is_on_screen(&self, window: &Window) -> bool {
        let workspace = Some(&window.workspace_id);
        self.window_state.iter().flat_map(|state| &state.screens).any(|screen| {
            Some(&screen.shown_workspace) == workspace || screen.special_workspace.as_ref() == workspace
        })
    }

    /// Returns a mode's windows on any workspace. Windows that match by their app come before those that
    /// match by their title, so that a game comes before Steam's Big Picture.
    fn windows_of<'a>(&'a self, mode: &'a Mode) -> impl Iterator<Item = &'a Window> {
        let matches_app = move |window: &&Window| {
            matches_any(&mode.app_patterns, &window.app_id)
                || mode.matches_steam
                    && self.steam_windows.get(&(window.id.clone(), window.process_id)) == Some(&true)
        };
        let windows = self.window_state.iter().flat_map(|state| &state.windows);
        let windows_by_title = windows
            .clone()
            .filter(move |window| !matches_app(window) && matches_any(&mode.title_patterns, &window.title));
        windows.filter(matches_app).chain(windows_by_title)
    }

    fn window_id_of(&self, mode: &Mode) -> Option<String> {
        self.windows_of(mode).next().map(|window| window.id.clone())
    }

    fn find_mode(&self, name: &str) -> Option<&Mode> {
        self.modes.iter().find(|mode| mode.name == name)
    }

    fn current_mode(&self) -> Option<&Mode> {
        match &self.user_choice {
            Some(UserChoice::Off) => None,
            Some(UserChoice::On(name)) => self.find_mode(name),
            None => {
                let automation_mode = self.automation_mode.as_ref().filter(|_| !self.is_automation_mode_off);
                self.find_mode(self.window_mode.as_ref().or(automation_mode)?)
            }
        }
    }

    /// Returns every window, or None if they aren't known yet.
    pub fn windows(&self) -> Option<&[Window]> {
        self.window_state.as_ref().map(|state| state.windows.as_slice())
    }

    /// Returns the windows that are on a screen now.
    pub fn windows_on_screen(&self) -> impl Iterator<Item = &Window> {
        self.windows().unwrap_or_default().iter().filter(|window| self.is_on_screen(window))
    }

    pub fn has_mode(&self, name: &str) -> bool {
        self.find_mode(name).is_some()
    }

    /// Sets the mode of an automation when it starts, or None when it ends. What the user set by hand gives
    /// way.
    pub fn set_automation_mode(&mut self, name: Option<String>) {
        (self.automation_mode, self.user_choice, self.is_automation_mode_off) = (name, None, false);
    }

    /// Returns what the config says about a mode.
    pub fn settings_of(&self, name: &str) -> Option<&Object> {
        self.find_mode(name).map(|mode| &mode.settings)
    }

    /// Returns the name of the mode that is on.
    pub fn current_name(&self) -> Option<&str> {
        self.current_mode().map(|mode| mode.name.as_str())
    }

    /// Returns what the config says about the mode that is on.
    pub fn current_settings(&self) -> Option<&Object> {
        self.current_mode().map(|mode| &mode.settings)
    }

    /// Whether the bar should also be on top of fullscreen windows.
    pub fn is_above_fullscreen(&self) -> bool {
        self.current_settings().and_then(|settings| settings.get("aboveFullscreen")).and_then(Json::as_bool)
            == Some(true)
    }

    /// Returns the answer to `ostrobar mode get`.
    pub fn status_text(&self) -> String {
        let hand_note = if self.user_choice.is_some() { " (by hand)" } else { "" };
        format!("{}{hand_note}", self.current_name().unwrap_or("none"))
    }

    /// Sets the mode by hand. "off" means no mode, whatever windows there are, and "auto" lets the windows and the
    /// automations decide.
    pub fn set_by_hand(&mut self, name: &str) -> Result<(), String> {
        self.user_choice = match name {
            "auto" => None,
            "off" => Some(UserChoice::Off),
            name if self.find_mode(name).is_some() => Some(UserChoice::On(name.into())),
            _ => {
                let mode_names: Vec<_> = self.modes.iter().map(|mode| mode.name.as_str()).collect();
                return Err(format!("no mode \"{name}\" ({})", mode_names.join(", ")));
            }
        };
        self.is_automation_mode_off = name == "off";
        Ok(())
    }

    /// Does what a mode's key asks for. Without a name, it uses the first mode that opens something.
    ///
    /// If the mode is on, it is turned off until its windows are gone. If it isn't on, its window gets the
    /// focus, or what the mode opens is started.
    pub fn toggle(&mut self, name: Option<&str>) -> Result<KeyAction, String> {
        let default_mode =
            || self.modes.iter().find(|mode| mode.open_command().is_some()).or(self.modes.first());
        let mode = match name {
            Some(name) => self.find_mode(name).ok_or_else(|| format!("no mode \"{name}\""))?,
            None => default_mode().ok_or("no modes in the config")?,
        };
        let (name, has_window_rules) = (mode.name.clone(), mode.has_window_rules());
        let is_automation_mode = self.automation_mode.as_ref() == Some(&name);
        if self.current_name() == Some(&name) {
            self.user_choice = has_window_rules.then_some(UserChoice::Off);
            self.is_automation_mode_off |= is_automation_mode;
            self.awaited_mode = None;
            return Ok(KeyAction::Nothing);
        }
        let (window_id, open_command) = (self.window_id_of(mode), mode.open_command().map(str::to_owned));
        self.user_choice = (!has_window_rules).then(|| UserChoice::On(name.clone()));
        self.is_automation_mode_off &= !is_automation_mode;
        Ok(match (window_id, open_command) {
            (Some(window), _) => KeyAction::FocusWindow(window),
            (None, Some(open)) => {
                self.awaited_mode = has_window_rules.then(|| (name, Instant::now() + WINDOW_TIME_LIMIT));
                KeyAction::StartCommand(open)
            }
            (None, None) => KeyAction::Nothing,
        })
    }
}

fn is_started_by_steam(process: u32) -> bool {
    let environment = fs::read(format!("/proc/{process}/environ")).unwrap_or_default();
    environment.split(|byte| *byte == 0).any(|variable| variable.starts_with(STEAM_GAME_VARIABLE))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ostrobar_compositor::Screen;
    use serde_json::json;

    fn modes() -> Modes {
        let config = json!({ "modes": {
            "game": { "when": { "apps": ["^steam_app_"], "titles": ["Big.?Picture"], "background": true }, "startCommand": "steam" },
            "film": { "when": { "apps": ["^mpv$", "("] } },
            "quiet": { "bar": false },
        } });
        let mut modes = Modes::default();
        modes.read_config(config.as_object().unwrap());
        modes
    }

    fn state_with_windows(windows: &[(&str, &str, &str)]) -> State {
        let window = |(app, title, workspace): &(&str, &str, &str)| Window {
            id: format!("{app}{title}"),
            app_id: (*app).into(),
            title: (*title).into(),
            workspace_id: (*workspace).into(),
            ..Window::default()
        };
        let screen = Screen { shown_workspace: "1".into(), ..Screen::default() };
        State { screens: vec![screen], windows: windows.iter().map(window).collect(), ..State::default() }
    }

    #[test]
    fn the_windows_decide() {
        let mut modes = modes();
        assert_eq!(modes.current_name(), None);
        modes.update_windows(state_with_windows(&[("mpv", "a", "2")]));
        assert_eq!(modes.current_name(), None, "on no screen");
        modes.update_windows(state_with_windows(&[("MPV", "a", "1")]));
        assert_eq!(modes.current_name(), Some("film"));
        modes.update_windows(state_with_windows(&[("mpv", "a", "1"), ("steam", "Big Picture", "2")]));
        assert_eq!(modes.current_name(), Some("game"), "the first in the config, wherever its window is");
    }

    #[test]
    fn a_choice_by_hand_wins() {
        let mut modes = modes();
        assert!(modes.set_by_hand("nope").is_err());
        assert_eq!(modes.set_by_hand("quiet"), Ok(()));
        modes.update_windows(state_with_windows(&[("mpv", "a", "1")]));
        assert_eq!(modes.status_text(), "quiet (by hand)");
        assert_eq!(modes.set_by_hand("off"), Ok(()));
        assert_eq!(modes.status_text(), "none (by hand)");
        modes.update_windows(state_with_windows(&[]));
        assert_eq!(modes.status_text(), "none", "its windows are gone: they decide again");
    }

    #[test]
    fn the_key_of_a_mode() {
        let mut modes = modes();
        assert_eq!(modes.toggle(None), Ok(KeyAction::StartCommand("steam".into())));
        assert_eq!(modes.update_windows(state_with_windows(&[])), None);
        let both_windows = state_with_windows(&[("steam", "Big Picture", "2"), ("steam_app_1", "x", "2")]);
        assert_eq!(
            modes.update_windows(both_windows.clone()),
            Some("steam_app_1x".into()),
            "the game before Big Picture"
        );
        assert_eq!(modes.update_windows(both_windows), None, "once");
        modes.update_windows(state_with_windows(&[]));
        assert_eq!(modes.toggle(Some("game")), Ok(KeyAction::StartCommand("steam".into())));
        modes.awaited_mode.as_mut().unwrap().1 = Instant::now().checked_sub(WINDOW_TIME_LIMIT).unwrap();
        assert_eq!(modes.update_windows(state_with_windows(&[("steam_app_1", "x", "2")])), None, "too late");
        modes.update_windows(state_with_windows(&[("steam", "Big Picture", "2"), ("steam_app_1", "x", "2")]));
        assert_eq!(modes.toggle(Some("game")), Ok(KeyAction::Nothing));
        assert_eq!(modes.status_text(), "none (by hand)");
        assert_eq!(modes.toggle(Some("game")), Ok(KeyAction::FocusWindow("steam_app_1x".into())));
        assert_eq!(modes.status_text(), "game");
        // A mode without windows.
        assert_eq!(modes.toggle(Some("quiet")), Ok(KeyAction::Nothing));
        assert_eq!(modes.status_text(), "quiet (by hand)");
        assert_eq!(modes.toggle(Some("quiet")), Ok(KeyAction::Nothing));
        assert_eq!(modes.status_text(), "game");
    }

    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Event {
        Toggle(&'static str),
        SetByHand(&'static str),
        Automation(Option<&'static str>),
        Windows(&'static [(&'static str, &'static str, &'static str)]),
        WaitingTimeIsUp,
        QuietIsTakenOutOfConfig,
    }

    fn modes_after(events: &[Event]) -> Modes {
        let mut modes = modes();
        for event in events {
            match event {
                Event::Toggle(name) => _ = modes.toggle(Some(name)),
                Event::SetByHand(name) => _ = modes.set_by_hand(name),
                Event::Automation(name) => modes.set_automation_mode(name.map(Into::into)),
                Event::Windows(windows) => _ = modes.update_windows(state_with_windows(windows)),
                Event::WaitingTimeIsUp => {
                    if let Some((_, deadline)) = &mut modes.awaited_mode {
                        *deadline = Instant::now().checked_sub(WINDOW_TIME_LIMIT).unwrap();
                    }
                }
                Event::QuietIsTakenOutOfConfig => {
                    let config = json!({ "modes": { "film": { "when": { "apps": ["^mpv$"] } } } });
                    modes.read_config(config.as_object().unwrap());
                }
            }
        }
        modes
    }

    /// Tries every state that the modes can get into, whatever happens and in whatever order.
    #[test]
    fn what_the_user_turns_off_stays_off() {
        let events = [
            Event::Toggle("quiet"),
            Event::Toggle("film"),
            Event::Toggle("game"),
            Event::SetByHand("off"),
            Event::SetByHand("auto"),
            Event::SetByHand("quiet"),
            Event::Automation(None),
            Event::Automation(Some("quiet")),
            Event::Automation(Some("film")),
            Event::Windows(&[]),
            Event::Windows(&[("mpv", "a", "1")]),
            Event::WaitingTimeIsUp,
            Event::QuietIsTakenOutOfConfig,
        ];
        let ways = ostrobar_fuzz::explore(&events, |events| {
            let modes = modes_after(events);
            let awaited_mode = modes.awaited_mode.as_ref();
            let awaited_mode = awaited_mode.map(|(name, until)| (name.clone(), *until < Instant::now()));
            let has_window = modes.window_state.as_ref().map(|state| !state.windows.is_empty());
            (
                format!("{:?}", modes.user_choice),
                (modes.window_mode.clone(), modes.automation_mode.clone(), modes.is_automation_mode_off),
                (awaited_mode, has_window, modes.has_mode("quiet")),
            )
        });
        assert!(ways.len() > 100, "only {} states", ways.len());
        for way in ways.values() {
            let mut modes = modes_after(way);
            let Some(name) = modes.current_name().map(str::to_owned) else { continue };
            modes.toggle(Some(&name)).expect("it is a mode");
            assert_ne!(modes.current_name(), Some(name.as_str()), "at once, after {way:?}");
            // Something else about the windows changes, such as a title.
            if let Some(state) = modes.window_state.clone() {
                modes.update_windows(state);
                assert_ne!(modes.current_name(), Some(name.as_str()), "later, after {way:?}");
            }
            if modes.automation_mode.as_ref() == Some(&name) {
                modes.toggle(Some(&name)).expect("it is a mode");
                assert!(modes.current_name().is_some(), "the key turns it on again, after {way:?}");
            }
        }
    }

    #[test]
    fn an_automations_mode_comes_back_when_the_user_or_an_automation_says_so() {
        for (event, name) in [
            (Event::SetByHand("auto"), "quiet"),
            (Event::Toggle("quiet"), "quiet"),
            (Event::Automation(Some("film")), "film"),
        ] {
            let start = [Event::Automation(Some("quiet")), Event::SetByHand("off")];
            assert_eq!(modes_after(&start).current_name(), None);
            assert_eq!(modes_after(&[&start[..], &[event]].concat()).current_name(), Some(name));
        }
    }
}
