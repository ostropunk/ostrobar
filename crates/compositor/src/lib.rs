//! What the bar and its pills ask of the compositor: its screens, workspaces and windows, the mode it's in, and
//! commands. The same for each compositor; an adapter for each (Hyprland's now). With none that's known, there's
//! none: a pill that needs one shows nothing.
//!
//! Made from what Hyprland, niri and Sway have in common. What only some have is optional: a special workspace
//! (Hyprland's; Sway's scratchpad), a mode (Hyprland's submap, Sway's mode; niri has none).

pub mod binds;
mod hyprland;
pub mod picture;

pub use binds::runs;
use ostrobar_core::{keep, keys::Shortcut};
use std::{
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
    time::Instant,
};

/// How it all is now.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct State {
    pub screens: Vec<Screen>,
    /// In the compositor's order.
    pub workspaces: Vec<Workspace>,
    pub windows: Vec<Window>,
    /// The window with the keyboard, by [`Window::id`].
    pub active: Option<String>,
    /// The mode it's in ("resize"); "" for its usual one, and always for one that has none.
    pub mode: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Screen {
    /// Its connector's: "DP-2", as the bar knows it.
    pub name: String,
    pub focused: bool,
    /// The workspace it shows, by [`Workspace::id`], and a special one shown over it.
    pub shown: String,
    pub special: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Workspace {
    /// What it's known by: commands and windows name it so.
    pub id: String,
    /// What's shown: "3", "steam", "music" (a special one's without "special:").
    pub name: String,
    /// The screen it's on.
    pub screen: String,
    /// Its number, if it has one.
    pub number: Option<i64>,
    /// Shown over the others, and hidden again (Hyprland's special workspaces).
    pub special: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Window {
    pub id: String,
    pub title: String,
    /// The app's id ("firefox"): what its desktop entry and icon are found by.
    pub app: String,
    pub workspace: String,
    /// What ext-foreign-toplevel-list calls it: how [`picture::take`] finds it.
    pub identifier: String,
    /// It covers its screen, the bar too. (Not one that's only maximised.)
    pub fullscreen: bool,
    /// It asks for attention, until it's looked at.
    pub urgent: bool,
    /// Its program's number; 0: it isn't known.
    pub process: u32,
}

/// A keyboard as the compositor has it: it keeps the lock keys' state for each.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Keyboard {
    /// The compositor's name for it.
    pub name: String,
    pub caps: bool,
    pub num: bool,
    /// The one whose state is the compositor's own.
    pub main: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command<'a> {
    /// Its own if it's special: shown, or hidden again.
    ShowWorkspace(&'a Workspace),
    FocusWindow(&'a str),
    /// A program (a shell's command line) started on a special workspace, by its name, which is shown then.
    StartOnSpecial(&'a str, &'a str),
    /// A key pressed in a window, whichever has the keyboard: the window, what's held ("CTRL"), the key as xkb calls it.
    Press(&'a str, &'a str, &'a str),
    /// Whether screenshots, recordings and screen sharing show a layer, by its namespace.
    Captured(&'a str, bool),
}

/// A key the compositor has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bind {
    /// As the bar writes it ("Super+q"); none for one it doesn't know, or that's only for one of its modes.
    pub key: Option<String>,
    /// As it's shown ("Super+Q", "Super+←").
    pub shown: String,
    pub does: String,
    /// The bar's command it runs ("music toggle"), this one's or the QML one's, if it does.
    pub command: Option<String>,
    /// It's from the bar's own file.
    pub ours: bool,
    /// What the user says of it there.
    pub note: String,
    /// It's several, from this digit to that ([`runs`]).
    pub digits: Option<(u8, u8)>,
}

pub trait Compositor: Send + Sync {
    /// The screen the user is on, by its name.
    fn focused_screen(&self) -> Option<String>;
    fn state(&self) -> io::Result<State>;
    fn send(&self, command: Command) -> io::Result<()>;
    fn keyboards(&self) -> io::Result<Vec<Keyboard>>;
    /// The keyboard layout's options ("caps:escape"), as xkb writes them.
    fn key_options(&self) -> io::Result<Vec<String>>;
    /// Every key it has itself, with what it does.
    fn binds(&self) -> io::Result<Vec<Bind>>;
    /// A file for it to read, with these.
    fn shortcuts(&self, program: &Path, all: &[Shortcut]) -> String;
    /// What its config needs to read that file: which of its files, and the line. None: it does.
    fn needs_for(&self, file: &Path) -> Option<(PathBuf, String)>;
    /// Readies what [`Command::Captured`] needs, by the bar's script for it. It may take a minute.
    fn ready_captures(&self, script: &Path) -> io::Result<()>;
    /// Its config is read again.
    fn reload(&self) -> io::Result<()>;
    /// What changes, as it happens: [`Change`]s, until it's gone.
    fn changes(&self) -> io::Result<Box<dyn Iterator<Item = Change> + Send>>;
}

/// What happened, as far as it says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// More than it says: the whole state is to be read again.
    Some,
    Title {
        window: String,
        title: String,
    },
    Active(Option<String>),
    /// A window opened: the whole state is to be read again.
    Opened(String),
    Mode(String),
    /// A window asks for attention.
    Urgent(String),
    /// Its config was read again: what it was told with [`Command::Captured`] is gone.
    Reloaded,
}

/// The one that's running, if it's known.
pub fn current() -> Option<Box<dyn Compositor>> {
    hyprland::Hyprland::new().map(|h| Box::new(h) as Box<dyn Compositor>)
}

impl State {
    /// What changed, without asking it again; false: it has to be read again.
    pub fn take(&mut self, change: Change) -> bool {
        match change {
            Change::Some | Change::Reloaded | Change::Opened(_) => return false,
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

    /// Read again: what asked for attention still does, but where it's shown now.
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

/// The state, kept up to date beside the caller's thread: `wake` is called each time it's another.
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

    /// The newest, if it's another since it was last taken.
    pub fn take(&self) -> Option<State> {
        self.latest.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

/// Calls `then` now, and each time the compositor has read its config again. Not on the caller's thread.
pub fn on_reload(then: impl Fn() + Send + 'static) {
    let Some(compositor) = current() else { return };
    keep("the compositor", move |began| {
        let changes = compositor.changes()?;
        began();
        then();
        changes.filter(|change| *change == Change::Reloaded).for_each(|_| then());
        Err(io::ErrorKind::UnexpectedEof.into())
    });
}

/// When the compositor last gave the keyboard back, by itself, to the window that had it: Hyprland does as a window opens
/// where the user isn't. Whoever had the keyboard meanwhile lost it, and the user did nothing.
#[derive(Debug, Clone, Default)]
pub struct GivenBack(Arc<Mutex<Option<Instant>>>);

impl GivenBack {
    /// Follows it from now on. With no compositor that's known it never happens.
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

    /// It has happened since then.
    pub fn since(&self, then: Instant) -> bool {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).is_some_and(|at| at >= then)
    }
}

/// What [`GivenBack`] knows it by.
struct Seen {
    active: Option<String>,
    /// The change before this one was that it opened.
    opened: Option<String>,
}

impl Seen {
    /// A window opened, and the next that's told is that another one is active: the one that was so already.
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

/// Reads it all, then follows each change, until the compositor's gone.
fn follow(compositor: &dyn Compositor, mut now: impl FnMut(State)) -> io::Result<()> {
    // (listening first: nothing between the reading and the listening is missed)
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
