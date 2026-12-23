//! The weather services: their addresses, and how to read their answers. None of them needs an account or a
//! key.

use crate::{forecast::Step, symbol::Symbol};
use jiff::Timestamp;
use ostrobar_pill::web;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Service {
    /// The Swedish service, which covers the Nordic countries.
    Smhi,
    /// Covers the whole world. It can also use the model of a national weather service.
    OpenMeteo,
    /// The Norwegian service, which covers the whole world.
    MetNorway,
    /// The German service DWD, through Bright Sky.
    BrightSky,
    /// The Finnish service, which covers Scandinavia and the Baltic countries.
    Fmi,
}

const HOUR: i64 = 60 * 60;

impl Service {
    /// All services, with their names in the config.
    pub const ALL: [(Self, &'static str); 5] = [
        (Self::Smhi, "smhi"),
        (Self::OpenMeteo, "openmeteo"),
        (Self::MetNorway, "metno"),
        (Self::BrightSky, "brightsky"),
        (Self::Fmi, "fmi"),
    ];

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|(_, n)| *n == name).map(|(service, _)| *service)
    }

    pub fn name(self) -> &'static str {
        Self::ALL.iter().find(|(service, _)| *service == self).map_or("", |(_, name)| name)
    }

    /// Returns the service that is made for a country, given as a code such as "SE". For other countries it
    /// returns one that covers the whole world.
    pub fn of(country: &str) -> Self {
        match country {
            "SE" => Self::Smhi,
            "NO" => Self::MetNorway,
            "FI" | "EE" | "LV" | "LT" => Self::Fmi,
            "DE" => Self::BrightSky,
            _ => Self::OpenMeteo,
        }
    }

    /// Returns the name that the service uses for itself.
    pub fn title(self) -> &'static str {
        match self {
            Self::Smhi => "SMHI",
            Self::OpenMeteo => "Open-Meteo",
            Self::MetNorway => "MET Norway",
            Self::BrightSky => "DWD (Bright Sky)",
            Self::Fmi => "FMI",
        }
    }

    /// Returns the address of the forecast for a place from `now` on, which is in milliseconds. `model` is
    /// only for Open-Meteo, and is empty for its usual one.
    pub fn address(self, (lat, lon): (f64, f64), model: &str, now: i64) -> String {
        // The start of the current hour, in seconds.
        let start = now.div_euclid(HOUR * 1000) * HOUR;
        let time = |seconds| Timestamp::from_second(seconds).unwrap_or_default().to_string();
        let end = |days: i64| time(start + days * 24 * HOUR);
        match self {
            Self::Smhi => format!(
                "https://opendata-download-metfcst.smhi.se/api/category/snow1g/version/1\
                 /geotype/point/lon/{lon:.4}/lat/{lat:.4}/data.json"
            ),
            Self::OpenMeteo => {
                let model =
                    if model.is_empty() { String::new() } else { format!("&models={}", web::escaped(model)) };
                format!(
                    "https://api.open-meteo.com/v1/forecast?latitude={lat:.4}&longitude={lon:.4}&forecast_days=8\
                     &timezone=UTC&wind_speed_unit=ms&timeformat=unixtime&hourly=temperature_2m,\
                     relative_humidity_2m,precipitation,precipitation_probability,weather_code,wind_speed_10m,\
                     wind_direction_10m,wind_gusts_10m{model}"
                )
            }
            Self::MetNorway => format!(
                "https://api.met.no/weatherapi/locationforecast/2.0/complete?lat={lat:.4}&lon={lon:.4}"
            ),
            Self::BrightSky => format!(
                "https://api.brightsky.dev/weather?lat={lat:.4}&lon={lon:.4}&date={}&last_date={}",
                time(start),
                end(8)
            ),
            Self::Fmi => format!(
                "https://opendata.fmi.fi/wfs?service=WFS&version=2.0.0&request=getFeature\
                 &storedquery_id=fmi::forecast::edited::weather::scandinavia::point::simple\
                 &latlon={lat:.4},{lon:.4}&timestep=60&starttime={}&endtime={}&parameters=Temperature,\
                 WindSpeedMS,WindDirection,WindGust,Humidity,Precipitation1h,PoP,WeatherSymbol3",
                time(start),
                end(7)
            ),
        }
    }

    /// Reads the service's answer. The steps are in order of time. Returns None if the answer isn't a
    /// forecast.
    pub fn read(self, answer: &str) -> Option<Vec<Step>> {
        let mut steps = match self {
            Self::Fmi => fmi(answer),
            _ => {
                let answer: Json = serde_json::from_str(answer).ok()?;
                match self {
                    Self::Smhi => answer["timeSeries"].as_array()?.iter().filter_map(smhi).collect(),
                    Self::OpenMeteo => open_meteo(&answer["hourly"])?,
                    Self::MetNorway => {
                        answer["properties"]["timeseries"].as_array()?.iter().filter_map(met_norway).collect()
                    }
                    _ => answer["weather"].as_array()?.iter().filter_map(bright_sky).collect(),
                }
            }
        };
        steps.sort_by_key(|s| s.at);
        Some(steps).filter(|s| !s.is_empty())
    }
}

