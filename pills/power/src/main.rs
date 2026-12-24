//! Locks, suspends, hibernates, restarts or shuts down the computer, from the card.

use ostrobar_pill::{
    Bar, Program, SentViews, Settings, Start, Texts, launch, load_texts, now,
    parts::{capitalize, column, glyph, view},
    run, text_setting,
};
use ostrobar_protocol::{
    look::{CardWidth, Color, TextSize},
    message::{Place, ToPill},
    node::{Kind, Node},
    view::Part,
};
use std::{collections::BTreeMap, io, process::ExitCode};

/// How long the user has to press a second time, in milliseconds.
const AGAIN: i64 = 5_000;

struct Action {
    /// The action's id, which is also part of the key of its text.
    name: &'static str,
    icon: &'static str,
    color: &'static str,
    /// The command for `systemctl`. None for the lock, which has a command of its own in the settings.
    verb: Option<&'static str>,
    /// The user must press twice, because open work is lost or the computer takes a while to come back.
    twice: bool,
}

const ACTIONS: [Action; 5] = [
    Action { name: "lock", icon: "locked", color: "aqua", verb: None, twice: false },
    Action { name: "suspend", icon: "suspend", color: "blue", verb: Some("suspend"), twice: false },
    Action { name: "hibernate", icon: "hibernate", color: "purple", verb: Some("hibernate"), twice: true },
    Action { name: "reboot", icon: "reboot", color: "yellow", verb: Some("reboot"), twice: true },
    Action { name: "shutdown", icon: "shutdown", color: "red", verb: Some("poweroff"), twice: true },
];

struct Pill {
    words: Texts,
    /// The command that locks the screen, by entry.
    entries: BTreeMap<String, String>,
    /// The action that was pressed once: the entry, the action's name, and until when a second press counts.
    armed: Option<(String, &'static str, i64)>,
    sent: SentViews,
}

fn main() -> ExitCode {
    run::<Pill>()
}

impl Program for Pill {
    fn start(bar: &Bar, Start { instances, surroundings, .. }: Start) -> io::Result<Self> {
        bar.hello(&[], Vec::new())?;
        let words = load_texts(&surroundings);
        Ok(Self { words, entries: locks(&instances), armed: None, sent: SentViews::default() })
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.entries = locks(&instances);
                self.sent.retain_entries(&instances);
            }
            ToPill::Surroundings { surroundings } => self.words = load_texts(&surroundings),
            ToPill::Closed { .. } => self.armed = None,
            ToPill::Action { place, action, .. } => self.act(bar, place, &action)?,
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        self.armed.take_if(|(_, _, until)| *until <= now());
        self.show(bar)
    }

    fn next_wake(&self) -> Option<i64> {
        self.armed.as_ref().map(|(_, _, until)| *until)
    }
}

fn locks(instances: &BTreeMap<String, Settings>) -> BTreeMap<String, String> {
    instances
        .iter()
        .map(|(name, settings)| (name.clone(), text_setting(settings, "lock").to_owned()))
        .collect()
}

impl Pill {
    fn is_armed(&self, instance: &str, action: &Action) -> bool {
        self.armed.as_ref().is_some_and(|(at, name, _)| at == instance && *name == action.name)
    }

    fn act(&mut self, bar: &Bar, place: Place, name: &str) -> io::Result<()> {
        let action = ACTIONS.iter().find(|action| action.name == name);
        let (Some(action), Some(lock)) = (action, self.entries.get(&place.instance)) else { return Ok(()) };
        if action.twice && !self.is_armed(&place.instance, action) {
            self.armed = Some((place.instance, action.name, now() + AGAIN));
            return Ok(());
        }
        match action.verb {
            Some(verb) => launch(&["systemctl", verb]),
            None => launch(&["sh", "-c", lock]),
        }
        self.armed = None;
        self.show(bar)?;
        bar.close(&place)
    }

    fn show(&mut self, bar: &Bar) -> io::Result<()> {
        let words = &self.words;
        let name = words.t("power", &[]);
        for instance in self.entries.keys() {
            let row = |action: &Action| {
                let label = capitalize(&words.t(&format!("action.{}", action.name), &[]));
                let armed = self.is_armed(instance, action);
                let row = Kind::Row {
                    label: if armed { words.t("click_again", &[("action", label.into())]) } else { label },
                    value: String::new(),
                    icon: action.icon.into(),
                    app: String::new(),
                    color: Some(Color::theme(action.color)),
                    action: Some(action.name.into()),
                };
                Node::from(row).id(action.name)
            };
            let tab = glyph("power", TextSize::Body, "text");
            let card = column(0.5, ACTIONS.iter().map(row).collect());
            let views = [(Part::Tab, tab), (Part::Peek, card)];
            let views = views.map(|(part, root)| (part, view(root, name.clone(), CardWidth::XS)));
            self.sent.show(bar, &Place::of(instance.clone()), views)?;
        }
        Ok(())
    }
}
