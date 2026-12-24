//! Shows the laptop's battery, as UPower describes it: its level and whether it is charging. It also sends a
//! notification when the battery is low, and lets the user choose a power profile.

use ostrobar_bus::{self as bus, Objects, Wanted, Watch};
use ostrobar_pill::{
    Bar, Program, SentViews, Settings, Start, Texts, Waker, Work, load_texts, notice, number_setting,
    parts::{bold_text, capitalize, column, glyph, line, small_text, text, view},
    run,
};
use ostrobar_protocol::{
    look::{CardWidth, TextSize},
    message::{Place, ToPill},
    node::{Kind, Node},
    view::{Part, View},
};
use serde_json::{Map, Value as Json};
use std::{collections::BTreeMap, io, process::ExitCode};

const SERVICE: &str = "org.freedesktop.UPower";
const MANAGER: &str = "/org/freedesktop/UPower";
const DEVICE: &str = "org.freedesktop.UPower.Device";
/// UPower's combined view of all the batteries, as if they were one.
const ALL: &str = "/org/freedesktop/UPower/devices/DisplayDevice";
const WANTED: Wanted = Wanted::These(&[(MANAGER, SERVICE), (ALL, DEVICE)]);

const PROFILES: &str = "org.freedesktop.UPower.PowerProfiles";
const PROFILES_AT: &str = "/org/freedesktop/UPower/PowerProfiles";
const WANTED_PROFILES: Wanted = Wanted::These(&[(PROFILES_AT, PROFILES)]);
/// The power profiles that can be shown: UPower's name, the key of the text, and the icon.
const KNOWN: [(&str, &str, &str); 3] = [
    ("power-saver", "power_saver", "powerSaver"),
    ("balanced", "balanced", "powerBalanced"),
    ("performance", "performance", "powerPerformance"),
];

/// The numbers that UPower uses for a device's type and state.
const BATTERY: u64 = 2;
const CHARGING: u64 = 1;
const FULL: u64 = 4;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Full,
    Charging,
    OnBattery,
    /// Plugged in, but not charging.
    Idle,
}

#[derive(Debug, PartialEq)]
struct Battery {
    percent: u8,
    state: State,
    /// How many minutes are left until the battery is empty, or full if it is charging. None if UPower
    /// doesn't know, or if the battery is neither charging nor in use.
    left: Option<u64>,
    /// The power that the battery gives or takes, in tenths of a watt.
    draws: u64,
}

#[derive(Default, PartialEq)]
struct Profiles {
    all: Vec<String>,
    now: String,
}

struct Pill {
    words: Texts,
    /// Each entry's `warnAt` setting: the level, in percent, where the battery counts as low. With 0 there is
    /// no warning.
    entries: BTreeMap<String, u8>,
    waker: Waker,
    watch: Watch,
    battery: Option<Battery>,
    /// The watch on the power profiles. It begins only when a battery has been found, because it makes the
    /// system start the service that handles the profiles.
    watch_profiles: Option<Watch>,
    profiles: Profiles,
    /// How much the battery can hold, in percent of what it held when it was new.
    health: Option<u8>,
    read_health: Work<Option<u8>>,
    warned: bool,
    sent: SentViews,
}

fn main() -> ExitCode {
    run::<Pill>()
}

impl Program for Pill {
    fn start(bar: &Bar, Start { instances, surroundings, waker, .. }: Start) -> io::Result<Self> {
        bar.hello(&["get"], Vec::new())?;
        Ok(Self {
            words: load_texts(&surroundings),
            entries: warn_at(&instances),
            watch: follow(SERVICE, WANTED, &waker),
            battery: None,
            watch_profiles: None,
            profiles: Profiles::default(),
            health: None,
            read_health: Work::new(waker.clone()),
            waker,
            warned: false,
            sent: SentViews::default(),
        })
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.entries = warn_at(&instances);
                self.sent.retain_entries(&instances);
            }
            ToPill::Surroundings { surroundings } => self.words = load_texts(&surroundings),
            ToPill::Action { action, .. } if self.profiles.all.contains(&action) => {
                // The chip has already changed in the bar because of the click, so the card must be sent
                // again to show the real profile.
                self.sent.forget(Part::Peek);
                std::thread::spawn(move || {
                    if let Err(e) = bus::set(PROFILES, PROFILES_AT, PROFILES, "ActiveProfile", &*action) {
                        eprintln!("{action}: {e}");
                    }
                });
            }
            ToPill::Call { request, command, .. } => bar.reply(request, command == "get", self.said())?,
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        if let Some(said) = self.watch.take() {
            let battery = Battery::read(&said);
            if battery.is_some() && self.battery.is_none() {
                self.read_health.start(read_health);
                self.watch_profiles.get_or_insert_with(|| follow(PROFILES, WANTED_PROFILES, &self.waker));
            }
            self.battery = battery;
        }
        if let Some(health) = self.read_health.take_result() {
            self.health = health;
        }
        if let Some(said) = self.watch_profiles.as_ref().and_then(Watch::take) {
            self.profiles = Profiles::read(&said);
        }
        self.warn();
        self.show(bar)
    }
}