fn time(at: &Json) -> Option<i64> {
    at.as_str()?.parse::<Timestamp>().ok().map(|t| t.as_millisecond())
}

/// Returns a number. If the service doesn't have it, the card treats it as 0.
fn number(of: &Json, key: &str) -> f64 {
    of[key].as_f64().unwrap_or(0.0)
}

fn smhi(step: &Json) -> Option<Step> {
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

/// Reads Open-Meteo's answer. It has one list for each kind of value, and not one object for each time.
fn open_meteo(hourly: &Json) -> Option<Vec<Step>> {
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

fn met_norway(step: &Json) -> Option<Step> {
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
        symbol: Symbol::new(met_norway_symbol(next["summary"]["symbol_code"].as_str().unwrap_or_default())),
    })
}

/// Converts MET Norway's code to SMHI's symbol number. A code looks like "lightrainshowers_day".
fn met_norway_symbol(code: &str) -> f64 {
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

fn bright_sky(step: &Json) -> Option<Step> {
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
        symbol: Symbol::new(bright_sky_symbol(
            text("condition"),
            text("icon"),
            rain,
            number(step, "cloud_cover"),
        )),
    })
}

/// Returns SMHI's symbol number for what falls, or for how the sky looks if nothing does.
fn bright_sky_symbol(condition: &str, icon: &str, rain: f64, clouds: f64) -> f64 {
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

/// Reads FMI's answer. It is XML with one element for each number, and only the text inside a few tags is
/// needed.
fn fmi(answer: &str) -> Vec<Step> {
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
            symbol: Symbol::new(fmi_symbol(number("WeatherSymbol3"))),
        })
    };
    times.into_iter().filter_map(one).collect()
}

