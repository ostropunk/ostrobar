//! Controls the brightness of the screen and of the keyboard's light. The user changes it with the wheel,
//! with the sliders on the card, or with commands bound to keys. Other pills can also set the screen's
//! brightness.

mod light;

use light::{Light, LightKind, Lights};
use ostrobar_pill::{
    Bar, LatestCommandRunner, Program, SentViews, Settings, Start, TemporaryValues, Texts, Work,
    elements::{glyph, line, text, view},
    first_settings, is_not_turned_off, load_texts, now, number_setting, run,
};
use ostrobar_protocol::{
    look::{CardWidth, TextSize},
    message::{ElementValue, FromPill, Parcel, Place, Receiver, ToPill},
    node::{Kind, Node},
    view::{Part, View},
};
use std::{collections::BTreeMap, io, process::ExitCode};

/// How often the lights are read again while the pill is visible, in milliseconds. Another program may have
/// changed them.
const READ_INTERVAL_MS: i64 = 5_000;
/// How often to look for lights when there are none, in milliseconds. A screen or a keyboard with a light may have been
/// connected.
const FIND_INTERVAL_MS: i64 = 60_000;
/// How long it takes until a light has reached the level it was set to, in milliseconds.
const CHANGE_TIME_MS: i64 = 500;
/// How long the tab shows the keyboard's light after its key was pressed, in milliseconds.
const KEYBOARD_LIGHT_SHOWN_MS: i64 = 1_500;
/// The type of what other pills send here. The data is a whole number of percent.
const PARCEL_KIND: &str = "brightness";

struct Pill {
    texts: Texts,
    /// Each entry, and whether a change is also shown on the screen when the bar can't be seen.
    shows_indicator: BTreeMap<String, bool>,
    /// How much one step changes the brightness, in percent.
    step_percent: f64,
    lights: Lights,
    command_runner: LatestCommandRunner<LightKind>,
    /// Readings of the lights. Each result includes the time when the reading began.
    read_work: Work<(i64, Lights)>,
    is_reading: bool,
    read_at: i64,
    changed_at: i64,
    is_visible: bool,
    /// The tab shows the keyboard's light until this time. None if it shows the screen's brightness as usual.
    keyboard_light_until: Option<i64>,
    /// Other pills have been told that there is a screen whose brightness they can set.
    is_offered: bool,
    /// The screen's brightness that other pills have set, in percent.
    temporary_values: TemporaryValues<f64>,
    sent_views: SentViews,
}

fn main() -> ExitCode {
    run::<Pill>()
}

