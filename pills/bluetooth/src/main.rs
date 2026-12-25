//! Shows Bluetooth: the paired devices and their batteries. The card connects and disconnects devices, and
//! turns Bluetooth on and off. Pairing is left to another program, which the card can start.

use ostrobar_bus::{self as bus, Objects, ServiceWatch, WatchedObjects};
use ostrobar_pill::{
    Bar, Program, SentViews, Settings, Start, Texts, Work, keep_order, launch, load_texts, number_setting,
    parts::{self, button, capitalize, column, glyph, line, small_wrapped_text, text},
    run, text_setting,
};
use ostrobar_protocol::{
    look::{CardWidth, TextSize},
    message::{FromPill, Place, ToPill},
    node::{Kind, Node},
    view::{Part, View},
};
use serde_json::{Map, Value as Json};
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    process::ExitCode,
};

const SERVICE: &str = "org.bluez";
const ADAPTER_INTERFACE: &str = "org.bluez.Adapter1";
const DEVICE_INTERFACE: &str = "org.bluez.Device1";
const BATTERY_INTERFACE: &str = "org.bluez.Battery1";
const WATCHED_OBJECTS: WatchedObjects =
    WatchedObjects::Managed("/", &[ADAPTER_INTERFACE, DEVICE_INTERFACE, BATTERY_INTERFACE]);

#[derive(Debug, PartialEq)]
struct Device {
    path: String,
    name: String,
    icon: &'static str,
    is_connected: bool,
    battery: Option<u8>,
    /// The device is no longer paired. It is still listed because it was there when the open card was opened.
    is_gone: bool,
}

#[derive(Debug, Default, PartialEq)]
struct Bluetooth {
    /// The D-Bus path of the Bluetooth adapter. None if the computer has none.
    adapter_path: Option<String>,
    is_on: bool,
    /// The connected devices come first, and then they are sorted by name. While a card is open, they keep
    /// the order they had when it opened.
    devices: Vec<Device>,
}

/// Finished work.
struct WorkResult {
    /// The path of the device or adapter that it was for.
    path: String,
    /// The key of the text that says what went wrong, if something did.
    failure_key: Option<&'static str>,
}

struct InstanceSettings {
    manager_command: String,
    low_percent: u8,
}

struct Pill {
    texts: Texts,
    settings: BTreeMap<String, InstanceSettings>,
    watch: ServiceWatch,
    bluetooth: Bluetooth,
    /// The places where the pill's card is open.
    open_places: Vec<Place>,
    /// The paths of the devices that are being connected or disconnected.
    busy_devices: BTreeSet<String>,
    work: Work<WorkResult>,
    sent_views: SentViews,
}

fn main() -> ExitCode {
    run::<Pill>()
}

impl Program for Pill {
    fn start(bar: &Bar, Start { instances, surroundings, waker, .. }: Start) -> io::Result<Self> {
        bar.send_hello(&[], Vec::new())?;
        Ok(Self {
            texts: load_texts(&surroundings),
            settings: read_settings(&instances),
            work: Work::new(waker.clone()),
            watch: ServiceWatch::start(SERVICE, WATCHED_OBJECTS, move || waker.wake()),
            bluetooth: Bluetooth::default(),
            open_places: Vec::new(),
            busy_devices: BTreeSet::new(),
            sent_views: SentViews::default(),
        })
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.settings = read_settings(&instances);
                self.sent_views.retain_instances(&instances);
            }
            ToPill::Surroundings { surroundings } => self.texts = load_texts(&surroundings),
            ToPill::Opened { place, .. } if !self.open_places.contains(&place) => {
                self.open_places.push(place)
            }
            ToPill::Closed { place, .. } => {
                self.open_places.retain(|open_place| *open_place != place);
                if self.open_places.is_empty() {
                    self.bluetooth.sort_devices();
                }
            }
            ToPill::Action { place, action, .. } => self.handle_action(bar, &place, &action)?,
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        if let Some(objects) = self.watch.take_latest() {
            let mut new_state = Bluetooth::read(&objects);
            if !self.open_places.is_empty() {
                let old_state = std::mem::take(&mut self.bluetooth);
                self.announce_new_devices(bar, &old_state, &new_state)?;
                new_state = new_state.keep_device_order(old_state);
            }
            self.bluetooth = new_state;
        }
        while let Some(result) = self.work.take_result() {
            self.busy_devices.remove(&result.path);
            self.announce_failure(bar, &result)?;
        }
        for (instance, settings) in &self.settings {
            let views = [(Part::Tab, self.tab(settings)), (Part::Peek, self.card(settings))];
            self.sent_views.show(bar, &Place::for_instance(instance.clone()), views)?;
        }
        Ok(())
    }
}

