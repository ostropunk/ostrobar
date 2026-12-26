//! Reads the lights from the system's files, and asks logind to change them. logind lets the user who is logged
//! in do that, so no special rights are needed.

use std::{
    env, fs,
    path::{Path, PathBuf},
};

/// A part of the name of every light behind a keyboard.
const KEYBOARD_LIGHT: &str = "kbd_backlight";
const LOGIND_SERVICE: &str = "org.freedesktop.login1";
/// The session that the user is logged in to, whichever it is.
const SESSION_PATH: &str = "/org/freedesktop/login1/session/auto";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LightKind {
    Screen,
    Keyboard,
}

/// A light that can be dimmed. Its levels are the device's own steps, from 0 to `max_level`.
#[derive(Debug, Clone, PartialEq)]
pub struct Light {
    class: String,
    name: String,
    level: u32,
    max_level: u32,
    /// The lowest level that can be set. For the screen it is above 0, because a black screen would look as
    /// if it were turned off.
    min_level: u32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Lights {
    pub screen: Option<Light>,
    pub keyboard: Option<Light>,
}

/// Returns the lights that the computer has.
pub fn read_lights() -> Lights {
    // The tests have made-up lights in a folder of their own.
    let root = env::var_os("OSTROBAR_SYS").map_or_else(|| PathBuf::from("/sys"), PathBuf::from);
    Lights::from_lights(
        ["backlight", "leds"].iter().flat_map(|class| lights_of_class(&root.join("class"), class)).collect(),
    )
}

/// Reads the lights of one class, sorted by name. The system has a folder for each of them.
fn lights_of_class(classes_folder: &Path, class: &str) -> Vec<Light> {
    let folders = fs::read_dir(classes_folder.join(class)).into_iter().flatten().flatten();
    let mut lights: Vec<_> = folders
        .filter_map(|folder| {
            let read_number =
                |file: &str| fs::read_to_string(folder.path().join(file)).ok()?.trim().parse().ok();
            let name = folder.file_name().into_string().ok()?;
            // The other lamps, such as the one for Caps Lock, aren't read.
            if class == "leds" && !name.contains(KEYBOARD_LIGHT) {
                return None;
            }
            Light::new(class, &name, read_number("brightness")?, read_number("max_brightness")?)
        })
        .collect();
    lights.sort_by(|a, b| a.name.cmp(&b.name));
    lights
}

impl Lights {
    fn from_lights(lights: Vec<Light>) -> Self {
        let screens = || lights.iter().filter(|light| light.class == "backlight");
        // `acpi_video` is a second way to control the same screen, and it often doesn't work. Use it only if
        // there is nothing else.
        let screen =
            screens().find(|light| !light.name.starts_with("acpi_video")).or_else(|| screens().next());
        let keyboard =
            lights.iter().find(|light| light.class == "leds" && light.name.contains(KEYBOARD_LIGHT));
        Self { screen: screen.cloned(), keyboard: keyboard.cloned() }
    }

    pub fn light(&self, kind: LightKind) -> Option<&Light> {
        match kind {
            LightKind::Screen => self.screen.as_ref(),
            LightKind::Keyboard => self.keyboard.as_ref(),
        }
    }

    pub fn light_mut(&mut self, kind: LightKind) -> Option<&mut Light> {
        match kind {
            LightKind::Screen => self.screen.as_mut(),
            LightKind::Keyboard => self.keyboard.as_mut(),
        }
    }
}

impl Light {
    /// Returns None for a light that can't be dimmed.
    pub fn new(class: &str, name: &str, level: u32, max_level: u32) -> Option<Self> {
        let min_level = if class == "backlight" { (max_level / 100).max(1) } else { 0 };
        (max_level > 0).then(|| Self { class: class.into(), name: name.into(), level, max_level, min_level })
    }

    pub fn percent(&self) -> f64 {
        (f64::from(self.level) * 100.0 / f64::from(self.max_level)).round()
    }

    /// The lowest value of the light's slider, in percent.
    pub fn min_percent(&self) -> f64 {
        if self.min_level > 0 { 1.0 } else { 0.0 }
    }

