//! The music client: a button that shows or hides the special workspace it lives on, and starts it there while that's empty.

use ostrobar_pill::{
    Bar, Next, Settings,
    compositor::{self, Command, Compositor, Screen, State, Watch, Workspace},
    parts::{glyph, line},
    words,
};
use ostrobar_protocol::{
    look::{CardWidth, Color, TextSize},
    message::{FromPill, Place, Surroundings, ToPill},
    node::{Kind, Node},
    view::{Part, Style, View},
};
use std::{collections::BTreeMap, io};

/// Beside the icon, within its background.
const ROOM: f32 = 4.0;

/// An entry's settings.
struct Entry {
    workspace: String,
    command: String,
}

struct MusicClient {
    compositor: Option<Box<dyn Compositor>>,
    surroundings: Surroundings,
    entries: BTreeMap<String, Entry>,
    state: State,
    /// What each place shows.
    sent: BTreeMap<(String, String), View>,
}

fn main() -> io::Result<()> {
    let mut bar = Bar::connect();
    let waker = bar.waker()?;
    let watch = Watch::start(move || waker.wake());
    let mut pill = MusicClient {
        compositor: compositor::current(),
        surroundings: Surroundings::default(),
        entries: BTreeMap::new(),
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
                    pill.show(&bar)?;
                }
                ToPill::Action { place, .. } => {
                    if let Err(e) = pill.press(&place.instance) {
                        eprintln!("the compositor didn't do it: {e}");
                    }
                }
                _ => {}
            },
        }
    }
}

impl MusicClient {
    fn set(&mut self, instances: &BTreeMap<String, Settings>) {
        let text = |settings: &Settings, key: &str| {
            settings.get(key).and_then(|value| value.as_str()).unwrap_or_default().trim().to_owned()
        };
        let entry = |settings: &Settings| Entry {
            workspace: text(settings, "workspace"),
            command: text(settings, "command"),
        };
        self.entries = instances.iter().map(|(name, settings)| (name.clone(), entry(settings))).collect();
        self.sent.retain(|(name, _), _| instances.contains_key(name));
    }

    fn press(&self, instance: &str) -> io::Result<()> {
        let (Some(compositor), Some(entry)) = (&self.compositor, self.entries.get(instance)) else {
            return Ok(());
        };
        // (asked now: started a moment ago it's there already)
        let state = compositor.state()?;
        match special(&state, &entry.workspace) {
            Some(there) => compositor.send(Command::ShowWorkspace(there)),
            None => compositor.send(Command::StartOnSpecial(&entry.workspace, &entry.command)),
        }
    }

    /// Each screen its own: the background is where the workspace is shown.
    fn show(&mut self, bar: &Bar) -> io::Result<()> {
        let screens = &self.state.screens;
        self.sent.retain(|(_, screen), _| screens.iter().any(|one| one.name == *screen));
        for (instance, entry) in &self.entries {
            for screen in screens {
                let view = tab(is_shown(&self.state, screen, &entry.workspace), &self.surroundings);
                let key = (instance.clone(), screen.name.clone());
                if self.sent.get(&key) != Some(&view) {
                    let place = Place { screen: Some(screen.name.clone()), ..Place::of(instance.clone()) };
                    bar.send(&FromPill::Show { place, part: Part::Tab, view: view.clone() })?;
                    self.sent.insert(key, view);
                }
            }
        }
        Ok(())
    }
}

/// It's there only while there's something on it.
fn special<'a>(state: &'a State, name: &str) -> Option<&'a Workspace> {
    state.workspaces.iter().find(|one| one.special && one.name == name)
}

fn is_shown(state: &State, screen: &Screen, name: &str) -> bool {
    special(state, name).is_some_and(|one| screen.special.as_ref() == Some(&one.id))
}

fn tab(shown: bool, surroundings: &Surroundings) -> View {
    let name = words(surroundings).t("music_player", &[]);
    // (a little room at both ends: with a background or not, it's as wide)
    let end = || {
        let room = Kind::Drawing { width: ROOM, height: ROOM, shapes: Vec::new(), areas: Vec::new() };
        Node::from(room).spoken("")
    };
    let mut content = line(0.0, vec![end(), glyph("musicClient", TextSize::Body, "yellow"), end()]);
    if shown {
        let color = Some(Color::theme("focused"));
        content = Kind::Frame { color, padding: 0.0, child: Box::new(content) }.into();
    }
    let press = Kind::Press { action: "press".into(), aside: None, child: Box::new(content) };
    let root = Node::from(press).spoken(name.clone());
    View { root, name, width: CardWidth::S, style: Style::Card, focus: None }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shown_on_its_own_screen() {
        let screen = |name: &str, special: Option<&str>| Screen {
            name: name.into(),
            special: special.map(Into::into),
            ..Screen::default()
        };
        let workspace = |name: &str, special| Workspace {
            id: if special { format!("special:{name}") } else { name.into() },
            name: name.into(),
            special,
            ..Workspace::default()
        };
        let state = State {
            screens: vec![
                screen("A", Some("special:music")),
                screen("B", None),
                screen("C", Some("special:x")),
            ],
            workspaces: vec![workspace("music", true), workspace("x", true), workspace("y", false)],
            ..State::default()
        };
        let shown = |name: &str| state.screens.iter().map(|s| is_shown(&state, s, name)).collect::<Vec<_>>();
        assert_eq!((shown("music"), shown("y")), (vec![true, false, false], vec![false; 3]));
        assert!(special(&state, "y").is_none(), "a usual one isn't it");
    }
}
