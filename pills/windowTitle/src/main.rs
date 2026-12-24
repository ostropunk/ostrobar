//! Shows the title of the active window. The window must be on the workspace that the focused screen shows,
//! or on a special workspace over it. This has to be checked, because on an empty workspace the compositor
//! still reports the window that was active last. The pill is hidden if there is no title to show.

use ostrobar_pill::{
    Bar, Program, SentViews, Settings, Start, Texts,
    compositor::{State, Watch},
    load_texts, number_setting,
    parts::{line, view},
    run,
};
use ostrobar_protocol::{
    look::{CardWidth, TextSize},
    message::{Place, ToPill},
    node::{Kind, Node},
    view::Part,
};
use std::{collections::BTreeMap, io, process::ExitCode};

struct WindowTitle {
    words: Texts,
    /// The most characters that each entry in config.json shows.
    most: BTreeMap<String, usize>,
    watch: Option<Watch>,
    title: String,
    sent: SentViews,
}

fn main() -> ExitCode {
    run::<WindowTitle>()
}

impl Program for WindowTitle {
    fn start(bar: &Bar, Start { instances, surroundings, waker, .. }: Start) -> io::Result<Self> {
        bar.hello(&[], Vec::new())?;
        Ok(Self {
            words: load_texts(&surroundings),
            most: most(&instances),
            watch: Watch::start(move || waker.wake()),
            title: String::new(),
            sent: SentViews::default(),
        })
    }

    fn handle_message(&mut self, _: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.most = most(&instances);
                self.sent.retain_entries(&instances);
            }
            ToPill::Surroundings { surroundings } => self.words = load_texts(&surroundings),
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        if let Some(state) = self.watch.as_ref().and_then(Watch::take) {
            self.title = title(&state);
        }
        for (instance, most) in &self.most {
            let place = Place::of(instance.clone());
            if self.title.is_empty() {
                self.sent.hide(bar, &place)?;
                continue;
            }
            let tab = view(shown(&self.title, *most), self.words.t("window_title", &[]), CardWidth::S);
            self.sent.show(bar, &place, [(Part::Tab, tab)])?;
        }
        Ok(())
    }
}

fn most(instances: &BTreeMap<String, Settings>) -> BTreeMap<String, usize> {
    let most = |settings: &Settings| number_setting(settings, "most", 10..=200) as usize;
    instances.iter().map(|(name, settings)| (name.clone(), most(settings))).collect()
}

/// Returns the active window's title, or an empty text if the window isn't on a workspace that the focused
/// screen shows.
fn title(state: &State) -> String {
    let Some(window) = state.active_window() else { return String::new() };
    let shown = state.screens.iter().any(|screen| {
        screen.focused
            && (screen.shown == window.workspace || screen.special.as_ref() == Some(&window.workspace))
    });
    if shown { window.title.clone() } else { String::new() }
}

/// Builds the title. If there is too little room on the bar, only the first half is shown.
fn shown(title: &str, most: usize) -> Node {
    let [first, rest] = halves(title, most);
    // A screen reader would otherwise read the halves as two words.
    line(0.0, vec![text(first), text(rest).extra()]).spoken(title)
}

/// Returns text in the bar's own colour.
fn text(text: String) -> Node {
    Kind::Text { text, size: TextSize::Body, color: None, bold: false, wrap: false }.into()
}

/// Shortens the title to at most `most` characters, with "…" at the end if something was cut off, and splits
/// it into two halves.
fn halves(title: &str, most: usize) -> [String; 2] {
    let chars: Vec<char> = title.chars().collect();
    let mut shown: String = chars.iter().take(most).collect();
    if chars.len() > most {
        shown = chars[..most - 1].iter().chain(['…'].iter()).collect();
    }
    let half = shown.char_indices().nth(most / 2).map_or(shown.len(), |(at, _)| at);
    let rest = shown.split_off(half);
    [shown, rest]
}

#[cfg(test)]
mod tests {
    use super::*;
    use ostrobar_pill::compositor::{Screen, Window};

    #[test]
    fn cut_in_halves() {
        assert_eq!(halves("abcdef", 4), ["ab", "c…"]);
        assert_eq!(halves("abcd", 4), ["ab", "cd"]);
        assert_eq!(halves("åäö", 10), ["åäö", ""]);
    }

    #[test]
    fn read_as_one_text() {
        assert_eq!(shown("Firefox", 8).spoken.as_deref(), Some("Firefox"));
    }

    #[test]
    fn only_on_a_shown_workspace() {
        let screen = |shown: &str, special: Option<&str>| Screen {
            name: "DP-1".into(),
            focused: true,
            shown: shown.into(),
            special: special.map(Into::into),
        };
        let window = Window {
            id: "a".into(),
            title: "~".into(),
            app: "kitty".into(),
            workspace: "1".into(),
            ..Window::default()
        };
        let mut state = State { windows: vec![window], active: Some("a".into()), ..State::default() };
        state.screens = vec![screen("1", None)];
        assert_eq!(title(&state), "~");
        state.screens = vec![screen("2", None)];
        assert_eq!(title(&state), "", "the last active one, kept on an empty workspace");
        state.windows[0].workspace = "special:music".into();
        state.screens = vec![screen("2", Some("special:music"))];
        assert_eq!(title(&state), "~");
    }
}
