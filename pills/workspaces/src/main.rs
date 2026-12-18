//! The workspaces: a tab each, on every screen, numbered ones first, then named ones, then special ones. A click
//! goes there, the wheel steps through the ones that aren't special. Hovering one that isn't on a screen shows its
//! windows (a click goes to one); a right click keeps that card open, with the windows' pictures.

mod pictures;

use ostrobar_pill::{
    Bar, Next, Settings,
    compositor::{self, Command, Compositor, State, Watch, Window, Workspace},
    parts::{column, line, text},
    words,
};
use ostrobar_protocol::{
    look::{Align, CardWidth, Color, TextSize},
    message::{FromPill, Place, PointerButton, Surroundings, ToPill, Value},
    node::{Kind, Node},
    view::{Part, Style, View},
};
use pictures::Pictures;
use std::{collections::BTreeMap, io};

/// How many window rows show before they scroll.
const ROWS: u16 = 12;
/// How many windows have a picture; the rest are rows.
const TILES: usize = 6;
/// A picture's room: its width for a height of 1.
const RATIO: f32 = 1.6;

#[derive(Default, Clone, PartialEq)]
struct Entry {
    hidden: Vec<String>,
    preview: bool,
    thumbnails: bool,
}

/// A tab's view, and its card's: hovered, and kept open.
type Views = (View, Option<View>, Option<View>);
/// An entry's tabs, and each tab's views, as last sent.
type Sent = (Vec<String>, BTreeMap<String, Views>);

struct Workspaces {
    surroundings: Surroundings,
    entries: BTreeMap<String, Entry>,
    compositor: Option<Box<dyn Compositor>>,
    state: State,
    pictures: Pictures,
    /// What each entry was last sent, so only what changed is sent again: its tabs, and each tab's views.
    sent: BTreeMap<String, Sent>,
}

fn main() -> io::Result<()> {
    let mut bar = Bar::connect();
    let waker = bar.waker()?;
    let pictures = Pictures::new(waker.clone());
    let watch = Watch::start(move || waker.wake());
    let mut pill = Workspaces {
        surroundings: Surroundings::default(),
        entries: BTreeMap::new(),
        compositor: compositor::current(),
        state: State::default(),
        pictures,
        sent: BTreeMap::new(),
    };
    loop {
        match bar.next_by(pill.pictures.again())? {
            Next::End => return Ok(()),
            Next::Time => {
                let state = watch.as_ref().and_then(Watch::take);
                let changed = state.is_some();
                if let Some(state) = state {
                    pill.state = state;
                    if let Some(open) = pill.pictures.open() {
                        let windows = pill.tiled(open);
                        pill.pictures.changed(&windows);
                    }
                }
                if let Some(open) = pill.pictures.open() {
                    let windows = pill.tiled(open);
                    pill.pictures.look(windows);
                }
                // (both are taken, whichever woke it)
                if pill.pictures.take() || changed {
                    pill.show(&bar)?;
                }
            }
            Next::Message(message) => match *message {
                ToPill::Hello { instances, surroundings, .. } => {
                    bar.hello(&[], Vec::new())?;
                    pill.surroundings = surroundings;
                    pill.set(&instances);
                    pill.show(&bar)?;
                }
                ToPill::Settings { instances } => {
                    pill.set(&instances);
                    pill.show(&bar)?;
                }
                ToPill::Surroundings { surroundings } if surroundings != pill.surroundings => {
                    pill.surroundings = surroundings;
                    pill.sent.clear();
                    pill.show(&bar)?;
                }
                ToPill::Action { place, action, value } => pill.act(&bar, place, &action, value)?,
                ToPill::Click { place, button: PointerButton::Right } => {
                    let opens =
                        pill.sent.get(&place.instance).and_then(|(_, tabs)| tabs.get(place.tab.as_ref()?));
                    if opens.is_some_and(|(_, peek, _)| peek.is_some()) {
                        bar.send(&FromPill::Open { place, part: Part::Full })?;
                    }
                }
                ToPill::Opened { place, part: Part::Full } => {
                    let pictures = pill.entries.get(&place.instance).is_some_and(|entry| entry.thumbnails);
                    if let Some(tab) = place.tab.filter(|_| pictures) {
                        let windows = pill.tiled(&tab);
                        pill.pictures.opened(&tab, windows);
                    }
                }
                ToPill::Closed { place, .. } if pill.pictures.open() == place.tab.as_deref() => {
                    pill.pictures.closed();
                    pill.show(&bar)?;
                }
                _ => {}
            },
        }
    }
}

