//! The workspaces: a tab each, on every screen, numbered ones first, then named ones, then special ones. A click
//! goes there, the wheel steps through the ones that aren't special. Hovering one that isn't on a screen shows its
//! windows (a click goes to one); a right click keeps that card open.

use ostrobar_pill::{
    Bar, Next, Settings,
    compositor::{self, Command, Compositor, State, Watch, Workspace},
    parts::line,
    words,
};
use ostrobar_protocol::{
    look::{CardWidth, Color, TextSize},
    message::{FromPill, Place, PointerButton, Surroundings, ToPill, Value},
    node::{Kind, Node},
    view::{Part, Style, View},
};
use std::{collections::BTreeMap, io};

/// How many window rows show before they scroll.
const ROWS: u16 = 12;

#[derive(Default, Clone, PartialEq)]
struct Entry {
    hidden: Vec<String>,
    preview: bool,
}

/// An entry's tabs, and each tab's view and card, as last sent.
type Sent = (Vec<String>, BTreeMap<String, (View, Option<View>)>);

struct Workspaces {
    surroundings: Surroundings,
    entries: BTreeMap<String, Entry>,
    compositor: Option<Box<dyn Compositor>>,
    state: State,
    /// What each entry was last sent, so only what changed is sent again: its tabs, and each tab's views.
    sent: BTreeMap<String, Sent>,
}

fn main() -> io::Result<()> {
    let mut bar = Bar::connect();
    let waker = bar.waker()?;
    let watch = Watch::start(move || waker.wake());
    let mut pill = Workspaces {
        surroundings: Surroundings::default(),
        entries: BTreeMap::new(),
        compositor: compositor::current(),
        state: State::default(),
        sent: BTreeMap::new(),
    };
    loop {
        match bar.next_by(None)? {
            Next::End => return Ok(()),
            Next::Time => {
                if let Some(state) = watch.as_ref().and_then(Watch::take) {
                    pill.state = state;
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
                    if opens.is_some_and(|(_, peek)| peek.is_some()) {
                        bar.send(&FromPill::Open { place, part: Part::Full })?;
                    }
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
        };
        self.entries = instances.iter().map(|(name, settings)| (name.clone(), entry(settings))).collect();
        self.sent.retain(|name, _| instances.contains_key(name));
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
                let now = (
                    tab(&self.state, workspace, &self.surroundings),
                    peek(&self.state, workspace, entry, &self.surroundings),
                );
                if views.get(&workspace.id) == Some(&now) {
                    continue;
                }
                let place = Place { tab: Some(workspace.id.clone()), ..Place::of(instance.clone()) };
                let had_peek = views.get(&workspace.id).is_some_and(|(_, peek)| peek.is_some());
                // (a card that's no more: the tab is shown anew without it)
                if had_peek && now.1.is_none() {
                    bar.send(&FromPill::Hide { place: place.clone() })?;
                }
                bar.send(&FromPill::Show { place: place.clone(), part: Part::Tab, view: now.0.clone() })?;
                if let Some(peek) = &now.1 {
                    bar.send(&FromPill::Show { place, part: Part::Peek, view: peek.clone() })?;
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

fn urgent(state: &State, workspace: &Workspace) -> bool {
    state.windows.iter().any(|w| w.workspace == workspace.id && w.urgent)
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
    let windows: Vec<_> = state.windows.iter().filter(|w| w.workspace == workspace.id).collect();
    if !entry.preview || shown(state, workspace).0 || windows.is_empty() {
        return None;
    }
    let rows = windows.iter().map(|w| {
        let label = if w.title.is_empty() { w.app.clone() } else { w.title.clone() };
        let action = Some(format!("window:{}", w.id));
        Node::from(Kind::Row {
            label,
            value: String::new(),
            icon: "app".into(),
            app: w.app.clone(),
            color: None,
            action,
        })
    });
    let column = Kind::Column { gap: 0.0, align: Default::default(), children: rows.collect() };
    let root = Node::from(Kind::Scroll { rows: ROWS, child: Box::new(column.into()) }).id("windows");
    let name = words(surroundings).t("workspace", &[("short_name", workspace.name.as_str().into())]);
    Some(View { root, name, width: CardWidth::S, style: Style::Card, focus: None })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ostrobar_pill::compositor::{Screen, Window};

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
                urgent: false,
            }],
            ..State::default()
        }
    }

    #[test]
    fn numbered_then_named_then_special() {
        let entry = Entry { hidden: Vec::new(), preview: true };
        let all = state();
        let ids: Vec<_> = sorted(&all, &entry).iter().map(|w| w.id.as_str()).collect();
        assert_eq!(ids, ["1", "2", "10", "steam", "special:music"]);
        let hidden = Entry { hidden: vec!["special:music".into()], preview: true };
        assert_eq!(sorted(&state(), &hidden).len(), 4);
    }

    #[test]
    fn the_wheel_steps_but_not_past_the_ends() {
        let entry = Entry { hidden: Vec::new(), preview: true };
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
        let (state, entry) = (state(), Entry { hidden: Vec::new(), preview: true });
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
