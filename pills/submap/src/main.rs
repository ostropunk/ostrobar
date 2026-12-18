//! The submap: the compositor's mode (Hyprland's submap) by its name, while it's in one; gone otherwise.

use ostrobar_pill::{Bar, Next, compositor::Watch, words};
use ostrobar_protocol::{
    look::TextSize,
    message::{FromPill, Place, Surroundings, ToPill},
    node::Kind,
    view::{Part, View},
};
use std::{collections::BTreeMap, io};

#[derive(Default)]
struct Submap {
    surroundings: Surroundings,
    instances: Vec<String>,
    mode: String,
}

fn main() -> io::Result<()> {
    let mut bar = Bar::connect();
    let waker = bar.waker()?;
    let watch = Watch::start(move || waker.wake());
    let mut pill = Submap::default();
    loop {
        match bar.next_by(None)? {
            Next::End => return Ok(()),
            Next::Time => {
                if let Some(state) = watch.as_ref().and_then(Watch::take)
                    && state.mode != pill.mode
                {
                    pill.mode = state.mode;
                    pill.show(&bar)?;
                }
            }
            Next::Message(message) => match *message {
                ToPill::Hello { instances, surroundings, .. } => {
                    bar.hello(&[], Vec::new())?;
                    pill.surroundings = surroundings;
                    pill.set(instances);
                    pill.show(&bar)?;
                }
                ToPill::Settings { instances } => {
                    pill.set(instances);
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

impl Submap {
    fn set<T>(&mut self, instances: BTreeMap<String, T>) {
        self.instances = instances.into_keys().collect();
    }

    fn show(&self, bar: &Bar) -> io::Result<()> {
        let name = words(&self.surroundings).t("keybind_mode", &[]);
        for instance in &self.instances {
            let place = Place::of(instance.clone());
            if self.mode.is_empty() {
                bar.send(&FromPill::Hide { place })?;
                continue;
            }
            let text = Kind::Text {
                text: self.mode.clone(),
                size: TextSize::Body,
                color: None,
                bold: false,
                wrap: false,
            };
            let view = View {
                root: text.into(),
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
