//! The keyboards: their lights (sysfs), whether the bar may press their keys, and pressing them.

use ostrobar_pill::compositor::{Compositor, Keyboard};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

const LEDS: &str = "/sys/class/leds";
const DEVICES: &str = "/proc/bus/input/devices";
const EV_SYN: u16 = 0;
const EV_KEY: u16 = 1;
const KEY_CAPSLOCK: u16 = 58;
const KEY_NUMLOCK: u16 = 69;
const BUS_VIRTUAL: u32 = 0x06;
/// Between a press's events: the kernel takes them as typed.
const BETWEEN: Duration = Duration::from_millis(20);

/// The lights' files, the first keyboard's that has them: [num, caps].
#[derive(Default)]
pub struct Lights([Option<PathBuf>; 2]);

impl Lights {
    pub fn find() -> Self {
        let mut all: Vec<PathBuf> =
            fs::read_dir(LEDS).into_iter().flatten().flatten().map(|e| e.path()).collect();
        all.sort();
        let first = |end: &str| all.iter().find(|path| path.to_string_lossy().ends_with(end)).cloned();
        Self([first("::numlock"), first("::capslock")])
    }

    pub fn none(&self) -> bool {
        self.0.iter().all(Option::is_none)
    }

    /// None: one can't be read (its keyboard went), or there are none.
    pub fn read(&self) -> Option<[bool; 2]> {
        if self.none() {
            return None;
        }
        let mut on = [false; 2];
        for (at, path) in self.0.iter().enumerate() {
            if let Some(path) = path {
                on[at] = fs::read_to_string(path.join("brightness")).ok()?.trim() != "0";
            }
        }
        Some(on)
    }
}

/// A physical keyboard with lock lights, as the kernel has it.
#[derive(Debug, PartialEq, Eq)]
struct Device {
    name: String,
    path: PathBuf,
}

/// From /proc/bus/input/devices: blocks of `X: what` lines.
fn devices(text: &str) -> Vec<Device> {
    text.split("\n\n")
        .filter_map(|block| {
            let line = |start: &str| block.lines().find_map(|line| line.strip_prefix(start));
            let bus = u32::from_str_radix(line("I: Bus=")?.split_whitespace().next()?, 16).ok()?;
            let name = line("N: Name=")?.trim_matches('"');
            let handlers: Vec<&str> = line("H: Handlers=")?.split_whitespace().collect();
            let leds = u64::from_str_radix(line("B: LED=")?.split_whitespace().last()?, 16).ok()?;
            let event = handlers.iter().find(|h| h.starts_with("event"))?;
            let keyboard = handlers.contains(&"kbd") && leds & 0b11 != 0 && bus != BUS_VIRTUAL;
            keyboard.then(|| Device { name: name.into(), path: Path::new("/dev/input").join(event) })
        })
        .collect()
}

fn writable() -> Vec<Device> {
    let all = devices(&fs::read_to_string(DEVICES).unwrap_or_default());
    all.into_iter().filter(|one| fs::OpenOptions::new().write(true).open(&one.path).is_ok()).collect()
}

/// Whether the bar may switch them: [num, caps]. Caps Lock not while the layout makes its key another.
pub fn can_switch(compositor: Option<&dyn Compositor>) -> [bool; 2] {
    let Some(compositor) = compositor else { return [false; 2] };
    let can = !writable().is_empty();
    let options = compositor.key_options().unwrap_or_default();
    [can, can && !options.iter().any(|one| remaps_caps(one))]
}

/// xkb options that make the Caps Lock key something else.
fn remaps_caps(option: &str) -> bool {
    let caps = option
        .strip_prefix("caps:")
        .is_some_and(|to| !to.starts_with("shiftlock") && !to.starts_with("capslock"));
    caps || ["ctrl:nocaps", "ctrl:swapcaps"].iter().any(|one| option.starts_with(one))
}

