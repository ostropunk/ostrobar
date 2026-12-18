//! Bluetooth: the paired devices with their battery, connected and disconnected from the card; on and off. Pairing is another
//! program's, which the card starts.

use ostrobar_bus::{self as bus, Objects, Wanted, Watch};
use ostrobar_pill::{
    Bar, Next, Settings, Waker, Words, Work, launch, number,
    parts::{button, column, glyph, line, small, text},
    steady, words,
};
use ostrobar_protocol::{
    look::{CardWidth, TextSize},
    message::{FromPill, Place, Surroundings, ToPill},
    node::{Kind, Node},
    view::{Part, Style, View},
};
use serde_json::{Map, Value as Json};
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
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
    /// Not paired any more, on a card that's open since it was.
    gone: bool,
}

#[derive(Debug, Default, PartialEq)]
struct Bluetooth {
    /// The adapter, when there is one.
    adapter: Option<String>,
    on: bool,
    /// Connected ones first, then by name; while a card is open, in the order it opened with.
    devices: Vec<Device>,
}

struct Entry {
    manager: String,
    low: u8,
}

struct Pill {
    surroundings: Surroundings,
    words: Words,
    entries: BTreeMap<String, Entry>,
    bluetooth: Bluetooth,
    /// Where its card is open.
    open: Vec<Place>,
    /// Being connected or disconnected.
    busy: BTreeSet<String>,
    /// Each tells which device it was for.
    work: Work<String>,
}

fn main() -> io::Result<()> {
    let mut bar = Bar::connect();
    let waker = bar.waker()?;
    let mut pill = Pill::new(waker.clone());
    let watch = Watch::start(SERVICE, WANTED, move || waker.wake());
    loop {
        match bar.next_by(None)? {
            Next::End => return Ok(()),
            Next::Time => {
                if let Some(said) = watch.take() {
                    let mut now = Bluetooth::read(&said);
                    if !pill.open.is_empty() {
                        let before = std::mem::take(&mut pill.bluetooth);
                        pill.announce(&bar, &before, &now)?;
                        now = now.on_open_card(before);
                    }
                    pill.bluetooth = now;
                }
                while let Some(done) = pill.work.take() {
                    pill.busy.remove(&done);
                }
                pill.show(&bar)?;
            }
            Next::Message(message) => match *message {
                ToPill::Hello { instances, surroundings, .. } => {
                    bar.hello(&[], Vec::new())?;
                    pill.words = words(&surroundings);
                    pill.surroundings = surroundings;
                    pill.set(&instances);
                    pill.show(&bar)?;
                }
                ToPill::Settings { instances } => {
                    pill.set(&instances);
                    pill.show(&bar)?;
                }
                ToPill::Surroundings { surroundings } if surroundings != pill.surroundings => {
                    pill.words = words(&surroundings);
                    pill.surroundings = surroundings;
                    pill.show(&bar)?;
                }
                ToPill::Opened { place, .. } if !pill.open.contains(&place) => pill.open.push(place),
                ToPill::Closed { place, .. } => {
                    pill.open.retain(|one| *one != place);
                    if pill.open.is_empty() {
                        pill.bluetooth.sort();
                        pill.show(&bar)?;
                    }
                }
                ToPill::Action { place, action, .. } => pill.act(&bar, place, &action)?,
                _ => {}
            },
        }
    }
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

    /// As it is now, on a card that's open since before.
    fn on_open_card(mut self, before: Self) -> Self {
        let gone = |one: &mut Device| (one.connected, one.battery, one.gone) = (false, None, true);
        self.devices = steady(before.devices, self.devices, |one| one.path.clone(), gone);
        self
    }
}