impl Workspaces {
    fn set(&mut self, instances: &BTreeMap<String, Settings>) {
        let entry = |settings: &Settings| Entry {
            hidden: settings
                .get("hidden")
                .and_then(|h| h.as_array())
                .into_iter()
                .flatten()
                .filter_map(|name| name.as_str().map(Into::into))
                .collect(),
            preview: settings.get("preview").and_then(|p| p.as_bool()).unwrap_or(true),
            thumbnails: settings.get("thumbnails").and_then(|t| t.as_bool()).unwrap_or(true),
        };
        self.entries = instances.iter().map(|(name, settings)| (name.clone(), entry(settings))).collect();
        self.sent.retain(|name, _| instances.contains_key(name));
    }

    /// The windows there that have a picture.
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
                    bar.send(&FromPill::Close { place })?;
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

    /// Each entry's tabs, and of each tab only what changed.
    fn show(&mut self, bar: &Bar) -> io::Result<()> {
        for (instance, entry) in &self.entries {
            let listed = sorted(&self.state, entry);
            let (tabs, views) = self.sent.entry(instance.clone()).or_default();
            let ids: Vec<String> = listed.iter().map(|w| w.id.clone()).collect();
            if *tabs != ids {
                bar.send(&FromPill::Tabs { place: Place::of(instance.clone()), tabs: ids.clone() })?;
                views.retain(|id, _| ids.contains(id));
                *tabs = ids;
            }
            for workspace in listed {
                let peek = peek(&self.state, workspace, entry, &self.surroundings);
                let full = (peek.is_some() && entry.thumbnails)
                    .then(|| full(&self.state, workspace, &self.pictures, &self.surroundings));
                let now = (tab(&self.state, workspace, &self.surroundings), peek, full);
                if views.get(&workspace.id) == Some(&now) {
                    continue;
                }
                let place = Place { tab: Some(workspace.id.clone()), ..Place::of(instance.clone()) };
                let had = views.get(&workspace.id).map(|(_, peek, full)| (peek.is_some(), full.is_some()));
                // (a card that's no more: the tab is shown anew without it)
                if had.is_some_and(|(peek, full)| peek && now.1.is_none() || full && now.2.is_none()) {
                    bar.send(&FromPill::Hide { place: place.clone() })?;
                }
                bar.send(&FromPill::Show { place: place.clone(), part: Part::Tab, view: now.0.clone() })?;
                for (part, view) in [(Part::Peek, &now.1), (Part::Full, &now.2)] {
                    if let Some(view) = view {
                        bar.send(&FromPill::Show { place: place.clone(), part, view: view.clone() })?;
                    }
                }
                views.insert(workspace.id.clone(), now);
            }
        }
        Ok(())
    }
}

/// Numbered ones first, then named ones, then special ones; each once, the hidden ones left out.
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

/// The one the wheel goes to from the one the user is on: up, the one before. None at either end.
fn step<'a>(state: &'a State, entry: &Entry, up: f64) -> Option<&'a Workspace> {
    let list: Vec<&Workspace> = sorted(state, entry).into_iter().filter(|w| !w.special).collect();
    let here = state.screens.iter().find(|s| s.focused).map(|s| &s.shown)?;
    let at = list.iter().position(|w| &w.id == here)?;
    let next = if up > 0.0 { at.checked_sub(1)? } else { at + 1 };
    list.get(next).copied()
}

/// On a screen; and the one the user is on.
fn shown(state: &State, workspace: &Workspace) -> (bool, bool) {
    let on = |s: &compositor::Screen| s.shown == workspace.id || s.special.as_ref() == Some(&workspace.id);
    let shown = state.screens.iter().any(on);
    let focused = state.screens.iter().any(|s| s.focused && on(s));
    (shown, focused)
}

/// The windows there, by the workspace's id.
fn on<'a>(state: &'a State, workspace: &'a str) -> impl Iterator<Item = &'a Window> {
    state.windows.iter().filter(move |w| w.workspace == workspace)
}