fn read_settings(instances: &BTreeMap<String, Settings>) -> BTreeMap<String, InstanceSettings> {
    let read_instance = |settings| InstanceSettings {
        manager_command: text_setting(settings, "manager").trim().into(),
        low_percent: number_setting(settings, "lowBattery", 0..=100) as u8,
    };
    instances.iter().map(|(name, settings)| (name.clone(), read_instance(settings))).collect()
}

impl Bluetooth {
    fn read(objects: &Objects) -> Self {
        let with_interface = |interface| {
            objects.iter().filter(move |((_, object_interface), _)| object_interface == interface)
        };
        let is_true = |properties: &Map<String, Json>, key| properties.get(key) == Some(&Json::Bool(true));
        let adapter = with_interface(ADAPTER_INTERFACE).next();
        let read_device = |((path, _), properties): (&(String, String), &Map<String, Json>)| {
            let is_connected = is_true(properties, "Connected");
            let read_text = |key| properties.get(key).and_then(Json::as_str).unwrap_or_default().to_owned();
            let battery = objects.get(&(path.clone(), BATTERY_INTERFACE.into())).filter(|_| is_connected);
            (is_connected || is_true(properties, "Paired") || is_true(properties, "Bonded")).then(|| Device {
                path: path.clone(),
                name: read_text("Alias"),
                icon: icon_name(&read_text("Icon")),
                is_connected,
                battery: battery.and_then(|battery_properties| {
                    battery_properties.get("Percentage")?.as_u64()?.try_into().ok()
                }),
                is_gone: false,
            })
        };
        let mut bluetooth = Self {
            adapter_path: adapter.map(|((path, _), _)| path.clone()),
            is_on: adapter.is_some_and(|(_, adapter_properties)| is_true(adapter_properties, "Powered")),
            devices: with_interface(DEVICE_INTERFACE).filter_map(read_device).collect(),
        };
        bluetooth.sort_devices();
        bluetooth
    }

    fn sort_devices(&mut self) {
        self.devices.retain(|device| !device.is_gone);
        self.devices.sort_by_key(|device| (!device.is_connected, device.name.to_lowercase()));
    }

    /// Returns the new state for a card that is already open. The devices from `old_state` stay where they are,
    /// those that are gone are marked, and new ones come last.
    fn keep_device_order(mut self, old_state: Self) -> Self {
        let mark_gone =
            |device: &mut Device| (device.is_connected, device.battery, device.is_gone) = (false, None, true);
        self.devices = keep_order(old_state.devices, self.devices, |device| device.path.clone(), mark_gone);
        self
    }
}

/// Turns BlueZ's name for a kind of device into the name of an icon in the theme.
fn icon_name(kind: &str) -> &'static str {
    let contains_any = |words: &[&str]| words.iter().any(|word| kind.contains(word));
    match () {
        () if contains_any(&["headset"]) => "headset",
        () if contains_any(&["headphone", "audio"]) => "headphones",
        () if contains_any(&["gaming", "joystick"]) => "gamepad",
        () if contains_any(&["keyboard"]) => "keyboard",
        () if contains_any(&["mouse"]) => "mouse",
        () if contains_any(&["phone"]) => "phone",
        () => "bluetooth",
    }
}

impl Pill {
    fn handle_action(&mut self, bar: &Bar, place: &Place, action: &str) -> io::Result<()> {
        match action {
            "power" => {
                let Some(adapter) = self.bluetooth.adapter_path.clone() else { return Ok(()) };
                let turns_on = !self.bluetooth.is_on;
                self.work.start(move || {
                    log_error(
                        &adapter,
                        bus::set_property(SERVICE, &adapter, ADAPTER_INTERFACE, "Powered", turns_on),
                    );
                    WorkResult { path: adapter, failure_key: None }
                });
            }
            "manager" => {
                if let Some(settings) = self.settings.get(&place.instance) {
                    launch(&settings.manager_command.split_whitespace().collect::<Vec<_>>());
                    bar.close_card_for_window(place)?;
                }
            }
            _ => {
                let path = action.strip_prefix("device:").unwrap_or_default();
                let Some(device) = self.bluetooth.devices.iter().find(|device| device.path == path) else {
                    return Ok(());
                };
                let (method, failure_key) = if device.is_connected {
                    ("Disconnect", "couldn_t_disconnect")
                } else {
                    ("Connect", "couldn_t_connect")
                };
                if self.busy_devices.insert(path.into()) {
                    let path = path.to_owned();
                    self.work.start(move || {
                        let is_done = log_error(&path, bus::call(SERVICE, &path, DEVICE_INTERFACE, method));
                        WorkResult { path, failure_key: (!is_done).then_some(failure_key) }
                    });
                }
            }
        }
        // The chip has already changed in the bar because of the click, so the card must be sent again to
        // show the real state.
        self.sent_views.forget_part(Part::Peek);
        Ok(())
    }

