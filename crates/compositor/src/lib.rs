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

pub use binds::runs;
use ostrobar_core::{keep, keys::Shortcut};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use std::{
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
    pub active: Option<String>,
    /// The current mode, such as "resize". It is empty in the normal mode, and always for a compositor
    /// without modes.
    pub mode: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Screen {
    /// The name of the screen's connector, such as "DP-2". The bar uses the same name.
    pub name: String,
    pub focused: bool,
    /// The workspace that the screen shows, as a [`Workspace::id`], and the special workspace that is shown
    /// on top of it, if any.
    pub shown: String,
    pub special: Option<String>,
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
    pub special: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Window {
    pub id: String,
    pub title: String,
    /// The id of the app, such as "firefox". It is used to find the app's desktop entry and icon.
    pub app: String,
    pub workspace: String,
    /// The window's identifier in ext-foreign-toplevel-list. [`picture::take`] finds the window by it.
    pub identifier: String,
    /// The window covers its whole screen, including the bar. This is false for a window that is only
    /// maximised.
    pub fullscreen: bool,
    /// The window asks for attention. This stays true until the user looks at it.
    pub urgent: bool,
    /// The process id of the window's program, or 0 if it isn't known.
    pub process: u32,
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
    fn around(self, other: Self) -> Self {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        let width = (self.x + self.width).max(other.x + other.width) - x;
        let height = (self.y + self.height).max(other.y + other.height) - y;
        Self { x, y, width, height }
    }

    /// Returns the part that is also in `other`, or None if they have nothing in common.
    fn within(self, other: Self) -> Option<Self> {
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
    pub caps: bool,
    pub num: bool,
    /// The state of this keyboard is the one that the compositor itself goes by.
    pub main: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command<'a> {
    /// Goes to a workspace. A special workspace is shown, or hidden if it was already shown.
    ShowWorkspace(&'a Workspace),
    FocusWindow(&'a str),
    /// Starts a program on a special workspace, and shows that workspace. The values are the name of the
    /// workspace, and the program as a command line for a shell.
    StartOnSpecial(&'a str, &'a str),
    /// Presses a key in a window, whether it has the keyboard focus or not. The values are the window, the
    /// modifier keys, such as "CTRL", and xkb's name for the key.
    Press(&'a str, &'a str, &'a str),
    /// Sets whether a layer is visible in screenshots, recordings and screen sharing. The layer is given by
    /// its namespace.
    Captured(&'a str, bool),
}

/// A shortcut in the compositor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bind {
    /// The key in the bar's spelling, such as "Super+q". It is None if the bar doesn't know the key, or if
    /// the shortcut only works in one of the compositor's modes.
    pub key: Option<String>,
    /// The key in a form for people to read, such as "Super+Q" or "Super+←".
    pub shown: String,
    pub does: String,
    /// The bar's command that the shortcut runs, such as "music toggle", if it runs one.
    pub command: Option<String>,
    /// The shortcut comes from the bar's own file.
    pub ours: bool,
    /// The description that the user has given the shortcut in the compositor's config.
    pub note: String,
    /// The entry stands for several shortcuts, from the first digit to the last one ([`runs`]).
    pub digits: Option<(u8, u8)>,
}

pub trait Compositor: Send + Sync {
    /// Returns the name of the screen that the user is on.
    fn focused_screen(&self) -> Option<String>;
    fn state(&self) -> io::Result<State>;
    fn send(&self, command: Command) -> io::Result<()>;
    fn keyboards(&self) -> io::Result<Vec<Keyboard>>;
    /// Returns the options of the keyboard layout, as xkb writes them, such as "caps:escape".
    fn key_options(&self) -> io::Result<Vec<String>>;
    /// Returns all shortcuts of the compositor, with what they do.
    fn binds(&self) -> io::Result<Vec<Bind>>;
    /// Returns the text of a file with these shortcuts, for the compositor to load.
    fn shortcuts(&self, program: &Path, all: &[Shortcut]) -> String;
    /// Returns what must be added for the compositor to load that file: the path of the compositor's config
    /// file and the line to add to it. Returns None if the line is already there.
    fn needs_for(&self, file: &Path) -> Option<(PathBuf, String)>;
    /// Loads those of the bar's plugins for the compositor that the user has, by running the bar's script for
    /// them. This can take a minute.
    fn ready_plugins(&self, script: &Path) -> io::Result<()>;
    /// Returns the areas of the windows that can be seen now, without what is outside all screens.
    fn seen_windows(&self) -> io::Result<Vec<Area>>;
    /// Returns the lens as it is now, or None if the compositor has no lens.
    fn lens(&self) -> io::Result<Option<Lens>>;
    /// The error is `Unsupported` if the compositor has no lens.
    fn tell_lens(&self, what: LensDoes) -> io::Result<()>;
    /// Sets how the lens looks. The settings have the names that the plugin gives them. They hold until the
    /// compositor reads its config again.
    fn set_lens(&self, settings: &[(&str, Json)]) -> io::Result<()>;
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

/// What the lens can be told to do. The names are those of the bar's commands and the plugin's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LensDoes {
    On,
    Off,
    Toggle,
    In,
    Out,
}

impl LensDoes {
    const ALL: [(&'static str, Self); 5] = [
        ("on", Self::On),
        ("off", Self::Off),
        ("toggle", Self::Toggle),
        ("in", Self::In),
        ("out", Self::Out),
    ];

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|(its, _)| *its == name).map(|(_, does)| *does)
    }

    fn name(self) -> &'static str {
        Self::ALL.iter().find(|(_, does)| *does == self).map_or("", |(name, _)| name)
    }
}

/// A change, with as much as the compositor tells about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// The compositor doesn't tell enough about the change, so the whole state has to be read again.
    Some,
    Title {
        window: String,
        title: String,
    },
    Active(Option<String>),
    /// A window was opened. The whole state has to be read again.
    Opened(String),
    Mode(String),
    /// A window asks for attention.
    Urgent(String),
    /// The compositor has read its config again. Everything that was set with [`Command::Captured`] and
    /// [`Compositor::set_lens`] is lost.
    Reloaded,
    /// The lens was turned on or off, or its plugin was loaded or unloaded.
    Lens,
}

/// Returns the compositor that is running, or None if it isn't a known one.
pub fn current() -> Option<Box<dyn Compositor>> {
    hyprland::Hyprland::new().map(|h| Box::new(h) as Box<dyn Compositor>)
}

impl State {
    /// Updates the state with a change, without asking the compositor. Returns false if the state has to be
    /// read again.
    pub fn take(&mut self, change: Change) -> bool {
        match change {
            Change::Some | Change::Reloaded | Change::Opened(_) => return false,
            Change::Lens => {}
            Change::Title { window, title } => {
                let Some(one) = self.windows.iter_mut().find(|one| one.id == window) else { return false };
                one.title = title;
            }
            Change::Active(window) => {
                let one = self.windows.iter_mut().find(|one| Some(&one.id) == window.as_ref());
                one.into_iter().for_each(|one| one.urgent = false);
                self.active = window;
            }
            Change::Mode(mode) => self.mode = mode,
            Change::Urgent(window) => {
                let Some(one) = self.windows.iter_mut().find(|one| one.id == window) else { return false };
                one.urgent = true;
            }
        }
        true
    }

    /// Replaces the state with one that was just read. Windows that asked for attention still do, except
    /// those that the user can see now on the focused screen.
    pub(crate) fn read_again(&mut self, now: State) {
        let urgent: Vec<String> =
            self.windows.iter().filter(|one| one.urgent).map(|one| one.id.clone()).collect();
        *self = now;
        let shown: Vec<&String> = self
            .screens
            .iter()
            .filter(|s| s.focused)
            .flat_map(|s| [Some(&s.shown), s.special.as_ref()])
            .flatten()
            .collect();
        for one in &mut self.windows {
            one.urgent = urgent.contains(&one.id) && !shown.contains(&&one.workspace);
        }
    }

    /// Whether a fullscreen window covers the screen.
    pub fn covered(&self, screen: &Screen) -> bool {
        let shown = [Some(&screen.shown), screen.special.as_ref()];
        self.windows.iter().any(|one| one.fullscreen && shown.contains(&Some(&one.workspace)))
    }

    pub fn active_window(&self) -> Option<&Window> {
        let id = self.active.as_ref()?;
        self.windows.iter().find(|one| &one.id == id)
    }
}

/// The state of the compositor, kept up to date on a thread of its own. `wake` is called each time it
/// changes.
pub struct Watch {
    latest: Arc<Mutex<Option<State>>>,
}

impl Watch {
    pub fn start(wake: impl Fn() + Send + 'static) -> Option<Self> {
        let compositor = current()?;
        let latest = Arc::new(Mutex::new(None));
        let kept = latest.clone();
        keep("the compositor", move |began| {
            let mut state = None;
            follow(compositor.as_ref(), |now| {
                began();
                if state.as_ref() != Some(&now) {
                    state = Some(now.clone());
                    *kept.lock().unwrap_or_else(PoisonError::into_inner) = Some(now);
                    wake();
                }
            })
        });
        Some(Self { latest })
    }

    /// Returns the latest state, or None if it hasn't changed since the last call.
    pub fn take(&self) -> Option<State> {
        self.latest.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

/// Calls `then` each time the compositor has read its config again, and each time the lens changes. The first
/// call is made at once, as if the config had just been read. The calls are made on another thread.
pub fn on_reload_or_lens(then: impl Fn(Change) + Send + 'static) {
    let Some(compositor) = current() else { return };
    keep("the compositor", move |began| {
        let changes = compositor.changes()?;
        began();
        then(Change::Reloaded);
        changes.filter(|change| matches!(change, Change::Reloaded | Change::Lens)).for_each(&then);
        Err(io::ErrorKind::UnexpectedEof.into())
    });
}

/// Tells when the compositor last gave the keyboard focus back to the window that had it, without the user
/// doing anything. Hyprland does that when a window opens where the user isn't. Anything else that had the
/// keyboard at the time has then lost it.
#[derive(Debug, Clone, Default)]
pub struct GivenBack(Arc<Mutex<Option<Instant>>>);

impl GivenBack {
    /// Starts to follow the compositor. If no known compositor is running, the focus is never reported as
    /// given back.
    pub fn watch() -> Self {
        let new = Self::default();
        let (Some(compositor), last) = (current(), new.0.clone()) else { return new };
        keep("the compositor", move |began| {
            let changes = compositor.changes()?;
            let mut seen = Seen { active: compositor.state()?.active, opened: None };
            began();
            for change in changes {
                if seen.given_back(change) {
                    *last.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
                }
            }
            Err(io::ErrorKind::UnexpectedEof.into())
        });
        new
    }

    /// Whether the focus has been given back since `then`.
    pub fn since(&self, then: Instant) -> bool {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).is_some_and(|at| at >= then)
    }
}

/// What [`GivenBack`] has seen, to recognise when the focus is given back.
struct Seen {
    active: Option<String>,
    /// The window that was opened, if that was the change just before this one.
    opened: Option<String>,
}

impl Seen {
    /// Whether this change means that the focus was given back. That is so when a window opens and the very
    /// next change says that a window is active, but it is the one that was active already.
    fn given_back(&mut self, change: Change) -> bool {
        let opened = self.opened.take();
        match change {
            Change::Opened(window) => self.opened = Some(window),
            Change::Active(window) => {
                let back = window.is_some() && window == self.active && opened.is_some() && opened != window;
                self.active = window;
                return back;
            }
            _ => {}
        }
        false
    }
}

/// Reads the whole state, and then follows each change until the connection to the compositor is lost.
fn follow(compositor: &dyn Compositor, mut now: impl FnMut(State)) -> io::Result<()> {
    // This starts to listen before it reads the state, so that no change in between is missed.
    let changes = compositor.changes()?;
    let mut state = compositor.state()?;
    now(state.clone());
    for change in changes {
        if !state.take(change) {
            state.read_again(compositor.state()?);
        }
        now(state.clone());
    }
    Err(io::Error::new(io::ErrorKind::UnexpectedEof, "it stopped telling"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn given_back_only_by_the_compositor_itself() {
        let active = |window: &str| Change::Active(Some(window.into()));
        let opened = |window: &str| Change::Opened(window.into());
        let seen = || Seen { active: Some("a".into()), opened: None };
        let last = |changes: Vec<Change>| {
            let mut seen = seen();
            changes.into_iter().map(|change| seen.given_back(change)).last()
        };
        assert_eq!(last(vec![opened("b"), active("a")]), Some(true), "b opened elsewhere");
        assert_eq!(last(vec![opened("b"), active("b")]), Some(false), "b opened here");
        assert_eq!(last(vec![active("a")]), Some(false), "the user went to it");
        assert_eq!(last(vec![opened("b"), Change::Some, active("a")]), Some(false), "something else between");
        assert_eq!(last(vec![opened("b"), Change::Active(None)]), Some(false), "to an empty workspace");
        assert_eq!(last(vec![active("c"), opened("b"), active("a")]), Some(false), "to another than before");
    }
}
