//! The window title: the active window's title, while it's on a workspace that's shown (the compositor keeps the
//! last one active on an empty workspace) or on a special one shown over it. Gone when there's none.

use ostrobar_pill::{
    Bar, Next, Settings,
    compositor::{State, Watch},
    number,
    parts::line,
    words,
};
use ostrobar_protocol::{
    look::TextSize,
    message::{FromPill, Place, Surroundings, ToPill},
    node::{Kind, Node},
    view::{Part, View},
};
use std::{collections::BTreeMap, io};

#[derive(Default)]
struct WindowTitle {
    surroundings: Surroundings,
    /// Each entry in config.json → its most characters.
    most: BTreeMap<String, usize>,
    title: String,
}

fn main() -> io::Result<()> {
    let mut bar = Bar::connect();
    let waker = bar.waker()?;
    let watch = Watch::start(move || waker.wake());
    let mut pill = WindowTitle::default();
    loop {
        match bar.next_by(None)? {
            Next::End => return Ok(()),
            Next::Time => {
                if let Some(state) = watch.as_ref().and_then(Watch::take) {
                    let title = title(&state);
                    if title != pill.title {
                        pill.title = title;
                        pill.show(&bar)?;
                    }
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
                _ => {}
            },
        }
    }
}

/// The active window's, if it's on a workspace that's shown.
fn title(state: &State) -> String {
    let Some(window) = state.active_window() else { return String::new() };
    let shown = state.screens.iter().any(|screen| {
        screen.focused
            && (screen.shown == window.workspace || screen.special.as_ref() == Some(&window.workspace))
    });
    if shown { window.title.clone() } else { String::new() }
}

impl WindowTitle {
    fn set(&mut self, instances: &BTreeMap<String, Settings>) {
        let most = |settings: &Settings| number(settings, "most", 10..=200) as usize;
        self.most = instances.iter().map(|(name, settings)| (name.clone(), most(settings))).collect();
    }

    fn show(&self, bar: &Bar) -> io::Result<()> {
        let name = words(&self.surroundings).t("window_title", &[]);
        for (instance, most) in &self.most {
            let place = Place::of(instance.clone());
            if self.title.is_empty() {
                bar.send(&FromPill::Hide { place })?;
                continue;
            }
            let [first, rest] = halves(&self.title, *most);
            // (short of room: its first half)
            let root = line(0.0, vec![text(first), text(rest).extra()]);
            let view = View {
                root,
                name: name.clone(),
                width: Default::default(),
                style: Default::default(),
                focus: None,
            };
            bar.send(&FromPill::Show { place, part: Part::Tab, view })?;
        }
        Ok(())
    }
}

fn text(text: String) -> Node {
    Kind::Text { text, size: TextSize::Body, color: None, bold: false, wrap: false }.into()
}

/// At most `most` characters, "…" for the rest, cut in two halves.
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
