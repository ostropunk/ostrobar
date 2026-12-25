//! Shows the name of the compositor's keybind mode, which Hyprland calls a submap. The pill is hidden when no
//! mode is active.

use ostrobar_pill::{
    Bar, Program, SentViews, Start, Texts, compositor::StateWatch, elements::view, load_texts, run,
};
use ostrobar_protocol::{
    look::{CardWidth, TextSize},
    message::{Place, ToPill},
    node::Kind,
    view::Part,
};
use std::{io, process::ExitCode};

struct Submap {
    texts: Texts,
    instances: Vec<String>,
    watch: Option<StateWatch>,
    mode: String,
    sent_views: SentViews,
}

fn main() -> ExitCode {
    run::<Submap>()
}

impl Program for Submap {
    fn start(bar: &Bar, Start { instances, surroundings, waker, .. }: Start) -> io::Result<Self> {
        bar.send_hello(&[], Vec::new())?;
        Ok(Self {
            texts: load_texts(&surroundings),
            instances: instances.into_keys().collect(),
            watch: StateWatch::start(move || waker.wake()),
            mode: String::new(),
            sent_views: SentViews::default(),
        })
    }

    fn handle_message(&mut self, _: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.sent_views.retain_instances(&instances);
                self.instances = instances.into_keys().collect();
            }
            ToPill::Surroundings { surroundings } => self.texts = load_texts(&surroundings),
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        if let Some(state) = self.watch.as_ref().and_then(StateWatch::take_latest) {
            self.mode = state.key_mode;
        }
        for instance in &self.instances {
            let place = Place::for_instance(instance.clone());
            if self.mode.is_empty() {
                self.sent_views.hide(bar, &place)?;
                continue;
            }
            let (text, size) = (self.mode.clone(), TextSize::Body);
            let mode_text = Kind::Text { text, size, color: None, bold: false, wrap: false };
            let tab = view(mode_text.into(), self.texts.t("keybind_mode", &[]), CardWidth::S);
            self.sent_views.show(bar, &place, [(Part::Tab, tab)])?;
        }
        Ok(())
    }
}
