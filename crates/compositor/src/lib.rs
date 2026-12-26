//! What the bar and its pills need from the compositor: its screens, workspaces and windows, its current
//! mode, and commands. The interface is the same for every compositor, and each compositor has an adapter.
//! Only Hyprland has one so far. If no known compositor is running, there is no adapter, and a pill that
//! needs one shows nothing.
//!
//! The interface is based on what Hyprland, niri and Sway have in common. Things that only some of them have
//! are optional, such as special workspaces (Hyprland's, or Sway's scratchpad) and modes (Hyprland's submaps
//! and Sway's modes, while niri has none).

pub mod binds;
mod hyprland;
pub mod picture;

pub use binds::combine_digits;
use ostrobar_core::{keep_running, keys::Shortcut};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
    time::Instant,
};

/// The current state of the compositor.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct State {
    pub screens: Vec<Screen>,
    /// The workspaces in the compositor's order.
    pub workspaces: Vec<Workspace>,
    pub windows: Vec<Window>,
    /// The window with the keyboard focus, as a [`Window::id`].
    pub active_window_id: Option<String>,
    /// The current mode, such as "resize". It is empty in the normal mode, and always for a compositor
    /// without modes.
    pub key_mode: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Screen {
    /// The name of the screen's connector, such as "DP-2". The bar uses the same name.
    pub name: String,
    pub is_focused: bool,
    /// The workspace that the screen shows, as a [`Workspace::id`], and the special workspace that is shown
    /// on top of it, if any.
    pub shown_workspace: String,
    pub special_workspace: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Workspace {
    /// The id that commands and windows use for the workspace.
    pub id: String,
    /// The name to show, such as "3", "steam" or "music". For a special workspace, it doesn't include
    /// "special:".
    pub name: String,
    /// The screen that the workspace is on.
    pub screen: String,
    /// The number of the workspace, if it has one.
    pub number: Option<i64>,
    /// The workspace can be shown on top of the others and hidden again, like Hyprland's special workspaces.
    pub is_special: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Window {
    pub id: String,
    pub title: String,
    /// The id of the app, such as "firefox". It is used to find the app's desktop entry and icon.
    pub app_id: String,
    pub workspace_id: String,
    /// The window's identifier in ext-foreign-toplevel-list. [`picture::capture_windows`] finds the window by it.
    pub toplevel_identifier: String,
    /// The window covers its whole screen, including the bar. This is false for a window that is only
    /// maximised.
    pub is_fullscreen: bool,
    /// The window asks for attention. This stays true until the user looks at it.
    pub is_urgent: bool,
    /// The process id of the window's program, or 0 if it isn't known.
    pub process_id: u32,
}

/// An area of the desktop, in the desktop's own pixels. A scaled screen has fewer of them than it has pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Area {
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
}

impl Area {
    /// Returns the smallest area that holds both.
    fn union(self, other: Self) -> Self {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        let width = (self.x + self.width).max(other.x + other.width) - x;
        let height = (self.y + self.height).max(other.y + other.height) - y;
        Self { x, y, width, height }
    }

    /// Returns the part that is also in `other`, or None if they have nothing in common.
    fn intersection(self, other: Self) -> Option<Self> {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        let width = (self.x + self.width).min(other.x + other.width) - x;
        let height = (self.y + self.height).min(other.y + other.height) - y;
        (width > 0 && height > 0).then_some(Self { x, y, width, height })
    }
}

/// A keyboard. The compositor keeps the state of the lock keys for each keyboard.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Keyboard {
    /// The compositor's name for the keyboard.
    pub name: String,
    pub is_caps_on: bool,
    pub is_num_on: bool,
    /// The state of this keyboard is the one that the compositor itself goes by.
    pub is_main: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command<'a> {
    /// Goes to a workspace. A special workspace is shown, or hidden if it was already shown.
    ShowWorkspace(&'a Workspace),
    FocusWindow(&'a str),
    /// Starts a program on a special workspace, and shows that workspace. The program is a command line for a
    /// shell.
    StartOnSpecial {
        workspace: &'a str,
        program: &'a str,
    },
    /// Presses a key in a window, whether it has the keyboard focus or not. The modifier keys are written as
    /// "CTRL", and the key has xkb's name.
    PressKey {
        window: &'a str,
        modifiers: &'a str,
        key: &'a str,
    },
    /// Sets whether layers are visible in screenshots, recordings and screen sharing. The layers are given by a regular
    /// expression for their namespace.
    SetLayerCaptured(&'a str, bool),
    /// Draws the layer with this namespace under all others at the same level, and shows and hides it without an animation.
    PutLayerUnderOthers(&'a str),
    /// Hides the windows of these classes in screenshots, recordings and screen sharing, and no others of those that it
    /// has hidden in the same way before.
    HideApps {
        way: HidingWay,
        window_classes: &'a BTreeSet<&'a str>,
    },
    /// Hides everything but the wallpaper, what the user draws on the screen and the windows of these classes in screenshots, recordings and screen sharing.
    /// None ends that.
    ShowOnlyApps(Option<&'a BTreeSet<&'a str>>),
    /// Sets whether captures leave out what no rule can hide, such as the list of an input method. It needs the capture plugin.
    HideWhatHasNoRule(bool),
    /// Gives [`SHARED_SCREEN`] this mode, a workspace of its own and a place far from the other screens. It can be sent before the
    /// screen has been created.
    PlaceSharedScreen {
        mode: &'a str,
    },
    /// Has [`SHARED_SCREEN`] show what captures show of the screen with this name. It is empty if the name is. It needs
    /// [a new enough capture plugin](Compositor::can_share_screen).
    ShowOnSharedScreen(&'a str),
    FocusScreen(&'a str),
}

impl Command<'_> {
    /// Whether the command is a rule for captures, which holds until the compositor reads its config again.
    fn is_capture_rule(self) -> bool {
        matches!(
            self,
            Self::SetLayerCaptured(..)
                | Self::PutLayerUnderOthers(_)
                | Self::HideApps { .. }
                | Self::ShowOnlyApps(_)
                | Self::HideWhatHasNoRule(_)
                | Self::PlaceSharedScreen { .. }
                | Self::ShowOnSharedScreen(_)
        )
    }
}

/// How the name of a layer begins that its program hides in captures with [`Command::SetLayerCaptured`]. While there is one, the
/// capture pill records through the compositor, since a recording straight from the screen would show it.
pub const PRIVATE_LAYER_PREFIX: &str = "ostrobar-private";

/// The name of the virtual screen that the user can share instead of a real one. Programs show the name when the user chooses a screen.
/// It is in none of the lists of screens and workspaces here, except in [`Compositor::screen_modes`].
pub const SHARED_SCREEN: &str = "ostrobar-shared";

/// How captures hide a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HidingWay {
    /// What is behind the window is shown, if the capture plugin is loaded. Otherwise it is a black box.
    LeftOut,
    BlackBox,
}

/// Returns a regular expression that fits just this text.
pub fn escape_regex(text: &str) -> String {
    let is_special = |c: char| c.is_ascii_punctuation() && c != '_';
    text.chars().flat_map(|c| is_special(c).then_some('\\').into_iter().chain([c])).collect()
}

/// A shortcut in the compositor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bind {
    /// The key in the bar's spelling, such as "Super+q". It is None if the bar doesn't know the key, or if
    /// the shortcut only works in one of the compositor's modes.
    pub key: Option<String>,
    /// The key in a form for people to read, such as "Super+Q" or "Super+←".
    pub key_label: String,
    pub action: String,
    /// The bar's command that the shortcut runs, such as "music toggle", if it runs one.
    pub command: Option<String>,
    /// The shortcut comes from the bar's own file.
    pub is_ours: bool,
    /// The description that the user has given the shortcut in the compositor's config.
    pub description: String,
    /// The entry stands for several shortcuts, from the first digit to the last one ([`combine_digits`]).
    pub digit_range: Option<(u8, u8)>,
}

pub trait Compositor: Send + Sync {
    /// Returns the name of the screen that the user is on.
    fn focused_screen(&self) -> Option<String>;
    fn state(&self) -> io::Result<State>;
    fn send(&self, command: Command) -> io::Result<()>;
    fn keyboards(&self) -> io::Result<Vec<Keyboard>>;
    /// Returns the options of the keyboard layout, as xkb writes them, such as "caps:escape".
    fn keyboard_options(&self) -> io::Result<Vec<String>>;
    /// Returns all shortcuts of the compositor, with what they do.
    fn binds(&self) -> io::Result<Vec<Bind>>;
    /// Returns the text of a file with these shortcuts, for the compositor to load. The file loads `rules_file` too.
    fn shortcuts_file_text(&self, program: &Path, shortcuts: &[Shortcut], rules_file: &Path) -> String;
    /// Sends several rules for captures in one request.
    fn send_rules(&self, rules: &[Command]) -> io::Result<()>;
    /// Returns the text of a file that does the same as these rules for captures each time the compositor reads its config.
    fn rules_file_text(&self, commands: &[Command]) -> String;
    /// Returns what must be added for the compositor to load that file: the path of the compositor's config
    /// file and the line to add to it. Returns None if the line is already there.
    fn missing_config_line(&self, file: &Path) -> Option<(PathBuf, String)>;
    /// Loads those of the bar's plugins for the compositor that the user has, by running the bar's script for
    /// them. This can take a minute.
    fn load_plugins(&self, script: &Path) -> io::Result<()>;
    /// Whether the compositor has the plugin that leaves windows out of captures, in a version that can also
    /// [hide what has no rule](Command::HideWhatHasNoRule).
    fn has_capture_plugin(&self) -> io::Result<bool>;
    /// Whether the capture plugin is there and can [draw a screen on another](Command::ShowOnSharedScreen).
    fn can_share_screen(&self) -> io::Result<bool>;
    /// Returns the mode of each screen, by the screen's name. The mode has the size as the user sees it, also on a turned screen.
    fn screen_modes(&self) -> io::Result<BTreeMap<String, String>>;
    fn create_shared_screen(&self) -> io::Result<()>;
    fn remove_shared_screen(&self) -> io::Result<()>;
    /// Returns the areas of this program's own layers with this namespace, on all screens.
    fn own_layer_areas(&self, layer: &str) -> io::Result<Vec<Area>>;
    /// Returns the areas of the windows that can be seen now, without what is outside all screens.
    fn visible_window_areas(&self) -> io::Result<Vec<Area>>;
    /// Returns the lens as it is now, or None if the compositor has no lens.
    fn lens(&self) -> io::Result<Option<Lens>>;
    /// The error is `Unsupported` if the compositor has no lens.
    fn control_lens(&self, action: LensAction) -> io::Result<()>;
    /// Sets how the lens looks. The settings have the names that the plugin gives them. They hold until the
    /// compositor reads its config again.
    fn configure_lens(&self, settings: &[(&str, Json)]) -> io::Result<()>;
    /// Whether a layer is open whose name begins with [`PRIVATE_LAYER_PREFIX`].
    fn has_private_layer(&self) -> io::Result<bool>;
    /// Makes the compositor read its config again.
    fn reload(&self) -> io::Result<()>;
    /// Returns the changes as they happen, until the connection to the compositor is lost.
    fn changes(&self) -> io::Result<Box<dyn Iterator<Item = Change> + Send>>;
}

/// The magnifying glass that follows the cursor: whether it is on, and its settings.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Lens {
    pub on: bool,
    /// How much it enlarges when it is turned on. The user can change that until it is turned off again.
    pub zoom: f64,
    /// Its width in px.
    pub size: f64,
    /// The colour of its border, as #rrggbb.
    pub color: String,
    /// Whether it is visible in screenshots, recordings and screen sharing.
    pub in_captures: bool,
}

/// What the lens can be told to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LensAction {
    On,
    Off,
    Toggle,
    ZoomIn,
    ZoomOut,
}

impl LensAction {
    /// Reads the name that the action has in the bar's own commands.
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "on" => Self::On,
            "off" => Self::Off,
            "toggle" => Self::Toggle,
            "zoomIn" => Self::ZoomIn,
            "zoomOut" => Self::ZoomOut,
            _ => return None,
        })
    }

    /// Returns the word that the plugin has for the action.
    fn plugin_word(self) -> &'static str {
        match self {
            Self::On => "on",
            Self::Off => "off",
            Self::Toggle => "toggle",
            Self::ZoomIn => "in",
            Self::ZoomOut => "out",
        }
    }
}

