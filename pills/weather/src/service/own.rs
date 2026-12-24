//! Reads the forecast from one of the user's own providers: docs/reference/providers.md. The values are
//! checked, because the program may be anything.

use crate::{forecast::Step, symbol::Symbol};
use serde_json::Value as Json;

const HOUR: i64 = 60 * 60 * 1000;
/// How far ahead the forecast is read, in milliseconds.
const AHEAD: i64 = 31 * 24 * HOUR;
/// The most steps that are read.
const MOST: usize = 24 * 31;

/// Returns None if there is no step that can be used. Steps with a time that is long gone or far ahead are
/// left out. The provider may have given seconds instead of milliseconds.
pub fn read(answer: &Json, now: i64) -> Option<Vec<Step>> {
    let mut steps: Vec<_> = answer["forecast"].as_array()?.iter().filter_map(step).collect();
    steps.retain(|step| (now - 2 * HOUR..now + AHEAD).contains(&step.at));
    steps.sort_by_key(|step| step.at);
    steps.dedup_by_key(|step| step.at);
    steps.truncate(MOST);
    Some(steps).filter(|steps| !steps.is_empty())
}

fn step(of: &Json) -> Option<Step> {
    let within = |key: &str, least: f64, most: f64| of[key].as_f64().filter(|n| (least..=most).contains(n));
    let share = |key: &str| of[key].as_f64().unwrap_or(0.0).clamp(0.0, 100.0);
    let wind = within("wind", 0.0, 150.0).unwrap_or(0.0);
    Some(Step {
        at: of["at"].as_i64().filter(|at| *at > 0)?,
        temperature: within("temperature", -100.0, 100.0)?,
        wind,
        gust: within("gust", wind, 200.0).unwrap_or(wind),
        from: of["from"].as_f64().unwrap_or(0.0).rem_euclid(360.0),
        rain: within("rain", 0.0, 1000.0).unwrap_or(0.0),
        chance: share("chance"),
        humidity: share("humidity"),
        symbol: Symbol::new(sky(of["sky"].as_str().unwrap_or_default())),
    })
}

/// Converts a word for the weather to SMHI's symbol number, or 0 for a word that isn't known.
fn sky(word: &str) -> f64 {
    // The three strengths follow each other in SMHI's numbers.
    let (hard, what) = if let Some(rest) = word.strip_prefix("light") {
        (Some(0.0), rest)
    } else if let Some(rest) = word.strip_prefix("heavy") {
        (Some(2.0), rest)
    } else {
        (None, word)
    };
    let falls = match what.to_ascii_lowercase().as_str() {
        "showers" => 8.0,
        "sleetshowers" => 12.0,
        "snowshowers" => 15.0,
        "rain" => 18.0,
        "sleet" => 22.0,
        "snow" => 25.0,
        _ => 0.0,
    };
    if falls > 0.0 {
        return falls + hard.unwrap_or(1.0);
    }
    match word {
        "clear" => 1.0,
        "mostlyClear" => 2.0,
        "partlyCloudy" => 3.0,
        "cloudy" => 5.0,
        "overcast" => 6.0,
        "fog" => 7.0,
        "thunderShowers" => 11.0,
        "thunder" => 21.0,
        _ => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_forecast_with_and_without_faults() {
        let answer = json!({ "forecast": [
            { "at": 2000, "temperature": 3, "sky": "heavySnowShowers", "wind": 5, "gust": 2, "chance": 400, "from": -90 },
            { "at": 1000, "temperature": 2.5, "sky": "lightRain", "rain": 0.2, "gust": 8, "humidity": 85 },
            { "at": 1000, "temperature": 9 },
            { "at": 3000 },
            { "at": "soon", "temperature": 1 },
            { "at": 4000, "temperature": 5000 },
            { "at": AHEAD * 2, "temperature": 1 },
            7,
        ] });
        let steps = read(&answer, 1500).unwrap_or_default();
        let [first, second] = steps.as_slice() else { panic!("{steps:?}") };
        assert_eq!((first.at, first.temperature, first.symbol.number()), (1000, 2.5, 18));
        assert_eq!((first.gust, first.rain, first.humidity), (8.0, 0.2, 85.0));
        assert_eq!(
            (second.symbol.number(), second.gust, second.chance, second.from),
            (17, 5.0, 100.0, 270.0)
        );
        for nothing in [json!({}), json!({ "forecast": [] }), json!({ "forecast": "rain" }), json!([1])] {
            assert_eq!(read(&nothing, 1500), None);
        }
    }

    #[test]
    fn fuzz() {
        let example = r#"{"forecast": [{"at": 1000, "temperature": 2.5, "sky": "lightRain", "wind": 4, "from": -9e99}]}"#;
        let words = [r#"{"at": 5, "temperature": "#, "-1e308", "9223372036854775807", "[", "null", "}, "];
        ostrobar_fuzz::fuzz("own-weather", &[example], &words, |input| {
            for step in
                serde_json::from_slice(input).ok().and_then(|answer| read(&answer, 1500)).unwrap_or_default()
            {
                assert!(
                    step.temperature.is_finite()
                        && step.gust >= step.wind
                        && (0.0..=360.0).contains(&step.from)
                );
            }
        });
    }

    #[test]
    fn every_word_in_the_docs_is_known() {
        let docs = include_str!("../../../../docs/reference/providers.md");
        let line = docs.lines().find(|line| line.starts_with("| `sky`")).unwrap_or_default();
        let words: Vec<_> =
            line.split('`').skip(3).step_by(2).filter(|w| !matches!(*w, "light" | "heavy")).collect();
        assert!(words.len() > 14, "{words:?}");
        assert!(words.iter().all(|word| sky(word) > 0.0), "{words:?}");
    }
}
