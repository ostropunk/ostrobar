//! Covers the whole world. It can also use the model of a national weather service.

use super::Source;
use crate::{forecast::Step, symbol::Symbol};
use jiff::Timestamp;
use ostrobar_pill::web;
use serde_json::Value as Json;

pub struct OpenMeteo;

impl Source for OpenMeteo {
    fn id(&self) -> &'static str {
        "openmeteo"
    }

    fn title(&self) -> &'static str {
        "Open-Meteo"
    }

    fn has_models(&self) -> bool {
        true
    }

    fn address(&self, (lat, lon): (f64, f64), model: &str, _: Timestamp) -> String {
        let model =
            if model.is_empty() { String::new() } else { format!("&models={}", web::percent_encode(model)) };
        format!(
            "https://api.open-meteo.com/v1/forecast?latitude={lat:.4}&longitude={lon:.4}&forecast_days=8\
             &timezone=UTC&wind_speed_unit=ms&timeformat=unixtime&hourly=temperature_2m,\
             relative_humidity_2m,precipitation,precipitation_probability,weather_code,wind_speed_10m,\
             wind_direction_10m,wind_gusts_10m{model}"
        )
    }

    fn read(&self, answer: &str) -> Option<Vec<Step>> {
        let answer: Json = serde_json::from_str(answer).ok()?;
        steps(&answer["hourly"])
    }
}

/// Reads the forecast. It has one list for each kind of value, and not one object for each time.
fn steps(hourly: &Json) -> Option<Vec<Step>> {
    let one = |(i, at): (usize, &Json)| {
        let get = |key: &str| hourly[key].get(i).and_then(Json::as_f64);
        let number = |key: &str| get(key).unwrap_or(0.0);
        let wind = number("wind_speed_10m");
        Some(Step {
            at: at.as_i64()? * 1000,
            temperature: get("temperature_2m")?,
            wind,
            gust: get("wind_gusts_10m").unwrap_or(wind),
            from: number("wind_direction_10m"),
            rain: number("precipitation"),
            chance: number("precipitation_probability"),
            humidity: number("relative_humidity_2m"),
            symbol: Symbol::new(wmo(get("weather_code"))),
        })
    };
    Some(hourly["time"].as_array()?.iter().enumerate().filter_map(one).collect())
}

/// Converts a weather code from the World Meteorological Organization to SMHI's symbol number.
fn wmo(code: Option<f64>) -> f64 {
    let symbol = match code.map_or(-1, |c| c as i32) {
        0 => 1,
        1 => 2,
        2 => 3,
        3 => 6,
        45 | 48 => 7,
        51 | 53 | 61 => 18,
        55 | 63 => 19,
        65 => 20,
        56 | 66 => 22,
        57 | 67 => 23,
        71 | 77 => 25,
        73 => 26,
        75 => 27,
        80 => 8,
        81 => 9,
        82 => 10,
        85 => 15,
        86 => 16,
        95 => 21,
        96 | 99 => 11,
        _ => 0,
    };
    f64::from(symbol)
}