/// A change, with as much as the compositor tells about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// The compositor doesn't tell enough about the change, so the whole state has to be read again.
    Unknown,
    Title {
        window: String,
        title: String,
    },
    ActiveWindow(Option<String>),
    /// A window was opened. The whole state has to be read again.
    WindowOpened(String),
    Mode(String),
    /// A window asks for attention.
    UrgentWindow(String),
    /// The compositor has read its config again. The rules for captures and what was set with
    /// [`Compositor::configure_lens`] are lost.
    Reloaded,
    /// The lens was turned on or off, or its plugin was loaded or unloaded.
    Lens,
    /// The plugin that leaves windows out of captures was loaded or unloaded.
    CapturePlugin,
    /// A layer was opened or closed. The others may have been moved to make room.
    Layers,
    /// The user has come to [`SHARED_SCREEN`], which they can't see.
    SharedScreenFocused,
}

/// Returns the compositor that is running, or None if it isn't a known one.
pub fn current() -> Option<Box<dyn Compositor>> {
    hyprland::Hyprland::new().map(|adapter| Box::new(adapter) as Box<dyn Compositor>)
}

impl State {
    /// Updates the state with a change, without asking the compositor. Returns false if the state has to be
    /// read again.
    pub fn apply_change(&mut self, change: Change) -> bool {
        match change {
            Change::Unknown | Change::Reloaded | Change::WindowOpened(_) | Change::SharedScreenFocused => {
                return false;
            }
            Change::Lens | Change::CapturePlugin | Change::Layers => {}
            Change::Title { window, title } => {
                let Some(changed_window) = self.windows.iter_mut().find(|candidate| candidate.id == window)
                else {
                    return false;
                };
                changed_window.title = title;
            }
            Change::ActiveWindow(window) => {
                let newly_active =
                    self.windows.iter_mut().find(|candidate| Some(&candidate.id) == window.as_ref());
                newly_active.into_iter().for_each(|newly_active| newly_active.is_urgent = false);
                self.active_window_id = window;
            }
            Change::Mode(mode) => self.key_mode = mode,
            Change::UrgentWindow(window) => {
                let Some(changed_window) = self.windows.iter_mut().find(|candidate| candidate.id == window)
                else {
                    return false;
                };
                changed_window.is_urgent = true;
            }
        }
        true
    }

