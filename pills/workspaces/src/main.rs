//! Shows a tab for each workspace, on every screen. Numbered workspaces come first, then named ones, and then
//! special ones. A click goes to the workspace, and the wheel steps through those that aren't special.
//!
//! Pointing at a workspace that isn't on any screen shows a list of its windows, and a click on a window goes
//! to it. A right click opens a card that stays open, with pictures of the windows.

mod pictures;

use ostrobar_pill::{
    Bar, Program, SentTabs, Settings, Start, TemporaryFolder, Texts,
    compositor::{self, Command, Compositor, State, StateWatch, Window, Workspace},
    elements::{column, line, scrollable, text, view},
    is_not_turned_off, list_setting, load_texts, run,
};
use ostrobar_protocol::{
    look::{Align, CardWidth, Color, TextSize},
    message::{ElementValue, Place, PointerButton, ToPill},
    node::{Kind, Node},
    view::{Part, View},
};
use pictures::Pictures;
use std::{collections::BTreeMap, io, process::ExitCode};

/// The greatest height of the list of windows before it scrolls, in rows of text.
const MAX_LIST_ROWS: u16 = 12;
/// How many windows are shown as pictures. The rest are shown as rows of text.
const MAX_PICTURES: usize = 6;
/// The shape of a picture: its width divided by its height.
const PICTURE_RATIO: f32 = 1.6;

#[derive(Default, Clone, PartialEq)]
struct InstanceSettings {
    hidden_ids: Vec<String>,
    shows_list: bool,
    shows_pictures: bool,
}

struct Workspaces {
    texts: Texts,
    settings: BTreeMap<String, InstanceSettings>,
    compositor: Option<Box<dyn Compositor>>,
    watch: Option<StateWatch>,
    state: State,
    pictures: Pictures,
    tabs: SentTabs,
}

fn main() -> ExitCode {
    run::<Workspaces>()
}

impl Program for Workspaces {
    fn start(bar: &Bar, Start { instances, surroundings, waker, .. }: Start) -> io::Result<Self> {
        bar.send_hello(&[], Vec::new())?;
        Ok(Self {
            texts: load_texts(&surroundings),
            settings: read_settings(&instances),
            compositor: compositor::current(),
            pictures: Pictures::new(TemporaryFolder::new("workspaces"), waker.clone()),
            watch: StateWatch::start(move || waker.wake()),
            state: State::default(),
            tabs: SentTabs::default(),
        })
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.settings = read_settings(&instances);
                self.tabs.retain(|name| instances.contains_key(name));
            }
            ToPill::Surroundings { surroundings } => self.texts = load_texts(&surroundings),
            ToPill::Action { place, action, value } => self.handle_action(bar, place, &action, value)?,
            ToPill::Click { place, button: PointerButton::Right } => {
                if self.has_card(&place) {
                    bar.open_card(place, Part::Full)?;
                }
            }
            ToPill::Opened { place, part: Part::Full, .. } => {
                let shows_pictures =
                    self.settings.get(&place.instance).is_some_and(|settings| settings.shows_pictures);
                if let Some(tab) = place.tab.filter(|_| shows_pictures) {
                    let windows = self.pictured_windows(&tab);
                    self.pictures.start_for_card(&tab, windows);
                }
            }
            ToPill::Closed { place, .. } if self.pictures.open_workspace() == place.tab.as_deref() => {
                self.pictures.stop_and_delete_pictures();
            }
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        let state = self.watch.as_ref().and_then(StateWatch::take_latest);
        let has_changed = state.is_some();
        self.state = state.unwrap_or_else(|| std::mem::take(&mut self.state));
        if let Some(open_workspace) = self.pictures.open_workspace() {
            let windows = self.pictured_windows(open_workspace);
            if has_changed {
                self.pictures.drop_closed_and_plan_new(&windows);
            }
            self.pictures.request_if_due(windows);
        }
        self.pictures.collect_taken();
        self.send_views(bar)
    }

    fn next_wake(&self) -> Option<i64> {
        self.pictures.next_request_at()
    }
}

fn read_settings(instances: &BTreeMap<String, Settings>) -> BTreeMap<String, InstanceSettings> {
    let read_instance = |settings| InstanceSettings {
        hidden_ids: list_setting(settings, "hidden").map(Into::into).collect(),
        shows_list: is_not_turned_off(settings, "windowList"),
        shows_pictures: is_not_turned_off(settings, "pictures"),
    };
    instances.iter().map(|(name, settings)| (name.clone(), read_instance(settings))).collect()
}

