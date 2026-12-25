//! A button for Signal, which has a special workspace of its own. The button shows or hides that workspace,
//! and shows how many messages are unread.

use ostrobar_pill::{
    Bar, Program, SentViews, Settings, Start, Texts,
    compositor::{self, Command, Compositor, Screen, State, StateWatch, Window},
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

const RECEIVER_ID: &str = "signal.ownNotifications";
/// The question whether a notification is already shown by some pill.
const OWN_NOTIFICATION_QUESTION: &str = "is-own-notification";
/// The name of the app that Signal's windows have.
const SIGNAL_APP_ID: &str = "signal";

/// The settings of an entry.
struct InstanceSettings {
    workspace: String,
    command: String,
}

struct Signal {
    texts: Texts,
    settings: BTreeMap<String, InstanceSettings>,
    compositor: Option<Box<dyn Compositor>>,
    watch: Option<StateWatch>,
    state: State,
    sent_views: SentViews,
}

fn main() -> ExitCode {
    run::<Signal>()
}

impl Program for Signal {
    fn start(bar: &Bar, Start { instances, surroundings, waker, .. }: Start) -> io::Result<Self> {
        let pill = Self {
            texts: load_texts(&surroundings),
            settings: read_settings(&instances),
            compositor: compositor::current(),
            watch: StateWatch::start(move || waker.wake()),
            state: State::default(),
            sent_views: SentViews::default(),
        };
        pill.send_hello(bar)?;
        Ok(pill)
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.settings = read_settings(&instances);
                self.sent_views.retain_instances(&instances);
            }
            ToPill::Surroundings { surroundings } => {
                self.texts = load_texts(&surroundings);
                self.send_hello(bar)?;
            }
            ToPill::Action { place, .. } => {
                if let Err(e) = self.start_show_or_hide(&place.instance) {
                    eprintln!("the compositor didn't do it: {e}");
                }
            }
            ToPill::Question { request, question, data, .. } => {
                let answer = if question == OWN_NOTIFICATION_QUESTION {
                    is_from_signal(&data).into()
                } else {
                    Json::Null
                };
                bar.send(&FromPill::Answer { request, answer })?;
            }
            _ => {}
        }
        Ok(())
    }

    /// Shows a tab of its own for each screen, because the background tells whether Signal is shown on that
    /// screen.
    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        if let Some(state) = self.watch.as_ref().and_then(StateWatch::take_latest) {
            self.state = state;
            self.sent_views.retain(|place| {
                self.state.screens.iter().any(|screen| Some(&screen.name) == place.screen.as_ref())
            });
        }
        let signal_window = signal_window(&self.state);
        for instance in self.settings.keys() {
            for screen in &self.state.screens {
                let tab = tab(
                    signal_window,
                    signal_window.is_some_and(|signal_window| is_shown(signal_window, screen)),
                    &self.texts,
                );
                let place =
                    Place { screen: Some(screen.name.clone()), ..Place::for_instance(instance.clone()) };
                self.sent_views.show(bar, &place, [(Part::Tab, tab)])?;
            }
        }
        Ok(())
    }
}

fn read_settings(instances: &BTreeMap<String, Settings>) -> BTreeMap<String, InstanceSettings> {
    let read_text = |settings, key| text_setting(settings, key).trim().to_owned();
    let read_instance = |settings| InstanceSettings {
        workspace: read_text(settings, "workspace"),
        command: read_text(settings, "command"),
    };
    instances.iter().map(|(name, settings)| (name.clone(), read_instance(settings))).collect()
}

impl Signal {
    fn send_hello(&self, bar: &Bar) -> io::Result<()> {
        let receiver = Receiver {
            id: RECEIVER_ID.into(),
            types: Vec::new(),
            questions: vec![OWN_NOTIFICATION_QUESTION.into()],
            label: self.texts.t("signal", &[]),
            icon: "signal".into(),
            shows: false,
        };
        bar.send_hello(&[], vec![receiver])
    }

    fn start_show_or_hide(&self, instance: &str) -> io::Result<()> {
        let (Some(compositor), Some(settings)) = (&self.compositor, self.settings.get(instance)) else {
            return Ok(());
        };
        // Ask the compositor now. If Signal was started a moment ago, the stored state may not have its
        // window yet, and it would be started twice.
        let state = compositor.state()?;
        match signal_window(&state) {
            None => compositor
                .send(Command::StartOnSpecial { workspace: &settings.workspace, program: &settings.command }),
            Some(window) => {
                match state.workspaces.iter().find(|workspace| workspace.id == window.workspace_id) {
                    Some(workspace) if workspace.is_special => {
                        compositor.send(Command::ShowWorkspace(workspace))
                    }
                    // The user has moved the window to an ordinary workspace, so go there.
                    _ => compositor.send(Command::FocusWindow(&window.id)),
                }
            }
        }
    }
}

fn signal_window(state: &State) -> Option<&Window> {
    state.windows.iter().find(|window| window.app_id.eq_ignore_ascii_case(SIGNAL_APP_ID))
}

fn is_shown(window: &Window, screen: &Screen) -> bool {
    screen.special_workspace.as_ref() == Some(&window.workspace_id)
}

/// Reads the number of unread messages from the window's title, such as "Signal (3)".
fn unread_count(title: &str) -> u32 {
    let mut parts = title.split('(').skip(1).filter_map(|part| part.split_once(')')?.0.parse().ok());
    parts.next().unwrap_or(0)
}

/// Whether the notification is Signal's own, or comes from Signal on the phone through KDE Connect. Those
/// messages also arrive in Signal on this computer.
fn is_from_signal(notification: &Json) -> bool {
    let lower_text =
        |key: &str| notification.get(key).and_then(Json::as_str).unwrap_or_default().to_lowercase();
    let (entry, app, title) = (lower_text("entry"), lower_text("app"), lower_text("title"));
    matches!(entry.as_str(), "signal" | "signal-desktop")
        || app == "signal"
        || entry.contains("kdeconnect") && title == "signal"
}

fn tab(window: Option<&Window>, is_shown: bool, texts: &Texts) -> View {
    let unread_count = window.map_or(0, |window| unread_count(&window.title));
    let mut name = texts.t("signal", &[]);
    let color = if window.is_some() { "blue" } else { "textFaint" };
    let mut parts = vec![glyph("signal", TextSize::Body, color)];
    if unread_count > 0 {
        parts.push(text(unread_count.to_string(), TextSize::Body, "text"));
        name = format!("{name}, {unread_count}");
    }
    button_tab(line(1.0, parts), is_shown, name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn unread_from_the_title() {
        assert_eq!(["Signal", "Signal (3)", "Signal (x) (12)", "(4"].map(unread_count), [0, 3, 12, 0]);
    }

    #[test]
    fn signal_notifications_are_recognized() {
        let is_signal_notification = |entry: &str, app: &str, title: &str| {
            is_from_signal(&json!({ "entry": entry, "app": app, "title": title }))
        };
        assert!(
            is_signal_notification("signal-desktop", "Signal", "Ada")
                && is_signal_notification("", "signal", "Ada")
        );
        assert!(is_signal_notification("org.kde.kdeconnect.daemon", "KDE Connect", "Signal"));
        assert!(
            !is_signal_notification("org.kde.kdeconnect.daemon", "KDE Connect", "Gmail")
                && !is_signal_notification("firefox", "Firefox", "Signal")
        );
    }
}
