//! Shows a tab for each workspace, on every screen. Numbered workspaces come first, then named ones, and then
//! special ones. A click goes to the workspace, and the wheel steps through those that aren't special.
//!
//! Pointing at a workspace that isn't on any screen shows a list of its windows, and a click on a window goes
//! to it. A right click opens a card that stays open, with pictures of the windows.

mod pictures;

use ostrobar_pill::{
    Bar, Program, SentTabs, Settings, Start, Words,
    compositor::{self, Command, Compositor, State, Watch, Window, Workspace},
    is_on, list_setting, load_texts,
    parts::{column, line, scroll, text, view},
    run,
};
use ostrobar_protocol::{
    look::{Align, CardWidth, Color, TextSize},
    message::{Place, PointerButton, ToPill, Value},
    node::{Kind, Node},
    view::{Part, View},
};
use pictures::Pictures;
use std::{collections::BTreeMap, io, process::ExitCode};

/// The greatest height of the list of windows before it scrolls, in rows of text.
const ROWS: u16 = 12;
/// How many windows are shown as pictures. The rest are shown as rows of text.
const TILES: usize = 6;
/// The shape of a picture: its width divided by its height.
const RATIO: f32 = 1.6;

#[derive(Default, Clone, PartialEq)]
struct Entry {
    hidden: Vec<String>,
    preview: bool,
    thumbnails: bool,
}

struct Workspaces {
    words: Words,
    entries: BTreeMap<String, Entry>,
    compositor: Option<Box<dyn Compositor>>,
    watch: Option<Watch>,
    state: State,
    pictures: Pictures,
    tabs: SentTabs,
}

fn main() -> ExitCode {
    run::<Workspaces>()
}

impl Program for Workspaces {
    fn start(bar: &Bar, Start { instances, surroundings, waker, .. }: Start) -> io::Result<Self> {
        bar.hello(&[], Vec::new())?;
        Ok(Self {
            words: load_texts(&surroundings),
            entries: entries(&instances),
            compositor: compositor::current(),
            pictures: Pictures::new(waker.clone()),
            watch: Watch::start(move || waker.wake()),
            state: State::default(),
            tabs: SentTabs::default(),
        })
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.entries = entries(&instances);
                self.tabs.retain(|name| instances.contains_key(name));
            }
            ToPill::Surroundings { surroundings } => self.words = load_texts(&surroundings),
            ToPill::Action { place, action, value } => self.act(bar, place, &action, value)?,
            ToPill::Click { place, button: PointerButton::Right } => {
                if self.opens(&place) {
                    bar.open(place, Part::Full)?;
                }
            }
            ToPill::Opened { place, part: Part::Full, .. } => {
                let pictures = self.entries.get(&place.instance).is_some_and(|entry| entry.thumbnails);
                if let Some(tab) = place.tab.filter(|_| pictures) {
                    let windows = self.tiled(&tab);
                    self.pictures.opened(&tab, windows);
                }
            }
            ToPill::Closed { place, .. } if self.pictures.open() == place.tab.as_deref() => {
                self.pictures.closed();
            }
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        let state = self.watch.as_ref().and_then(Watch::take);
        let changed = state.is_some();
        self.state = state.unwrap_or_else(|| std::mem::take(&mut self.state));
        if let Some(open) = self.pictures.open() {
            let windows = self.tiled(open);
            if changed {
                self.pictures.changed(&windows);
            }
            self.pictures.look(windows);
        }
        self.pictures.take();
        self.show(bar)
    }

    fn next_wake(&self) -> Option<i64> {
        self.pictures.again()
    }
}

fn entries(instances: &BTreeMap<String, Settings>) -> BTreeMap<String, Entry> {
    let entry = |settings| Entry {
        hidden: list_setting(settings, "hidden").map(Into::into).collect(),
        preview: is_on(settings, "preview"),
        thumbnails: is_on(settings, "thumbnails"),
    };
    instances.iter().map(|(name, settings)| (name.clone(), entry(settings))).collect()
}

