//! A button for the music client, which has a special workspace of its own. The button shows or hides that
//! workspace, and starts the client there if the workspace is empty.

use ostrobar_pill::{
    Bar, Program, SentViews, Settings, Start, Texts,
    compositor::{self, Command, Compositor, Screen, State, Watch, Workspace},
    load_texts,
    parts::{button_tab, glyph},
    run, text_setting,
};
use ostrobar_protocol::{
    look::TextSize,
    message::{Place, ToPill},
    view::Part,
};
use std::{collections::BTreeMap, io, process::ExitCode};

/// The settings of an entry.
struct Entry {
    workspace: String,
    command: String,
}

struct MusicClient {
    words: Texts,
    entries: BTreeMap<String, Entry>,
    compositor: Option<Box<dyn Compositor>>,
    watch: Option<Watch>,
    state: State,
    sent: SentViews,
}

fn main() -> ExitCode {
    run::<MusicClient>()
}

impl Program for MusicClient {
    fn start(bar: &Bar, Start { instances, surroundings, waker, .. }: Start) -> io::Result<Self> {
        bar.hello(&[], Vec::new())?;
        Ok(Self {
            words: load_texts(&surroundings),
            entries: entries(&instances),
            compositor: compositor::current(),
            watch: Watch::start(move || waker.wake()),
            state: State::default(),
            sent: SentViews::default(),
        })
    }

    fn handle_message(&mut self, _: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.entries = entries(&instances);
                self.sent.retain_entries(&instances);
            }
            ToPill::Surroundings { surroundings } => self.words = load_texts(&surroundings),
            ToPill::Action { place, .. } => {
                if let Err(e) = self.press(&place.instance) {
                    eprintln!("the compositor didn't do it: {e}");
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Shows a tab of its own for each screen, because the background tells whether the workspace is shown on
    /// that screen.
    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        if let Some(state) = self.watch.as_ref().and_then(Watch::take) {
            self.state = state;
            self.sent.retain(|place| {
                self.state.screens.iter().any(|one| Some(&one.name) == place.screen.as_ref())
            });
        }
        for (instance, entry) in &self.entries {
            for screen in &self.state.screens {
                let shown = is_shown(&self.state, screen, &entry.workspace);
                let icon = glyph("musicClient", TextSize::Body, "yellow");
                let tab = button_tab(icon, shown, self.words.t("music_player", &[]));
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

impl MusicClient {
    fn press(&self, instance: &str) -> io::Result<()> {
        let (Some(compositor), Some(entry)) = (&self.compositor, self.entries.get(instance)) else {
            return Ok(());
        };
        // Ask the compositor now. If the client was started a moment ago, the stored state may not have its
        // workspace yet, and the client would be started twice.
        let state = compositor.state()?;
        match special(&state, &entry.workspace) {
            Some(there) => compositor.send(Command::ShowWorkspace(there)),
            None => compositor.send(Command::StartOnSpecial(&entry.workspace, &entry.command)),
        }
    }
}

/// Finds the special workspace. It only exists while there is a window on it.
fn special<'a>(state: &'a State, name: &str) -> Option<&'a Workspace> {
    state.workspaces.iter().find(|one| one.special && one.name == name)
}

fn is_shown(state: &State, screen: &Screen, name: &str) -> bool {
    special(state, name).is_some_and(|one| screen.special.as_ref() == Some(&one.id))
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