    /// Tells screen readers about devices that are new on an open card. New devices are added last, away from
    /// the keyboard focus, so they would otherwise go unnoticed.
    fn announce_new_devices(
        &self,
        bar: &Bar,
        old_state: &Bluetooth,
        new_state: &Bluetooth,
    ) -> io::Result<()> {
        let is_new =
            |device: &&Device| !old_state.devices.iter().any(|old_device| old_device.path == device.path);
        for device in new_state.devices.iter().filter(is_new) {
            self.announce_device(bar, "new", device)?;
        }
        Ok(())
    }

    /// Tells screen readers that a device wasn't connected or disconnected. On the card, the device only goes
    /// back to what it was.
    fn announce_failure(&self, bar: &Bar, result: &WorkResult) -> io::Result<()> {
        let device = self.bluetooth.devices.iter().find(|device| device.path == result.path);
        result.failure_key.zip(device).map_or(Ok(()), |(key, device)| self.announce_device(bar, key, device))
    }

    /// Has screen readers say a text about a device, where the card is open.
    fn announce_device(&self, bar: &Bar, key: &str, device: &Device) -> io::Result<()> {
        let text = self.texts.t(key, &[("name", device.name.as_str().into())]);
        let announcement = |place: &Place| FromPill::Announce { place: place.clone(), text: text.clone() };
        self.open_places.iter().try_for_each(|place| bar.send(&announcement(place)))
    }

    fn percent_text(&self, battery: u8) -> String {
        self.texts.t("percent", &[("n", f64::from(battery).into())])
    }

    fn tab(&self, settings: &InstanceSettings) -> View {
        let connected: Vec<_> = self.bluetooth.devices.iter().filter(|device| device.is_connected).collect();
        let (icon, color) = match () {
            () if !self.bluetooth.is_on => ("bluetoothOff", "textFaint"),
            () if connected.is_empty() => ("bluetooth", "text"),
            () => ("bluetoothConnected", "blue"),
        };
        let mut parts = vec![glyph(icon, TextSize::Body, color)];
        if let Some(battery) = connected.iter().find_map(|device| device.battery) {
            let color = if battery <= settings.low_percent { "error" } else { "text" };
            parts.push(text(self.percent_text(battery), TextSize::Body, color));
        }
        let state = if connected.is_empty() {
            self.texts.t(if self.bluetooth.is_on { "on" } else { "off" }, &[])
        } else {
            connected.iter().map(|device| device.name.as_str()).collect::<Vec<_>>().join(", ")
        };
        parts::view(line(1.5, parts), format!("{}, {state}", self.texts.t("bluetooth", &[])), CardWidth::S)
    }

    fn card(&self, settings: &InstanceSettings) -> View {
        let name = self.texts.t("bluetooth", &[]);
        let mut controls = Vec::new();
        if self.bluetooth.adapter_path.is_some() {
            let is_on = self.bluetooth.is_on;
            let label = capitalize(&self.texts.t(if is_on { "on" } else { "off" }, &[]));
            let chip =
                Kind::Chip { plain: false, label, icon: String::new(), on: is_on, action: "power".into() };
            controls.push(Node::from(chip).id("power").spoken(name.clone()));
        }
        if !settings.manager_command.is_empty() {
            let settings = button("", "settings", "manager").spoken(self.texts.t("bluetooth_settings", &[]));
            controls.push(settings.id("manager"));
        }
        let mut nodes = vec![line(1.5, controls)];
        if self.bluetooth.devices.is_empty() {
            let key = if self.bluetooth.is_on { "no_paired_devices_pair_one_in" } else { "bluetooth_is_off" };
            nodes.push(small_wrapped_text(self.texts.t(key, &[]), "textFaint"));
        }
        let devices = self.bluetooth.devices.iter().map(|device| self.device_row(settings, device)).collect();
        nodes.push(column(2.0, devices));
        parts::view(column(2.0, nodes), name, CardWidth::S)
    }

