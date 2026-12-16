//! The example pill: an icon, a word, and how many times it's been clicked. One program, however many
//! screens it's on: a click on one of them shows on all.

use ostrobar_pill::{Bar, Settings, words};
use ostrobar_protocol::{
    look::{Align, TextSize},
    message::{FromPill, Place, Surroundings, ToPill},
    node::{Kind, Node},
    view::{Part, View},
};
use std::{collections::BTreeMap, io};

#[derive(Default)]
struct Example {
    surroundings: Surroundings,
    /// Each entry in config.json → its "text".
    texts: BTreeMap<String, String>,
    clicks: BTreeMap<String, u32>,
}

fn main() -> io::Result<()> {
    let mut bar = Bar::connect();
    let mut pill = Example::default();
    while let Some(message) = bar.next()? {
        match message {
            ToPill::Hello { instances, surroundings, .. } => {
                bar.hello(&["count", "reset"], Vec::new())?;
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
            ToPill::Click { place, .. } => {
                let clicks = pill.clicks.entry(place.instance.clone()).or_default();
                *clicks += 1;
                let nodes = vec![count(*clicks)];
                let place = Place { screen: None, ..place };
                bar.send(&FromPill::Update { place, part: Part::Tab, nodes })?;
            }
            // ostrobar-rs example count
            ToPill::Call { request, command, .. } => {
                if command == "reset" {
                    pill.clicks.clear();
                    pill.show(&bar)?;
                }
                bar.reply(request, true, pill.clicks.values().sum::<u32>().to_string())?;
            }
            _ => {}
        }
    }
    Ok(())
}

impl Example {
    fn set(&mut self, instances: BTreeMap<String, Settings>) {
        let text = |settings: &Settings| {
            settings.get("text").and_then(|t| t.as_str()).unwrap_or_default().to_owned()
        };
        self.texts = instances.iter().map(|(name, settings)| (name.clone(), text(settings))).collect();
    }

    fn show(&self, bar: &Bar) -> io::Result<()> {
        let name = words(&self.surroundings).t("pill_name", &[]);
        for (instance, text) in &self.texts {
            let text = if text.is_empty() { &name } else { text };
            let clicks = self.clicks.get(instance).copied().unwrap_or_default();
            let text = Kind::Text {
                text: text.clone(),
                size: TextSize::Body,
                color: None,
                bold: false,
                wrap: false,
            };
            let children = vec![
                Kind::Glyph { icon: "app".into(), size: TextSize::Body, color: None }.into(),
                // (short of room, its icon and its count are left)
                Node::from(text).extra(),
                count(clicks),
            ];
            let root = Kind::Line { gap: 1.0, align: Align::Center, wrap: false, children }.into();
            let view = View {
                root,
                name: name.clone(),
                width: Default::default(),
                style: Default::default(),
                focus: None,
            };
            let place = Place { instance: instance.clone(), screen: None };
            bar.send(&FromPill::Show { place, part: Part::Tab, view })?;
        }
        Ok(())
    }
}

/// The part that changes, by its id.
fn count(clicks: u32) -> Node {
    let text = if clicks == 0 { String::new() } else { clicks.to_string() };
    Node::from(Kind::Text { text, size: TextSize::Body, color: None, bold: false, wrap: false }).id("count")
}
