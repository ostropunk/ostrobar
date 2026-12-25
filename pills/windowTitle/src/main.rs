//! Shows the title of the active window. The window must be on the workspace that the focused screen shows,
//! or on a special workspace over it. This has to be checked, because on an empty workspace the compositor
//! still reports the window that was active last. The pill is hidden if there is no title to show.

use ostrobar_pill::{
    Bar, Program, SentViews, Settings, Start, Texts,
    compositor::{State, StateWatch},
    elements::{line, view},
    load_texts, number_setting, run,
};
use ostrobar_protocol::{
    look::{CardWidth, TextSize},
    message::{Place, ToPill},
    node::{Kind, Node},
    view::Part,
};
use std::{collections::BTreeMap, io, process::ExitCode};

struct WindowTitle {
    texts: Texts,
    /// The most characters that each entry in config.json shows.
    max_characters: BTreeMap<String, usize>,
    watch: Option<StateWatch>,
    title: String,
    sent_views: SentViews,
}

fn main() -> ExitCode {
    run::<WindowTitle>()
}

impl Program for WindowTitle {
    fn start(bar: &Bar, Start { instances, surroundings, waker, .. }: Start) -> io::Result<Self> {
        bar.send_hello(&[], Vec::new())?;
        Ok(Self {
            texts: load_texts(&surroundings),
            max_characters: read_max_characters(&instances),
            watch: StateWatch::start(move || waker.wake()),
            title: String::new(),
            sent_views: SentViews::default(),
        })
    }

    fn handle_message(&mut self, _: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.max_characters = read_max_characters(&instances);
                self.sent_views.retain_instances(&instances);
            }
            ToPill::Surroundings { surroundings } => self.texts = load_texts(&surroundings),
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        if let Some(state) = self.watch.as_ref().and_then(StateWatch::take_latest) {
            self.title = shown_title(&state);
        }
        for (instance, max_characters) in &self.max_characters {
            let place = Place::for_instance(instance.clone());
            if self.title.is_empty() {
                self.sent_views.hide(bar, &place)?;
                continue;
            }
            let tab = view(
                title_node(&self.title, *max_characters),
                self.texts.t("window_title", &[]),
                CardWidth::S,
            );
            self.sent_views.show(bar, &place, [(Part::Tab, tab)])?;
        }
        Ok(())
    }
}

fn read_max_characters(instances: &BTreeMap<String, Settings>) -> BTreeMap<String, usize> {
    let read_instance = |settings: &Settings| number_setting(settings, "maxCharacters", 10..=200) as usize;
    instances.iter().map(|(name, settings)| (name.clone(), read_instance(settings))).collect()
}

/// Returns the active window's title, or an empty text if the window isn't on a workspace that the focused
/// screen shows.
fn shown_title(state: &State) -> String {
    let Some(window) = state.active_window() else { return String::new() };
    let is_shown = state.screens.iter().any(|screen| {
        screen.is_focused
            && (screen.shown_workspace == window.workspace_id
                || screen.special_workspace.as_ref() == Some(&window.workspace_id))
    });
    if is_shown { window.title.clone() } else { String::new() }
}

/// Builds the title. If there is too little room on the bar, only the first half is shown.
fn title_node(title: &str, max_characters: usize) -> Node {
    let [first_half, second_half] = shorten_and_split(title, max_characters);
    // A screen reader would otherwise read the halves as two words.
    line(0.0, vec![plain_text(first_half), plain_text(second_half).extra()]).spoken(title)
}

/// Returns text in the bar's own colour.
fn plain_text(text: String) -> Node {
    Kind::Text { text, size: TextSize::Body, color: None, bold: false, wrap: false }.into()
}

/// Shortens the title to at most `max_characters` characters, with "…" at the end if something was cut off, and splits
/// it into two halves.
fn shorten_and_split(title: &str, max_characters: usize) -> [String; 2] {
    let chars: Vec<char> = title.chars().collect();
    let mut first_half: String = chars.iter().take(max_characters).collect();
    if chars.len() > max_characters {
        first_half = chars[..max_characters - 1].iter().chain(['…'].iter()).collect();
    }
    let middle =
        first_half.char_indices().nth(max_characters / 2).map_or(first_half.len(), |(index, _)| index);
    let second_half = first_half.split_off(middle);
    [first_half, second_half]
}

#[cfg(test)]
mod tests {
    use super::*;
    use ostrobar_pill::compositor::{Screen, Window};

    #[test]
    fn cut_in_halves() {
        assert_eq!(shorten_and_split("abcdef", 4), ["ab", "c…"]);
        assert_eq!(shorten_and_split("abcd", 4), ["ab", "cd"]);
        assert_eq!(shorten_and_split("åäö", 10), ["åäö", ""]);
    }

    #[test]
    fn read_as_one_text() {
        assert_eq!(title_node("Firefox", 8).spoken.as_deref(), Some("Firefox"));
    }

    #[test]
    fn only_on_a_shown_workspace() {
        let screen = |shown_workspace: &str, special_workspace: Option<&str>| Screen {
            name: "DP-1".into(),
            is_focused: true,
            shown_workspace: shown_workspace.into(),
            special_workspace: special_workspace.map(Into::into),
        };
        let window = Window {
            id: "a".into(),
            title: "~".into(),
            app_id: "kitty".into(),
            workspace_id: "1".into(),
            ..Window::default()
        };
        let mut state =
            State { windows: vec![window], active_window_id: Some("a".into()), ..State::default() };
        state.screens = vec![screen("1", None)];
        assert_eq!(shown_title(&state), "~");
        state.screens = vec![screen("2", None)];
        assert_eq!(shown_title(&state), "", "the last active one, kept on an empty workspace");
        state.windows[0].workspace_id = "special:music".into();
        state.screens = vec![screen("2", Some("special:music"))];
        assert_eq!(shown_title(&state), "~");
    }
}