    fn device_row(&self, settings: &InstanceSettings, device: &Device) -> Node {
        let is_busy = self.busy_devices.contains(&device.path);
        let state_key = match (is_busy, device.is_connected) {
            (true, true) => "disconnecting",
            (true, false) => "connecting",
            (false, true) => "connected",
            (false, false) => "not_connected",
        };
        let color = if device.is_connected { "accent" } else { "textFaint" };
        let state_text = self.texts.t(state_key, &[]);
        let mut spoken = format!("{}, {state_text}", device.name);
        let mut details = vec![text(state_text, TextSize::Tiny, color)];
        if let Some(battery) = device.battery {
            let color = if battery <= settings.low_percent { "error" } else { "textSoft" };
            details.push(glyph(&format!("battery.{battery}"), TextSize::Small, color));
            details.push(text(self.percent_text(battery), TextSize::Tiny, color));
            spoken = format!("{spoken}, {}", self.percent_text(battery));
        }
        let name_column = [
            text(
                device.name.clone(),
                TextSize::Medium,
                match () {
                    () if device.is_connected => "text",
                    () if device.is_gone => "textFaint",
                    () => "textSoft",
                },
            ),
            line(1.5, details),
        ];
        let icon =
            glyph(device.icon, TextSize::Title, if device.is_connected { "blue" } else { "textFaint" });
        let mut parts = vec![icon, column(0.5, name_column.into()).spoken(spoken).grow()];
        if self.bluetooth.is_on && !device.is_gone {
            let action_text = self.texts.t(if device.is_connected { "disconnect" } else { "connect" }, &[]);
            let spoken = format!("{action_text}: {}", device.name);
            let label = if is_busy { "…".into() } else { action_text };
            let action = format!("device:{}", device.path);
            parts.push(button(label, "", &action).id(action.clone()).spoken(spoken));
        }
        line(3.0, parts).id(device.path.clone())
    }
}

/// Writes in the log what went wrong, if something did. Returns whether it was done.
fn log_error<T>(subject: &str, result: Result<T, String>) -> bool {
    result.inspect_err(|e| eprintln!("{subject}: {e}")).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn devices_are_read_and_keep_their_order() {
        let object = |path: &str, interface: &str, properties: Json| {
            ((path.to_owned(), interface.to_owned()), properties.as_object().cloned().unwrap_or_default())
        };
        let device_properties = |name: &str, paired: bool, connected: bool| json!({ "Alias": name, "Paired": paired, "Connected": connected, "Icon": "audio-headset" });
        let objects = Objects::from([
            object("/a", ADAPTER_INTERFACE, json!({ "Powered": true })),
            object("/a/1", DEVICE_INTERFACE, device_properties("alpha", true, false)),
            object("/a/1", BATTERY_INTERFACE, json!({ "Percentage": 3 })),
            object("/a/2", DEVICE_INTERFACE, device_properties("Zeta", false, true)),
            object("/a/2", BATTERY_INTERFACE, json!({ "Percentage": 70 })),
            object("/a/3", DEVICE_INTERFACE, device_properties("stranger", false, false)),
        ]);
        let bluetooth = Bluetooth::read(&objects);
        assert_eq!((bluetooth.adapter_path.as_deref(), bluetooth.is_on), (Some("/a"), true));
        let devices: Vec<_> = bluetooth
            .devices
            .iter()
            .map(|device| (device.name.as_str(), device.icon, device.battery))
            .collect();
        assert_eq!(devices, [("Zeta", "headset", Some(70)), ("alpha", "headset", None)]);
        let mut old_state = Bluetooth::read(&objects);
        old_state.devices.reverse();
        old_state.devices[1].path = "/a/9".into();
        let mut updated = bluetooth.keep_device_order(old_state);
        let devices: Vec<_> = updated
            .devices
            .iter()
            .map(|device| (device.path.as_str(), device.is_connected, device.is_gone))
            .collect();
        assert_eq!(devices, [("/a/1", false, false), ("/a/9", false, true), ("/a/2", true, false)]);
        updated.sort_devices();
        assert_eq!(
            updated.devices.iter().map(|device| device.path.as_str()).collect::<Vec<_>>(),
            ["/a/2", "/a/1"]
        );
        assert_eq!(Bluetooth::read(&Objects::new()), Bluetooth::default());
    }
}