fn follow(service: &'static str, wanted: Wanted, waker: &Waker) -> Watch {
    let waker = waker.clone();
    Watch::start(service, wanted, move || waker.wake())
}

fn warn_at(instances: &BTreeMap<String, Settings>) -> BTreeMap<String, u8> {
    let warn_at = |settings| number_setting(settings, "warnAt", 0..=100) as u8;
    instances.iter().map(|(name, settings)| (name.clone(), warn_at(settings))).collect()
}

/// Reads the health of the first battery that reports it. The combined battery doesn't report any.
fn read_health() -> Option<u8> {
    let devices = bus::call(SERVICE, MANAGER, SERVICE, "EnumerateDevices")
        .inspect_err(|e| eprintln!("the batteries: {e}"))
        .ok()?;
    let paths = devices.get(0)?.as_array()?.iter().filter_map(Json::as_str);
    let health = |path| {
        let its = bus::get(SERVICE, path, DEVICE).ok()?;
        let health = amount(&its, "Capacity").round() as u8;
        (is_there(&its) && health > 0).then_some(health)
    };
    paths.into_iter().find_map(health)
}

/// Whether the device is a laptop's battery that is in place. A mouse's battery or a UPS doesn't count.
fn is_there(its: &Map<String, Json>) -> bool {
    let is = |key| its.get(key) == Some(&Json::Bool(true));
    its.get("Type").and_then(Json::as_u64) == Some(BATTERY) && is("IsPresent") && is("PowerSupply")
}

fn amount(its: &Map<String, Json>, key: &str) -> f64 {
    its.get(key).and_then(Json::as_f64).unwrap_or_default()
}

impl Battery {
    /// Returns None if the computer has no battery or UPower isn't running.
    fn read(said: &Objects) -> Option<Self> {
        let at = |path: &str, interface: &str| said.get(&(path.into(), interface.into()));
        let its = at(ALL, DEVICE).filter(|its| is_there(its))?;
        let on_battery = at(MANAGER, SERVICE)?.get("OnBattery") == Some(&Json::Bool(true));
        let state = match its.get("State").and_then(Json::as_u64) {
            Some(FULL) => State::Full,
            Some(CHARGING) => State::Charging,
            _ if on_battery => State::OnBattery,
            _ => State::Idle,
        };
        let seconds = match state {
            State::Charging => amount(its, "TimeToFull"),
            State::OnBattery => amount(its, "TimeToEmpty"),
            State::Full | State::Idle => 0.0,
        };
        Some(Self {
            percent: amount(its, "Percentage").round() as u8,
            state,
            left: (seconds > 0.0).then(|| ((seconds / 60.0).round() as u64).max(1)),
            draws: (amount(its, "EnergyRate").abs() * 10.0).round() as u64,
        })
    }

    fn is_low(&self, warn_at: u8) -> bool {
        self.state == State::OnBattery && warn_at > 0 && self.percent <= warn_at
    }

    fn icon(&self) -> String {
        let family = if self.state == State::Charging { "batteryCharging" } else { "battery" };
        format!("{family}.{}", self.percent)
    }
}

impl Profiles {
    fn read(said: &Objects) -> Self {
        let Some(its) = said.values().next() else { return Self::default() };
        let all = its.get("Profiles").and_then(Json::as_array).into_iter().flatten();
        let name = |one: &Json| Some(one.get("Profile")?.as_str()?.to_owned());
        Self {
            all: all.filter_map(name).collect(),
            now: its.get("ActiveProfile").and_then(Json::as_str).unwrap_or_default().into(),
        }
    }
}

impl Pill {
    fn t(&self, key: &str) -> String {
        self.words.t(key, &[])
    }

    fn count(&self, key: &str, count: f64) -> String {
        self.words.t(key, &[("count", count.into())])
    }

    fn percent(&self, percent: u8) -> String {
        self.words.t("percent", &[("n", f64::from(percent).into())])
    }

    fn state(&self, battery: &Battery) -> String {
        self.t(match battery.state {
            State::Full => "full",
            State::Charging => "charging",
            State::OnBattery => "on_battery",
            State::Idle => "plugged_in_not_charging",
        })
    }

    /// Returns the time that is left in whole words, such as "2 hours 15 minutes left".
    fn left(&self, battery: &Battery) -> Option<String> {
        let left = battery.left?;
        let part = |key, count: u64| (count > 0).then(|| self.count(key, count as f64));
        let span: Vec<_> =
            [part("hours", left / 60), part("minutes", left % 60)].into_iter().flatten().collect();
        let key = if battery.state == State::Charging { "full_in" } else { "left" };
        Some(self.words.t(key, &[("span", span.join(" ").into())]))
    }

    /// The answer to the command `battery get`.
    fn said(&self) -> String {
        let Some(battery) = &self.battery else { return "no battery".into() };
        let parts = [Some(self.percent(battery.percent)), Some(self.state(battery)), self.left(battery)];
        parts.into_iter().flatten().collect::<Vec<_>>().join(" · ")
    }