impl Program for Pill {
    fn start(
        bar: &Bar,
        Start { instances, surroundings, state_folder: folder, waker }: Start,
    ) -> io::Result<Self> {
        let (shows_indicator, step_percent) = read_settings(&instances);
        let mut pill = Self {
            texts: load_texts(&surroundings),
            shows_indicator,
            step_percent,
            lights: Lights::default(),
            command_runner: LatestCommandRunner::start(),
            read_work: Work::new(waker),
            is_reading: false,
            read_at: 0,
            changed_at: 0,
            is_visible: false,
            keyboard_light_until: None,
            is_offered: false,
            temporary_values: TemporaryValues::read(folder.join("brightness.json")),
            sent_views: SentViews::default(),
        };
        pill.send_hello(bar)?;
        pill.start_reading();
        Ok(pill)
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                (self.shows_indicator, self.step_percent) = read_settings(&instances);
                self.sent_views.retain_instances(&instances);
            }
            ToPill::Surroundings { surroundings } => {
                self.texts = load_texts(&surroundings);
                self.send_hello(bar)?;
            }
            ToPill::Visible { visible, .. } => self.is_visible = visible,
            ToPill::Opened { .. } => self.start_reading(),
            ToPill::Action { action, value: Some(ElementValue::Number(number)), .. } => {
                let (name, light_name) = action.split_once(':').unwrap_or((&action, ""));
                let kind = match light_name {
                    "keyboard" => LightKind::Keyboard,
                    "" if self.lights.screen.is_none() => LightKind::Keyboard,
                    _ => LightKind::Screen,
                };
                let step_percent = self.step_percent;
                self.change_light(kind, |light| {
                    if name == "step" {
                        light.change_by_steps(number, step_percent)
                    } else {
                        light.set_percent(number)
                    }
                });
                // The bar leaves the slider where the user let go of it, even if the light can't go that far.
                // Send the card again to correct it.
                self.sent_views.forget_part(Part::Peek);
            }
            ToPill::Call { request, command, args } => {
                let (is_valid, answer) = self.run_command(bar, &command, &args)?;
                bar.reply(request, is_valid, answer)?;
            }
            ToPill::Parcel { request, id, parcel, .. } => {
                let info = self.apply_parcel(id, &parcel);
                bar.send(&FromPill::Receipt { request, info, reason: String::new() })?;
            }
            ToPill::Withdraw { id, .. } => {
                if let Some(old_percent) = self.temporary_values.withdraw(&id) {
                    self.change_light(LightKind::Screen, |light| light.set_percent(old_percent));
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        self.keyboard_light_until.take_if(|until| *until <= now());
        while let Some((started_at, lights)) = self.read_work.take_result() {
            self.is_reading = false;
            // A light that was set in the meantime is newer than what was read, so such a reading is ignored.
            if started_at >= self.changed_at + CHANGE_TIME_MS || self.changed_at == 0 {
                self.lights = lights;
            }
        }
        if self.next_read_at().is_some_and(|read_at| read_at <= now()) {
            self.start_reading();
        }
        if self.is_offered != self.lights.screen.is_some() {
            self.is_offered = !self.is_offered;
            self.send_hello(bar)?;
        }
        self.send_views(bar)
    }

    fn next_wake(&self) -> Option<i64> {
        [self.next_read_at(), self.keyboard_light_until].into_iter().flatten().min()
    }
}

/// Returns each entry with whether a change is also shown when the bar can't be seen, and the step from the
/// first entry.
fn read_settings(instances: &BTreeMap<String, Settings>) -> (BTreeMap<String, bool>, f64) {
    let shows_indicator =
        instances.iter().map(|(name, settings)| (name.clone(), is_not_turned_off(settings, "showChanges")));
    (shows_indicator.collect(), number_setting(first_settings(instances), "step", 1..=25) as f64)
}

impl Pill {
    fn t(&self, key: &str) -> String {
        self.texts.t(key, &[])
    }

    fn percent_text(&self, light: &Light) -> String {
        self.texts.t("percent", &[("n", light.percent().into())])
    }

    fn send_hello(&self, bar: &Bar) -> io::Result<()> {
        let screen = Receiver {
            id: "brightness.screen".into(),
            types: vec![PARCEL_KIND.into()],
            questions: Vec::new(),
            label: self.t("brightness"),
            icon: "monitor".into(),
            shows: false,
        };
        let receivers = if self.is_offered { vec![screen] } else { Vec::new() };
        bar.send_hello(&["up", "down", "keyboardUp", "keyboardDown", "set", "get"], receivers)
    }

    // ── reading the lights ──

    /// Returns when to read the lights again. Returns None while a reading is under way, or while nobody can see
    /// the pill. A pill without lights is hidden, so it looks for them anyway.
    fn next_read_at(&self) -> Option<i64> {
        if self.is_reading {
            return None;
        }
        if self.lights == Lights::default() {
            return Some(self.read_at + FIND_INTERVAL_MS);
        }
        self.is_visible.then(|| (self.read_at + READ_INTERVAL_MS).max(self.changed_at + CHANGE_TIME_MS))
    }

    fn start_reading(&mut self) {
        if !self.is_reading {
            self.is_reading = true;
            self.read_at = now();
            let started_at = self.read_at;
            self.read_work.start(move || (started_at, light::read_lights()));
        }
    }

    // ── changing the lights ──

