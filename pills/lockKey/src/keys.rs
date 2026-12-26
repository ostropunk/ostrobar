//! The keyboards. This reads their lights from sysfs, checks whether the pill may press their keys, and
//! presses them.

use ostrobar_pill::compositor::{Compositor, Keyboard};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

pub const LEDS_FOLDER: &str = "/sys/class/leds";
const DEVICES_FILE: &str = "/proc/bus/input/devices";
const EV_SYN: u16 = 0;
const EV_KEY: u16 = 1;
const KEY_CAPSLOCK: u16 = 58;
const KEY_NUMLOCK: u16 = 69;
const BUS_VIRTUAL: u32 = 0x06;
/// The pause between the events of a key press, so that the kernel treats them as real typing.
const EVENT_PAUSE: Duration = Duration::from_millis(20);

/// The files of the lights: [num, caps]. Each is from the first keyboard that has such a light.
pub struct LockLights([Option<PathBuf>; 2]);

impl LockLights {
    /// Finds the lights. `leds_folder` is [`LEDS_FOLDER`], or a made-up one in the tests.
    pub fn find(leds_folder: &Path) -> Self {
        let mut paths: Vec<PathBuf> =
            fs::read_dir(leds_folder).into_iter().flatten().flatten().map(|e| e.path()).collect();
        paths.sort();
        let first_light =
            |suffix: &str| paths.iter().find(|path| path.to_string_lossy().ends_with(suffix)).cloned();
        Self([first_light("::numlock"), first_light("::capslock")])
    }

    pub fn is_one_missing(&self) -> bool {
        self.0.iter().any(Option::is_none)
    }

    /// Returns None if a light can't be read because its keyboard was unplugged. A light that is missing is off.
    pub fn read(&self) -> Option<[bool; 2]> {
        let mut locks_on = [false; 2];
        for (index, path) in self.0.iter().enumerate() {
            if let Some(path) = path {
                locks_on[index] = fs::read_to_string(path.join("brightness")).ok()?.trim() != "0";
            }
        }
        Some(locks_on)
    }
}

/// A physical keyboard with lock lights, as the kernel describes it.
#[derive(Debug, PartialEq, Eq)]
struct Device {
    name: String,
    path: PathBuf,
}

/// Reads /proc/bus/input/devices, which has a block of `X: what` lines for each device.
fn parse_devices(text: &str) -> Vec<Device> {
    text.split("\n\n")
        .filter_map(|block| {
            let line_value = |label: &str| block.lines().find_map(|line| line.strip_prefix(label));
            let bus = u32::from_str_radix(line_value("I: Bus=")?.split_whitespace().next()?, 16).ok()?;
            let name = line_value("N: Name=")?.trim_matches('"');
            let handlers: Vec<&str> = line_value("H: Handlers=")?.split_whitespace().collect();
            let leds = u64::from_str_radix(line_value("B: LED=")?.split_whitespace().last()?, 16).ok()?;
            let event = handlers.iter().find(|h| h.starts_with("event"))?;
            let is_keyboard = handlers.contains(&"kbd") && leds & 0b11 != 0 && bus != BUS_VIRTUAL;
            is_keyboard.then(|| Device { name: name.into(), path: Path::new("/dev/input").join(event) })
        })
        .collect()
}

fn writable_devices() -> Vec<Device> {
    let devices = parse_devices(&fs::read_to_string(DEVICES_FILE).unwrap_or_default());
    devices
        .into_iter()
        .filter(|device| fs::OpenOptions::new().write(true).open(&device.path).is_ok())
        .collect()
}

/// Whether the pill may switch the keys: [num, caps]. It can't switch Caps Lock if the keyboard layout gives
/// that key another meaning.
pub fn can_switch(compositor: Option<&dyn Compositor>) -> [bool; 2] {
    let Some(compositor) = compositor else { return [false; 2] };
    let has_devices = !writable_devices().is_empty();
    let options = compositor.keyboard_options().unwrap_or_default();
    [has_devices, has_devices && !options.iter().any(|option| remaps_caps(option))]
}

/// Whether an xkb option gives the Caps Lock key another meaning.
fn remaps_caps(option: &str) -> bool {
    let changes_caps = option
        .strip_prefix("caps:")
        .is_some_and(|meaning| !meaning.starts_with("shiftlock") && !meaning.starts_with("capslock"));
    changes_caps || ["ctrl:nocaps", "ctrl:swapcaps"].iter().any(|prefix| option.starts_with(prefix))
}