    /// Sends one notification each time the battery becomes low.
    fn warn(&mut self) {
        let low = self.battery.as_ref().filter(|one| self.entries.values().any(|at| one.is_low(*at)));
        if let Some(battery) = low.filter(|_| !self.warned) {
            let what = [("pct", self.percent(battery.percent).into())];
            let text = self.words.t("left_plug_in_the_charger", &what);
            notice::show("battery-caution", true, &self.t("battery_low"), &text);
        }
        self.warned = low.is_some();
    }

    fn show(&mut self, bar: &Bar) -> io::Result<()> {
        for (instance, warn_at) in &self.entries {
            let place = Place::of(instance.clone());
            let Some(battery) = &self.battery else {
                self.sent.hide(bar, &place)?;
                continue;
            };
            let low = battery.is_low(*warn_at);
            let views = [(Part::Tab, self.tab(battery, low)), (Part::Peek, self.card(battery, low))];
            self.sent.show(bar, &place, views)?;
        }
        Ok(())
    }

    fn tab(&self, battery: &Battery, low: bool) -> View {
        let percent = self.percent(battery.percent);
        let name = format!("{}, {percent}, {}", self.t("battery"), self.state(battery));
        let icon = glyph(&battery.icon(), TextSize::Body, icon_color(battery, low));
        view(line(1.0, vec![icon, text(percent, TextSize::Body, level_color(low))]), name, CardWidth::S)
    }

    fn card(&self, battery: &Battery, low: bool) -> View {
        let doing = [Some(capitalize(&self.state(battery))), self.left(battery)];
        let doing = doing.into_iter().flatten().collect::<Vec<_>>().join(" · ");
        let level = [
            bold_text(self.percent(battery.percent), TextSize::Title, level_color(low)),
            text(doing, TextSize::Small, "textSoft"),
        ];
        let icon = glyph(&battery.icon(), TextSize::Display, icon_color(battery, low));
        let mut all = vec![line(3.0, vec![icon, column(0.0, level.into())])];
        let draws = (battery.draws > 0).then(|| self.count("watts", battery.draws as f64 / 10.0));
        let health =
            self.health.map(|health| self.words.t("health", &[("value", self.percent(health).into())]));
        let more: Vec<_> = [draws, health].into_iter().flatten().collect();
        if !more.is_empty() {
            all.push(small_text(more.join(" · "), "textFaint"));
        }
        let chip = |(name, key, icon): &(&str, &str, &str)| {
            let on = self.profiles.now == *name;
            let chip = Kind::Chip {
                plain: false,
                label: self.t(key),
                icon: (*icon).into(),
                on,
                action: (*name).into(),
            };
            Node::from(chip).id(*name)
        };
        let there = KNOWN.iter().filter(|(name, ..)| self.profiles.all.iter().any(|one| one == name));
        let chips: Vec<_> = there.map(chip).collect();
        if !chips.is_empty() {
            all.push(Kind::Heading { text: self.t("power_profile") }.into());
            all.push(line(1.5, chips));
        }
        view(column(1.5, all), self.t("battery"), CardWidth::S)
    }
}

fn icon_color(battery: &Battery, low: bool) -> &'static str {
    if battery.state == State::Charging { "green" } else { level_color(low) }
}

fn level_color(low: bool) -> &'static str {
    if low { "error" } else { "text" }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn read(on_battery: bool, its: Json) -> Option<Battery> {
        let one = |path: &str, interface: &str, its: Json| {
            ((path.to_owned(), interface.to_owned()), its.as_object().cloned().unwrap_or_default())
        };
        let mut all = json!({ "Type": 2, "IsPresent": true, "PowerSupply": true, "Percentage": 49.6, "EnergyRate": 8.24,
            "TimeToEmpty": 8100, "TimeToFull": 20 });
        all.as_object_mut()?.extend(its.as_object()?.clone());
        Battery::read(&Objects::from([
            one(MANAGER, SERVICE, json!({ "OnBattery": on_battery })),
            one(ALL, DEVICE, all),
        ]))
    }

    #[test]
    fn what_its_doing() {
        let battery = |percent, state, left| Some(Battery { percent, state, left, draws: 82 });
        assert_eq!(read(true, json!({ "State": 2 })), battery(50, State::OnBattery, Some(135)));
        assert_eq!(read(false, json!({ "State": 1 })), battery(50, State::Charging, Some(1)));
        assert_eq!(read(false, json!({ "State": 5 })), battery(50, State::Idle, None));
        assert_eq!(read(false, json!({ "State": 4, "Percentage": 100.0 })), battery(100, State::Full, None));
        assert_eq!(read(true, json!({ "Type": 3 })), None, "a UPS");
        assert_eq!(read(false, json!({ "IsPresent": false })), None);
    }

    #[test]
    fn its_low_only_on_battery() {
        let low = |on_battery, state, at| {
            read(on_battery, json!({ "State": state, "Percentage": 10.0 })).map(|one| one.is_low(at))
        };
        assert_eq!((low(true, 2, 10), low(true, 2, 9)), (Some(true), Some(false)));
        assert_eq!((low(false, 1, 10), low(true, 2, 0)), (Some(false), Some(false)));
    }
}