/// Converts FMI's code, WeatherSymbol3, to SMHI's symbol number.
fn fmi_symbol(code: f64) -> f64 {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forecast::{Forecast, Hour, Shown};
    use jiff::tz::TimeZone;
    use ostrobar_pill::Sun;

    const PLACE: (f64, f64) = (59.33, 18.07);
    /// 2026-11-25 14:40 UTC.
    const NOW: i64 = 1_795_617_600_000;

    const SAMPLES: [(&str, &str); 5] = [
        ("smhi", include_str!("../samples/smhi.json")),
        ("openmeteo", include_str!("../samples/openmeteo.json")),
        ("metno", include_str!("../samples/metno.json")),
        ("brightsky", include_str!("../samples/brightsky.json")),
        ("fmi", include_str!("../samples/fmi.xml")),
    ];

    /// Reads made-up answers from every service and compares the result with `expected.json`.
    #[test]
    fn every_service_gives_what_the_qml_bar_got() -> Result<(), Box<dyn std::error::Error>> {
        let expected: Json = serde_json::from_str(include_str!("../samples/expected.json"))?;
        let zone = TimeZone::get("Europe/Stockholm")?;
        for (name, answer) in SAMPLES {
            let steps = Service::named(name).and_then(|s| s.read(answer)).ok_or(name)?;
            let got = Forecast::new(&steps, PLACE, NOW, &zone, Shown { hours: 12, days: 7 }).ok_or(name)?;
            let right = &expected[name];
            let near = |got: f64, right: &Json, what: &str| {
                let off = right.as_f64().map_or(f64::INFINITY, |r| (r - got).abs());
                assert!(off < 0.051, "{name}: {what}: {got}, not {right}");
            };
            let hour = |got: &Hour, right: &Json| {
                let s = &got.step;
                assert_eq!(Some(s.at), right["t"].as_i64(), "{name}");
                let at = right["t"].to_string();
                assert_eq!(
                    Some(u64::from(s.symbol.number())),
                    right["symbol"].as_u64(),
                    "{name}: symbol at {at}"
                );
                assert_eq!(Some(got.night), right["night"].as_bool(), "{name}: night at {at}");
                for (value, key) in [
                    (s.temperature, "temp"),
                    (s.feels(), "feels"),
                    (s.wind, "wind"),
                    (s.gust, "gust"),
                    (s.from, "windDir"),
                    (s.rain, "precip"),
                    (s.chance, "precipProb"),
                    (s.humidity, "humidity"),
                ] {
                    near(value, &right[key], key);
                }
            };
            hour(&got.now, &right["now"]);
            let hours = right["hours"].as_array().ok_or("hours")?;
            assert_eq!(got.hours.len(), hours.len(), "{name}");
            got.hours.iter().zip(hours).for_each(|(got, right)| hour(got, right));
            let days = right["days"].as_array().ok_or("days")?;
            assert_eq!(got.days.len(), days.len(), "{name}");
            for (day, right) in got.days.iter().zip(days) {
                assert_eq!(Some(day.date.to_string().as_str()), right["date"].as_str(), "{name}");
                assert_eq!(
                    Some(u64::from(day.symbol.number())),
                    right["symbol"].as_u64(),
                    "{name}: {}",
                    day.date
                );
                near(day.low, &right["min"], "low");
                near(day.high, &right["max"], "high");
                near(day.rain, &right["precip"], "rain");
            }
            let Sun::Rises { rise, set } = got.sun else { return Err("no sun".into()) };
            near(
                (rise - right["sun"]["rise"].as_i64().unwrap_or(0)) as f64 / 1000.0,
                &Json::from(0),
                "sunrise",
            );
            near((set - right["sun"]["set"].as_i64().unwrap_or(0)) as f64 / 1000.0, &Json::from(0), "sunset");
        }
        Ok(())
    }

    #[test]
    fn what_is_no_forecast_is_none() {
        for (service, _) in Service::ALL {
            for answer in [
                "",
                "{}",
                "null",
                "FIELD POINT OUT OF BOUNDS",
                "{\"hourly\": {\"time\": []}}",
                "<html>é</html>",
            ] {
                assert_eq!(service.read(answer), None, "{service:?}: {answer}");
            }
        }
        // A step without a temperature is left out, and no value is made up for it.
        let two = r#"{"timeSeries": [{"time": "2026-11-25T14:00:00Z", "data": {}}, {"time": "2026-11-25T15:00:00Z", "data": {"air_temperature": 2}}]}"#;
        assert_eq!(Service::Smhi.read(two).map(|s| s.len()), Some(1));
    }

    #[test]
    fn its_asked_for_the_place_and_from_this_hour() {
        let all =
            Service::ALL.map(|(service, _)| service.address((59.330_04, -18.07), "icon seamless&x", NOW));
        assert!(
            all.iter().all(|a| a.starts_with("https://") && a.contains("59.3300") && a.contains("-18.0700"))
        );
        assert!(all.iter().all(|a| !a.contains(' ')), "{all:?}");
        assert!(all[1].ends_with("&models=icon%20seamless%26x"));
        assert!(all[3].ends_with("&date=2026-11-25T14:00:00Z&last_date=2026-12-03T14:00:00Z"));
    }
}
