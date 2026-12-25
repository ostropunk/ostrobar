//! The example pill. It shows an icon, a word, and how many times it has been clicked. It is one program
//! however many screens it is on, so a click on one screen shows on all of them.

use ostrobar_pill::{
    Bar, Program, SentViews, Settings, Start,
    elements::{line, view},
    load_texts, run, text_setting,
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
    click_counts: BTreeMap<String, u32>,
    sent_views: SentViews,
}

fn main() -> ExitCode {
    run::<Example>()
}

impl Program for Example {
    fn start(bar: &Bar, Start { instances, surroundings, .. }: Start) -> io::Result<Self> {
        bar.send_hello(&["count", "reset"], Vec::new())?;
        Ok(Self { surroundings, instances, click_counts: BTreeMap::new(), sent_views: SentViews::default() })
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.sent_views.retain_instances(&instances);
                self.instances = instances;
            }
            ToPill::Surroundings { surroundings } => self.surroundings = surroundings,
            ToPill::Click { place, .. } => *self.click_counts.entry(place.instance).or_default() += 1,
            // Answers `ostrobar example count` and `ostrobar example reset`.
            ToPill::Call { request, command, .. } => {
                if command == "reset" {
                    self.click_counts.clear();
                }
                bar.reply(request, true, self.click_counts.values().sum::<u32>().to_string())?;
            }
            _ => {}
        }
        Ok(())
    }

    /// Called after the start and after each message. It shows whatever has changed.
    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        let pill_name = load_texts(&self.surroundings).t("pill_name", &[]);
        for (instance, settings) in &self.instances {
            let shown_text = match text_setting(settings, "text") {
                "" => &pill_name,
                setting_text => setting_text,
            };
            let count = self.click_counts.get(instance).map(u32::to_string).unwrap_or_default();
            let icon = Kind::Glyph { icon: "app".into(), size: TextSize::Body, color: None, breathes: false };
            // If there is too little room on the bar, the word is left out, and the icon and the count stay.
            let parts = vec![icon.into(), body_text(shown_text).extra(), body_text(&count).id("count")];
            let tab = view(line(1.0, parts), pill_name.clone(), CardWidth::default());
            self.sent_views.show(bar, &Place::for_instance(instance.clone()), [(Part::Tab, tab)])?;
        }
        Ok(())
    }
}

/// Returns text in the bar's own colour.
fn body_text(text: &str) -> Node {
    Kind::Text { text: text.into(), size: TextSize::Body, color: None, bold: false, wrap: false }.into()
}