    /// Replaces the state with one that was just read. Windows that asked for attention still do, except
    /// those that the user can see now on the focused screen.
    pub(crate) fn replace_with(&mut self, new_state: State) {
        let urgent_ids: Vec<String> =
            self.windows.iter().filter(|window| window.is_urgent).map(|window| window.id.clone()).collect();
        *self = new_state;
        let shown_workspaces: Vec<&String> = self
            .screens
            .iter()
            .filter(|screen| screen.is_focused)
            .flat_map(|screen| [Some(&screen.shown_workspace), screen.special_workspace.as_ref()])
            .flatten()
            .collect();
        for window in &mut self.windows {
            window.is_urgent =
                urgent_ids.contains(&window.id) && !shown_workspaces.contains(&&window.workspace_id);
        }
    }

    /// Whether a fullscreen window covers the screen.
    pub fn is_covered(&self, screen: &Screen) -> bool {
        let shown_workspaces = [Some(&screen.shown_workspace), screen.special_workspace.as_ref()];
        self.windows
            .iter()
            .any(|window| window.is_fullscreen && shown_workspaces.contains(&Some(&window.workspace_id)))
    }

    pub fn active_window(&self) -> Option<&Window> {
        let id = self.active_window_id.as_ref()?;
        self.windows.iter().find(|window| &window.id == id)
    }
}

