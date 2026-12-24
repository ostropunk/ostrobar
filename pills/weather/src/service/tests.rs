//! Reads made-up answers from every service.

use super::*;
use crate::forecast::{Forecast, Hour, Shown};
use jiff::tz::TimeZone;
use ostrobar_pill::Sun;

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

fn built_in(id: &str) -> &'static dyn Source {
    let Service::BuiltIn(source) = Service::named(id) else { panic!("{id} isn't one of ours") };
    source
}

/// Reads made-up answers from every service and compares the result with `expected.json`.
#[test]
fn every_service_gives_what_the_qml_bar_got() -> Result<(), Box<dyn std::error::Error>> {
    let expected: Json = serde_json::from_str(include_str!("../../samples/expected.json"))?;
    let zone = TimeZone::get("Europe/Stockholm")?;
    for (name, answer) in SAMPLES {
        let steps = read(built_in(name), answer).ok_or(name)?;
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
        near((rise - right["sun"]["rise"].as_i64().unwrap_or(0)) as f64 / 1000.0, &Json::from(0), "sunrise");
        near((set - right["sun"]["set"].as_i64().unwrap_or(0)) as f64 / 1000.0, &Json::from(0), "sunset");
    }
    Ok(())
}

#[test]
fn what_is_no_forecast_is_none() {
    for service in Service::ALL {
        for answer in
            ["", "{}", "null", "FIELD POINT OUT OF BOUNDS", "{\"hourly\": {\"time\": []}}", "<html>é</html>"]
        {
            assert_eq!(read(built_in(service.id()), answer), None, "{}: {answer}", service.id());
        }
    }
    // A step without a temperature is left out, and no value is made up for it.
    let two = r#"{"timeSeries": [{"time": "2026-11-25T14:00:00Z", "data": {}}, {"time": "2026-11-25T15:00:00Z", "data": {"air_temperature": 2}}]}"#;
    assert_eq!(read(built_in("smhi"), two).map(|s| s.len()), Some(1));
}

#[test]
fn its_asked_for_the_place_and_from_this_hour() {
    let all = Service::ALL.map(|service| {
        built_in(service.id()).address(
            (59.330_04, -18.07),
            "icon seamless&x",
            Timestamp::from_second(1_795_615_200).unwrap_or_default(),
        )
    });
    assert!(all.iter().all(|a| a.starts_with("https://") && a.contains("59.3300") && a.contains("-18.0700")));
    assert!(all.iter().all(|a| !a.contains(' ')), "{all:?}");
    assert!(all[1].ends_with("&models=icon%20seamless%26x"));
    assert!(all[3].ends_with("&date=2026-11-25T14:00:00Z&last_date=2026-12-03T14:00:00Z"));
}
