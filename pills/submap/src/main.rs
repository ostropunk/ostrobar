//! Shows the name of the compositor's keybind mode, which Hyprland calls a submap. The pill is hidden when no
//! mode is active.

use ostrobar_pill::{Bar, Program, SentViews, Start, Words, compositor::Watch, load_texts, parts::view, run};
use ostrobar_protocol::{
    look::{CardWidth, TextSize},
    message::{Place, ToPill},
    node::Kind,
    view::Part,
};
use std::{io, process::ExitCode};

struct Submap {
    words: Words,
    instances: Vec<String>,
    watch: Option<Watch>,
    mode: String,
    sent: SentViews,
}

fn main() -> ExitCode {
    run::<Submap>()
}

impl Program for Submap {
    fn start(bar: &Bar, Start { instances, surroundings, waker, .. }: Start) -> io::Result<Self> {
        bar.hello(&[], Vec::new())?;
        Ok(Self {
            words: load_texts(&surroundings),
            instances: instances.into_keys().collect(),
            watch: Watch::start(move || waker.wake()),
            mode: String::new(),
            sent: SentViews::default(),
        })
    }

    fn handle_message(&mut self, _: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.sent.retain_entries(&instances);
                self.instances = instances.into_keys().collect();
            }
            ToPill::Surroundings { surroundings } => self.words = load_texts(&surroundings),
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        if let Some(state) = self.watch.as_ref().and_then(Watch::take) {
            self.mode = state.mode;
        }
        for instance in &self.instances {
            let place = Place::of(instance.clone());
            if self.mode.is_empty() {
                self.sent.hide(bar, &place)?;
                continue;
            }
            let (text, size) = (self.mode.clone(), TextSize::Body);
            let mode = Kind::Text { text, size, color: None, bold: false, wrap: false };
            let tab = view(mode.into(), self.words.t("keybind_mode", &[]), CardWidth::S);
            self.sent.show(bar, &place, [(Part::Tab, tab)])?;
        }
        Ok(())
    }
}
