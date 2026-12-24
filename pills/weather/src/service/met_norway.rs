//! The Norwegian service, which covers the whole world.

use super::{Source, number, time};
use crate::{forecast::Step, symbol::Symbol};
use jiff::Timestamp;
use serde_json::Value as Json;

pub struct MetNorway;

impl Source for MetNorway {
    fn id(&self) -> &'static str {
        "metno"
    }

    fn title(&self) -> &'static str {
        "MET Norway"
    }

    fn wants_contact(&self) -> bool {
        true
    }

    fn address(&self, (lat, lon): (f64, f64), _: &str, _: Timestamp) -> String {
        format!("https://api.met.no/weatherapi/locationforecast/2.0/complete?lat={lat:.4}&lon={lon:.4}")
    }

    fn read(&self, answer: &str) -> Option<Vec<Step>> {
        let answer: Json = serde_json::from_str(answer).ok()?;
        Some(answer["properties"]["timeseries"].as_array()?.iter().filter_map(step).collect())
    }
}

fn step(step: &Json) -> Option<Step> {
    let data = &step["data"];
    let now = &data["instant"]["details"];
    // The steps are one hour apart at first and then six. The amount that falls is taken for the same length
    // of time, so that the sum for a day is right.
    let next = ["next_1_hours", "next_6_hours", "next_12_hours"].iter().find_map(|key| data.get(key));
    let next = next.unwrap_or(&Json::Null);
    let wind = number(now, "wind_speed");
    Some(Step {
        at: time(&step["time"])?,
        temperature: now["air_temperature"].as_f64()?,
        wind,
        gust: now["wind_speed_of_gust"].as_f64().unwrap_or(wind),
        from: number(now, "wind_from_direction"),
        rain: number(&next["details"], "precipitation_amount"),
        chance: number(&next["details"], "probability_of_precipitation"),
        humidity: number(now, "relative_humidity"),
        symbol: Symbol::new(symbol(next["summary"]["symbol_code"].as_str().unwrap_or_default())),
    })
}

/// Converts the service's code to SMHI's symbol number. A code looks like "lightrainshowers_day".
fn symbol(code: &str) -> f64 {
    let code = code.split('_').next().unwrap_or_default();
    let showers = code.contains("showers");
    if code.contains("thunder") {
        return if showers { 11.0 } else { 21.0 };
    }
    let (hard, what) = match code {
        code if code.starts_with("light") => (0, &code[5..]),
        code if code.starts_with("heavy") => (2, &code[5..]),
        code => (1, code),
    };
    let symbol = match what {
        "clearsky" => 1,
        "fair" => 2,
        "partlycloudy" => 3,
        "cloudy" => 5,
        "fog" => 7,
        "rainshowers" => 8 + hard,
        "sleetshowers" => 12 + hard,
        "snowshowers" => 15 + hard,
        "rain" => 18 + hard,
        "sleet" => 22 + hard,
        "snow" => 25 + hard,
        _ => 0,
    };
    f64::from(symbol)
}
