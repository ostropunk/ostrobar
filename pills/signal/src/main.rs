//! Signal: a button that shows or hides the special workspace it lives on, with how many messages are unread.

use ostrobar_pill::{
    Bar, Next, Settings, Words,
    compositor::{self, Command, Compositor, Screen, State, Watch, Window},
    parts::{glyph, line, text},
    words,
};
use ostrobar_protocol::{
    look::{CardWidth, Color, TextSize},
    message::{FromPill, Place, Receiver, Surroundings, ToPill},
    node::{Kind, Node},
    view::{Part, Style, View},
};
use serde_json::Value as Json;
use std::{collections::BTreeMap, io};

const RECEIVER: &str = "signal.notices";
/// Whether a notification is shown by somebody already.
const NOTICE: &str = "notice";
/// What its windows are called.
const APP: &str = "signal";
/// Beside the icon, within its background.
const ROOM: f32 = 4.0;

/// An entry's settings.
struct Entry {
    workspace: String,
    command: String,
}

struct Signal {
    compositor: Option<Box<dyn Compositor>>,
    surroundings: Surroundings,
    words: Words,
    entries: BTreeMap<String, Entry>,
    state: State,
    /// What each place shows.
    sent: BTreeMap<(String, String), View>,
}

fn main() -> io::Result<()> {
    let mut bar = Bar::connect();
    let waker = bar.waker()?;
    let watch = Watch::start(move || waker.wake());
    let surroundings = Surroundings::default();
    let mut pill = Signal {
        compositor: compositor::current(),
        words: words(&surroundings),
        surroundings,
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
                }
            }
            Next::Message(message) => match *message {
                ToPill::Hello { instances, surroundings, .. } => {
                    pill.set(&instances);
                    pill.greet(&bar, surroundings)?;
                }
                ToPill::Settings { instances } => pill.set(&instances),
                ToPill::Surroundings { surroundings } if surroundings != pill.surroundings => {
                    pill.greet(&bar, surroundings)?;
                }
                ToPill::Action { place, .. } => {
                    if let Err(e) = pill.press(&place.instance) {
                        eprintln!("the compositor didn't do it: {e}");
                    }
                }
                ToPill::Question { request, question, data, .. } => {
                    let answer = if question == NOTICE { is_ours(&data).into() } else { Json::Null };
                    bar.send(&FromPill::Answer { request, answer })?;
                }
                _ => {}
            },
        }
        pill.show(&bar)?;
    }
}

impl Signal {
    fn greet(&mut self, bar: &Bar, surroundings: Surroundings) -> io::Result<()> {
        self.words = words(&surroundings);
        self.surroundings = surroundings;
        let notices = Receiver {
            id: RECEIVER.into(),
            types: Vec::new(),
            questions: vec![NOTICE.into()],
            label: self.words.t("signal", &[]),
            icon: "signal".into(),
            shows: false,
        };
        bar.hello(&[], vec![notices])
    }

    fn set(&mut self, instances: &BTreeMap<String, Settings>) {
        let text = |settings: &Settings, key: &str| {
            settings.get(key).and_then(Json::as_str).unwrap_or_default().trim().to_owned()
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
        match window(&state) {
            None => compositor.send(Command::StartOnSpecial(&entry.workspace, &entry.command)),
            Some(window) => match state.workspaces.iter().find(|one| one.id == window.workspace) {
                Some(there) if there.special => compositor.send(Command::ShowWorkspace(there)),
                // (the user has moved it: gone to where it is)
                _ => compositor.send(Command::FocusWindow(&window.id)),
            },
        }
    }

    /// Each screen its own: the background is where it's shown.
    fn show(&mut self, bar: &Bar) -> io::Result<()> {
        let (state, words) = (&self.state, &self.words);
        self.sent.retain(|(_, screen), _| state.screens.iter().any(|one| one.name == *screen));
        let window = window(state);
        for instance in self.entries.keys() {
            for screen in &state.screens {
                let shown = window.is_some_and(|window| is_shown(window, screen));
                let view = tab(window, shown, words);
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

fn window(state: &State) -> Option<&Window> {
    state.windows.iter().find(|window| window.app.eq_ignore_ascii_case(APP))
}

fn is_shown(window: &Window, screen: &Screen) -> bool {
    screen.special.as_ref() == Some(&window.workspace)
}

/// "Signal (3)": what its window says.
fn unread(title: &str) -> u32 {
    let mut parts = title.split('(').skip(1).filter_map(|part| part.split_once(')')?.0.parse().ok());
    parts.next().unwrap_or(0)
}

/// Signal's own, or the phone's, that KDE Connect shows here: those messages come to Signal here too.
fn is_ours(notice: &Json) -> bool {
    let is = |key: &str| notice.get(key).and_then(Json::as_str).unwrap_or_default().to_lowercase();
    let (entry, app, title) = (is("entry"), is("app"), is("title"));
    matches!(entry.as_str(), "signal" | "signal-desktop")
        || app == "signal"
        || entry.contains("kdeconnect") && title == "signal"
}

fn tab(window: Option<&Window>, shown: bool, words: &Words) -> View {
    let unread = window.map_or(0, |window| unread(&window.title));
    let mut name = words.t("signal", &[]);
    // (a little room at both ends: with a background or not, it's as wide)
    let end = || {
        let room = Kind::Drawing { width: ROOM, height: ROOM, shapes: Vec::new(), areas: Vec::new() };
        Node::from(room).spoken("")
    };
    let color = if window.is_some() { "blue" } else { "textFaint" };
    let mut parts = vec![glyph("signal", TextSize::Body, color)];
    if unread > 0 {
        parts.push(text(unread.to_string(), TextSize::Body, "text"));
        name = format!("{name}, {unread}");
    }
    let mut content = line(0.0, vec![end(), line(1.0, parts), end()]);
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
    use serde_json::json;

    #[test]
    fn unread_from_the_title() {
        assert_eq!(["Signal", "Signal (3)", "Signal (x) (12)", "(4"].map(unread), [0, 3, 12, 0]);
    }

    #[test]
    fn whose_a_notice_is() {
        let is = |entry: &str, app: &str, title: &str| {
            is_ours(&json!({ "entry": entry, "app": app, "title": title }))
        };
        assert!(is("signal-desktop", "Signal", "Ada") && is("", "signal", "Ada"));
        assert!(is("org.kde.kdeconnect.daemon", "KDE Connect", "Signal"));
        assert!(
            !is("org.kde.kdeconnect.daemon", "KDE Connect", "Gmail") && !is("firefox", "Firefox", "Signal")
        );
    }
}
