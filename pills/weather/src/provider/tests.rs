//! Reads made-up answers from every service.

use super::*;
use crate::forecast::{Forecast, ForecastLength, Hour};
use jiff::tz::TimeZone;
use ostrobar_pill::SunTimes;

const PLACE: (f64, f64) = (59.33, 18.07);
/// 2026-11-25 14:40 UTC.
const NOW: i64 = 1_795_617_600_000;

const SAMPLES: [(&str, &str); 5] = [
    ("smhi", include_str!("../../samples/smhi.json")),
    ("openmeteo", include_str!("../../samples/openmeteo.json")),
    ("metno", include_str!("../../samples/metno.json")),
    ("brightsky", include_str!("../../samples/brightsky.json")),
    ("fmi", include_str!("../../samples/fmi.xml")),
];

fn built_in_provider(id: &str) -> &'static dyn BuiltInProvider {
    let WeatherProvider::BuiltIn(provider) = WeatherProvider::from_id(id) else {
        panic!("{id} isn't one of ours")
    };
    provider
}

/// Reads made-up answers from every service and compares the result with `expected.json`.
#[test]
fn every_service_gives_the_expected_forecast() -> Result<(), Box<dyn std::error::Error>> {
    let expected: Json = serde_json::from_str(include_str!("../../samples/expected.json"))?;
    let zone = TimeZone::get("Europe/Stockholm")?;
    for (name, answer) in SAMPLES {
        let steps = read_forecast(built_in_provider(name), answer).ok_or(name)?;
        let forecast =
            Forecast::new(&steps, PLACE, NOW, &zone, ForecastLength { hours: 12, days: 7 }).ok_or(name)?;
        let expected_forecast = &expected[name];
        let assert_near = |value: f64, expected: &Json, quantity: &str| {
            let difference = expected.as_f64().map_or(f64::INFINITY, |number| (number - value).abs());
            assert!(difference < 0.051, "{name}: {quantity}: {value}, not {expected}");
        };
        let assert_hour = |hour: &Hour, expected: &Json| {
            let step = &hour.step;
            assert_eq!(Some(step.at), expected["t"].as_i64(), "{name}");
            let time = expected["t"].to_string();
            assert_eq!(
                Some(u64::from(step.symbol.number())),
                expected["symbol"].as_u64(),
                "{name}: symbol at {time}"
            );
            assert_eq!(Some(hour.is_night), expected["night"].as_bool(), "{name}: night at {time}");
            for (value, key) in [
                (step.temperature, "temp"),
                (step.feels_like(), "feels"),
                (step.wind, "wind"),
                (step.gust, "gust"),
                (step.from, "windDir"),
                (step.rain, "precip"),
                (step.chance, "precipProb"),
                (step.humidity, "humidity"),
            ] {
                assert_near(value, &expected[key], key);
            }
        };
        assert_hour(&forecast.now, &expected_forecast["now"]);
        let expected_hours = expected_forecast["hours"].as_array().ok_or("hours")?;
        assert_eq!(forecast.hours.len(), expected_hours.len(), "{name}");
        forecast.hours.iter().zip(expected_hours).for_each(|(hour, expected)| assert_hour(hour, expected));
        let expected_days = expected_forecast["days"].as_array().ok_or("days")?;
        assert_eq!(forecast.days.len(), expected_days.len(), "{name}");
        for (day, expected_day) in forecast.days.iter().zip(expected_days) {
            assert_eq!(Some(day.date.to_string().as_str()), expected_day["date"].as_str(), "{name}");
            assert_eq!(
                Some(u64::from(day.symbol.number())),
                expected_day["symbol"].as_u64(),
                "{name}: {}",
                day.date
            );
            assert_near(day.low, &expected_day["min"], "low");
            assert_near(day.high, &expected_day["max"], "high");
            assert_near(day.rain, &expected_day["precip"], "rain");
        }
        let SunTimes::RisesAndSets { rise, set } = forecast.sun else { return Err("no sun".into()) };
        assert_near(
            (rise - expected_forecast["sun"]["rise"].as_i64().unwrap_or(0)) as f64 / 1000.0,
            &Json::from(0),
            "sunrise",
        );
        assert_near(
            (set - expected_forecast["sun"]["set"].as_i64().unwrap_or(0)) as f64 / 1000.0,
            &Json::from(0),
            "sunset",
        );
    }
    Ok(())
}

#[test]
fn what_is_no_forecast_is_none() {
    for provider in WeatherProvider::ALL {
        for answer in
            ["", "{}", "null", "FIELD POINT OUT OF BOUNDS", "{\"hourly\": {\"time\": []}}", "<html>é</html>"]
        {
            assert_eq!(
                read_forecast(built_in_provider(provider.id()), answer),
                None,
                "{}: {answer}",
                provider.id()
            );
        }
    }
    // A step without a temperature is left out, and no value is made up for it.
    let answer = r#"{"timeSeries": [{"time": "2026-11-25T14:00:00Z", "data": {}}, {"time": "2026-11-25T15:00:00Z", "data": {"air_temperature": 2}}]}"#;
    assert_eq!(read_forecast(built_in_provider("smhi"), answer).map(|steps| steps.len()), Some(1));
}

#[test]
fn the_address_has_the_place_and_this_hour() {
    let addresses = WeatherProvider::ALL.map(|provider| {
        built_in_provider(provider.id()).address(
            (59.330_04, -18.07),
            "icon seamless&x",
            Timestamp::from_second(1_795_615_200).unwrap_or_default(),
        )
    });
    assert!(addresses.iter().all(|address| address.starts_with("https://")
        && address.contains("59.3300")
        && address.contains("-18.0700")));
    assert!(addresses.iter().all(|address| !address.contains(' ')), "{addresses:?}");
    assert!(addresses[1].ends_with("&models=icon%20seamless%26x"));
    assert!(addresses[3].ends_with("&date=2026-11-25T14:00:00Z&last_date=2026-12-03T14:00:00Z"));
}
