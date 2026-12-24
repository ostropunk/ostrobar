//! A button for Signal, which has a special workspace of its own. The button shows or hides that workspace,
//! and shows how many messages are unread.

use ostrobar_pill::{
    Bar, Program, SentViews, Settings, Start, Texts,
    compositor::{self, Command, Compositor, Screen, State, Watch, Window},
    load_texts,
    parts::{button_tab, glyph, line, text},
    run, text_setting,
};
use ostrobar_protocol::{
    look::TextSize,
    message::{FromPill, Place, Receiver, ToPill},
    view::{Part, View},
};
use serde_json::Value as Json;
use std::{collections::BTreeMap, io, process::ExitCode};

const RECEIVER: &str = "signal.notices";
/// The question whether a notification is already shown by some pill.
const NOTICE: &str = "notice";
/// The name of the app that Signal's windows have.
const APP: &str = "signal";

/// The settings of an entry.
struct Entry {
    workspace: String,
    command: String,
}

struct Signal {
    words: Texts,
    entries: BTreeMap<String, Entry>,
    compositor: Option<Box<dyn Compositor>>,
    watch: Option<Watch>,
    state: State,
    sent: SentViews,
}

fn main() -> ExitCode {
    run::<Signal>()
}

impl Program for Signal {
    fn start(bar: &Bar, Start { instances, surroundings, waker, .. }: Start) -> io::Result<Self> {
        let pill = Self {
            words: load_texts(&surroundings),
            entries: entries(&instances),
            compositor: compositor::current(),
            watch: Watch::start(move || waker.wake()),
            state: State::default(),
            sent: SentViews::default(),
        };
        pill.greet(bar)?;
        Ok(pill)
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.entries = entries(&instances);
                self.sent.retain_entries(&instances);
            }
            ToPill::Surroundings { surroundings } => {
                self.words = load_texts(&surroundings);
                self.greet(bar)?;
            }
            ToPill::Action { place, .. } => {
                if let Err(e) = self.press(&place.instance) {
                    eprintln!("the compositor didn't do it: {e}");
                }
            }
            ToPill::Question { request, question, data, .. } => {
                let answer = if question == NOTICE { is_ours(&data).into() } else { Json::Null };
                bar.send(&FromPill::Answer { request, answer })?;
            }
            _ => {}
        }
        Ok(())
    }

    /// Shows a tab of its own for each screen, because the background tells whether Signal is shown on that
    /// screen.
    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        if let Some(state) = self.watch.as_ref().and_then(Watch::take) {
            self.state = state;
            self.sent.retain(|place| {
                self.state.screens.iter().any(|one| Some(&one.name) == place.screen.as_ref())
            });
        }
        let window = window(&self.state);
        for instance in self.entries.keys() {
            for screen in &self.state.screens {
                let tab = tab(window, window.is_some_and(|window| is_shown(window, screen)), &self.words);
                let place = Place { screen: Some(screen.name.clone()), ..Place::of(instance.clone()) };
                self.sent.show(bar, &place, [(Part::Tab, tab)])?;
            }
        }
        Ok(())
    }
}

fn entries(instances: &BTreeMap<String, Settings>) -> BTreeMap<String, Entry> {
    let text = |settings, key| text_setting(settings, key).trim().to_owned();
    let entry =
        |settings| Entry { workspace: text(settings, "workspace"), command: text(settings, "command") };
    instances.iter().map(|(name, settings)| (name.clone(), entry(settings))).collect()
}

impl Signal {
    fn greet(&self, bar: &Bar) -> io::Result<()> {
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

    fn press(&self, instance: &str) -> io::Result<()> {
        let (Some(compositor), Some(entry)) = (&self.compositor, self.entries.get(instance)) else {
            return Ok(());
        };
        // Ask the compositor now. If Signal was started a moment ago, the stored state may not have its
        // window yet, and it would be started twice.
        let state = compositor.state()?;
        match window(&state) {
            None => compositor.send(Command::StartOnSpecial(&entry.workspace, &entry.command)),
            Some(window) => match state.workspaces.iter().find(|one| one.id == window.workspace) {
                Some(there) if there.special => compositor.send(Command::ShowWorkspace(there)),
                // The user has moved the window to an ordinary workspace, so go there.
                _ => compositor.send(Command::FocusWindow(&window.id)),
            },
        }
    }
}

fn window(state: &State) -> Option<&Window> {
    state.windows.iter().find(|window| window.app.eq_ignore_ascii_case(APP))
}

fn is_shown(window: &Window, screen: &Screen) -> bool {
    screen.special.as_ref() == Some(&window.workspace)
}

/// Reads the number of unread messages from the window's title, such as "Signal (3)".
fn unread(title: &str) -> u32 {
    let mut parts = title.split('(').skip(1).filter_map(|part| part.split_once(')')?.0.parse().ok());
    parts.next().unwrap_or(0)
}

/// Whether the notification is Signal's own, or comes from Signal on the phone through KDE Connect. Those
/// messages also arrive in Signal on this computer.
fn is_ours(notice: &Json) -> bool {
    let is = |key: &str| notice.get(key).and_then(Json::as_str).unwrap_or_default().to_lowercase();
    let (entry, app, title) = (is("entry"), is("app"), is("title"));
    matches!(entry.as_str(), "signal" | "signal-desktop")
        || app == "signal"
        || entry.contains("kdeconnect") && title == "signal"
}

fn tab(window: Option<&Window>, shown: bool, words: &Texts) -> View {
    let unread = window.map_or(0, |window| unread(&window.title));
    let mut name = words.t("signal", &[]);
    let color = if window.is_some() { "blue" } else { "textFaint" };
    let mut parts = vec![glyph("signal", TextSize::Body, color)];
    if unread > 0 {
        parts.push(text(unread.to_string(), TextSize::Body, "text"));
        name = format!("{name}, {unread}");
    }
    button_tab(line(1.0, parts), shown, name)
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