/// The state of the compositor, kept up to date on a thread of its own. `wake` is called each time it
/// changes.
pub struct StateWatch {
    latest: Arc<Mutex<Option<State>>>,
}

impl StateWatch {
    pub fn start(wake: impl Fn() + Send + 'static) -> Option<Self> {
        let compositor = current()?;
        let latest = Arc::new(Mutex::new(None));
        let shared_state = latest.clone();
        keep_running("the compositor", move |on_started| {
            let mut state = None;
            follow_state(compositor.as_ref(), |new_state| {
                on_started();
                if state.as_ref() != Some(&new_state) {
                    state = Some(new_state.clone());
                    *shared_state.lock().unwrap_or_else(PoisonError::into_inner) = Some(new_state);
                    wake();
                }
            })
        });
        Some(Self { latest })
    }

    /// Returns the latest state, or None if it hasn't changed since the last call.
    pub fn take_latest(&self) -> Option<State> {
        self.latest.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

/// Calls `on_change` each time the compositor has read its config again, and each time the lens, the capture plugin or the
/// layers change or the user comes to [`SHARED_SCREEN`]. The first call is made at once, as if the config had just been read. The
/// calls are made on another thread.
pub fn on_change_outside_state(on_change: impl Fn(Change) + Send + 'static) {
    let Some(compositor) = current() else { return };
    keep_running("the compositor", move |on_started| {
        let changes = compositor.changes()?;
        on_started();
        on_change(Change::Reloaded);
        let is_wanted = |change: &Change| {
            matches!(
                change,
                Change::Reloaded
                    | Change::Lens
                    | Change::CapturePlugin
                    | Change::Layers
                    | Change::SharedScreenFocused
            )
        };
        changes.filter(is_wanted).for_each(&on_change);
        Err(io::ErrorKind::UnexpectedEof.into())
    });
}

/// Tells when the compositor last gave the keyboard focus back to the window that had it, without the user
/// doing anything. Hyprland does that when a window opens where the user isn't. Anything else that had the
/// keyboard at the time has then lost it.
#[derive(Debug, Clone, Default)]
pub struct FocusReturnWatch(Arc<Mutex<Option<Instant>>>);

impl FocusReturnWatch {
    /// Starts to follow the compositor. If no known compositor is running, the focus is never reported as
    /// given back.
    pub fn start() -> Self {
        let focus_watch = Self::default();
        let (Some(compositor), returned_at) = (current(), focus_watch.0.clone()) else { return focus_watch };
        keep_running("the compositor", move |on_started| {
            let changes = compositor.changes()?;
            let mut history = FocusHistory {
                active_window_id: compositor.state()?.active_window_id,
                opened_window_id: None,
            };
            on_started();
            for change in changes {
                if history.record_change(change) {
                    *returned_at.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
                }
            }
            Err(io::ErrorKind::UnexpectedEof.into())
        });
        focus_watch
    }

    /// Whether the focus has been given back since `moment`.
    pub fn has_returned_since(&self, moment: Instant) -> bool {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).is_some_and(|returned_at| returned_at >= moment)
    }
}

/// What [`FocusReturnWatch`] has seen, to recognise when the focus is given back.
struct FocusHistory {
    active_window_id: Option<String>,
    /// The window that was opened, if that was the change just before this one.
    opened_window_id: Option<String>,
}

impl FocusHistory {
    /// Whether this change means that the focus was given back. That is so when a window opens and the very
    /// next change says that a window is active, but it is the one that was active already.
    fn record_change(&mut self, change: Change) -> bool {
        if change == Change::Layers {
            return false;
        }
        let opened_before = self.opened_window_id.take();
        match change {
            Change::WindowOpened(window) => self.opened_window_id = Some(window),
            Change::ActiveWindow(window) => {
                let is_returned = window.is_some()
                    && window == self.active_window_id
                    && opened_before.is_some()
                    && opened_before != window;
                self.active_window_id = window;
                return is_returned;
            }
            _ => {}
        }
        false
    }
}

/// Reads the whole state, and then follows each change until the connection to the compositor is lost.
fn follow_state(compositor: &dyn Compositor, mut on_state: impl FnMut(State)) -> io::Result<()> {
    // This starts to listen before it reads the state, so that no change in between is missed.
    let changes = compositor.changes()?;
    let mut state = compositor.state()?;
    on_state(state.clone());
    for change in changes.filter(|change| *change != Change::Layers) {
        if !state.apply_change(change) {
            state.replace_with(compositor.state()?);
        }
        on_state(state.clone());
    }
    Err(io::Error::new(io::ErrorKind::UnexpectedEof, "it stopped telling"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focus_return_is_recognized() {
        let active_change = |window: &str| Change::ActiveWindow(Some(window.into()));
        let opened_change = |window: &str| Change::WindowOpened(window.into());
        let new_history = || FocusHistory { active_window_id: Some("a".into()), opened_window_id: None };
        let last_result = |changes: Vec<Change>| {
            let mut history = new_history();
            changes.into_iter().map(|change| history.record_change(change)).last()
        };
        assert_eq!(
            last_result(vec![opened_change("b"), active_change("a")]),
            Some(true),
            "b opened elsewhere"
        );
        assert_eq!(
            last_result(vec![opened_change("b"), Change::Layers, active_change("a")]),
            Some(true),
            "a layer has nothing to do with it"
        );
        assert_eq!(last_result(vec![opened_change("b"), active_change("b")]), Some(false), "b opened here");
        assert_eq!(last_result(vec![active_change("a")]), Some(false), "the user went to it");
        assert_eq!(
            last_result(vec![opened_change("b"), Change::Unknown, active_change("a")]),
            Some(false),
            "something else between"
        );
        assert_eq!(
            last_result(vec![opened_change("b"), Change::ActiveWindow(None)]),
            Some(false),
            "to an empty workspace"
        );
        assert_eq!(
            last_result(vec![active_change("c"), opened_change("b"), active_change("a")]),
            Some(false),
            "to another than before"
        );
    }
}
