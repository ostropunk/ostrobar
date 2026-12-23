//! Reads the lights from the system's files, and asks logind to change them. logind lets the user who is logged
//! in do that, so no special rights are needed.

use std::{
    env, fs,
    path::{Path, PathBuf},
};

/// A part of the name of every light behind a keyboard.
const KEYBOARD: &str = "kbd_backlight";
const LOGIND: &str = "org.freedesktop.login1";
/// The session that the user is logged in to, whichever it is.
const SESSION: &str = "/org/freedesktop/login1/session/auto";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Which {
    Screen,
    Keyboard,
}

/// A light that can be dimmed. Its levels are the device's own steps, from 0 to `most`.
#[derive(Debug, Clone, PartialEq)]
pub struct Light {
    class: String,
    name: String,
    now: u32,
    most: u32,
    /// The lowest level that can be set. For the screen it is above 0, because a black screen would look as
    /// if it were turned off.
    least: u32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Lights {
    pub screen: Option<Light>,
    pub keyboard: Option<Light>,
}

/// Returns the lights that the computer has.
pub fn read() -> Lights {
    // The tests have made-up lights in a folder of their own.
    let root = env::var_os("OSTROBAR_SYS").map_or_else(|| PathBuf::from("/sys"), PathBuf::from);
    Lights::of(["backlight", "leds"].iter().flat_map(|class| lights(&root.join("class"), class)).collect())
}

/// Reads the lights of one class, sorted by name. The system has a folder for each of them.
fn lights(classes: &Path, class: &str) -> Vec<Light> {
    let folders = fs::read_dir(classes.join(class)).into_iter().flatten().flatten();
    let mut all: Vec<_> = folders
        .filter_map(|folder| {
            let number = |file: &str| fs::read_to_string(folder.path().join(file)).ok()?.trim().parse().ok();
            let name = folder.file_name().into_string().ok()?;
            // The other lamps, such as the one for Caps Lock, aren't read.
            if class == "leds" && !name.contains(KEYBOARD) {
                return None;
            }
            Light::new(class, &name, number("brightness")?, number("max_brightness")?)
        })
        .collect();
    all.sort_by(|a, b| a.name.cmp(&b.name));
    all
}

impl Lights {
    fn of(all: Vec<Light>) -> Self {
        let screens = || all.iter().filter(|one| one.class == "backlight");
        // `acpi_video` is a second way to control the same screen, and it often doesn't work. Use it only if
        // there is nothing else.
        let own = screens().find(|one| !one.name.starts_with("acpi_video")).or_else(|| screens().next());
        let keyboard = all.iter().find(|one| one.class == "leds" && one.name.contains(KEYBOARD));
        Self { screen: own.cloned(), keyboard: keyboard.cloned() }
    }

    pub fn get(&self, which: Which) -> Option<&Light> {
        match which {
            Which::Screen => self.screen.as_ref(),
            Which::Keyboard => self.keyboard.as_ref(),
        }
    }

    pub fn get_mut(&mut self, which: Which) -> Option<&mut Light> {
        match which {
            Which::Screen => self.screen.as_mut(),
            Which::Keyboard => self.keyboard.as_mut(),
        }
    }
}

impl Light {
    /// Returns None for a light that can't be dimmed.
    fn new(class: &str, name: &str, now: u32, most: u32) -> Option<Self> {
        let least = if class == "backlight" { (most / 100).max(1) } else { 0 };
        (most > 0).then(|| Self { class: class.into(), name: name.into(), now, most, least })
    }

    pub fn percent(&self) -> f64 {
        (f64::from(self.now) * 100.0 / f64::from(self.most)).round()
    }

    /// The lowest value of the light's slider, in percent.
    pub fn least(&self) -> f64 {
        if self.least > 0 { 1.0 } else { 0.0 }
    }

    pub fn set(&mut self, percent: f64) {
        self.now = ((percent / 100.0 * f64::from(self.most)).round() as u32).clamp(self.least, self.most);
    }

    /// Changes the level by `steps` times `by` percent. A light with few steps moves by its own steps
    /// instead. Near the bottom the screen moves by 1 percent at a time, because a change is most visible
    /// there.
    pub fn step(&mut self, steps: f64, by: f64) {
        const FEW: u32 = 10;
        let before = self.now;
        if self.most <= FEW {
            self.now =
                (f64::from(self.now) + steps).clamp(f64::from(self.least), f64::from(self.most)) as u32;
            return;
        }
        let percent = self.percent();
        let by = if self.least > 0 && percent + steps.signum() <= by { 1.0 } else { by };
        self.set(percent + steps * by);
        // The light's own step is larger than the change, so nothing happened. Move by one of its own steps.
        if self.now == before {
            self.now = (f64::from(before) + steps.signum()).clamp(f64::from(self.least), f64::from(self.most))
                as u32;
        }
    }

    /// Returns the program, with its arguments, that sets the real light to the level stored here.
    pub fn program(&self) -> Vec<String> {
        let ask = ["busctl", "--system", "--timeout=2", "--quiet", "call", LOGIND, SESSION];
        let session = "org.freedesktop.login1.Session";
        let level = self.now.to_string();
        let what = [session, "SetBrightness", "ssu", &self.class, &self.name, &level];
        ask.into_iter().chain(what).map(Into::into).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn laptop() -> Lights {
        let all = [
            ("backlight", "acpi_video0", 5, 10),
            ("backlight", "intel_backlight", 9600, 19200),
            ("leds", "input3::capslock", 0, 1),
            ("leds", "tpacpi::kbd_backlight", 1, 2),
        ];
        Lights::of(
            all.iter().filter_map(|(class, name, now, most)| Light::new(class, name, *now, *most)).collect(),
        )
    }

    #[test]
    fn the_lights_there_are() {
        let all = laptop();
        let name = |which| all.get(which).map(|one| (one.name.as_str(), one.percent()));
        assert_eq!(name(Which::Screen), Some(("intel_backlight", 50.0)));
        assert_eq!(name(Which::Keyboard), Some(("tpacpi::kbd_backlight", 50.0)));
        let no_lamp = Light::new("leds", "input3::capslock", 0, 1);
        assert_eq!(Lights::of(no_lamp.into_iter().collect()), Lights::default());
        assert_eq!(Light::new("backlight", "broken", 0, 0), None);
    }

    #[test]
    fn a_step_is_small_at_the_bottom_and_never_to_black() {
        let mut light = laptop().screen.unwrap_or_else(|| unreachable!());
        let mut to = |percent: f64, steps: f64| {
            light.set(percent);
            light.step(steps, 5.0);
            light.percent()
        };
        assert_eq!((to(50.0, 1.0), to(50.0, -1.0), to(98.0, 1.0)), (55.0, 45.0, 100.0));
        assert_eq!((to(5.0, -1.0), to(3.0, 1.0), to(1.0, -1.0)), (4.0, 4.0, 1.0));
        light.set(0.0);
        assert_eq!(light.program().last().map(String::as_str), Some("192"));
    }

    #[test]
    fn one_with_few_steps_goes_by_its_own() {
        let mut light = laptop().keyboard.unwrap_or_else(|| unreachable!());
        light.step(1.0, 5.0);
        assert_eq!(light.percent(), 100.0);
        light.step(-5.0, 5.0);
        assert_eq!(light.percent(), 0.0);
    }
}
