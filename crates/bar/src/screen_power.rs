//! Follows which screens are off to save power. The compositor tells the bar through the protocol
//! wlr-output-power-management, once at the start and then each time a screen goes off or comes on. A screen
//! that the compositor tells nothing about counts as on.

use std::{
    collections::{BTreeMap, BTreeSet},
    thread,
};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum, delegate_noop,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{
        wl_output::{self, WlOutput},
        wl_registry::{self, WlRegistry},
    },
};
use wlr_output_power::{
    zwlr_output_power_manager_v1::ZwlrOutputPowerManagerV1,
    zwlr_output_power_v1::{self, Mode, ZwlrOutputPowerV1},
};

/// The first version in which the compositor tells a screen's name.
const OUTPUT_VERSION: u32 = 4;

/// The protocol's code, made from its description.
#[allow(unsafe_code, clippy::all, clippy::unwrap_used, clippy::panic, clippy::too_many_lines)]
#[allow(dead_code, non_camel_case_types, non_upper_case_globals, unused_imports, unused_variables)]
mod wlr_output_power {
    use wayland_client::{self, protocol::*};

    pub mod __interfaces {
        use wayland_client::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("protocols/wlr-output-power-management-unstable-v1.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_client_code!("protocols/wlr-output-power-management-unstable-v1.xml");
}

/// The screens that count as off. A screen that somebody uses counts as on, even if the compositor has said that it is
/// off, because nothing else would put it right if the compositor never said that it had come on.
#[derive(Debug, Default)]
pub struct DarkScreens {
    /// The screens that the compositor says are off.
    reported_off: BTreeSet<String>,
    /// Those of them that have been used since they went off.
    used_since_off: BTreeSet<String>,
}

impl DarkScreens {
    /// Takes in what the compositor says.
    pub fn set_reported_off(&mut self, reported_off: BTreeSet<String>) {
        self.used_since_off.retain(|screen| reported_off.contains(screen));
        self.reported_off = reported_off;
    }

    /// Notes that somebody uses the bar on a screen. Returns whether the screen counted as off until now.
    pub fn note_use(&mut self, screen: &str) -> bool {
        self.reported_off.contains(screen) && self.used_since_off.insert(screen.to_owned())
    }

    pub fn contains(&self, screen: &str) -> bool {
        self.reported_off.contains(screen) && !self.used_since_off.contains(screen)
    }
}

/// Sends the names of the screens that are off, each time they change.
pub fn watch(sender: async_channel::Sender<BTreeSet<String>>) {
    let result = Connection::connect_to_env().map_err(Into::into).and_then(|connection| {
        let (events, handler) = connect(&connection, sender)?;
        thread::Builder::new().name("screen power".into()).spawn(move || dispatch_events(events, handler))?;
        Ok::<_, Box<dyn std::error::Error>>(())
    });
    if let Err(e) = result {
        log::info!("screens that are off aren't noticed: {e}");
    }
}

type Error = Box<dyn std::error::Error>;

fn connect(
    connection: &Connection,
    sender: async_channel::Sender<BTreeSet<String>>,
) -> Result<(EventQueue<PowerEventHandler>, PowerEventHandler), Error> {
    let (globals, events) = registry_queue_init::<PowerEventHandler>(connection)?;
    let queue_handle = events.handle();
    let manager = globals.bind(&queue_handle, 1..=1, ())?;
    let mut handler =
        PowerEventHandler { manager, screens: BTreeMap::new(), told_dark: BTreeSet::new(), sender };
    for global in globals.contents().clone_list() {
        if global.interface == WlOutput::interface().name {
            handler.add_screen(globals.registry(), global.name, global.version, &queue_handle);
        }
    }
    Ok((events, handler))
}

fn dispatch_events(mut events: EventQueue<PowerEventHandler>, mut handler: PowerEventHandler) {
    while events.blocking_dispatch(&mut handler).is_ok() {}
    // Nobody tells any more when a screen comes on.
    handler.screens.clear();
    handler.tell_changes();
}

/// Gets the compositor's events.
struct PowerEventHandler {
    manager: ZwlrOutputPowerManagerV1,
    /// The screens, by the numbers that the compositor gives them.
    screens: BTreeMap<u32, Screen>,
    /// The names of the screens that were off when it was last told.
    told_dark: BTreeSet<String>,
    sender: async_channel::Sender<BTreeSet<String>>,
}

struct Screen {
    output: WlOutput,
    power: ZwlrOutputPowerV1,
    name: Option<String>,
    is_off: bool,
}

impl PowerEventHandler {
    fn add_screen(&mut self, registry: &WlRegistry, number: u32, version: u32, queue: &QueueHandle<Self>) {
        // Without its name, nobody could tell which screen it is.
        if version < OUTPUT_VERSION {
            return;
        }
        let output = registry.bind(number, OUTPUT_VERSION, queue, number);
        let power = self.manager.get_output_power(&output, queue, number);
        self.screens.insert(number, Screen { output, power, name: None, is_off: false });
    }