/// The opposite of the main keyboard's state, on each keyboard that isn't so yet.
pub fn switch(compositor: Option<&dyn Compositor>, caps: bool) -> io::Result<()> {
    let compositor = compositor.ok_or_else(|| io::Error::other("no compositor that's known"))?;
    let keyboards = compositor.keyboards()?;
    let state = |one: &Keyboard| if caps { one.caps } else { one.num };
    let main = keyboards.iter().find(|one| one.main).or(keyboards.first());
    let Some(to) = main.map(|main| !state(main)) else { return Err(io::Error::other("no keyboard")) };
    let devices = writable();
    let mut pressed: Vec<&Path> = Vec::new();
    for keyboard in keyboards.iter().filter(|one| state(one) != to) {
        let device =
            devices.iter().find(|d| named(&keyboard.name, &d.name, &devices) && !pressed.contains(&&*d.path));
        if let Some(device) = device {
            press(&device.path, if caps { KEY_CAPSLOCK } else { KEY_NUMLOCK })?;
            pressed.push(&device.path);
        }
    }
    if pressed.is_empty() {
        Err(io::Error::other("no keyboard of the compositor's could be pressed"))
    } else {
        Ok(())
    }
}

/// Whether the compositor's name is that device's: lower case, spaces as dashes; a second one of the same name
/// has "-1", "-2" added.
fn named(compositor: &str, device: &str, devices: &[Device]) -> bool {
    let slug = |name: &str| name.to_lowercase().replace(' ', "-");
    let known = devices.iter().any(|one| slug(&one.name) == compositor);
    let wanted = match compositor.rsplit_once('-') {
        Some((base, n)) if !known && n.chars().all(|c| c.is_ascii_digit()) && !n.is_empty() => base,
        _ => compositor,
    };
    slug(device) == wanted
}

/// A release first: the kernel drops a press of a key it thinks is still down, and ignores a release of one
/// that isn't.
fn press(device: &Path, code: u16) -> io::Result<()> {
    let mut file = fs::OpenOptions::new().write(true).open(device)?;
    for value in [0, 1, 0] {
        file.write_all(&event(EV_KEY, code, value))?;
        file.write_all(&event(EV_SYN, 0, 0))?;
        thread::sleep(BETWEEN);
    }
    Ok(())
}

/// The kernel's input_event: a time (left 0: the kernel's own), type, code, value.
fn event(kind: u16, code: u16, value: i32) -> Vec<u8> {
    let mut bytes = vec![0; 16];
    bytes.extend(kind.to_ne_bytes());
    bytes.extend(code.to_ne_bytes());
    bytes.extend(value.to_ne_bytes());
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROC: &str = "I: Bus=0003 Vendor=046d Product=b35b Version=0011\nN: Name=\"Logitech ERGO K860\"\n\
        H: Handlers=sysrq kbd leds event4 \nB: LED=1f\n\n\
        I: Bus=0019 Vendor=0000 Product=0001 Version=0000\nN: Name=\"Power Button\"\nH: Handlers=kbd event1 \n\n\
        I: Bus=0006 Vendor=0000 Product=0000 Version=0000\nN: Name=\"virtual\"\nH: Handlers=kbd event9 \nB: LED=7\n";

    #[test]
    fn the_keyboards_with_lights() {
        let all = devices(PROC);
        assert_eq!(all, [Device { name: "Logitech ERGO K860".into(), path: "/dev/input/event4".into() }]);
        assert!(named("logitech-ergo-k860", "Logitech ERGO K860", &all));
        assert!(named("logitech-ergo-k860-1", "Logitech ERGO K860", &all), "a second of the same name");
        assert!(!named("power-button", "Logitech ERGO K860", &all));
    }

    #[test]
    fn caps_made_another_key() {
        assert!(remaps_caps("caps:escape"));
        assert!(remaps_caps("ctrl:nocaps"));
        assert!(!remaps_caps("caps:shiftlock"));
        assert!(!remaps_caps("grp:alt_shift_toggle"));
    }

    #[test]
    fn an_input_event() {
        let bytes = event(EV_KEY, KEY_CAPSLOCK, 1);
        assert_eq!(bytes.len(), 24);
        assert_eq!(&bytes[16..], [1, 0, 58, 0, 1, 0, 0, 0]);
    }
}
