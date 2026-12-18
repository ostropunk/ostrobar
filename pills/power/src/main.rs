//! Lock, suspend, hibernate, reboot and shut down, from the card.

use ostrobar_pill::{
    Bar, Next, launch, now,
    parts::{capital, column, glyph},
    words,
};
use ostrobar_protocol::{
    look::{CardWidth, Color, TextSize},
    message::{FromPill, Place, Surroundings, ToPill},
    node::{Kind, Node},
    view::{Part, Style, View},
};
use serde_json::Value as Json;
use std::{collections::BTreeMap, io};

/// The second press comes within this, in milliseconds.
const AGAIN: i64 = 5_000;

struct Action {
    /// Its icon, and its text.
    name: &'static str,
    icon: &'static str,
    color: &'static str,
    /// What `systemctl` calls it; none: the lock's command.
    verb: Option<&'static str>,
    /// What's open is lost, or the computer takes a while to come back: asked for twice.
    twice: bool,
}

const ACTIONS: [Action; 5] = [
    Action { name: "lock", icon: "locked", color: "aqua", verb: None, twice: false },
    Action { name: "suspend", icon: "suspend", color: "blue", verb: Some("suspend"), twice: false },
    Action { name: "hibernate", icon: "hibernate", color: "purple", verb: Some("hibernate"), twice: true },
    Action { name: "reboot", icon: "reboot", color: "yellow", verb: Some("reboot"), twice: true },
    Action { name: "shutdown", icon: "shutdown", color: "red", verb: Some("poweroff"), twice: true },
];

#[derive(Default)]
struct Pill {
    surroundings: Surroundings,
    /// Each entry's command that locks.
    entries: BTreeMap<String, String>,
    /// Pressed once, on the card of an entry, and until when the second press counts.
    armed: Option<(String, &'static str, i64)>,
}

fn main() -> io::Result<()> {
    let mut bar = Bar::connect();
    let mut pill = Pill::default();
    loop {
        match bar.next_by(pill.armed.as_ref().map(|(_, _, until)| *until))? {
            Next::End => return Ok(()),
            Next::Time => {
                if pill.armed.take_if(|(_, _, until)| *until <= now()).is_some() {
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
                ToPill::Closed { .. } if pill.armed.take().is_some() => pill.show(&bar)?,
                ToPill::Action { place, action, .. } => pill.act(&bar, place, &action)?,
                _ => {}
            },
        }
    }
}

impl Pill {
    fn set(&mut self, instances: BTreeMap<String, ostrobar_pill::Settings>) {
        let lock = |settings: &ostrobar_pill::Settings| {
            settings.get("lock").and_then(Json::as_str).unwrap_or_default().to_owned()
        };
        self.entries = instances.iter().map(|(name, settings)| (name.clone(), lock(settings))).collect();
    }

    fn is_armed(&self, instance: &str, action: &Action) -> bool {
        self.armed.as_ref().is_some_and(|(at, name, _)| at == instance && *name == action.name)
    }

    fn act(&mut self, bar: &Bar, place: Place, name: &str) -> io::Result<()> {
        let action = ACTIONS.iter().find(|action| action.name == name);
        let (Some(action), Some(lock)) = (action, self.entries.get(&place.instance)) else { return Ok(()) };
        if action.twice && !self.is_armed(&place.instance, action) {
            self.armed = Some((place.instance, action.name, now() + AGAIN));
            return self.show(bar);
        }
        match action.verb {
            Some(verb) => launch(&["systemctl", verb]),
            None => launch(&["sh", "-c", lock]),
        }
        self.armed = None;
        self.show(bar)?;
        bar.send(&FromPill::Close { place })
    }

    fn show(&self, bar: &Bar) -> io::Result<()> {
        let words = words(&self.surroundings);
        let name = words.t("power", &[]);
        for instance in self.entries.keys() {
            let row = |action: &Action| {
                let label = capital(&words.t(&format!("action.{}", action.name), &[]));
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
            for (part, root) in [(Part::Tab, tab), (Part::Peek, card)] {
                let name = name.clone();
                let view = View { root, name, width: CardWidth::XS, style: Style::Card, focus: None };
                bar.send(&FromPill::Show { place: Place::of(instance.clone()), part, view })?;
            }
        }
        Ok(())
    }
}