impl Workspaces {
    /// Whether the tab has a card to open.
    fn has_card(&self, place: &Place) -> bool {
        let workspace = self.state.workspaces.iter().find(|w| Some(&w.id) == place.tab.as_ref());
        let settings = self.settings.get(&place.instance);
        workspace.zip(settings).is_some_and(|(w, settings)| {
            (settings.shows_list || settings.shows_pictures) && has_card_windows(&self.state, w)
        })
    }

    /// Returns the ids of the windows on a workspace that are shown as pictures.
    fn pictured_windows(&self, workspace: &str) -> Vec<String> {
        windows_on(&self.state, workspace).take(MAX_PICTURES).map(|w| w.id.clone()).collect()
    }

    fn handle_action(
        &self,
        bar: &Bar,
        place: Place,
        action: &str,
        value: Option<ElementValue>,
    ) -> io::Result<()> {
        let Some(compositor) = &self.compositor else { return Ok(()) };
        let result = match action {
            "go" => {
                let Some(workspace) =
                    place.tab.as_ref().and_then(|id| self.state.workspaces.iter().find(|w| &w.id == id))
                else {
                    return Ok(());
                };
                compositor.send(Command::ShowWorkspace(workspace))
            }
            "step" => {
                let Some(ElementValue::Number(amount)) = value else { return Ok(()) };
                let Some(settings) = self.settings.get(&place.instance) else { return Ok(()) };
                match next_workspace(&self.state, settings, amount) {
                    Some(next_workspace) => compositor.send(Command::ShowWorkspace(next_workspace)),
                    None => Ok(()),
                }
            }
            _ => match action.strip_prefix("window:") {
                Some(window) => {
                    let result = compositor.send(Command::FocusWindow(window));
                    bar.close_card_for_window(&place)?;
                    result
                }
                None => Ok(()),
            },
        };
        if let Err(e) = result {
            eprintln!("the compositor didn't do it: {e}");
        }
        Ok(())
    }

    fn send_views(&mut self, bar: &Bar) -> io::Result<()> {
        for (instance, settings) in &self.settings {
            let workspace_views = |workspace: &Workspace| {
                let peek = peek(&self.state, workspace, settings, &self.texts);
                let full_card = (settings.shows_pictures && has_card_windows(&self.state, workspace))
                    .then(|| full_card(&self.state, workspace, &self.pictures, &self.texts));
                (workspace.id.clone(), tab(&self.state, workspace, &self.texts), peek, full_card)
            };
            let tabs = shown_workspaces(&self.state, settings).into_iter().map(workspace_views).collect();
            self.tabs.show(bar, instance, tabs)?;
        }
        Ok(())
    }
}

/// Returns the workspaces to show: numbered ones first, then named ones, then special ones. Each comes only
/// once, and the hidden ones are left out.
fn shown_workspaces<'a>(state: &'a State, settings: &InstanceSettings) -> Vec<&'a Workspace> {
    let mut workspaces: Vec<&Workspace> = Vec::new();
    for workspace in &state.workspaces {
        if !settings.hidden_ids.contains(&workspace.id) && !workspaces.iter().any(|w| w.id == workspace.id) {
            workspaces.push(workspace);
        }
    }
    let rank = |w: &Workspace| match (w.is_special, w.number) {
        (true, _) => (2, 0),
        (false, Some(number)) => (0, number),
        (false, None) => (1, 0),
    };
    workspaces.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| a.name.cmp(&b.name)));
    workspaces
}

/// Returns the workspace that the wheel goes to from the one the user is on. Scrolling up goes to the
/// previous one. Returns None at either end.
fn next_workspace<'a>(state: &'a State, settings: &InstanceSettings, amount: f64) -> Option<&'a Workspace> {
    let workspaces: Vec<&Workspace> =
        shown_workspaces(state, settings).into_iter().filter(|w| !w.is_special).collect();
    let current_id = state.screens.iter().find(|s| s.is_focused).map(|s| &s.shown_workspace)?;
    let index = workspaces.iter().position(|w| &w.id == current_id)?;
    let next_index = if amount > 0.0 { index.checked_sub(1)? } else { index + 1 };
    workspaces.get(next_index).copied()
}