    /// Changes a light. Returns false if the computer doesn't have it.
    fn change_light(&mut self, kind: LightKind, change: impl FnOnce(&mut Light)) -> bool {
        let Some(light) = self.lights.light_mut(kind) else { return false };
        change(light);
        self.command_runner.run(kind, light.set_level_command());
        self.changed_at = now();
        true
    }

    /// Runs a command, which is usually bound to a key. The new level is also shown on the screen, for when
    /// the bar can't be seen, if an entry asks for that. Returns whether the command worked, and the answer
    /// to it.
    fn run_command(&mut self, bar: &Bar, command: &str, args: &[String]) -> io::Result<(bool, String)> {
        let (kind, steps) = match command {
            "up" => (LightKind::Screen, 1.0),
            "down" => (LightKind::Screen, -1.0),
            "keyboardUp" => (LightKind::Keyboard, 1.0),
            "keyboardDown" => (LightKind::Keyboard, -1.0),
            "set" => (LightKind::Screen, 0.0),
            "get" => return Ok((true, self.status_text())),
            _ => return Ok((false, String::new())),
        };
        let percent =
            args.first().and_then(|text| text.parse().ok()).filter(|percent| (0.0..=100.0).contains(percent));
        if command == "set" && percent.is_none() {
            return Ok((false, "0 to 100".into()));
        }
        if kind == LightKind::Keyboard {
            self.keyboard_light_until = Some(now() + KEYBOARD_LIGHT_SHOWN_MS);
        }
        let step_percent = self.step_percent;
        let has_light = self.change_light(kind, |light| match percent {
            Some(percent) if command == "set" => light.set_percent(percent),
            _ => light.change_by_steps(steps, step_percent),
        });
        if let Some(light) = self
            .lights
            .light(kind)
            .filter(|_| self.shows_indicator.values().any(|shows_indicator| *shows_indicator))
        {
            let (icon, text) = (icon_name(kind, light), self.percent_text(light));
            bar.send(&FromPill::Indicate { icon, level: light.percent() / 100.0, text, off: false })?;
        }
        Ok((has_light, if has_light { String::new() } else { "no light".into() }))
    }

    /// The answer to the command `brightness get`.
    fn status_text(&self) -> String {
        let light_text =
            |(kind, name)| Some(format!("{name} {}", self.percent_text(self.lights.light(kind)?)));
        let kinds = [(LightKind::Screen, "screen"), (LightKind::Keyboard, "keyboard")];
        let light_texts: Vec<_> = kinds.into_iter().filter_map(light_text).collect();
        if light_texts.is_empty() { "no light".into() } else { light_texts.join(" · ") }
    }

    /// Sets the screen's brightness for another pill. The old brightness is kept, and comes back when that
    /// pill withdraws what it sent.
    fn apply_parcel(&mut self, id: String, parcel: &Parcel) -> Option<String> {
        let percent = parcel
            .data
            .parse::<u8>()
            .ok()
            .filter(|percent| parcel.kind == PARCEL_KIND && (1..=100).contains(percent))?;
        let old_percent = self.lights.screen.as_ref().map(Light::percent)?;
        self.temporary_values.set(id, old_percent, percent.into());
        self.change_light(LightKind::Screen, |light| light.set_percent(percent.into()));
        self.lights.screen.as_ref().map(|light| self.percent_text(light))
    }

    // ── showing the lights ──

    fn send_views(&mut self, bar: &Bar) -> io::Result<()> {
        for instance in self.shows_indicator.keys() {
            let place = Place::for_instance(instance.clone());
            match self.tab() {
                Some(tab) => {
                    self.sent_views.show(bar, &place, [(Part::Tab, tab), (Part::Peek, self.card())])?
                }
                None => self.sent_views.hide(bar, &place)?,
            }
        }
        Ok(())
    }

