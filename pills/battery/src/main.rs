//! Shows the laptop's battery, as UPower describes it: its level and whether it is charging. It also sends a
//! notification when the battery is low, and lets the user choose a power profile.

use ostrobar_bus::{self as bus, Objects, ServiceWatch, WatchedObjects};
use ostrobar_pill::{
    Bar, Program, SentViews, Settings, Start, Texts, Waker, Work,
    elements::{bold_text, capitalize, column, glyph, line, small_wrapped_text, text, view},
    load_texts, notification, number_setting, run,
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
const MANAGER_PATH: &str = "/org/freedesktop/UPower";
const DEVICE_INTERFACE: &str = "org.freedesktop.UPower.Device";
/// UPower's combined view of all the batteries, as if they were one.
const ALL_BATTERIES_PATH: &str = "/org/freedesktop/UPower/devices/DisplayDevice";
const WATCHED_OBJECTS: WatchedObjects =
    WatchedObjects::Listed(&[(MANAGER_PATH, SERVICE), (ALL_BATTERIES_PATH, DEVICE_INTERFACE)]);

const PROFILES_SERVICE: &str = "org.freedesktop.UPower.PowerProfiles";
const PROFILES_PATH: &str = "/org/freedesktop/UPower/PowerProfiles";
const WATCHED_PROFILES: WatchedObjects = WatchedObjects::Listed(&[(PROFILES_PATH, PROFILES_SERVICE)]);
/// The power profiles that can be shown: UPower's name, the key of the text, and the icon.
const KNOWN_PROFILES: [(&str, &str, &str); 3] = [
    ("power-saver", "power_saver", "powerSaver"),
    ("balanced", "balanced", "powerBalanced"),
    ("performance", "performance", "powerPerformance"),
];

/// The numbers that UPower uses for a device's type and state.
const BATTERY_TYPE: u64 = 2;
const CHARGING_STATE: u64 = 1;
const FULL_STATE: u64 = 4;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ChargeState {
    Full,
    Charging,
    OnBattery,
    /// Plugged in, but not charging.
    Idle,
}

#[derive(Debug, PartialEq)]
struct Battery {
    percent: u8,
    state: ChargeState,
    /// How many minutes are left until the battery is empty, or full if it is charging. None if UPower
    /// doesn't know, or if the battery is neither charging nor in use.
    minutes_left: Option<u64>,
    /// The power that the battery gives or takes, in tenths of a watt.
    power_tenth_watts: u64,
}

#[derive(Default, PartialEq)]
struct Profiles {
    available: Vec<String>,
    active: String,
}

struct Pill {
    texts: Texts,
    /// Each entry's `warnAt` setting: the level, in percent, where the battery counts as low. With 0 there is
    /// no warning.
    warn_levels: BTreeMap<String, u8>,
    waker: Waker,
    watch: ServiceWatch,
    battery: Option<Battery>,
    /// The watch on the power profiles. It begins only when a battery has been found, because it makes the
    /// system start the service that handles the profiles.
    profiles_watch: Option<ServiceWatch>,
    profiles: Profiles,
    /// How much the battery can hold, in percent of what it held when it was new.
    health_percent: Option<u8>,
    health_work: Work<Option<u8>>,
    has_warned: bool,
    sent_views: SentViews,
}

fn main() -> ExitCode {
    run::<Pill>()
}

impl Program for Pill {
    fn start(bar: &Bar, Start { instances, surroundings, waker, .. }: Start) -> io::Result<Self> {
        bar.send_hello(&["get"], Vec::new())?;
        Ok(Self {
            texts: load_texts(&surroundings),
            warn_levels: read_warn_levels(&instances),
            watch: watch_service(SERVICE, WATCHED_OBJECTS, &waker),
            battery: None,
            profiles_watch: None,
            profiles: Profiles::default(),
            health_percent: None,
            health_work: Work::new(waker.clone()),
            waker,
            has_warned: false,
            sent_views: SentViews::default(),
        })
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.warn_levels = read_warn_levels(&instances);
                self.sent_views.retain_instances(&instances);
            }
            ToPill::Surroundings { surroundings } => self.texts = load_texts(&surroundings),
            ToPill::Action { action, .. } if self.profiles.available.contains(&action) => {
                // The chip has already changed in the bar because of the click, so the card must be sent
                // again to show the real profile.
                self.sent_views.forget_part(Part::Peek);
                std::thread::spawn(move || {
                    if let Err(e) = bus::set_property(
                        PROFILES_SERVICE,
                        PROFILES_PATH,
                        PROFILES_SERVICE,
                        "ActiveProfile",
                        &*action,
                    ) {
                        eprintln!("{action}: {e}");
                    }
                });
            }
            ToPill::Call { request, command, .. } => {
                bar.reply(request, command == "get", self.status_text())?
            }
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        if let Some(objects) = self.watch.take_latest() {
            let battery = Battery::read(&objects);
            if battery.is_some() && self.battery.is_none() {
                self.health_work.start(read_health);
                self.profiles_watch
                    .get_or_insert_with(|| watch_service(PROFILES_SERVICE, WATCHED_PROFILES, &self.waker));
            }
            self.battery = battery;
        }
        if let Some(health) = self.health_work.take_result() {
            self.health_percent = health;
        }
        if let Some(objects) = self.profiles_watch.as_ref().and_then(ServiceWatch::take_latest) {
            self.profiles = Profiles::read(&objects);
        }
        self.warn_if_low();
        self.send_views(bar)
    }
}