    fn remove_screen(&mut self, number: u32) {
        if let Some(screen) = self.screens.remove(&number) {
            screen.power.destroy();
            screen.output.release();
            self.tell_changes();
        }
    }

    fn tell_changes(&mut self) {
        let dark: BTreeSet<_> = self
            .screens
            .values()
            .filter(|screen| screen.is_off)
            .filter_map(|screen| screen.name.clone())
            .collect();
        if dark != self.told_dark {
            self.told_dark.clone_from(&dark);
            _ = self.sender.try_send(dark);
        }
    }
}

impl Dispatch<ZwlrOutputPowerV1, u32> for PowerEventHandler {
    fn event(
        handler: &mut Self,
        _: &ZwlrOutputPowerV1,
        event: zwlr_output_power_v1::Event,
        number: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let Some(screen) = handler.screens.get_mut(number) {
            // The other event says that nothing more is told about the screen.
            screen.is_off =
                matches!(event, zwlr_output_power_v1::Event::Mode { mode: WEnum::Value(Mode::Off) });
            handler.tell_changes();
        }
    }
}

impl Dispatch<WlOutput, u32> for PowerEventHandler {
    fn event(
        handler: &mut Self,
        _: &WlOutput,
        event: wl_output::Event,
        number: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let (wl_output::Event::Name { name }, Some(screen)) = (event, handler.screens.get_mut(number)) {
            screen.name = Some(name);
            handler.tell_changes();
        }
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for PowerEventHandler {
    fn event(
        handler: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global { name, interface, version }
                if interface == WlOutput::interface().name =>
            {
                handler.add_screen(registry, name, version, queue);
            }
            wl_registry::Event::GlobalRemove { name } => handler.remove_screen(name),
            _ => {}
        }
    }
}

delegate_noop!(PowerEventHandler: ZwlrOutputPowerManagerV1);

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        collections::HashMap,
        io::{Read, Write},
        os::unix::net::UnixStream,
        time::Duration,
    };

    /// A compositor with screens that can be turned off, as far as the bar can tell.
    struct FakeCompositor {
        stream: UnixStream,
        has_power_manager: bool,
        screen_names: HashMap<u32, &'static str>,
        /// The bar's numbers for its registry and for the power of each screen.
        registry: u32,
        power_objects: HashMap<u32, u32>,
        output_objects: HashMap<u32, u32>,
        manager: u32,
    }

    const POWER_MANAGER_NUMBER: u32 = 1;

    fn word(bytes: &[u8], index: usize) -> u32 {
        u32::from_ne_bytes(bytes[index * 4..][..4].try_into().unwrap())
    }

    fn string(text: &str) -> Vec<u8> {
        let mut bytes = u32::try_from(text.len() + 1).unwrap().to_ne_bytes().to_vec();
        bytes.extend(text.as_bytes());
        bytes.push(0);
        bytes.resize(bytes.len().next_multiple_of(4), 0);
        bytes
    }

