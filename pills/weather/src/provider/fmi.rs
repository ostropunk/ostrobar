//! The Finnish service, which covers Scandinavia and the Baltic countries.

use super::{BuiltInProvider, days_after};
use crate::{forecast::ForecastStep, symbol::Symbol};
use jiff::Timestamp;
use std::collections::BTreeMap;

pub struct Fmi;

impl BuiltInProvider for Fmi {
    fn id(&self) -> &'static str {
        "fmi"
    }

    fn name(&self) -> &'static str {
        "FMI"
    }

    fn page(&self) -> &'static str {
        "https://en.ilmatieteenlaitos.fi/"
    }

    fn address(&self, (lat, lon): (f64, f64), _: &str, hour: Timestamp) -> String {
        format!(
            "https://opendata.fmi.fi/wfs?service=WFS&version=2.0.0&request=getFeature\
             &storedquery_id=fmi::forecast::edited::weather::scandinavia::point::simple\
             &latlon={lat:.4},{lon:.4}&timestep=60&starttime={hour}&endtime={}&parameters=Temperature,\
             WindSpeedMS,WindDirection,WindGust,Humidity,Precipitation1h,PoP,WeatherSymbol3",
            days_after(hour, 7)
        )
    }

    fn read(&self, answer: &str) -> Option<Vec<ForecastStep>> {
        Some(read_steps(answer))
    }
}

/// Reads the forecast. It is XML with one element for each number, and only the text inside a few tags is
/// needed.
fn read_steps(answer: &str) -> Vec<ForecastStep> {
    let mut values_by_time: BTreeMap<i64, BTreeMap<&str, f64>> = BTreeMap::new();
    for element in answer.split("<BsWfs:BsWfsElement").skip(1) {
        let text_in = |tag: &str| {
            let (_, rest) = element.split_once(&format!("<BsWfs:{tag}>"))?;
            rest.split_once('<').map(|(text, _)| text.trim())
        };
        let time = text_in("Time").and_then(|text| text.parse::<Timestamp>().ok());
        let value = text_in("ParameterValue")
            .and_then(|text| text.parse::<f64>().ok())
            .filter(|number| number.is_finite());
        if let (Some(time), Some(name), Some(value)) = (time, text_in("ParameterName"), value) {
            values_by_time.entry(time.as_millisecond()).or_default().insert(name, value);
        }
    }
    let read_step = |(time, values): (i64, BTreeMap<&str, f64>)| {
        let number_or_zero = |key: &str| values.get(key).copied().unwrap_or(0.0);
        let wind = number_or_zero("WindSpeedMS");
        Some(ForecastStep {
            at: time,
            temperature: *values.get("Temperature")?,
            wind,
            gust: values.get("WindGust").copied().unwrap_or(wind),
            from: number_or_zero("WindDirection"),
            rain: number_or_zero("Precipitation1h"),
            chance: number_or_zero("PoP"),
            humidity: number_or_zero("Humidity"),
            symbol: Symbol::new(symbol_number(number_or_zero("WeatherSymbol3"))),
        })
    };
    values_by_time.into_iter().filter_map(read_step).collect()
}

/// Converts the service's code, WeatherSymbol3, to SMHI's symbol number.
fn symbol_number(code: f64) -> f64 {
    let symbol = match code as i32 {
        1 => 1,
        2 => 3,
        3 => 6,
        code @ 21..=23 => code - 21 + 8,
        code @ 31..=33 => code - 31 + 18,
        code @ 41..=43 => code - 41 + 15,
        code @ 51..=53 => code - 51 + 25,
        61 | 62 => 11,
        63 | 64 => 21,
        code @ 71..=73 => code - 71 + 12,
        code @ 81..=83 => code - 81 + 22,
        91 | 92 => 7,
        _ => 0,
    };
    f64::from(symbol)
}
