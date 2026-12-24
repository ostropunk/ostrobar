//! The German service DWD, through Bright Sky.

use super::{Source, days_after, number, time};
use crate::{forecast::Step, symbol::Symbol};
use jiff::Timestamp;
use serde_json::Value as Json;

pub struct BrightSky;

impl Source for BrightSky {
    fn id(&self) -> &'static str {
        "brightsky"
    }

    fn title(&self) -> &'static str {
        "DWD (Bright Sky)"
    }

    fn address(&self, (lat, lon): (f64, f64), _: &str, hour: Timestamp) -> String {
        format!(
            "https://api.brightsky.dev/weather?lat={lat:.4}&lon={lon:.4}&date={hour}&last_date={}",
            days_after(hour, 8)
        )
    }

    fn read(&self, answer: &str) -> Option<Vec<Step>> {
        let answer: Json = serde_json::from_str(answer).ok()?;
        Some(answer["weather"].as_array()?.iter().filter_map(step).collect())
    }
}

fn step(step: &Json) -> Option<Step> {
    let temperature = step["temperature"].as_f64()?;
    // The service has kilometres per hour.
    let speed = |key: &str| step[key].as_f64().map(|v| v / 3.6);
    let wind = speed("wind_speed").unwrap_or(0.0);
    let rain = number(step, "precipitation");
    // Some stations don't measure the humidity. It is then calculated from the dew point.
    let damp = |celsius: f64| (17.625 * celsius / (243.04 + celsius)).exp();
    let from_dew = || step["dew_point"].as_f64().map(|dew| 100.0 * damp(dew) / damp(temperature));
    let humidity = step["relative_humidity"].as_f64().or_else(from_dew).unwrap_or(0.0);
    let text = |key: &str| step[key].as_str().unwrap_or_default();
    Some(Step {
        at: time(&step["timestamp"])?,
        temperature,
        wind,
        gust: speed("wind_gust_speed").unwrap_or(wind),
        from: number(step, "wind_direction"),
        rain,
        chance: number(step, "precipitation_probability"),
        humidity: humidity.min(100.0),
        symbol: Symbol::new(symbol(text("condition"), text("icon"), rain, number(step, "cloud_cover"))),
    })
}

/// Returns SMHI's symbol number for what falls, or for how the sky looks if nothing does.
fn symbol(condition: &str, icon: &str, rain: f64, clouds: f64) -> f64 {
    let hard = match rain {
        r if r < 0.5 => 0,
        r if r < 2.0 => 1,
        _ => 2,
    };
    let falls = matches!(condition, "rain" | "sleet" | "snow" | "hail" | "thunderstorm" | "fog");
    let symbol = match if falls { condition } else { icon } {
        "clear-day" | "clear-night" => 1,
        "partly-cloudy-day" | "partly-cloudy-night" => 3,
        "cloudy" if clouds >= 88.0 => 6,
        "cloudy" => 5,
        "fog" => 7,
        "rain" => 18 + hard,
        "sleet" | "hail" => 22 + hard,
        "snow" => 25 + hard,
        "thunderstorm" => 21,
        // The icon is "wind" or missing.
        _ if clouds < 30.0 => 2,
        _ if clouds < 70.0 => 3,
        _ => 5,
    };
    f64::from(symbol)
}