impl Workspaces {
    /// Whether the tab has a card to open.
    fn opens(&self, place: &Place) -> bool {
        let workspace = self.state.workspaces.iter().find(|w| Some(&w.id) == place.tab.as_ref());
        let entry = self.entries.get(&place.instance);
        workspace.zip(entry).is_some_and(|(w, entry)| peek(&self.state, w, entry, &self.words).is_some())
    }

    /// Returns the ids of the windows on a workspace that are shown as pictures.
    fn tiled(&self, workspace: &str) -> Vec<String> {
        on(&self.state, workspace).take(TILES).map(|w| w.id.clone()).collect()
    }

    fn act(&self, bar: &Bar, place: Place, action: &str, value: Option<Value>) -> io::Result<()> {
        let Some(compositor) = &self.compositor else { return Ok(()) };
        let done = match action {
            "go" => {
                let Some(one) =
                    place.tab.as_ref().and_then(|id| self.state.workspaces.iter().find(|w| &w.id == id))
                else {
                    return Ok(());
                };
                compositor.send(Command::ShowWorkspace(one))
            }
            "step" => {
                let Some(Value::Number(up)) = value else { return Ok(()) };
                let Some(entry) = self.entries.get(&place.instance) else { return Ok(()) };
                match step(&self.state, entry, up) {
                    Some(next) => compositor.send(Command::ShowWorkspace(next)),
                    None => Ok(()),
                }
            }
            _ => match action.strip_prefix("window:") {
                Some(window) => {
                    let done = compositor.send(Command::FocusWindow(window));
                    bar.close_for_window(&place)?;
                    done
                }
                None => Ok(()),
            },
        };
        if let Err(e) = done {
            eprintln!("the compositor didn't do it: {e}");
        }
        Ok(())
    }

    fn show(&mut self, bar: &Bar) -> io::Result<()> {
        for (instance, entry) in &self.entries {
            let one = |workspace: &Workspace| {
                let peek = peek(&self.state, workspace, entry, &self.words);
                let full = (peek.is_some() && entry.thumbnails)
                    .then(|| full(&self.state, workspace, &self.pictures, &self.words));
                (workspace.id.clone(), tab(&self.state, workspace, &self.words), peek, full)
            };
            let now = sorted(&self.state, entry).into_iter().map(one).collect();
            self.tabs.show(bar, instance, now)?;
        }
        Ok(())
    }
}

/// Returns the workspaces to show: numbered ones first, then named ones, then special ones. Each comes only
/// once, and the hidden ones are left out.
fn sorted<'a>(state: &'a State, entry: &Entry) -> Vec<&'a Workspace> {
    let mut all: Vec<&Workspace> = Vec::new();
    for one in &state.workspaces {
        if !entry.hidden.contains(&one.id) && !all.iter().any(|w| w.id == one.id) {
            all.push(one);
        }
    }
    let rank = |w: &Workspace| match (w.special, w.number) {
        (true, _) => (2, 0),
        (false, Some(n)) => (0, n),
        (false, None) => (1, 0),
    };
    all.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| a.name.cmp(&b.name)));
    all
}

/// Returns the workspace that the wheel goes to from the one the user is on. Scrolling up goes to the
/// previous one. Returns None at either end.
fn step<'a>(state: &'a State, entry: &Entry, up: f64) -> Option<&'a Workspace> {
    let list: Vec<&Workspace> = sorted(state, entry).into_iter().filter(|w| !w.special).collect();
    let here = state.screens.iter().find(|s| s.focused).map(|s| &s.shown)?;
    let at = list.iter().position(|w| &w.id == here)?;
    let next = if up > 0.0 { at.checked_sub(1)? } else { at + 1 };
    list.get(next).copied()
}

/// Returns whether the workspace is on any screen, and whether it is on the screen that the user is on.
fn shown(state: &State, workspace: &Workspace) -> (bool, bool) {
    let on = |s: &compositor::Screen| s.shown == workspace.id || s.special.as_ref() == Some(&workspace.id);
    let shown = state.screens.iter().any(on);
    let focused = state.screens.iter().any(|s| s.focused && on(s));
    (shown, focused)
}

