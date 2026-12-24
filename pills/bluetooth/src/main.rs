//! Shows Bluetooth: the paired devices and their batteries. The card connects and disconnects devices, and
//! turns Bluetooth on and off. Pairing is left to another program, which the card can start.

use ostrobar_bus::{self as bus, Objects, Wanted, Watch};
use ostrobar_pill::{
    Bar, Program, SentViews, Settings, Start, Texts, Work, keep_order, launch, load_texts, number_setting,
    parts::{self, button, capitalize, column, glyph, line, small_text, text},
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
const ADAPTER: &str = "org.bluez.Adapter1";
const DEVICE: &str = "org.bluez.Device1";
const BATTERY: &str = "org.bluez.Battery1";
const WANTED: Wanted = Wanted::All("/", &[ADAPTER, DEVICE, BATTERY]);

#[derive(Debug, PartialEq)]
struct Device {
    path: String,
    name: String,
    icon: &'static str,
    connected: bool,
    battery: Option<u8>,
    /// The device is no longer paired. It is still listed because it was there when the open card was opened.
    gone: bool,
}

#[derive(Debug, Default, PartialEq)]
struct Bluetooth {
    /// The D-Bus path of the Bluetooth adapter. None if the computer has none.
    adapter: Option<String>,
    on: bool,
    /// The connected devices come first, and then they are sorted by name. While a card is open, they keep
    /// the order they had when it opened.
    devices: Vec<Device>,
}

/// Finished work.
struct Done {
    /// The path of the device or adapter that it was for.
    path: String,
    /// The key of the text that says what went wrong, if something did.
    failed: Option<&'static str>,
}

struct Entry {
    manager: String,
    low: u8,
}

struct Pill {
    words: Texts,
    entries: BTreeMap<String, Entry>,
    watch: Watch,
    bluetooth: Bluetooth,
    /// The places where the pill's card is open.
    open: Vec<Place>,
    /// The paths of the devices that are being connected or disconnected.
    busy: BTreeSet<String>,
    work: Work<Done>,
    sent: SentViews,
}

fn main() -> ExitCode {
    run::<Pill>()
}

impl Program for Pill {
    fn start(bar: &Bar, Start { instances, surroundings, waker, .. }: Start) -> io::Result<Self> {
        bar.hello(&[], Vec::new())?;
        Ok(Self {
            words: load_texts(&surroundings),
            entries: entries(&instances),
            work: Work::new(waker.clone()),
            watch: Watch::start(SERVICE, WANTED, move || waker.wake()),
            bluetooth: Bluetooth::default(),
            open: Vec::new(),
            busy: BTreeSet::new(),
            sent: SentViews::default(),
        })
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.entries = entries(&instances);
                self.sent.retain_entries(&instances);
            }
            ToPill::Surroundings { surroundings } => self.words = load_texts(&surroundings),
            ToPill::Opened { place, .. } if !self.open.contains(&place) => self.open.push(place),
            ToPill::Closed { place, .. } => {
                self.open.retain(|one| *one != place);
                if self.open.is_empty() {
                    self.bluetooth.sort();
                }
            }
            ToPill::Action { place, action, .. } => self.act(bar, &place, &action)?,
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        if let Some(said) = self.watch.take() {
            let mut now = Bluetooth::read(&said);
            if !self.open.is_empty() {
                let before = std::mem::take(&mut self.bluetooth);
                self.announce(bar, &before, &now)?;
                now = now.on_open_card(before);
            }
            self.bluetooth = now;
        }
        while let Some(done) = self.work.take_result() {
            self.busy.remove(&done.path);
            self.say_failed(bar, &done)?;
        }
        for (instance, entry) in &self.entries {
            let views = [(Part::Tab, self.tab(entry)), (Part::Peek, self.card(entry))];
            self.sent.show(bar, &Place::of(instance.clone()), views)?;
        }
        Ok(())
    }
}