/// Returns whether the workspace is on any screen, and whether it is on the screen that the user is on.
fn is_shown_and_focused(state: &State, workspace: &Workspace) -> (bool, bool) {
    let is_on = |s: &compositor::Screen| {
        s.shown_workspace == workspace.id || s.special_workspace.as_ref() == Some(&workspace.id)
    };
    let is_shown = state.screens.iter().any(is_on);
    let is_focused = state.screens.iter().any(|s| s.is_focused && is_on(s));
    (is_shown, is_focused)
}

/// Returns the windows on the workspace with this id.
fn windows_on<'a>(state: &'a State, workspace: &'a str) -> impl Iterator<Item = &'a Window> {
    state.windows.iter().filter(move |w| w.workspace_id == workspace)
}

fn is_urgent(state: &State, workspace: &Workspace) -> bool {
    windows_on(state, &workspace.id).any(|w| w.is_urgent)
}

fn tab(state: &State, workspace: &Workspace, texts: &Texts) -> View {
    let (is_shown, is_focused) = is_shown_and_focused(state, workspace);
    let is_urgent = is_urgent(state, workspace);
    let icon = if is_urgent {
        "warning".to_owned()
    } else if is_shown {
        "workspaceShown".to_owned()
    } else {
        format!("workspace.{}", workspace.name)
    };
    let name = texts.t("workspace", &[("short_name", workspace.name.as_str().into())]);
    let state_word = if is_urgent {
        Some(texts.t("needs_attention", &[]))
    } else {
        is_shown.then(|| texts.t("shown", &[]))
    };
    let spoken = state_word.map_or_else(|| name.clone(), |word| format!("{name}, {word}"));
    let icon_node = Kind::Glyph { icon, size: TextSize::Body, color: None, breathes: false };
    let name_node = Kind::Text {
        text: format!("{} ", workspace.name),
        size: TextSize::Body,
        color: None,
        bold: false,
        wrap: false,
    };
    let mut content = line(0.0, vec![icon_node.into(), Node::from(name_node)]);
    let color = if is_urgent { Some("urgent") } else { is_focused.then_some("focused") };
    if let Some(color) = color {
        let child = Box::new(content);
        content = Kind::Frame { color: Some(Color::theme(color)), padding: 0.0, child }.into();
    }
    let root = Node::from(Kind::Press { action: "go".into(), aside: None, child: Box::new(content) })
        .wheel("step")
        .spoken(spoken.clone());
    view(root, spoken, CardWidth::S)
}

/// Whether a card can show the workspace's windows. There is no card for a workspace that is already on a
/// screen, or that has no windows.
fn has_card_windows(state: &State, workspace: &Workspace) -> bool {
    !is_shown_and_focused(state, workspace).0 && windows_on(state, &workspace.id).next().is_some()
}

/// Builds the list of a workspace's windows. Returns None if there is nothing to list, or if the user has
/// turned the list off.
fn peek(state: &State, workspace: &Workspace, settings: &InstanceSettings, texts: &Texts) -> Option<View> {
    if !settings.shows_list || !has_card_windows(state, workspace) {
        return None;
    }
    let rows = Kind::Column {
        gap: 0.0,
        align: Align::default(),
        children: windows_on(state, &workspace.id).map(window_row).collect(),
    };
    let root = scrollable(MAX_LIST_ROWS, rows.into()).id("windows");
    Some(titled_view(root, CardWidth::S, workspace, texts))
}

/// Builds the card that stays open. The first windows are shown as pictures, and the rest as rows. The card
/// is wider if there are more pictures.
fn full_card(state: &State, workspace: &Workspace, pictures: &Pictures, texts: &Texts) -> View {
    let windows: Vec<_> = windows_on(state, &workspace.id).collect();
    let (pictured, listed) = windows.split_at(windows.len().min(MAX_PICTURES));
    let (columns, width) = match pictured.len() {
        0..=1 => (1, CardWidth::S),
        2..=4 => (2, CardWidth::M),
        _ => (3, CardWidth::L),
    };
    let tiles = pictured.iter().map(|w| window_tile(w, pictures)).collect();
    let mut nodes = vec![Kind::Grid { columns, gap: 1.0, children: tiles }.into()];
    nodes.extend(listed.iter().copied().map(window_row));
    titled_view(column(1.0, nodes), width, workspace, texts)
}

fn titled_view(root: Node, width: CardWidth, workspace: &Workspace, texts: &Texts) -> View {
    let name = texts.t("workspace", &[("short_name", workspace.name.as_str().into())]);
    view(root, name, width)
}

fn window_title(window: &Window) -> String {
    if window.title.is_empty() { window.app_id.clone() } else { window.title.clone() }
}