fn watch_service(service: &'static str, watched_objects: WatchedObjects, waker: &Waker) -> ServiceWatch {
    let waker = waker.clone();
    ServiceWatch::start(service, watched_objects, move || waker.wake())
}

fn read_warn_levels(instances: &BTreeMap<String, Settings>) -> BTreeMap<String, u8> {
    let read_warn_level = |settings| number_setting(settings, "warnAt", 0..=100) as u8;
    instances.iter().map(|(name, settings)| (name.clone(), read_warn_level(settings))).collect()
}

/// Reads the health of the first battery that reports it. The combined battery doesn't report any.
fn read_health() -> Option<u8> {
    let devices = bus::call(SERVICE, MANAGER_PATH, SERVICE, "EnumerateDevices")
        .inspect_err(|e| eprintln!("the batteries: {e}"))
        .ok()?;
    let paths = devices.get(0)?.as_array()?.iter().filter_map(Json::as_str);
    let health = |path| {
        let properties = bus::object_properties(SERVICE, path, DEVICE_INTERFACE).ok()?;
        let health = number_property(&properties, "Capacity").round() as u8;
        (is_laptop_battery(&properties) && health > 0).then_some(health)
    };
    paths.into_iter().find_map(health)
}

/// Whether the device is a laptop's battery that is in place. A mouse's battery or a UPS doesn't count.
fn is_laptop_battery(properties: &Map<String, Json>) -> bool {
    let is_true = |key| properties.get(key) == Some(&Json::Bool(true));
    properties.get("Type").and_then(Json::as_u64) == Some(BATTERY_TYPE)
        && is_true("IsPresent")
        && is_true("PowerSupply")
}

fn number_property(properties: &Map<String, Json>, key: &str) -> f64 {
    properties.get(key).and_then(Json::as_f64).unwrap_or_default()
}

impl Battery {
    /// Returns None if the computer has no battery or UPower isn't running.
    fn read(objects: &Objects) -> Option<Self> {
        let object = |path: &str, interface: &str| objects.get(&(path.into(), interface.into()));
        let properties = object(ALL_BATTERIES_PATH, DEVICE_INTERFACE)
            .filter(|properties| is_laptop_battery(properties))?;
        let on_battery = object(MANAGER_PATH, SERVICE)?.get("OnBattery") == Some(&Json::Bool(true));
        let state = match properties.get("State").and_then(Json::as_u64) {
            Some(FULL_STATE) => ChargeState::Full,
            Some(CHARGING_STATE) => ChargeState::Charging,
            _ if on_battery => ChargeState::OnBattery,
            _ => ChargeState::Idle,
        };
        let seconds = match state {
            ChargeState::Charging => number_property(properties, "TimeToFull"),
            ChargeState::OnBattery => number_property(properties, "TimeToEmpty"),
            ChargeState::Full | ChargeState::Idle => 0.0,
        };
        Some(Self {
            percent: number_property(properties, "Percentage").round() as u8,
            state,
            minutes_left: (seconds > 0.0).then(|| ((seconds / 60.0).round() as u64).max(1)),
            power_tenth_watts: (number_property(properties, "EnergyRate").abs() * 10.0).round() as u64,
        })
    }