fn entries(instances: &BTreeMap<String, Settings>) -> BTreeMap<String, Entry> {
    let entry = |settings| Entry {
        manager: text_setting(settings, "manager").trim().into(),
        low: number_setting(settings, "low", 0..=100) as u8,
    };
    instances.iter().map(|(name, settings)| (name.clone(), entry(settings))).collect()
}

impl Bluetooth {
    fn read(said: &Objects) -> Self {
        let all = |interface| said.iter().filter(move |((_, its), _)| its == interface);
        let is = |its: &Map<String, Json>, key| its.get(key) == Some(&Json::Bool(true));
        let adapter = all(ADAPTER).next();
        let device = |((path, _), its): (&(String, String), &Map<String, Json>)| {
            let connected = is(its, "Connected");
            let word = |key| its.get(key).and_then(Json::as_str).unwrap_or_default().to_owned();
            let battery = said.get(&(path.clone(), BATTERY.into())).filter(|_| connected);
            (connected || is(its, "Paired") || is(its, "Bonded")).then(|| Device {
                path: path.clone(),
                name: word("Alias"),
                icon: icon(&word("Icon")),
                connected,
                battery: battery.and_then(|its| its.get("Percentage")?.as_u64()?.try_into().ok()),
                gone: false,
            })
        };
        let mut new = Self {
            adapter: adapter.map(|((path, _), _)| path.clone()),
            on: adapter.is_some_and(|(_, its)| is(its, "Powered")),
            devices: all(DEVICE).filter_map(device).collect(),
        };
        new.sort();
        new
    }

    fn sort(&mut self) {
        self.devices.retain(|one| !one.gone);
        self.devices.sort_by_key(|one| (!one.connected, one.name.to_lowercase()));
    }

    /// Returns the new state for a card that is already open. The devices from `before` stay where they are,
    /// those that are gone are marked, and new ones come last.
    fn on_open_card(mut self, before: Self) -> Self {
        let gone = |one: &mut Device| (one.connected, one.battery, one.gone) = (false, None, true);
        self.devices = keep_order(before.devices, self.devices, |one| one.path.clone(), gone);
        self
    }
}

/// Turns BlueZ's name for a kind of device into the name of an icon in the theme.
fn icon(kind: &str) -> &'static str {
    let has = |words: &[&str]| words.iter().any(|word| kind.contains(word));
    match () {
        () if has(&["headset"]) => "headset",
        () if has(&["headphone", "audio"]) => "headphones",
        () if has(&["gaming", "joystick"]) => "gamepad",
        () if has(&["keyboard"]) => "keyboard",
        () if has(&["mouse"]) => "mouse",
        () if has(&["phone"]) => "phone",
        () => "bluetooth",
    }
}

impl Pill {
    fn act(&mut self, bar: &Bar, place: &Place, action: &str) -> io::Result<()> {
        match action {
            "power" => {
                let Some(adapter) = self.bluetooth.adapter.clone() else { return Ok(()) };
                let on = !self.bluetooth.on;
                self.work.start(move || {
                    tell(&adapter, bus::set(SERVICE, &adapter, ADAPTER, "Powered", on));
                    Done { path: adapter, failed: None }
                });
            }
            "manager" => {
                if let Some(entry) = self.entries.get(&place.instance) {
                    launch(&entry.manager.split_whitespace().collect::<Vec<_>>());
                    bar.close_for_window(place)?;
                }
            }
            _ => {
                let path = action.strip_prefix("device:").unwrap_or_default();
                let Some(device) = self.bluetooth.devices.iter().find(|one| one.path == path) else {
                    return Ok(());
                };
                let (method, wrong) = if device.connected {
                    ("Disconnect", "couldn_t_disconnect")
                } else {
                    ("Connect", "couldn_t_connect")
                };
                if self.busy.insert(path.into()) {
                    let path = path.to_owned();
                    self.work.start(move || {
                        let is_done = tell(&path, bus::call(SERVICE, &path, DEVICE, method));
                        Done { path, failed: (!is_done).then_some(wrong) }
                    });
                }
            }
        }
        // The chip has already changed in the bar because of the click, so the card must be sent again to
        // show the real state.
        self.sent.forget(Part::Peek);
        Ok(())
    }