    /// Returns None if the computer has no lights.
    fn tab(&self) -> Option<View> {
        let preferred_kind =
            if self.keyboard_light_until.is_some() { LightKind::Keyboard } else { LightKind::Screen };
        let (kind, light) = [preferred_kind, LightKind::Screen, LightKind::Keyboard]
            .into_iter()
            .find_map(|kind| Some((kind, self.lights.light(kind)?)))?;
        let percent = self.percent_text(light);
        let name = match kind {
            LightKind::Screen => format!("{}, {percent}", self.t("brightness")),
            LightKind::Keyboard => format!("{}, {}, {percent}", self.t("brightness"), self.t("keyboard")),
        };
        let parts = vec![
            glyph(&icon_name(kind, light), TextSize::Body, "text"),
            text(percent, TextSize::Body, "text"),
        ];
        Some(view(line(1.5, parts).wheel("step"), name, CardWidth::S))
    }

    fn card(&self) -> View {
        let slider_row = |(kind, key, label)| {
            let light = self.lights.light(kind)?;
            let slider = Kind::Slider {
                label: self.t(label),
                value: light.percent(),
                min: light.min_percent(),
                max: 100.0,
                step: 1.0,
                text: Some(self.percent_text(light)),
                color: None,
                live: true,
                action: format!("set:{key}"),
            };
            let slider = Node::from(slider).id(key).wheel(format!("step:{key}")).grow();
            Some(line(1.5, vec![glyph(&icon_name(kind, light), TextSize::Medium, "text"), slider]))
        };
        let lights = [(LightKind::Screen, "screen", "screen"), (LightKind::Keyboard, "keyboard", "keyboard")];
        // In a table, the sliders start at the same place even if the icons have different widths.
        let children = lights.into_iter().filter_map(slider_row).collect();
        view(Kind::Table { gap: 1.5, children }.into(), self.t("brightness"), CardWidth::S)
    }
}

fn icon_name(kind: LightKind, light: &Light) -> String {
    match kind {
        LightKind::Screen => format!("brightness.{}", light.percent()),
        LightKind::Keyboard => "keyboardLight".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ostrobar_fuzz::explore;
    use serde_json::json;
    use std::thread;

    #[derive(Clone, Copy)]
    enum Event {
        LightRead,
        NoLightRead,
        Visible(bool),
        Opened,
    }

    fn pill_after(events: &[Event]) -> Pill {
        let mut bar = Bar::stand_in();
        let start = Start::for_test(&mut bar, "brightness", json!({})).expect("a start");
        let waker = start.waker.clone();
        let mut pill = Pill::start(&bar, start).expect("a pill");
        for event in events {
            match *event {
                Event::LightRead | Event::NoLightRead => {
                    let light = Light::new("leds", "x::kbd_backlight", 1, 2);
                    let keyboard = light.filter(|_| matches!(event, Event::LightRead));
                    // The made-up light comes instead of the computer's own.
                    pill.read_work = Work::new(waker.clone());
                    pill.is_reading = true;
                    pill.read_work.start(move || (now(), Lights { screen: None, keyboard }));
                    while pill.is_reading {
                        thread::yield_now();
                        pill.update(&bar).expect("updated");
                    }
                }
                Event::Visible(visible) => {
                    pill.handle_message(&bar, ToPill::Visible { visible, user_away: false })
                        .expect("handled");
                }
                Event::Opened => pill.start_reading(),
            }
        }
        pill
    }

    #[test]
    fn a_light_that_comes_later_is_found() {
        let events = [
            Event::LightRead,
            Event::NoLightRead,
            Event::Visible(false),
            Event::Visible(true),
            Event::Opened,
        ];
        let states = explore(&events, |events| {
            let pill = pill_after(events);
            (pill.tab().is_some(), pill.is_visible, pill.is_reading, pill.next_wake().is_some())
        });
        assert_eq!(states.len(), 8);
        for (has_light, is_visible, is_reading, reads_again) in states.into_keys() {
            // Without a light the pill is hidden, so it can't wait until somebody sees it.
            assert_eq!(reads_again, !is_reading && (is_visible || !has_light));
        }
    }
}
