//! The Finnish service, which covers Scandinavia and the Baltic countries.

use super::{Source, days_after};
use crate::{forecast::Step, symbol::Symbol};
use jiff::Timestamp;
use std::collections::BTreeMap;

pub struct Fmi;

impl Source for Fmi {
    fn id(&self) -> &'static str {
        "fmi"
    }

    fn title(&self) -> &'static str {
        "FMI"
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

    fn read(&self, answer: &str) -> Option<Vec<Step>> {
        Some(steps(answer))
    }
}

/// Reads the forecast. It is XML with one element for each number, and only the text inside a few tags is
/// needed.
fn steps(answer: &str) -> Vec<Step> {
    let mut times: BTreeMap<i64, BTreeMap<&str, f64>> = BTreeMap::new();
    for element in answer.split("<BsWfs:BsWfsElement").skip(1) {
        let inside = |tag: &str| {
            let (_, rest) = element.split_once(&format!("<BsWfs:{tag}>"))?;
            rest.split_once('<').map(|(text, _)| text.trim())
        };
        let at = inside("Time").and_then(|t| t.parse::<Timestamp>().ok());
        let value = inside("ParameterValue").and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite());
        if let (Some(at), Some(name), Some(value)) = (at, inside("ParameterName"), value) {
            times.entry(at.as_millisecond()).or_default().insert(name, value);
        }
    }
    let one = |(at, all): (i64, BTreeMap<&str, f64>)| {
        let number = |key: &str| all.get(key).copied().unwrap_or(0.0);
        let wind = number("WindSpeedMS");
        Some(Step {
            at,
            temperature: *all.get("Temperature")?,
            wind,
            gust: all.get("WindGust").copied().unwrap_or(wind),
            from: number("WindDirection"),
            rain: number("Precipitation1h"),
            chance: number("PoP"),
            humidity: number("Humidity"),
            symbol: Symbol::new(symbol(number("WeatherSymbol3"))),
        })
    };
    times.into_iter().filter_map(one).collect()
}

/// Converts the service's code, WeatherSymbol3, to SMHI's symbol number.
fn symbol(code: f64) -> f64 {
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