    fn is_low(&self, warn_level: u8) -> bool {
        self.state == ChargeState::OnBattery && warn_level > 0 && self.percent <= warn_level
    }

    fn icon_name(&self) -> String {
        let family = if self.state == ChargeState::Charging { "batteryCharging" } else { "battery" };
        format!("{family}.{}", self.percent)
    }
}

impl Profiles {
    fn read(objects: &Objects) -> Self {
        let Some(properties) = objects.values().next() else { return Self::default() };
        let profiles = properties.get("Profiles").and_then(Json::as_array).into_iter().flatten();
        let name = |profile: &Json| Some(profile.get("Profile")?.as_str()?.to_owned());
        Self {
            available: profiles.filter_map(name).collect(),
            active: properties.get("ActiveProfile").and_then(Json::as_str).unwrap_or_default().into(),
        }
    }
}

impl Pill {
    fn t(&self, key: &str) -> String {
        self.texts.t(key, &[])
    }

    fn count_text(&self, key: &str, count: f64) -> String {
        self.texts.t(key, &[("count", count.into())])
    }

    fn percent_text(&self, percent: u8) -> String {
        self.texts.t("percent", &[("n", f64::from(percent).into())])
    }

    fn state_text(&self, battery: &Battery) -> String {
        self.t(match battery.state {
            ChargeState::Full => "full",
            ChargeState::Charging => "charging",
            ChargeState::OnBattery => "on_battery",
            ChargeState::Idle => "plugged_in_not_charging",
        })
    }

    /// Returns the time that is left in whole words, such as "2 hours 15 minutes left".
    fn time_left_text(&self, battery: &Battery) -> Option<String> {
        let minutes_left = battery.minutes_left?;
        let unit_text = |key, count: u64| (count > 0).then(|| self.count_text(key, count as f64));
        let units: Vec<_> = [unit_text("hours", minutes_left / 60), unit_text("minutes", minutes_left % 60)]
            .into_iter()
            .flatten()
            .collect();
        let key = if battery.state == ChargeState::Charging { "full_in" } else { "left" };
        Some(self.texts.t(key, &[("span", units.join(" ").into())]))
    }

    /// The answer to the command `battery get`.
    fn status_text(&self) -> String {
        let Some(battery) = &self.battery else { return "no battery".into() };
        let parts = [
            Some(self.percent_text(battery.percent)),
            Some(self.state_text(battery)),
            self.time_left_text(battery),
        ];
        parts.into_iter().flatten().collect::<Vec<_>>().join(" · ")
    }

    /// Sends one notification each time the battery becomes low.
    fn warn_if_low(&mut self) {
        let low_battery = self
            .battery
            .as_ref()
            .filter(|battery| self.warn_levels.values().any(|warn_level| battery.is_low(*warn_level)));
        if let Some(battery) = low_battery.filter(|_| !self.has_warned) {
            let values = [("pct", self.percent_text(battery.percent).into())];
            let text = self.texts.t("left_plug_in_the_charger", &values);
            notification::show("battery-caution", true, &self.t("battery_low"), &text);
        }
        self.has_warned = low_battery.is_some();
    }

    fn send_views(&mut self, bar: &Bar) -> io::Result<()> {
        for (instance, warn_level) in &self.warn_levels {
            let place = Place::for_instance(instance.clone());
            let Some(battery) = &self.battery else {
                self.sent_views.hide(bar, &place)?;
                continue;
            };
            let is_low = battery.is_low(*warn_level);
            let views = [(Part::Tab, self.tab(battery, is_low)), (Part::Peek, self.card(battery, is_low))];
            self.sent_views.show(bar, &place, views)?;
        }
        Ok(())
    }

    fn tab(&self, battery: &Battery, is_low: bool) -> View {
        let percent = self.percent_text(battery.percent);
        let name = format!("{}, {percent}, {}", self.t("battery"), self.state_text(battery));
        let icon = glyph(&battery.icon_name(), TextSize::Body, icon_color(battery, is_low));
        view(line(1.0, vec![icon, text(percent, TextSize::Body, level_color(is_low))]), name, CardWidth::S)
    }

