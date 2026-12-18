//! The lights, by `brightnessctl`: it asks logind, so no rights are needed.

use std::{io, process::Command};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Which {
    Screen,
    Keyboard,
}

/// In its own steps, up to `most`.
#[derive(Debug, Clone, PartialEq)]
pub struct Light {
    class: String,
    name: String,
    now: u32,
    most: u32,
    /// The screen never goes dark: it would look off.
    least: u32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Lights {
    pub screen: Option<Light>,
    pub keyboard: Option<Light>,
}

/// None: it couldn't be asked. Without the program there are none.
pub fn read() -> Option<Lights> {
    match Command::new("brightnessctl").args(["-l", "-m"]).output() {
        Ok(said) => Some(Lights::of(&String::from_utf8_lossy(&said.stdout))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Some(Lights::default()),
        Err(e) => {
            eprintln!("brightnessctl: {e}");
            None
        }
    }
}

impl Lights {
    /// A line each: name,class,current,percent,max.
    fn of(said: &str) -> Self {
        let light = |line: &str| {
            let parts: Vec<_> = line.split(',').collect();
            let [name, class, now, _, most] = parts[..] else { return None };
            let most: u32 = most.trim().parse().ok().filter(|most| *most > 0)?;
            let least = if class == "backlight" { (most / 100).max(1) } else { 0 };
            Some(Light { class: class.into(), name: name.into(), now: now.parse().ok()?, most, least })
        };
        let all: Vec<_> = said.lines().filter_map(light).collect();
        let screens = || all.iter().filter(|one| one.class == "backlight");
        // (acpi_video is a second way to the same screen, and often doesn't work)
        let own = screens().find(|one| !one.name.starts_with("acpi_video")).or_else(|| screens().next());
        let keyboard = all.iter().find(|one| one.class == "leds" && one.name.contains("kbd_backlight"));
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
    pub fn percent(&self) -> f64 {
        (f64::from(self.now) * 100.0 / f64::from(self.most)).round()
    }

    /// Below this its slider doesn't go.
    pub fn least(&self) -> f64 {
        if self.least > 0 { 1.0 } else { 0.0 }
    }

    pub fn set(&mut self, percent: f64) {
        self.now = ((percent / 100.0 * f64::from(self.most)).round() as u32).clamp(self.least, self.most);
    }

    /// `steps` of `by` %, or of its own when it has few. The screen goes by 1 % at the bottom, where it shows most.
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
        // (a step of its own is more than that)
        if self.now == before {
            self.now = (f64::from(before) + steps.signum()).clamp(f64::from(self.least), f64::from(self.most))
                as u32;
        }
    }

    /// What sets it as it is here.
    pub fn program(&self) -> Vec<String> {
        let now = self.now.to_string();
        ["brightnessctl", "-q", "-c", &self.class, "-d", &self.name, "set", &now].map(Into::into).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAID: &str = "acpi_video0,backlight,5,50%,10\nintel_backlight,backlight,9600,50%,19200\n\
        input3::capslock,leds,0,0%,1\ntpacpi::kbd_backlight,leds,1,50%,2\n";

    #[test]
    fn the_lights_there_are() {
        let all = Lights::of(SAID);
        let name = |which| all.get(which).map(|one| (one.name.as_str(), one.percent()));
        assert_eq!(name(Which::Screen), Some(("intel_backlight", 50.0)));
        assert_eq!(name(Which::Keyboard), Some(("tpacpi::kbd_backlight", 50.0)));
        assert_eq!(Lights::of("input3::capslock,leds,0,0%,1\n"), Lights::default());
    }

    #[test]
    fn a_step_is_small_at_the_bottom_and_never_to_black() {
        let mut light = Lights::of(SAID).screen.unwrap_or_else(|| unreachable!());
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
        let mut light = Lights::of(SAID).keyboard.unwrap_or_else(|| unreachable!());
        light.step(1.0, 5.0);
        assert_eq!(light.percent(), 100.0);
        light.step(-5.0, 5.0);
        assert_eq!(light.percent(), 0.0);
    }
}