fn window_row(window: &Window) -> Node {
    Kind::Row {
        label: window_title(window),
        value: String::new(),
        icon: "app".into(),
        app: window.app_id.clone(),
        color: None,
        action: Some(format!("window:{}", window.id)),
    }
    .into()
}

/// Builds a window's picture with its title below. Until there is a picture, the app's icon is shown in the
/// same space.
fn window_tile(window: &Window, pictures: &Pictures) -> Node {
    let picture_path = pictures.picture_of(&window.id);
    let path = picture_path.map(|path| path.to_string_lossy().into_owned()).unwrap_or_default();
    let mut layers = vec![Node::from(Kind::Picture { path, ratio: Some(PICTURE_RATIO) }).spoken("")];
    if picture_path.is_none() {
        layers
            .push(Kind::AppIcon { app: window.app_id.clone(), size: TextSize::Display, faint: false }.into());
    }
    let title_line = line(
        1.5,
        vec![
            Kind::AppIcon { app: window.app_id.clone(), size: TextSize::Body, faint: false }.into(),
            text(window_title(window), TextSize::Body, "text").grow(),
        ],
    );
    let child = Box::new(column(1.0, vec![Kind::Stack { children: layers }.into(), title_line]));
    let frame = Kind::Frame { color: Some(Color::theme("clear")), padding: 1.0, child };
    Node::from(Kind::Press {
        action: format!("window:{}", window.id),
        aside: None,
        child: Box::new(frame.into()),
    })
    .id(format!("window:{}", window.id))
    .spoken(window_title(window))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ostrobar_pill::compositor::Screen;
    use ostrobar_protocol::message::Surroundings;

    fn workspace(id: &str, number: Option<i64>) -> Workspace {
        let is_special = id.starts_with("special:");
        let name = id.trim_start_matches("special:").into();
        Workspace { id: id.into(), name, screen: "DP-1".into(), number, is_special }
    }

    fn state() -> State {
        State {
            screens: vec![Screen {
                name: "DP-1".into(),
                is_focused: true,
                shown_workspace: "2".into(),
                special_workspace: None,
            }],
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
                app_id: "kitty".into(),
                workspace_id: "1".into(),
                ..Window::default()
            }],
            ..State::default()
        }
    }

    #[test]
    fn numbered_then_named_then_special() {
        let settings = InstanceSettings { hidden_ids: Vec::new(), shows_list: true, shows_pictures: true };
        let compositor_state = state();
        let ids: Vec<_> =
            shown_workspaces(&compositor_state, &settings).iter().map(|w| w.id.as_str()).collect();
        assert_eq!(ids, ["1", "2", "10", "steam", "special:music"]);
        let hidden = InstanceSettings {
            hidden_ids: vec!["special:music".into()],
            shows_list: true,
            shows_pictures: true,
        };
        assert_eq!(shown_workspaces(&state(), &hidden).len(), 4);
    }

    #[test]
    fn the_wheel_steps_but_not_past_the_ends() {
        let settings = InstanceSettings { hidden_ids: Vec::new(), shows_list: true, shows_pictures: true };
        let state = state();
        assert_eq!(next_workspace(&state, &settings, 1.0).map(|w| w.id.as_str()), Some("1"));
        assert_eq!(next_workspace(&state, &settings, -1.0).map(|w| w.id.as_str()), Some("10"));
        let mut first = state.clone();
        first.screens[0].shown_workspace = "1".into();
        assert!(next_workspace(&first, &settings, 1.0).is_none());
        let mut last = state;
        last.screens[0].shown_workspace = "steam".into();
        assert!(next_workspace(&last, &settings, -1.0).is_none(), "special ones aren't stepped to");
    }

    #[test]
    fn a_card_only_for_one_not_shown_with_windows() {
        let (state, settings) =
            (state(), InstanceSettings { hidden_ids: Vec::new(), shows_list: true, shows_pictures: true });
        let texts = load_texts(&Surroundings::default());
        assert!(peek(&state, &state.workspaces[4], &settings, &texts).is_some(), "1: not shown, a window");
        assert!(peek(&state, &state.workspaces[3], &settings, &texts).is_none(), "2: shown");
        assert!(peek(&state, &state.workspaces[2], &settings, &texts).is_none(), "10: no windows");
        let settings_without_list = InstanceSettings { shows_list: false, ..settings };
        assert!(peek(&state, &state.workspaces[4], &settings_without_list, &texts).is_none());
    }
}
