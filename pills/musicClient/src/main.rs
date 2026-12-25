//! A button for the music player, which has a special workspace of its own. The button shows or hides that
//! workspace, and starts the client there if the workspace is empty.

use ostrobar_pill::{
    Bar, Program, SentViews, Settings, Start, Texts,
    compositor::{self, Command, Compositor, Screen, State, StateWatch, Workspace},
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
struct InstanceSettings {
    workspace: String,
    command: String,
}

struct MusicClient {
    texts: Texts,
    instances: BTreeMap<String, InstanceSettings>,
    compositor: Option<Box<dyn Compositor>>,
    state_watch: Option<StateWatch>,
    state: State,
    sent_views: SentViews,
}

fn main() -> ExitCode {
    run::<MusicClient>()
}

impl Program for MusicClient {
    fn start(bar: &Bar, Start { instances, surroundings, waker, .. }: Start) -> io::Result<Self> {
        bar.send_hello(&[], Vec::new())?;
        Ok(Self {
            texts: load_texts(&surroundings),
            instances: read_settings(&instances),
            compositor: compositor::current(),
            state_watch: StateWatch::start(move || waker.wake()),
            state: State::default(),
            sent_views: SentViews::default(),
        })
    }

    fn handle_message(&mut self, _: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.instances = read_settings(&instances);
                self.sent_views.retain_instances(&instances);
            }
            ToPill::Surroundings { surroundings } => self.texts = load_texts(&surroundings),
            ToPill::Action { place, .. } => {
                if let Err(e) = self.toggle_client(&place.instance) {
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
        if let Some(state) = self.state_watch.as_ref().and_then(StateWatch::take_latest) {
            self.state = state;
            self.sent_views.retain(|place| {
                self.state.screens.iter().any(|screen| Some(&screen.name) == place.screen.as_ref())
            });
        }
        for (instance, settings) in &self.instances {
            for screen in &self.state.screens {
                let is_open = is_shown(&self.state, screen, &settings.workspace);
                let icon = glyph("musicClient", TextSize::Body, "yellow");
                let tab = button_tab(icon, is_open, self.texts.t("music_player", &[]));
                let place =
                    Place { screen: Some(screen.name.clone()), ..Place::for_instance(instance.clone()) };
                self.sent_views.show(bar, &place, [(Part::Tab, tab)])?;
            }
        }
        Ok(())
    }
}

fn read_settings(instances: &BTreeMap<String, Settings>) -> BTreeMap<String, InstanceSettings> {
    let trimmed_text = |settings, key| text_setting(settings, key).trim().to_owned();
    let to_instance_settings = |settings| InstanceSettings {
        workspace: trimmed_text(settings, "workspace"),
        command: trimmed_text(settings, "command"),
    };
    instances.iter().map(|(instance, settings)| (instance.clone(), to_instance_settings(settings))).collect()
}

impl MusicClient {
    fn toggle_client(&self, instance: &str) -> io::Result<()> {
        let (Some(compositor), Some(settings)) = (&self.compositor, self.instances.get(instance)) else {
            return Ok(());
        };
        // Ask the compositor now. If the client was started a moment ago, the stored state may not have its
        // workspace yet, and the client would be started twice.
        let state = compositor.state()?;
        match find_special_workspace(&state, &settings.workspace) {
            Some(workspace) => compositor.send(Command::ShowWorkspace(workspace)),
            None => compositor
                .send(Command::StartOnSpecial { workspace: &settings.workspace, program: &settings.command }),
        }
    }
}

/// Finds the special workspace. It only exists while there is a window on it.
fn find_special_workspace<'a>(state: &'a State, name: &str) -> Option<&'a Workspace> {
    state.workspaces.iter().find(|workspace| workspace.is_special && workspace.name == name)
}

fn is_shown(state: &State, screen: &Screen, workspace_name: &str) -> bool {
    find_special_workspace(state, workspace_name)
        .is_some_and(|workspace| screen.special_workspace.as_ref() == Some(&workspace.id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_workspace_is_only_shown_on_its_own_screen() {
        let screen = |name: &str, special_workspace: Option<&str>| Screen {
            name: name.into(),
            special_workspace: special_workspace.map(Into::into),
            ..Screen::default()
        };
        let workspace = |name: &str, is_special| Workspace {
            id: if is_special { format!("special:{name}") } else { name.into() },
            name: name.into(),
            is_special,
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
        let shown_on_screens =
            |name: &str| state.screens.iter().map(|s| is_shown(&state, s, name)).collect::<Vec<_>>();
        assert_eq!(
            (shown_on_screens("music"), shown_on_screens("y")),
            (vec![true, false, false], vec![false; 3])
        );
        assert!(find_special_workspace(&state, "y").is_none(), "a usual one isn't it");
    }
}