    fn card(&self, battery: &Battery, is_low: bool) -> View {
        let status_parts = [Some(capitalize(&self.state_text(battery))), self.time_left_text(battery)];
        let status = status_parts.into_iter().flatten().collect::<Vec<_>>().join(" · ");
        let level_texts = [
            bold_text(self.percent_text(battery.percent), TextSize::Title, level_color(is_low)),
            text(status, TextSize::Small, "textSoft"),
        ];
        let icon = glyph(&battery.icon_name(), TextSize::Display, icon_color(battery, is_low));
        let mut nodes = vec![line(3.0, vec![icon, column(0.0, level_texts.into())])];
        let power_text = (battery.power_tenth_watts > 0)
            .then(|| self.count_text("watts", battery.power_tenth_watts as f64 / 10.0));
        let health_text = self
            .health_percent
            .map(|health| self.texts.t("health", &[("value", self.percent_text(health).into())]));
        let details: Vec<_> = [power_text, health_text].into_iter().flatten().collect();
        if !details.is_empty() {
            nodes.push(small_wrapped_text(details.join(" · "), "textFaint"));
        }
        let profile_chip = |(name, key, icon): &(&str, &str, &str)| {
            let is_active = self.profiles.active == *name;
            let chip = Kind::Chip {
                plain: false,
                label: self.t(key),
                icon: (*icon).into(),
                on: is_active,
                action: (*name).into(),
            };
            Node::from(chip).id(*name)
        };
        let shown_profiles = KNOWN_PROFILES
            .iter()
            .filter(|(name, ..)| self.profiles.available.iter().any(|available_name| available_name == name));
        let chips: Vec<_> = shown_profiles.map(profile_chip).collect();
        if !chips.is_empty() {
            nodes.push(Kind::Heading { text: self.t("power_profile") }.into());
            nodes.push(line(1.5, chips));
        }
        view(column(1.5, nodes), self.t("battery"), CardWidth::S)
    }
}

fn icon_color(battery: &Battery, is_low: bool) -> &'static str {
    if battery.state == ChargeState::Charging { "green" } else { level_color(is_low) }
}

fn level_color(is_low: bool) -> &'static str {
    if is_low { "error" } else { "text" }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn read_battery(on_battery: bool, properties: Json) -> Option<Battery> {
        let object = |path: &str, interface: &str, properties: Json| {
            ((path.to_owned(), interface.to_owned()), properties.as_object().cloned().unwrap_or_default())
        };
        let mut all_properties = json!({ "Type": 2, "IsPresent": true, "PowerSupply": true, "Percentage": 49.6, "EnergyRate": 8.24,
            "TimeToEmpty": 8100, "TimeToFull": 20 });
        all_properties.as_object_mut()?.extend(properties.as_object()?.clone());
        Battery::read(&Objects::from([
            object(MANAGER_PATH, SERVICE, json!({ "OnBattery": on_battery })),
            object(ALL_BATTERIES_PATH, DEVICE_INTERFACE, all_properties),
        ]))
    }

    #[test]
    fn the_charge_state_is_read() {
        let battery = |percent, state, minutes_left| {
            Some(Battery { percent, state, minutes_left, power_tenth_watts: 82 })
        };
        assert_eq!(read_battery(true, json!({ "State": 2 })), battery(50, ChargeState::OnBattery, Some(135)));
        assert_eq!(read_battery(false, json!({ "State": 1 })), battery(50, ChargeState::Charging, Some(1)));
        assert_eq!(read_battery(false, json!({ "State": 5 })), battery(50, ChargeState::Idle, None));
        assert_eq!(
            read_battery(false, json!({ "State": 4, "Percentage": 100.0 })),
            battery(100, ChargeState::Full, None)
        );
        assert_eq!(read_battery(true, json!({ "Type": 3 })), None, "a UPS");
        assert_eq!(read_battery(false, json!({ "IsPresent": false })), None);
    }

    #[test]
    fn its_low_only_on_battery() {
        let is_low = |on_battery, state, warn_level| {
            read_battery(on_battery, json!({ "State": state, "Percentage": 10.0 }))
                .map(|battery| battery.is_low(warn_level))
        };
        assert_eq!((is_low(true, 2, 10), is_low(true, 2, 9)), (Some(true), Some(false)));
        assert_eq!((is_low(false, 1, 10), is_low(true, 2, 0)), (Some(false), Some(false)));
    }
}