    /// Tells screen readers about devices that are new on an open card. New devices are added last, away from
    /// the keyboard focus, so they would otherwise go unnoticed.
    fn announce(&self, bar: &Bar, before: &Bluetooth, now: &Bluetooth) -> io::Result<()> {
        let new = |one: &&Device| !before.devices.iter().any(|was| was.path == one.path);
        for one in now.devices.iter().filter(new) {
            self.say(bar, "new", one)?;
        }
        Ok(())
    }

    /// Tells screen readers that a device wasn't connected or disconnected. On the card, the device only goes
    /// back to what it was.
    fn say_failed(&self, bar: &Bar, done: &Done) -> io::Result<()> {
        let device = self.bluetooth.devices.iter().find(|one| one.path == done.path);
        done.failed.zip(device).map_or(Ok(()), |(key, device)| self.say(bar, key, device))
    }

    /// Has screen readers say a text about a device, where the card is open.
    fn say(&self, bar: &Bar, key: &str, device: &Device) -> io::Result<()> {
        let text = self.words.t(key, &[("name", device.name.as_str().into())]);
        let say = |place: &Place| FromPill::Announce { place: place.clone(), text: text.clone() };
        self.open.iter().try_for_each(|place| bar.send(&say(place)))
    }

    fn percent(&self, battery: u8) -> String {
        self.words.t("percent", &[("n", f64::from(battery).into())])
    }

    fn tab(&self, entry: &Entry) -> View {
        let connected: Vec<_> = self.bluetooth.devices.iter().filter(|one| one.connected).collect();
        let (icon, color) = match () {
            () if !self.bluetooth.on => ("bluetoothOff", "textFaint"),
            () if connected.is_empty() => ("bluetooth", "text"),
            () => ("bluetoothConnected", "blue"),
        };
        let mut parts = vec![glyph(icon, TextSize::Body, color)];
        if let Some(battery) = connected.iter().find_map(|one| one.battery) {
            let color = if battery <= entry.low { "error" } else { "text" };
            parts.push(text(self.percent(battery), TextSize::Body, color));
        }
        let state = if connected.is_empty() {
            self.words.t(if self.bluetooth.on { "on" } else { "off" }, &[])
        } else {
            connected.iter().map(|one| one.name.as_str()).collect::<Vec<_>>().join(", ")
        };
        parts::view(line(1.5, parts), format!("{}, {state}", self.words.t("bluetooth", &[])), CardWidth::S)
    }

    fn card(&self, entry: &Entry) -> View {
        let name = self.words.t("bluetooth", &[]);
        let mut top = Vec::new();
        if self.bluetooth.adapter.is_some() {
            let on = self.bluetooth.on;
            let label = capitalize(&self.words.t(if on { "on" } else { "off" }, &[]));
            let chip = Kind::Chip { plain: false, label, icon: String::new(), on, action: "power".into() };
            top.push(Node::from(chip).id("power").spoken(name.clone()));
        }
        if !entry.manager.is_empty() {
            let settings = button("", "settings", "manager").spoken(self.words.t("bluetooth_settings", &[]));
            top.push(settings.id("manager"));
        }
        let mut all = vec![line(1.5, top)];
        if self.bluetooth.devices.is_empty() {
            let key = if self.bluetooth.on { "no_paired_devices_pair_one_in" } else { "bluetooth_is_off" };
            all.push(small_text(self.words.t(key, &[]), "textFaint"));
        }
        let devices = self.bluetooth.devices.iter().map(|one| self.device(entry, one)).collect();
        all.push(column(2.0, devices));
        parts::view(column(2.0, all), name, CardWidth::S)
    }