/// Returns the windows on the workspace with this id.
fn on<'a>(state: &'a State, workspace: &'a str) -> impl Iterator<Item = &'a Window> {
    state.windows.iter().filter(move |w| w.workspace == workspace)
}

fn urgent(state: &State, workspace: &Workspace) -> bool {
    on(state, &workspace.id).any(|w| w.urgent)
}

fn tab(state: &State, workspace: &Workspace, words: &Words) -> View {
    let (shown, focused) = shown(state, workspace);
    let urgent = urgent(state, workspace);
    let icon = if urgent {
        "warning".to_owned()
    } else if shown {
        "workspaceShown".to_owned()
    } else {
        format!("workspace.{}", workspace.name)
    };
    let name = words.t("workspace", &[("short_name", workspace.name.as_str().into())]);
    let state_word =
        if urgent { Some(words.t("needs_attention", &[])) } else { shown.then(|| words.t("shown", &[])) };
    let spoken = state_word.map_or_else(|| name.clone(), |word| format!("{name}, {word}"));
    let glyph = Kind::Glyph { icon, size: TextSize::Body, color: None, breathes: false };
    let text = Kind::Text {
        text: format!("{} ", workspace.name),
        size: TextSize::Body,
        color: None,
        bold: false,
        wrap: false,
    };
    let mut content = line(0.0, vec![glyph.into(), Node::from(text)]);
    let color = if urgent { Some("urgent") } else { focused.then_some("focused") };
    if let Some(color) = color {
        let child = Box::new(content);
        content = Kind::Frame { color: Some(Color::theme(color)), padding: 0.0, child }.into();
    }
    let root = Node::from(Kind::Press { action: "go".into(), aside: None, child: Box::new(content) })
        .wheel("step")
        .spoken(spoken.clone());
    view(root, spoken, CardWidth::S)
}

/// Builds the list of a workspace's windows. Returns None if the workspace is on a screen, has no windows, or
/// if the user has turned the list off.
fn peek(state: &State, workspace: &Workspace, entry: &Entry, words: &Words) -> Option<View> {
    let windows: Vec<_> = on(state, &workspace.id).collect();
    if !entry.preview || shown(state, workspace).0 || windows.is_empty() {
        return None;
    }
    let rows =
        Kind::Column { gap: 0.0, align: Align::default(), children: windows.into_iter().map(row).collect() };
    let root = scroll(ROWS, rows.into()).id("windows");
    Some(card(root, CardWidth::S, workspace, words))
}

/// Builds the card that stays open. The first windows are shown as pictures, and the rest as rows. The card
/// is wider if there are more pictures.
fn full(state: &State, workspace: &Workspace, pictures: &Pictures, words: &Words) -> View {
    let windows: Vec<_> = on(state, &workspace.id).collect();
    let (tiled, listed) = windows.split_at(windows.len().min(TILES));
    let (columns, width) = match tiled.len() {
        0..=1 => (1, CardWidth::S),
        2..=4 => (2, CardWidth::M),
        _ => (3, CardWidth::L),
    };
    let tiles = tiled.iter().map(|w| tile(w, pictures)).collect();
    let mut all = vec![Kind::Grid { columns, gap: 1.0, children: tiles }.into()];
    all.extend(listed.iter().copied().map(row));
    card(column(1.0, all), width, workspace, words)
}

fn card(root: Node, width: CardWidth, workspace: &Workspace, words: &Words) -> View {
    let name = words.t("workspace", &[("short_name", workspace.name.as_str().into())]);
    view(root, name, width)
}

fn title(window: &Window) -> String {
    if window.title.is_empty() { window.app.clone() } else { window.title.clone() }
}

fn row(window: &Window) -> Node {
    Kind::Row {
        label: title(window),
        value: String::new(),
        icon: "app".into(),
        app: window.app.clone(),
        color: None,
        action: Some(format!("window:{}", window.id)),
    }
    .into()
}

