//! The Norwegian service, which covers the whole world.

use super::{BuiltInProvider, number_or_zero, time_ms};
use crate::{forecast::ForecastStep, symbol::Symbol};
use jiff::Timestamp;
use serde_json::Value as Json;

pub struct MetNorway;

impl BuiltInProvider for MetNorway {
    fn id(&self) -> &'static str {
        "metno"
    }

    fn name(&self) -> &'static str {
        "MET Norway"
    }

    fn page(&self) -> &'static str {
        "https://www.met.no/en"
    }

    fn wants_contact(&self) -> bool {
        true
    }

    fn address(&self, (lat, lon): (f64, f64), _: &str, _: Timestamp) -> String {
        format!("https://api.met.no/weatherapi/locationforecast/2.0/complete?lat={lat:.4}&lon={lon:.4}")
    }

    fn read(&self, answer: &str) -> Option<Vec<ForecastStep>> {
        let answer: Json = serde_json::from_str(answer).ok()?;
        Some(answer["properties"]["timeseries"].as_array()?.iter().filter_map(read_step).collect())
    }
}

fn read_step(json: &Json) -> Option<ForecastStep> {
    let data = &json["data"];
    let instant = &data["instant"]["details"];
    // The steps are one hour apart at first and then six. The amount that falls is taken for the same length
    // of time, so that the sum for a day is right.
    let period = ["next_1_hours", "next_6_hours", "next_12_hours"].iter().find_map(|key| data.get(key));
    let period = period.unwrap_or(&Json::Null);
    let wind = number_or_zero(instant, "wind_speed");
    Some(ForecastStep {
        at: time_ms(&json["time"])?,
        temperature: instant["air_temperature"].as_f64()?,
        wind,
        gust: instant["wind_speed_of_gust"].as_f64().unwrap_or(wind),
        from: number_or_zero(instant, "wind_from_direction"),
        rain: number_or_zero(&period["details"], "precipitation_amount"),
        chance: number_or_zero(&period["details"], "probability_of_precipitation"),
        humidity: number_or_zero(instant, "relative_humidity"),
        symbol: Symbol::new(symbol_number(period["summary"]["symbol_code"].as_str().unwrap_or_default())),
    })
}

/// Converts the service's code to SMHI's symbol number. A code looks like "lightrainshowers_day".
fn symbol_number(code: &str) -> f64 {
    let code = code.split('_').next().unwrap_or_default();
    let has_showers = code.contains("showers");
    if code.contains("thunder") {
        return if has_showers { 11.0 } else { 21.0 };
    }
    let (strength, kind) = match code {
        code if code.starts_with("light") => (0, &code[5..]),
        code if code.starts_with("heavy") => (2, &code[5..]),
        code => (1, code),
    };
    let symbol = match kind {
        "clearsky" => 1,
        "fair" => 2,
        "partlycloudy" => 3,
        "cloudy" => 5,
        "fog" => 7,
        "rainshowers" => 8 + strength,
        "sleetshowers" => 12 + strength,
        "snowshowers" => 15 + strength,
        "rain" => 18 + strength,
        "sleet" => 22 + strength,
        "snow" => 25 + strength,
        _ => 0,
    };
    f64::from(symbol)
}
