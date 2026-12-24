//! The Swedish service, which covers the Nordic countries.

use super::{Source, number, time};
use crate::{forecast::Step, symbol::Symbol};
use jiff::Timestamp;
use serde_json::Value as Json;

pub struct Smhi;

impl Source for Smhi {
    fn id(&self) -> &'static str {
        "smhi"
    }

    fn title(&self) -> &'static str {
        "SMHI"
    }

    fn address(&self, (lat, lon): (f64, f64), _: &str, _: Timestamp) -> String {
        format!(
            "https://opendata-download-metfcst.smhi.se/api/category/snow1g/version/1\
             /geotype/point/lon/{lon:.4}/lat/{lat:.4}/data.json"
        )
    }

    fn read(&self, answer: &str) -> Option<Vec<Step>> {
        let answer: Json = serde_json::from_str(answer).ok()?;
        Some(answer["timeSeries"].as_array()?.iter().filter_map(step).collect())
    }
}

fn step(step: &Json) -> Option<Step> {
    let data = &step["data"];
    let wind = number(data, "wind_speed");
    Some(Step {
        at: time(&step["time"])?,
        temperature: data["air_temperature"].as_f64()?,
        wind,
        gust: data["wind_speed_of_gust"].as_f64().unwrap_or(wind),
        from: number(data, "wind_from_direction"),
        rain: number(data, "precipitation_amount_mean"),
        chance: number(data, "probability_of_precipitation"),
        humidity: number(data, "relative_humidity"),
        symbol: Symbol::new(number(data, "symbol_code")),
    })
}
