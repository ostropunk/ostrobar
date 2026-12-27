//! The German service DWD, through Bright Sky.

use super::{BuiltInProvider, days_after, number_or_zero, time_ms};
use crate::{forecast::ForecastStep, symbol::Symbol};
use jiff::Timestamp;
use serde_json::Value as Json;

pub struct BrightSky;

impl BuiltInProvider for BrightSky {
    fn id(&self) -> &'static str {
        "brightsky"
    }

    fn name(&self) -> &'static str {
        "DWD (Bright Sky)"
    }

    fn page(&self) -> &'static str {
        "https://brightsky.dev/"
    }

    fn address(&self, (lat, lon): (f64, f64), _: &str, hour: Timestamp) -> String {
        format!(
            "https://api.brightsky.dev/weather?lat={lat:.4}&lon={lon:.4}&date={hour}&last_date={}",
            days_after(hour, 8)
        )
    }

    fn read(&self, answer: &str) -> Option<Vec<ForecastStep>> {
        let answer: Json = serde_json::from_str(answer).ok()?;
        Some(answer["weather"].as_array()?.iter().filter_map(read_step).collect())
    }
}

fn read_step(json: &Json) -> Option<ForecastStep> {
    let temperature = json["temperature"].as_f64()?;
    // The service has kilometres per hour.
    let metres_per_second = |key: &str| json[key].as_f64().map(|v| v / 3.6);
    let wind = metres_per_second("wind_speed").unwrap_or(0.0);
    let rain = number_or_zero(json, "precipitation");
    // Some stations don't measure the humidity. It is then calculated from the dew point.
    let saturation = |celsius: f64| (17.625 * celsius / (243.04 + celsius)).exp();
    let humidity_from_dew_point = || {
        json["dew_point"].as_f64().map(|dew_point| 100.0 * saturation(dew_point) / saturation(temperature))
    };
    let humidity = json["relative_humidity"].as_f64().or_else(humidity_from_dew_point).unwrap_or(0.0);
    let text = |key: &str| json[key].as_str().unwrap_or_default();
    Some(ForecastStep {
        at: time_ms(&json["timestamp"])?,
        temperature,
        wind,
        gust: metres_per_second("wind_gust_speed").unwrap_or(wind),
        from: number_or_zero(json, "wind_direction"),
        rain,
        chance: number_or_zero(json, "precipitation_probability"),
        humidity: humidity.min(100.0),
        symbol: Symbol::new(symbol_number(
            text("condition"),
            text("icon"),
            rain,
            number_or_zero(json, "cloud_cover"),
        )),
    })
}

/// Returns SMHI's symbol number for what falls, or for how the sky looks if nothing does.
fn symbol_number(condition: &str, icon: &str, rain: f64, clouds: f64) -> f64 {
    let strength = match rain {
        r if r < 0.5 => 0,
        r if r < 2.0 => 1,
        _ => 2,
    };
    let condition_decides = matches!(condition, "rain" | "sleet" | "snow" | "hail" | "thunderstorm" | "fog");
    let symbol = match if condition_decides { condition } else { icon } {
        "clear-day" | "clear-night" => 1,
        "partly-cloudy-day" | "partly-cloudy-night" => 3,
        "cloudy" if clouds >= 88.0 => 6,
        "cloudy" => 5,
        "fog" => 7,
        "rain" => 18 + strength,
        "sleet" | "hail" => 22 + strength,
        "snow" => 25 + strength,
        "thunderstorm" => 21,
        // The icon is "wind" or missing.
        _ if clouds < 30.0 => 2,
        _ if clouds < 70.0 => 3,
        _ => 5,
    };
    f64::from(symbol)
}
