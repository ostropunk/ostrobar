//! Locks, suspends, hibernates, restarts or shuts down the computer, from the card.

use ostrobar_pill::{
    Bar, Program, SentViews, Settings, Start, Texts,
    elements::{capitalize, column, glyph, view},
    launch, load_texts, now, run, text_setting,
};
use ostrobar_protocol::{
    look::{CardWidth, Color, TextSize},
    message::{Place, ToPill},
    node::{Kind, Node},
    view::Part,
};
use std::{collections::BTreeMap, io, process::ExitCode};

/// How long the user has to press a second time, in milliseconds.
const SECOND_PRESS_TIME_LIMIT_MS: i64 = 5_000;

struct Action {
    /// The action's id, which is also part of the key of its text.
    name: &'static str,
    icon: &'static str,
    color: &'static str,
    /// The command for `systemctl`. None for the lock, which has a command of its own in the settings.
    systemctl_command: Option<&'static str>,
    /// The user must press twice, because open work is lost or the computer takes a while to come back.
    needs_two_presses: bool,
}

const ACTIONS: [Action; 5] = [
    Action { name: "lock", icon: "locked", color: "aqua", systemctl_command: None, needs_two_presses: false },
    Action {
        name: "suspend",
        icon: "suspend",
        color: "blue",
        systemctl_command: Some("suspend"),
        needs_two_presses: false,
    },
    Action {
        name: "hibernate",
        icon: "hibernate",
        color: "purple",
        systemctl_command: Some("hibernate"),
        needs_two_presses: true,
    },
    Action {
        name: "reboot",
        icon: "reboot",
        color: "yellow",
        systemctl_command: Some("reboot"),
        needs_two_presses: true,
    },
    Action {
        name: "shutdown",
        icon: "shutdown",
        color: "red",
        systemctl_command: Some("poweroff"),
        needs_two_presses: true,
    },
];

struct Pill {
    texts: Texts,
    /// The command that locks the screen, by entry.
    lock_commands: BTreeMap<String, String>,
    /// The action that was pressed once: the entry, the action's name, and until when a second press counts.
    first_press: Option<(String, &'static str, i64)>,
    sent_views: SentViews,
}

fn main() -> ExitCode {
    run::<Pill>()
}

impl Program for Pill {
    fn start(bar: &Bar, Start { instances, surroundings, .. }: Start) -> io::Result<Self> {
        bar.send_hello(&[], Vec::new())?;
        let texts = load_texts(&surroundings);
        Ok(Self {
            texts,
            lock_commands: read_lock_commands(&instances),
            first_press: None,
            sent_views: SentViews::default(),
        })
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.lock_commands = read_lock_commands(&instances);
                self.sent_views.retain_instances(&instances);
            }
            ToPill::Surroundings { surroundings } => self.texts = load_texts(&surroundings),
            ToPill::Closed { .. } => self.first_press = None,
            ToPill::Action { place, action, .. } => self.handle_action(bar, place, &action)?,
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        self.first_press.take_if(|(_, _, until)| *until <= now());
        self.send_views(bar)
    }

    fn next_wake(&self) -> Option<i64> {
        self.first_press.as_ref().map(|(_, _, until)| *until)
    }
}

fn read_lock_commands(instances: &BTreeMap<String, Settings>) -> BTreeMap<String, String> {
    instances
        .iter()
        .map(|(name, settings)| (name.clone(), text_setting(settings, "lockCommand").to_owned()))
        .collect()
}

impl Pill {
    fn is_pressed_once(&self, instance: &str, action: &Action) -> bool {
        self.first_press
            .as_ref()
            .is_some_and(|(pressed_instance, name, _)| pressed_instance == instance && *name == action.name)
    }

    fn handle_action(&mut self, bar: &Bar, place: Place, name: &str) -> io::Result<()> {
        let action = ACTIONS.iter().find(|action| action.name == name);
        let (Some(action), Some(lock_command)) = (action, self.lock_commands.get(&place.instance)) else {
            return Ok(());
        };
        if action.needs_two_presses && !self.is_pressed_once(&place.instance, action) {
            self.first_press = Some((place.instance, action.name, now() + SECOND_PRESS_TIME_LIMIT_MS));
            return Ok(());
        }
        match action.systemctl_command {
            Some(command) => launch(&["systemctl", command]),
            None => launch(&["sh", "-c", lock_command]),
        }
        self.first_press = None;
        self.send_views(bar)?;
        bar.close_card(&place)
    }

    fn send_views(&mut self, bar: &Bar) -> io::Result<()> {
        let texts = &self.texts;
        let name = texts.t("power", &[]);
        for instance in self.lock_commands.keys() {
            let action_row = |action: &Action| {
                let label = capitalize(&texts.t(&format!("action.{}", action.name), &[]));
                let is_pressed_once = self.is_pressed_once(instance, action);
                let row = Kind::Row {
                    label: if is_pressed_once {
                        texts.t("click_again", &[("action", label.into())])
                    } else {
                        label
                    },
                    value: String::new(),
                    icon: action.icon.into(),
                    app: String::new(),
                    color: Some(Color::theme(action.color)),
                    action: Some(action.name.into()),
                };
                Node::from(row).id(action.name)
            };
            let tab = glyph("power", TextSize::Body, "text");
            let card = column(0.5, ACTIONS.iter().map(action_row).collect());
            let views = [(Part::Tab, tab), (Part::Peek, card)];
            let views = views.map(|(part, root)| (part, view(root, name.clone(), CardWidth::XS)));
            self.sent_views.show(bar, &Place::for_instance(instance.clone()), views)?;
        }
        Ok(())
    }
}
