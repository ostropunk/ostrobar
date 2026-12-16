//! What kind of weather it is. Every service's codes become SMHI's 27 symbols (Wsymb2): they tell showers from rain,
//! and how hard it falls.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Symbol(u8);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Unknown,
    Clear,
    Partly,
    Cloudy,
    Fog,
    Rain,
    Sleet,
    Snow,
    Thunder,
}

impl Symbol {
    /// 1 to 27; anything else isn't known.
    pub fn new(number: f64) -> Self {
        Self(if (1.0..28.0).contains(&number) { number as u8 } else { 0 })
    }

    pub fn number(self) -> u8 {
        self.0
    }

    pub fn kind(self) -> Kind {
        match self.0 {
            1 | 2 => Kind::Clear,
            3 | 4 => Kind::Partly,
            5 | 6 => Kind::Cloudy,
            7 => Kind::Fog,
            8..=10 | 18..=20 => Kind::Rain,
            11 | 21 => Kind::Thunder,
            12..=14 | 22..=24 => Kind::Sleet,
            15..=17 | 25..=27 => Kind::Snow,
            _ => Kind::Unknown,
        }
    }

    /// Light, moderate or heavy (0 to 2), for what falls.
    fn strength(self) -> u8 {
        match self.0 {
            8..=10 => self.0 - 8,
            12..=20 => (self.0 - 12) % 3,
            22..=27 => (self.0 - 22) % 3,
            _ => 0,
        }
    }

    /// Which of a day's says the most of it: thunder before snow before rain before clouds.
    pub fn weight(self) -> u8 {
        match self.kind() {
            Kind::Unknown => 0,
            Kind::Clear => self.0 - 1,
            Kind::Partly => 2,
            Kind::Cloudy => 3,
            Kind::Fog => 4,
            Kind::Rain => 5 + self.strength(),
            Kind::Sleet | Kind::Snow => 6 + self.strength(),
            Kind::Thunder => 9,
        }
    }

    /// The theme's icon for it.
    pub fn icon(self, night: bool) -> &'static str {
        match (self.0, night) {
            (1, false) => "weatherClear",
            (1, true) => "weatherClearNight",
            (2..=4, false) => "weatherPartlyCloudy",
            (2..=4, true) => "weatherPartlyCloudyNight",
            (7, _) => "weatherFog",
            (8 | 18, false) => "weatherShowers",
            (8 | 18, true) => "weatherShowersNight",
            (9 | 19, _) => "weatherRain",
            (10 | 20, _) => "weatherHeavyRain",
            (11 | 21, _) => "weatherThunder",
            (12..=14 | 22..=24, _) => "weatherSleet",
            (15..=17, false) => "weatherSnowShowers",
            (15..=17, true) => "weatherSnowShowersNight",
            (25..=27, _) => "weatherSnow",
            _ => "weatherCloudy",
        }
    }

    /// The theme's colour for it.
    pub fn color(self, night: bool) -> &'static str {
        match self.kind() {
            Kind::Clear | Kind::Partly => {
                if night {
                    "blue"
                } else {
                    "yellow"
                }
            }
            Kind::Thunder => "purple",
            Kind::Snow => "text",
            Kind::Rain => "blue",
            Kind::Sleet => "aqua",
            _ => "textSoft",
        }
    }

    /// The word other pills get; none when it isn't known.
    pub fn word(self) -> &'static str {
        match self.kind() {
            Kind::Unknown => "",
            Kind::Clear => "clear",
            Kind::Partly => "partly",
            Kind::Cloudy => "cloudy",
            Kind::Fog => "fog",
            Kind::Rain => "rain",
            Kind::Sleet => "sleet",
            Kind::Snow => "snow",
            Kind::Thunder => "thunder",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_worst_weather_weighs_the_most() {
        let weights: Vec<_> = (0..=28).map(|n| Symbol::new(f64::from(n)).weight()).collect();
        let right = [0, 0, 1, 2, 2, 3, 3, 4, 5, 6, 7, 9, 6, 7, 8, 6, 7, 8, 5, 6, 7, 9, 6, 7, 8, 6, 7, 8, 0];
        assert_eq!(weights, right);
    }

    #[test]
    fn a_code_that_isnt_known_is_no_weather() {
        for number in [0.0, -1.0, 28.0, 9999.0, f64::NAN] {
            assert_eq!(Symbol::new(number).word(), "");
        }
        assert_eq!(Symbol::new(27.0).word(), "snow");
    }
}