    pub fn set_percent(&mut self, percent: f64) {
        self.level = ((percent / 100.0 * f64::from(self.max_level)).round() as u32)
            .clamp(self.min_level, self.max_level);
    }

    /// Changes the level by `steps` times `step_percent` percent. A light with few steps moves by its own steps
    /// instead. Near the bottom the screen moves by 1 percent at a time, because a change is most visible
    /// there.
    pub fn change_by_steps(&mut self, steps: f64, step_percent: f64) {
        const FEW_STEPS: u32 = 10;
        let old_level = self.level;
        if self.max_level <= FEW_STEPS {
            self.level = (f64::from(self.level) + steps)
                .clamp(f64::from(self.min_level), f64::from(self.max_level)) as u32;
            return;
        }
        let percent = self.percent();
        let step_percent =
            if self.min_level > 0 && percent + steps.signum() <= step_percent { 1.0 } else { step_percent };
        self.set_percent(percent + steps * step_percent);
        // The light's own step is larger than the change, so nothing happened. Move by one of its own steps.
        if self.level == old_level {
            self.level = (f64::from(old_level) + steps.signum())
                .clamp(f64::from(self.min_level), f64::from(self.max_level)) as u32;
        }
    }

    /// Returns the program, with its arguments, that sets the real light to the level stored here.
    pub fn set_level_command(&self) -> Vec<String> {
        let call = ["busctl", "--system", "--timeout=2", "--quiet", "call", LOGIND_SERVICE, SESSION_PATH];
        let interface = "org.freedesktop.login1.Session";
        let level = self.level.to_string();
        let arguments = [interface, "SetBrightness", "ssu", &self.class, &self.name, &level];
        call.into_iter().chain(arguments).map(Into::into).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn laptop() -> Lights {
        let lights = [
            ("backlight", "acpi_video0", 5, 10),
            ("backlight", "intel_backlight", 9600, 19200),
            ("leds", "input3::capslock", 0, 1),
            ("leds", "tpacpi::kbd_backlight", 1, 2),
        ];
        Lights::from_lights(
            lights
                .iter()
                .filter_map(|(class, name, level, max_level)| Light::new(class, name, *level, *max_level))
                .collect(),
        )
    }

    #[test]
    fn the_lights_there_are() {
        let lights = laptop();
        let name_and_percent = |kind| lights.light(kind).map(|light| (light.name.as_str(), light.percent()));
        assert_eq!(name_and_percent(LightKind::Screen), Some(("intel_backlight", 50.0)));
        assert_eq!(name_and_percent(LightKind::Keyboard), Some(("tpacpi::kbd_backlight", 50.0)));
        let caps_lock_light = Light::new("leds", "input3::capslock", 0, 1);
        assert_eq!(Lights::from_lights(caps_lock_light.into_iter().collect()), Lights::default());
        assert_eq!(Light::new("backlight", "broken", 0, 0), None);
    }

    #[test]
    fn a_step_is_small_at_the_bottom_and_never_to_black() {
        let mut light = laptop().screen.unwrap_or_else(|| unreachable!());
        let mut percent_after_step = |percent: f64, steps: f64| {
            light.set_percent(percent);
            light.change_by_steps(steps, 5.0);
            light.percent()
        };
        assert_eq!(
            (percent_after_step(50.0, 1.0), percent_after_step(50.0, -1.0), percent_after_step(98.0, 1.0)),
            (55.0, 45.0, 100.0)
        );
        assert_eq!(
            (percent_after_step(5.0, -1.0), percent_after_step(3.0, 1.0), percent_after_step(1.0, -1.0)),
            (4.0, 4.0, 1.0)
        );
        light.set_percent(0.0);
        assert_eq!(light.set_level_command().last().map(String::as_str), Some("192"));
    }

    #[test]
    fn one_with_few_steps_goes_by_its_own() {
        let mut light = laptop().keyboard.unwrap_or_else(|| unreachable!());
        light.change_by_steps(1.0, 5.0);
        assert_eq!(light.percent(), 100.0);
        light.change_by_steps(-5.0, 5.0);
        assert_eq!(light.percent(), 0.0);
    }
}
