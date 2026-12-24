//! The example pill. It shows an icon, a word, and how many times it has been clicked. It is one program
//! however many screens it is on, so a click on one screen shows on all of them.

use ostrobar_pill::{
    Bar, Program, SentViews, Settings, Start, load_texts,
    parts::{line, view},
    run, text_setting,
};
use ostrobar_protocol::{
    look::{CardWidth, TextSize},
    message::{Place, Surroundings, ToPill},
    node::{Kind, Node},
    view::Part,
};
use std::{collections::BTreeMap, io, process::ExitCode};

struct Example {
    surroundings: Surroundings,
    /// Each entry in config.json, with its settings.
    instances: BTreeMap<String, Settings>,
    clicks: BTreeMap<String, u32>,
    sent: SentViews,
}

fn main() -> ExitCode {
    run::<Example>()
}

impl Program for Example {
    fn start(bar: &Bar, Start { instances, surroundings, .. }: Start) -> io::Result<Self> {
        bar.hello(&["count", "reset"], Vec::new())?;
        Ok(Self { surroundings, instances, clicks: BTreeMap::new(), sent: SentViews::default() })
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.sent.retain_entries(&instances);
                self.instances = instances;
            }
            ToPill::Surroundings { surroundings } => self.surroundings = surroundings,
            ToPill::Click { place, .. } => *self.clicks.entry(place.instance).or_default() += 1,
            // Answers `ostrobar example count` and `ostrobar example reset`.
            ToPill::Call { request, command, .. } => {
                if command == "reset" {
                    self.clicks.clear();
                }
                bar.reply(request, true, self.clicks.values().sum::<u32>().to_string())?;
            }
            _ => {}
        }
        Ok(())
    }

    /// Called after the start and after each message. It shows whatever has changed.
    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        let name = load_texts(&self.surroundings).t("pill_name", &[]);
        for (instance, settings) in &self.instances {
            let said = match text_setting(settings, "text") {
                "" => &name,
                said => said,
            };
            let count = self.clicks.get(instance).map(u32::to_string).unwrap_or_default();
            let icon = Kind::Glyph { icon: "app".into(), size: TextSize::Body, color: None, breathes: false };
            // If there is too little room on the bar, the word is left out, and the icon and the count stay.
            let parts = vec![icon.into(), plain(said).extra(), plain(&count).id("count")];
            let tab = view(line(1.0, parts), name.clone(), CardWidth::default());
            self.sent.show(bar, &Place::of(instance.clone()), [(Part::Tab, tab)])?;
        }
        Ok(())
    }
}

/// Returns text in the bar's own colour.
fn plain(said: &str) -> Node {
    Kind::Text { text: said.into(), size: TextSize::Body, color: None, bold: false, wrap: false }.into()
}