/// Builds a window's picture with its title below. Until there is a picture, the app's icon is shown in the
/// same space.
fn tile(window: &Window, pictures: &Pictures) -> Node {
    let taken = pictures.of(&window.id);
    let path = taken.map(|path| path.to_string_lossy().into_owned()).unwrap_or_default();
    let mut shown = vec![Node::from(Kind::Picture { path, ratio: Some(RATIO) }).spoken("")];
    if taken.is_none() {
        shown.push(Kind::AppIcon { app: window.app.clone(), size: TextSize::Display, faint: false }.into());
    }
    let name = line(
        1.5,
        vec![
            Kind::AppIcon { app: window.app.clone(), size: TextSize::Body, faint: false }.into(),
            text(title(window), TextSize::Body, "text").grow(),
        ],
    );
    let child = Box::new(column(1.0, vec![Kind::Stack { children: shown }.into(), name]));
    let frame = Kind::Frame { color: Some(Color::theme("clear")), padding: 1.0, child };
    Node::from(Kind::Press {
        action: format!("window:{}", window.id),
        aside: None,
        child: Box::new(frame.into()),
    })
    .id(format!("window:{}", window.id))
    .spoken(title(window))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ostrobar_pill::compositor::Screen;
    use ostrobar_protocol::message::Surroundings;

    fn workspace(id: &str, number: Option<i64>) -> Workspace {
        let special = id.starts_with("special:");
        let name = id.trim_start_matches("special:").into();
        Workspace { id: id.into(), name, screen: "DP-1".into(), number, special }
    }

    fn state() -> State {
        State {
            screens: vec![Screen { name: "DP-1".into(), focused: true, shown: "2".into(), special: None }],
            workspaces: vec![
                workspace("special:music", None),
                workspace("steam", None),
                workspace("10", Some(10)),
                workspace("2", Some(2)),
                workspace("1", Some(1)),
            ],
            windows: vec![Window {
                id: "a".into(),
                title: "~".into(),
                app: "kitty".into(),
                workspace: "1".into(),
                ..Window::default()
            }],
            ..State::default()
        }
    }

    #[test]
    fn numbered_then_named_then_special() {
        let entry = Entry { hidden: Vec::new(), preview: true, thumbnails: true };
        let all = state();
        let ids: Vec<_> = sorted(&all, &entry).iter().map(|w| w.id.as_str()).collect();
        assert_eq!(ids, ["1", "2", "10", "steam", "special:music"]);
        let hidden = Entry { hidden: vec!["special:music".into()], preview: true, thumbnails: true };
        assert_eq!(sorted(&state(), &hidden).len(), 4);
    }

    #[test]
    fn the_wheel_steps_but_not_past_the_ends() {
        let entry = Entry { hidden: Vec::new(), preview: true, thumbnails: true };
        let state = state();
        assert_eq!(step(&state, &entry, 1.0).map(|w| w.id.as_str()), Some("1"));
        assert_eq!(step(&state, &entry, -1.0).map(|w| w.id.as_str()), Some("10"));
        let mut first = state.clone();
        first.screens[0].shown = "1".into();
        assert!(step(&first, &entry, 1.0).is_none());
        let mut last = state;
        last.screens[0].shown = "steam".into();
        assert!(step(&last, &entry, -1.0).is_none(), "special ones aren't stepped to");
    }

    #[test]
    fn a_card_only_for_one_not_shown_with_windows() {
        let (state, entry) = (state(), Entry { hidden: Vec::new(), preview: true, thumbnails: true });
        let words = load_texts(&Surroundings::default());
        assert!(peek(&state, &state.workspaces[4], &entry, &words).is_some(), "1: not shown, a window");
        assert!(peek(&state, &state.workspaces[3], &entry, &words).is_none(), "2: shown");
        assert!(peek(&state, &state.workspaces[2], &entry, &words).is_none(), "10: no windows");
        let off = Entry { preview: false, ..entry };
        assert!(peek(&state, &state.workspaces[4], &off, &words).is_none());
    }
}
