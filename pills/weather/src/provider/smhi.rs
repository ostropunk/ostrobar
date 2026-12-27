//! The Swedish service, which covers the Nordic countries.

use super::{BuiltInProvider, number_or_zero, time_ms};
use crate::{forecast::ForecastStep, symbol::Symbol};
use jiff::Timestamp;
use serde_json::Value as Json;

pub struct Smhi;

impl BuiltInProvider for Smhi {
    fn id(&self) -> &'static str {
        "smhi"
    }

    fn name(&self) -> &'static str {
        "SMHI"
    }

    fn page(&self) -> &'static str {
        "https://www.smhi.se/"
    }

    fn address(&self, (lat, lon): (f64, f64), _: &str, _: Timestamp) -> String {
        format!(
            "https://opendata-download-metfcst.smhi.se/api/category/snow1g/version/1\
             /geotype/point/lon/{lon:.4}/lat/{lat:.4}/data.json"
        )
    }

    fn read(&self, answer: &str) -> Option<Vec<ForecastStep>> {
        let answer: Json = serde_json::from_str(answer).ok()?;
        Some(answer["timeSeries"].as_array()?.iter().filter_map(read_step).collect())
    }
}

fn read_step(json: &Json) -> Option<ForecastStep> {
    let data = &json["data"];
    let wind = number_or_zero(data, "wind_speed");
    Some(ForecastStep {
        at: time_ms(&json["time"])?,
        temperature: data["air_temperature"].as_f64()?,
        wind,
        gust: data["wind_speed_of_gust"].as_f64().unwrap_or(wind),
        from: number_or_zero(data, "wind_from_direction"),
        rain: number_or_zero(data, "precipitation_amount_mean"),
        chance: number_or_zero(data, "probability_of_precipitation"),
        humidity: number_or_zero(data, "relative_humidity"),
        symbol: Symbol::new(number_or_zero(data, "symbol_code")),
    })
}