/// Switches the lock to the opposite of its state on the main keyboard. The key is pressed on every keyboard
/// that isn't in the new state yet.
pub fn switch_lock(compositor: Option<&dyn Compositor>, is_caps: bool) -> io::Result<()> {
    let compositor = compositor.ok_or_else(|| io::Error::other("no compositor that's known"))?;
    let keyboards = compositor.keyboards()?;
    let is_on = |keyboard: &Keyboard| if is_caps { keyboard.is_caps_on } else { keyboard.is_num_on };
    let main = keyboards.iter().find(|keyboard| keyboard.is_main).or(keyboards.first());
    let Some(turns_on) = main.map(|main| !is_on(main)) else { return Err(io::Error::other("no keyboard")) };
    let devices = writable_devices();
    let mut pressed_paths: Vec<&Path> = Vec::new();
    for keyboard in keyboards.iter().filter(|keyboard| is_on(keyboard) != turns_on) {
        let device = devices.iter().find(|device| {
            is_same_device(&keyboard.name, &device.name, &devices) && !pressed_paths.contains(&&*device.path)
        });
        if let Some(device) = device {
            press_key(&device.path, if is_caps { KEY_CAPSLOCK } else { KEY_NUMLOCK })?;
            pressed_paths.push(&device.path);
        }
    }
    if pressed_paths.is_empty() {
        Err(io::Error::other("no keyboard of the compositor's could be pressed"))
    } else {
        Ok(())
    }
}

/// Whether the compositor's name for a keyboard means this device. The compositor writes the name in lower
/// case, with dashes for spaces. If several keyboards have the same name, it adds "-1", "-2" and so on.
fn is_same_device(compositor_name: &str, device_name: &str, devices: &[Device]) -> bool {
    let to_slug = |name: &str| name.to_lowercase().replace(' ', "-");
    let is_exact_name = devices.iter().any(|device| to_slug(&device.name) == compositor_name);
    let base_name = match compositor_name.rsplit_once('-') {
        Some((base, number))
            if !is_exact_name && number.chars().all(|c| c.is_ascii_digit()) && !number.is_empty() =>
        {
            base
        }
        _ => compositor_name,
    };
    to_slug(device_name) == base_name
}

/// Presses a key and lets it go. It begins with a release, because the kernel ignores a press of a key that
/// it thinks is already down. A release of a key that isn't down does nothing.
fn press_key(device: &Path, code: u16) -> io::Result<()> {
    let mut file = fs::OpenOptions::new().write(true).open(device)?;
    for value in [0, 1, 0] {
        file.write_all(&input_event(EV_KEY, code, value))?;
        file.write_all(&input_event(EV_SYN, 0, 0))?;
        thread::sleep(EVENT_PAUSE);
    }
    Ok(())
}

/// Builds the kernel's `input_event`: a time, the type, the code and the value. The time is left at 0, and
/// the kernel fills in its own.
fn input_event(kind: u16, code: u16, value: i32) -> Vec<u8> {
    let mut bytes = vec![0; 16];
    bytes.extend(kind.to_ne_bytes());
    bytes.extend(code.to_ne_bytes());
    bytes.extend(value.to_ne_bytes());
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEVICES_TEXT: &str = "I: Bus=0003 Vendor=046d Product=b35b Version=0011\nN: Name=\"Logitech ERGO K860\"\n\
        H: Handlers=sysrq kbd leds event4 \nB: LED=1f\n\n\
        I: Bus=0019 Vendor=0000 Product=0001 Version=0000\nN: Name=\"Power Button\"\nH: Handlers=kbd event1 \n\n\
        I: Bus=0006 Vendor=0000 Product=0000 Version=0000\nN: Name=\"virtual\"\nH: Handlers=kbd event9 \nB: LED=7\n";

    #[test]
    fn the_keyboards_with_lights() {
        let devices = parse_devices(DEVICES_TEXT);
        assert_eq!(devices, [Device { name: "Logitech ERGO K860".into(), path: "/dev/input/event4".into() }]);
        assert!(is_same_device("logitech-ergo-k860", "Logitech ERGO K860", &devices));
        assert!(
            is_same_device("logitech-ergo-k860-1", "Logitech ERGO K860", &devices),
            "a second of the same name"
        );
        assert!(!is_same_device("power-button", "Logitech ERGO K860", &devices));
    }

    #[test]
    fn caps_made_another_key() {
        assert!(remaps_caps("caps:escape"));
        assert!(remaps_caps("ctrl:nocaps"));
        assert!(!remaps_caps("caps:shiftlock"));
        assert!(!remaps_caps("grp:alt_shift_toggle"));
    }

    #[test]
    fn an_input_event_has_the_kernels_layout() {
        let bytes = input_event(EV_KEY, KEY_CAPSLOCK, 1);
        assert_eq!(bytes.len(), 24);
        assert_eq!(&bytes[16..], [1, 0, 58, 0, 1, 0, 0, 0]);
    }
}