    fn device(&self, entry: &Entry, one: &Device) -> Node {
        let busy = self.busy.contains(&one.path);
        let state = match (busy, one.connected) {
            (true, true) => "disconnecting",
            (true, false) => "connecting",
            (false, true) => "connected",
            (false, false) => "not_connected",
        };
        let color = if one.connected { "accent" } else { "textFaint" };
        let state = self.words.t(state, &[]);
        let mut said = format!("{}, {state}", one.name);
        let mut under = vec![text(state, TextSize::Tiny, color)];
        if let Some(battery) = one.battery {
            let color = if battery <= entry.low { "error" } else { "textSoft" };
            under.push(glyph(&format!("battery.{battery}"), TextSize::Small, color));
            under.push(text(self.percent(battery), TextSize::Tiny, color));
            said = format!("{said}, {}", self.percent(battery));
        }
        let name = [
            text(
                one.name.clone(),
                TextSize::Medium,
                match () {
                    () if one.connected => "text",
                    () if one.gone => "textFaint",
                    () => "textSoft",
                },
            ),
            line(1.5, under),
        ];
        let icon = glyph(one.icon, TextSize::Title, if one.connected { "blue" } else { "textFaint" });
        let mut parts = vec![icon, column(0.5, name.into()).spoken(said).grow()];
        if self.bluetooth.on && !one.gone {
            let does = self.words.t(if one.connected { "disconnect" } else { "connect" }, &[]);
            let spoken = format!("{does}: {}", one.name);
            let label = if busy { "…".into() } else { does };
            let action = format!("device:{}", one.path);
            parts.push(button(label, "", &action).id(action.clone()).spoken(spoken));
        }
        line(3.0, parts).id(one.path.clone())
    }
}

/// Writes in the log what went wrong, if something did. Returns whether it was done.
fn tell<T>(what: &str, done: Result<T, String>) -> bool {
    done.inspect_err(|e| eprintln!("{what}: {e}")).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn what_there_is() {
        let one = |path: &str, interface: &str, its: Json| {
            ((path.to_owned(), interface.to_owned()), its.as_object().cloned().unwrap_or_default())
        };
        let device = |name: &str, paired: bool, connected: bool| json!({ "Alias": name, "Paired": paired, "Connected": connected, "Icon": "audio-headset" });
        let said = Objects::from([
            one("/a", ADAPTER, json!({ "Powered": true })),
            one("/a/1", DEVICE, device("alpha", true, false)),
            one("/a/1", BATTERY, json!({ "Percentage": 3 })),
            one("/a/2", DEVICE, device("Zeta", false, true)),
            one("/a/2", BATTERY, json!({ "Percentage": 70 })),
            one("/a/3", DEVICE, device("stranger", false, false)),
        ]);
        let now = Bluetooth::read(&said);
        assert_eq!((now.adapter.as_deref(), now.on), (Some("/a"), true));
        let devices: Vec<_> =
            now.devices.iter().map(|one| (one.name.as_str(), one.icon, one.battery)).collect();
        assert_eq!(devices, [("Zeta", "headset", Some(70)), ("alpha", "headset", None)]);
        let mut before = Bluetooth::read(&said);
        before.devices.reverse();
        before.devices[1].path = "/a/9".into();
        let mut open = now.on_open_card(before);
        let devices: Vec<_> =
            open.devices.iter().map(|one| (one.path.as_str(), one.connected, one.gone)).collect();
        assert_eq!(devices, [("/a/1", false, false), ("/a/9", false, true), ("/a/2", true, false)]);
        open.sort();
        assert_eq!(open.devices.iter().map(|one| one.path.as_str()).collect::<Vec<_>>(), ["/a/2", "/a/1"]);
        assert_eq!(Bluetooth::read(&Objects::new()), Bluetooth::default());
    }
}
