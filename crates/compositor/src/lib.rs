//! What the bar and its pills ask of the compositor: its screens, workspaces and windows, the mode it's in, and
//! commands. The same for each compositor; an adapter for each (Hyprland's now). With none that's known, there's
//! none: a pill that needs one shows nothing.
//!
//! Made from what Hyprland, niri and Sway have in common. What only some have is optional: a special workspace
//! (Hyprland's; Sway's scratchpad), a mode (Hyprland's submap, Sway's mode; niri has none).

mod hyprland;
pub mod picture;

use std::{
    io,
    sync::{Arc, Mutex, PoisonError},
    thread,
    time::Duration,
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
    /// It asks for attention, until it's looked at.
    pub urgent: bool,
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
}

pub trait Compositor: Send + Sync {
    /// The screen the user is on, by its name.
    fn focused_screen(&self) -> Option<String>;
    fn state(&self) -> io::Result<State>;
    fn send(&self, command: Command) -> io::Result<()>;
    fn keyboards(&self) -> io::Result<Vec<Keyboard>>;
    /// The keyboard layout's options ("caps:escape"), as xkb writes them.
    fn key_options(&self) -> io::Result<Vec<String>>;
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
    Mode(String),
    /// A window asks for attention.
    Urgent(String),
}

/// The one that's running, if it's known.
pub fn current() -> Option<Box<dyn Compositor>> {
    hyprland::Hyprland::new().map(|h| Box::new(h) as Box<dyn Compositor>)
}

impl State {
    /// What changed, without asking it again; false: it has to be read again.
    pub fn take(&mut self, change: Change) -> bool {
        match change {
            Change::Some => return false,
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

    pub fn active_window(&self) -> Option<&Window> {
        let id = self.active.as_ref()?;
        self.windows.iter().find(|one| &one.id == id)
    }
}

/// The state, kept up to date beside the caller's thread: `wake` is called each time it's another.
pub struct Watch {
    latest: Arc<Mutex<Option<State>>>,
}

/// After a compositor's gone, how long before it's asked again; longer each time, up to the last.
const AGAIN: [u64; 4] = [100, 500, 2_000, 5_000];

impl Watch {
    pub fn start(wake: impl Fn() + Send + 'static) -> Option<Self> {
        let compositor = current()?;
        let latest = Arc::new(Mutex::new(None));
        let kept = latest.clone();
        thread::spawn(move || {
            let mut tries = 0;
            loop {
                let mut state = None;
                let ran = follow(compositor.as_ref(), |now| {
                    tries = 0;
                    if state.as_ref() != Some(&now) {
                        state = Some(now.clone());
                        *kept.lock().unwrap_or_else(PoisonError::into_inner) = Some(now);
                        wake();
                    }
                });
                if let Err(e) = ran {
                    eprintln!("the compositor: {e}");
                }
                thread::sleep(Duration::from_millis(AGAIN[tries.min(AGAIN.len() - 1)]));
                tries += 1;
            }
        });
        Some(Self { latest })
    }

    /// The newest, if it's another since it was last taken.
    pub fn take(&self) -> Option<State> {
        self.latest.lock().unwrap_or_else(PoisonError::into_inner).take()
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