/// BlueZ's name for what it is → the theme's.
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
    fn new(waker: Waker) -> Self {
        let surroundings = Surroundings::default();
        Self {
            words: words(&surroundings),
            surroundings,
            entries: BTreeMap::new(),
            bluetooth: Bluetooth::default(),
            open: Vec::new(),
            busy: BTreeSet::new(),
            work: Work::new(waker),
        }
    }

    fn set(&mut self, instances: &BTreeMap<String, Settings>) {
        let entry = |settings: &Settings| Entry {
            manager: settings.get("manager").and_then(Json::as_str).unwrap_or_default().trim().into(),
            low: number(settings, "low", 0..=100) as u8,
        };
        self.entries = instances.iter().map(|(name, settings)| (name.clone(), entry(settings))).collect();
    }

    fn act(&mut self, bar: &Bar, place: Place, action: &str) -> io::Result<()> {
        match action {
            "power" => {
                let Some(adapter) = self.bluetooth.adapter.clone() else { return Ok(()) };
                let on = !self.bluetooth.on;
                self.work.start(move || {
                    tell(&adapter, bus::set(SERVICE, &adapter, ADAPTER, "Powered", on));
                    adapter
                });
            }
            "manager" => {
                if let Some(entry) = self.entries.get(&place.instance) {
                    launch(&entry.manager.split_whitespace().collect::<Vec<_>>());
                    bar.send(&FromPill::Close { place })?;
                }
            }
            _ => {
                let path = action.strip_prefix("device:").unwrap_or_default();
                let Some(device) = self.bluetooth.devices.iter().find(|one| one.path == path) else {
                    return Ok(());
                };
                let method = if device.connected { "Disconnect" } else { "Connect" };
                if self.busy.insert(path.into()) {
                    let path = path.to_owned();
                    self.work.start(move || {
                        tell(&path, bus::call(SERVICE, &path, DEVICE, method));
                        path
                    });
                }
            }
        }
        // (what can't be clicked twice, and a chip that the click has turned)
        self.show(bar)
    }

    fn show(&self, bar: &Bar) -> io::Result<()> {
        for (instance, entry) in &self.entries {
            for (part, view) in [(Part::Tab, self.tab(entry)), (Part::Peek, self.card(entry))] {
                bar.send(&FromPill::Show { place: Place::of(instance.clone()), part, view })?;
            }
        }
        Ok(())
    }

    /// The devices that are new on an open card: they come last, where the keyboard isn't.
    fn announce(&self, bar: &Bar, before: &Bluetooth, now: &Bluetooth) -> io::Result<()> {
        let new = |one: &&Device| !before.devices.iter().any(|was| was.path == one.path);
        for one in now.devices.iter().filter(new) {
            let text = self.words.t("new", &[("name", one.name.as_str().into())]);
            for place in &self.open {
                bar.send(&FromPill::Announce { place: place.clone(), text: text.clone() })?;
            }
        }
        Ok(())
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
        view(line(1.5, parts), format!("{}, {state}", self.words.t("bluetooth", &[])))
    }

    fn card(&self, entry: &Entry) -> View {
        let name = self.words.t("bluetooth", &[]);
        let mut top = Vec::new();
        if self.bluetooth.adapter.is_some() {
            let on = self.bluetooth.on;
            let label = self.words.t(if on { "on" } else { "off" }, &[]);
            let chip = Kind::Chip { label, icon: String::new(), on, action: "power".into() };
            top.push(Node::from(chip).id("power").spoken(name.clone()));
        }
        if !entry.manager.is_empty() {
            let settings = button("", "settings", "manager").spoken(self.words.t("bluetooth_settings", &[]));
            top.push(settings.id("manager"));
        }
        let mut all = vec![line(1.5, top)];
        if self.bluetooth.devices.is_empty() {
            let key = if self.bluetooth.on { "no_paired_devices_pair_one_in" } else { "bluetooth_is_off" };
            all.push(small(self.words.t(key, &[]), "textFaint"));
        }
        let devices = self.bluetooth.devices.iter().map(|one| self.device(entry, one)).collect();
        all.push(column(2.0, devices));
        view(column(2.0, all), name)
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

fn view(root: Node, name: String) -> View {
    View { root, name, width: CardWidth::S, style: Style::Card, focus: None }
}

fn tell<T>(what: &str, done: Result<T, String>) {
    if let Err(e) = done {
        eprintln!("{what}: {e}");
    }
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