fn urgent(state: &State, workspace: &Workspace) -> bool {
    on(state, &workspace.id).any(|w| w.urgent)
}

fn tab(state: &State, workspace: &Workspace, surroundings: &Surroundings) -> View {
    let words = words(surroundings);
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
    let glyph = Kind::Glyph { icon, size: TextSize::Body, color: None };
    let text = Kind::Text {
        text: format!("{} ", workspace.name),
        size: TextSize::Body,
        color: None,
        bold: false,
        wrap: false,
    };
    // (spaces at both ends: with a colour behind it or not, it's as wide)
    let space = Kind::Text { text: " ".into(), size: TextSize::Body, color: None, bold: false, wrap: false };
    let mut content = line(0.0, vec![space.into(), glyph.into(), Node::from(text)]);
    let color = if urgent { Some("urgent") } else { focused.then_some("focused") };
    if let Some(color) = color {
        content =
            Kind::Frame { color: Some(Color::theme(color)), padding: 0.0, child: Box::new(content) }.into();
    }
    let root = Node::from(Kind::Press { action: "go".into(), child: Box::new(content) })
        .wheel("step")
        // (its name says it all: "Workspace 3, shown")
        .spoken("");
    View { root, name: spoken, width: CardWidth::S, style: Style::Card, focus: None }
}

/// Its windows, for one that isn't on a screen and has some.
fn peek(state: &State, workspace: &Workspace, entry: &Entry, surroundings: &Surroundings) -> Option<View> {
    let windows: Vec<_> = on(state, &workspace.id).collect();
    if !entry.preview || shown(state, workspace).0 || windows.is_empty() {
        return None;
    }
    let rows =
        Kind::Column { gap: 0.0, align: Align::default(), children: windows.into_iter().map(row).collect() };
    let root = Node::from(Kind::Scroll { rows: ROWS, child: Box::new(rows.into()) }).id("windows");
    Some(card(root, CardWidth::S, workspace, surroundings))
}

/// Kept open: the first as pictures of themselves (wider for more of them), the rest as rows.
fn full(state: &State, workspace: &Workspace, pictures: &Pictures, surroundings: &Surroundings) -> View {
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
    card(column(1.0, all), width, workspace, surroundings)
}

fn card(root: Node, width: CardWidth, workspace: &Workspace, surroundings: &Surroundings) -> View {
    let name = words(surroundings).t("workspace", &[("short_name", workspace.name.as_str().into())]);
    View { root, name, width, style: Style::Card, focus: None }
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

/// Its picture over its title; until there's one, its app's icon in the same room.
fn tile(window: &Window, pictures: &Pictures) -> Node {
    let taken = pictures.of(&window.id);
    let path = taken.map(|path| path.to_string_lossy().into_owned()).unwrap_or_default();
    let mut shown = vec![Node::from(Kind::Picture { path, ratio: Some(RATIO) }).spoken("")];
    if taken.is_none() {
        shown.push(Kind::AppIcon { app: window.app.clone(), size: TextSize::Display }.into());
    }
    let name = line(
        1.5,
        vec![
            Kind::AppIcon { app: window.app.clone(), size: TextSize::Body }.into(),
            text(title(window), TextSize::Body, "text").grow(),
        ],
    );
    let child = Box::new(column(1.0, vec![Kind::Stack { children: shown }.into(), name]));
    let frame = Kind::Frame { color: Some(Color::theme("clear")), padding: 1.0, child };
    Node::from(Kind::Press { action: format!("window:{}", window.id), child: Box::new(frame.into()) })
        .id(format!("window:{}", window.id))
        .spoken(title(window))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ostrobar_pill::compositor::Screen;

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
        let surroundings = Surroundings::default();
        assert!(
            peek(&state, &state.workspaces[4], &entry, &surroundings).is_some(),
            "1: not shown, a window"
        );
        assert!(peek(&state, &state.workspaces[3], &entry, &surroundings).is_none(), "2: shown");
        assert!(peek(&state, &state.workspaces[2], &entry, &surroundings).is_none(), "10: no windows");
        let off = Entry { preview: false, ..entry };
        assert!(peek(&state, &state.workspaces[4], &off, &surroundings).is_none());
    }
}