    impl FakeCompositor {
        fn new(stream: UnixStream, has_power_manager: bool, screens: &[(u32, &'static str)]) -> Self {
            Self {
                stream,
                has_power_manager,
                screen_names: screens.iter().copied().collect(),
                registry: 0,
                power_objects: HashMap::new(),
                output_objects: HashMap::new(),
                manager: 0,
            }
        }

        fn send(&mut self, object: u32, event: u32, arguments: &[u8]) {
            let size = u32::try_from(arguments.len() + 8).unwrap();
            let header = [object.to_ne_bytes(), (size << 16 | event).to_ne_bytes()].concat();
            self.stream.write_all(&[&header, arguments].concat()).unwrap();
        }

        fn announce(&mut self, number: u32, interface: &str, version: u32) {
            let arguments = [&number.to_ne_bytes()[..], &string(interface), &version.to_ne_bytes()].concat();
            self.send(self.registry, 0, &arguments);
        }

        fn plug_in(&mut self, number: u32, name: &'static str) {
            self.screen_names.insert(number, name);
            self.announce(number, "wl_output", 4);
        }

        fn unplug(&mut self, number: u32) {
            self.send(self.registry, 1, &number.to_ne_bytes());
        }

        fn set_power(&mut self, number: u32, is_on: bool) {
            self.send(self.power_objects[&number], 0, &u32::from(is_on).to_ne_bytes());
        }

        /// Answers the bar until it has asked about the power of this many screens, or has asked for the
        /// list of what there is.
        fn answer(&mut self, power_count: usize) {
            loop {
                let mut header = [0; 8];
                self.stream.read_exact(&mut header).unwrap();
                let (object, size_and_request) = (word(&header, 0), word(&header, 1));
                let mut arguments = vec![0; (size_and_request >> 16) as usize - 8];
                self.stream.read_exact(&mut arguments).unwrap();
                match (object, size_and_request & 0xffff) {
                    (1, 0) => {
                        self.send(word(&arguments, 0), 0, &0u32.to_ne_bytes());
                        if power_count == 0 {
                            return;
                        }
                    }
                    (1, 1) => {
                        self.registry = word(&arguments, 0);
                        if self.has_power_manager {
                            self.announce(POWER_MANAGER_NUMBER, "zwlr_output_power_manager_v1", 1);
                        }
                        let numbers: Vec<_> = self.screen_names.keys().copied().collect();
                        numbers.into_iter().for_each(|number| self.announce(number, "wl_output", 4));
                    }
                    (object, 0) if object == self.registry => {
                        let (number, new_object) =
                            (word(&arguments, 0), word(&arguments, arguments.len() / 4 - 1));
                        if number == POWER_MANAGER_NUMBER {
                            self.manager = new_object;
                        } else {
                            self.output_objects.insert(new_object, number);
                            self.send(new_object, 4, &string(self.screen_names[&number]));
                        }
                    }
                    (object, 0) if object == self.manager => {
                        let number = self.output_objects[&word(&arguments, 1)];
                        self.power_objects.insert(number, word(&arguments, 0));
                        self.set_power(number, true);
                        if self.power_objects.len() == power_count {
                            return;
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    fn next_dark(receiver: &async_channel::Receiver<BTreeSet<String>>) -> Vec<String> {
        for _ in 0..500 {
            if let Ok(dark) = receiver.try_recv() {
                return dark.into_iter().collect();
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("nothing is told");
    }

    /// Connects to a fake compositor on a thread of its own, as the bar does.
    fn start(stream: UnixStream) -> async_channel::Receiver<BTreeSet<String>> {
        let (sender, receiver) = async_channel::unbounded();
        thread::spawn(move || {
            let connection = Connection::from_socket(stream).unwrap();
            if let Ok((events, handler)) = connect(&connection, sender) {
                dispatch_events(events, handler);
            }
        });
        receiver
    }

    #[test]
    fn a_screen_that_is_used_counts_as_on() {
        let names = |screens: &[&str]| screens.iter().map(ToString::to_string).collect();
        let mut dark_screens = DarkScreens::default();
        assert!(!dark_screens.note_use("DP-1"), "it is on");
        dark_screens.set_reported_off(names(&["DP-1"]));
        assert!(dark_screens.contains("DP-1"), "a use before it went off doesn't count");
        assert!(dark_screens.note_use("DP-1"));
        assert!(!dark_screens.contains("DP-1"));
        assert!(!dark_screens.note_use("DP-1"), "nothing has changed");
        dark_screens.set_reported_off(names(&["DP-1", "DP-2"]));
        let are_dark = |dark_screens: &DarkScreens| ["DP-1", "DP-2"].map(|s| dark_screens.contains(s));
        assert_eq!(are_dark(&dark_screens), [false, true], "the other screen says nothing about it");
        dark_screens.set_reported_off(names(&["DP-2"]));
        dark_screens.set_reported_off(names(&["DP-1", "DP-2"]));
        assert_eq!(are_dark(&dark_screens), [true, true], "it has been on, and is off again");
    }

    #[test]
    fn it_tells_which_screens_are_off() {
        let (stream, bar_stream) = UnixStream::pair().unwrap();
        let mut compositor = FakeCompositor::new(stream, true, &[(10, "DP-1"), (11, "DP-2")]);
        let receiver = start(bar_stream);
        compositor.answer(2);
        compositor.set_power(10, false);
        assert_eq!(next_dark(&receiver), ["DP-1"], "nothing was told while both were on");
        compositor.set_power(11, false);
        assert_eq!(next_dark(&receiver), ["DP-1", "DP-2"]);
        compositor.set_power(10, true);
        assert_eq!(next_dark(&receiver), ["DP-2"]);

        // A screen that is plugged in again is a new one, and is on until something else is told.
        compositor.unplug(11);
        assert!(next_dark(&receiver).is_empty());
        compositor.plug_in(12, "DP-2");
        compositor.answer(3);
        compositor.set_power(12, false);
        assert_eq!(next_dark(&receiver), ["DP-2"]);

        // The compositor can stop telling about a screen, or go away.
        compositor.send(compositor.power_objects[&12], 1, &[]);
        assert!(next_dark(&receiver).is_empty());
        compositor.set_power(10, false);
        assert_eq!(next_dark(&receiver), ["DP-1"]);
        drop(compositor);
        assert!(next_dark(&receiver).is_empty());
    }

    #[test]
    fn screens_count_as_on_with_a_compositor_that_does_not_tell() {
        let (stream, bar_stream) = UnixStream::pair().unwrap();
        let mut compositor = FakeCompositor::new(stream, false, &[(10, "DP-1")]);
        let receiver = start(bar_stream);
        compositor.answer(0);
        assert!(receiver.recv_blocking().is_err(), "it ends without having told anything");
    }
}
