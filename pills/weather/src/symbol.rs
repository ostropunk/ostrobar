//! The kinds of weather. The codes of all services are converted to SMHI's 27 symbols, called Wsymb2, because
//! these tell showers from rain and say how hard it falls.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Symbol(u8);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeatherKind {
    Unknown,
    Clear,
    PartlyCloudy,
    Cloudy,
    Fog,
    Rain,
    Sleet,
    Snow,
    Thunder,
}

impl Symbol {
    /// Makes a symbol from its number, 1 to 27. Any other number means that the weather isn't known.
    pub fn new(number: f64) -> Self {
        Self(if (1.0..28.0).contains(&number) { number as u8 } else { 0 })
    }

    pub fn number(self) -> u8 {
        self.0
    }

    pub fn kind(self) -> WeatherKind {
        match self.0 {
            1 | 2 => WeatherKind::Clear,
            3 | 4 => WeatherKind::PartlyCloudy,
            5 | 6 => WeatherKind::Cloudy,
            7 => WeatherKind::Fog,
            8..=10 | 18..=20 => WeatherKind::Rain,
            11 | 21 => WeatherKind::Thunder,
            12..=14 | 22..=24 => WeatherKind::Sleet,
            15..=17 | 25..=27 => WeatherKind::Snow,
            _ => WeatherKind::Unknown,
        }
    }

    /// Returns how hard it rains or snows: 0 is light, 1 is moderate and 2 is heavy.
    fn strength(self) -> u8 {
        match self.0 {
            8..=10 => self.0 - 8,
            12..=20 => (self.0 - 12) % 3,
            22..=27 => (self.0 - 22) % 3,
            _ => 0,
        }
    }

    /// Returns how much a symbol matters when one has to stand for a whole day. Thunder matters the most,
    /// then snow and sleet, rain, fog and clouds. Heavy rain or snow counts for more than light.
    pub fn weight(self) -> u8 {
        match self.kind() {
            WeatherKind::Unknown => 0,
            WeatherKind::Clear => self.0 - 1,
            WeatherKind::PartlyCloudy => 2,
            WeatherKind::Cloudy => 3,
            WeatherKind::Fog => 4,
            WeatherKind::Rain => 5 + self.strength(),
            WeatherKind::Sleet | WeatherKind::Snow => 6 + self.strength(),
            WeatherKind::Thunder => 9,
        }
    }

    /// Returns the name of the theme's icon.
    pub fn icon(self, is_night: bool) -> &'static str {
        match (self.0, is_night) {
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

    /// Returns the name of the theme's colour.
    pub fn color(self, is_night: bool) -> &'static str {
        match self.kind() {
            WeatherKind::Clear | WeatherKind::PartlyCloudy => {
                if is_night {
                    "blue"
                } else {
                    "yellow"
                }
            }
            WeatherKind::Thunder => "purple",
            WeatherKind::Snow => "text",
            WeatherKind::Rain => "blue",
            WeatherKind::Sleet => "aqua",
            _ => "textSoft",
        }
    }

    /// Returns the word that other pills get. It is empty if the weather isn't known.
    pub fn condition_for_other_pills(self) -> &'static str {
        match self.kind() {
            WeatherKind::Unknown => "",
            WeatherKind::Clear => "clear",
            WeatherKind::PartlyCloudy => "partly",
            WeatherKind::Cloudy => "cloudy",
            WeatherKind::Fog => "fog",
            WeatherKind::Rain => "rain",
            WeatherKind::Sleet => "sleet",
            WeatherKind::Snow => "snow",
            WeatherKind::Thunder => "thunder",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_worst_weather_weighs_the_most() {
        let weights: Vec<_> = (0..=28).map(|n| Symbol::new(f64::from(n)).weight()).collect();
        let expected =
            [0, 0, 1, 2, 2, 3, 3, 4, 5, 6, 7, 9, 6, 7, 8, 6, 7, 8, 5, 6, 7, 9, 6, 7, 8, 6, 7, 8, 0];
        assert_eq!(weights, expected);
    }

    #[test]
    fn a_code_that_isnt_known_is_no_weather() {
        for number in [0.0, -1.0, 28.0, 9999.0, f64::NAN] {
            assert_eq!(Symbol::new(number).condition_for_other_pills(), "");
        }
        assert_eq!(Symbol::new(27.0).condition_for_other_pills(), "snow");
    }
}
