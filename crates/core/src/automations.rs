//! Works out when an automation in config.json's `"automations"` is active, from its times, its days, the
//! weather, the calendar and the open windows. The bar decides what the automation then does.

use crate::{Object, sun::Sun};
use jiff::{
    Timestamp, ToSpan,
    civil::{Date, Weekday},
    tz::TimeZone,
};
use serde::Deserialize;
use serde_json::Value as Json;
use std::collections::BTreeMap;

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
const WEATHERS: [&str; 8] = ["clear", "partly", "cloudy", "fog", "rain", "sleet", "snow", "thunder"];
/// How many hours ahead the forecast is searched. `WITHIN` is used if the automation doesn't say, and
/// `FARTHEST` is the most it can ask for.
const WITHIN: f64 = 3.0;
const FARTHEST: f64 = 12.0;

/// The current weather, as a pill answers it.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(default)]
pub struct Weather {
    pub condition: String,
    /// In °C.
    #[serde(alias = "temp")]
    pub temperature: Option<f64>,
    pub hours: Vec<Hour>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Hour {
    /// Milliseconds since 1970.
    pub at: i64,
    pub condition: String,
}

/// An event in the calendar, as a pill answers it.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Event {
    pub title: String,
    pub calendar: String,
    /// Milliseconds since 1970, and so is `end`.
    pub start: i64,
    pub end: i64,
    pub all_day: bool,
}

/// The current state that the automations are compared with.
#[derive(Debug, Clone)]
pub struct Now {
    /// The current time, in milliseconds since 1970.
    pub at: i64,
    pub zone: TimeZone,
    /// The latitude and longitude of the bar's location, for sunrise and sunset.
    pub place: Option<(f64, f64)>,
    pub weather: Weather,
    pub events: Vec<Event>,
    /// When a window of an `"app"` was first seen open, in milliseconds since 1970. The keys are from
    /// [`app_key`]. An app without an open window isn't here.
    pub apps: BTreeMap<String, i64>,
}

/// An automation that is active now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Holds {
    /// The place of the automation in the list, from 0.
    pub index: usize,
    pub start: i64,
    pub end: i64,
    /// The conditions other than the time that make the automation active. If they change, such as to another
    /// kind of weather, it counts as a new start.
    why: String,
}

impl Holds {
    /// Identifies the automation and this start of it. What the user sets by hand stays until the stamp
    /// changes.
    pub fn stamp(&self) -> String {
        format!("{}@{}:{}", self.index, self.start / MINUTE, self.why)
    }
}

/// Returns the first automation that is active now, among those that `sets` accepts. An automation with a
/// mistake in it is never active: see [`mistakes`].
pub fn first(all: &[Object], now: &Now, sets: impl Fn(&Object) -> bool) -> Option<Holds> {
    all.iter().enumerate().filter(|(_, one)| sets(one)).find_map(|(i, one)| holds(i, one, now).ok().flatten())
}

/// Describes what is wrong in the automations. Each text starts with the automation's number, from 1.
pub fn mistakes(all: &[Object], now: &Now) -> Vec<String> {
    let wrong = |(i, one)| holds(i, one, now).err().map(|why| format!("{}: {why}", i + 1));
    all.iter().enumerate().filter_map(wrong).collect()
}

/// Returns the patterns in an automation's `"app"`.
pub fn apps(one: &Object) -> Vec<String> {
    one.get("app").map(words).unwrap_or_default()
}

pub fn app_key(patterns: &[String]) -> String {
    patterns.join("\n")
}

/// Reads a single word or a list of words.
fn words(value: &Json) -> Vec<String> {
    let all = value.as_array().map_or(std::slice::from_ref(value), Vec::as_slice);
    all.iter().filter_map(Json::as_str).filter(|word| !word.is_empty()).map(Into::into).collect()
}

pub fn holds(index: usize, one: &Object, now: &Now) -> Result<Option<Holds>, String> {
    let today = day_of(now.at, &now.zone);
    let repeat = one.get("repeat");
    let event = event(one, now);
    // Checked first, so that mistakes in the conditions are reported even when the time is wrong for the
    // automation.
    let why = conditions(one, now, event)?;
    let (from, to) = match (one.get("from"), one.get("to")) {
        (None, None) => {
            let on = repeats_on(repeat, today)?;
            let whole = (midnight(today, &now.zone), midnight(next(today), &now.zone));
            let (start, end) = event.map_or(whole, |event| (event.start, event.end));
            return Ok(why.filter(|_| on).map(|why| Holds { index, start, end, why }));
        }
        (Some(from), Some(to)) => (When::read(from)?, When::read(to)?),
        _ => return Err("\"from\" and \"to\" go together".into()),
    };
    // Try the period that starts today, and then yesterday's, which may continue past midnight.
    for day in [Some(today), today.yesterday().ok()].into_iter().flatten() {
        if !repeats_on(repeat, day)? {
            continue;
        }
        let start = from.on(day, now)?;
        let mut end = to.on(day, now)?;
        // If the end isn't after the start, the period continues into the next day. The exception is from
        // sunrise to sunset: with offsets, a short day may have nothing left of it, and that must not become
        // a night.
        let is_day = matches!((from, to), (When::Sunrise(_), When::Sunset(_)));
        if end <= start && !is_day {
            end = to.on(next(day), now)?;
        }
        if (start..end).contains(&now.at) {
            let end = event.map_or(end, |event| end.min(event.end));
            return Ok(why.map(|why| Holds { index, start, end, why }));
        }
    }
    Ok(None)
}

fn day_of(ms: i64, zone: &TimeZone) -> Date {
    Timestamp::from_millisecond(ms).unwrap_or_default().to_zoned_datetime(zone.clone()).date()
}

fn next(day: Date) -> Date {
    day.tomorrow().unwrap_or(day)
}

fn midnight(day: Date, zone: &TimeZone) -> i64 {
    at(day, 0, zone)
}

/// Returns the time that is `minutes` after midnight by the clock, in milliseconds since 1970.
fn at(day: Date, minutes: i64, zone: &TimeZone) -> i64 {
    let time = day.at((minutes / 60) as i8, (minutes % 60) as i8, 0, 0);
    time.to_zoned_datetime(zone.clone()).map_or(0, |at| at.timestamp().as_millisecond())
}

/// The value of a `"from"` or a `"to"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum When {
    /// Minutes after midnight.
    Clock(i64),
    /// Minutes after sunrise. A negative number is before it. `Sunset` works the same way.
    Sunrise(i64),
    Sunset(i64),
}

impl When {
    /// Reads a time such as "22:30", "sunset", "sunrise+01:00", "sunset-30m" or "sunset-1h".
    fn read(value: &Json) -> Result<Self, String> {
        let wrong = || {
            format!(
                "{value} isn't a time: \"HH:MM\", \"sunrise\" or \"sunset\", maybe with \"+01:00\" or \"-00:30\""
            )
        };
        let text: String = value.as_str().unwrap_or_default().split_whitespace().collect();
        let (base, offset) = match text.find(['+', '-']) {
            Some(i) => {
                let (base, offset) = text.split_at(i);
                let minutes = minutes(&offset[1..]).ok_or_else(wrong)?;
                (base, if offset.starts_with('-') { -minutes } else { minutes })
            }
            None => (text.as_str(), 0),
        };
        match base {
            "sunrise" => Ok(Self::Sunrise(offset)),
            "sunset" => Ok(Self::Sunset(offset)),
            clock => {
                let minutes = clock_time(clock).filter(|minutes| *minutes < 24 * 60).ok_or_else(wrong)?;
                Ok(Self::Clock((minutes + offset).rem_euclid(24 * 60)))
            }
        }
    }

    /// Returns the time on a certain day, in milliseconds since 1970.
    fn on(self, day: Date, now: &Now) -> Result<i64, String> {
        let (sunrise, offset) = match self {
            Self::Clock(minutes) => return Ok(at(day, minutes, &now.zone)),
            Self::Sunrise(offset) => (true, offset),
            Self::Sunset(offset) => (false, offset),
        };
        let (lat, lon) = now.place.ok_or("sunrise and sunset need the bar's place")?;
        // Where the sun doesn't set, the day lasts from midnight to midnight. Where it doesn't rise, the day
        // is one minute at noon.
        let (rise, set) = match Sun::on(day, lat, lon) {
            Sun::Rises { rise, set } => (rise, set),
            Sun::Up => (at(day, 0, &now.zone), at(day, 24 * 60 - 1, &now.zone)),
            Sun::Down => (at(day, 12 * 60, &now.zone), at(day, 12 * 60 + 1, &now.zone)),
        };
        Ok(if sunrise { rise } else { set } + offset * MINUTE)
    }
}

/// Reads a time such as "01:30", and returns it in minutes.
fn clock_time(text: &str) -> Option<i64> {
    let (hours, minutes) = text.split_once(':')?;
    let number = |text: &str, longest| {
        let is = (1..=longest).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit());
        text.parse::<i64>().ok().filter(|_| is)
    };
    let minutes = number(minutes, 2).filter(|m| *m < 60 && minutes.len() == 2)?;
    Some(number(hours, 2)? * 60 + minutes)
}

/// Reads a length of time such as "01:30", "90", "90m" or "1h", and returns it in minutes.
fn minutes(text: &str) -> Option<i64> {
    if text.contains(':') {
        return clock_time(text);
    }
    let (number, each) = match text.strip_suffix('h') {
        Some(number) => (number, 60),
        None => (text.strip_suffix('m').unwrap_or(text), 1),
    };
    number.parse::<u16>().ok().map(|n| i64::from(n) * each)
}

/// Whether a `"repeat"` includes a certain day. Without a `"repeat"`, every day is included.
fn repeats_on(repeat: Option<&Json>, day: Date) -> Result<bool, String> {
    let Some(repeat) = repeat.filter(|repeat| !repeat.is_null()) else { return Ok(true) };
    let Some(repeat) = repeat.as_object() else {
        return Err("\"repeat\" is like { \"every\": \"week\", \"days\": [\"mon\"] }".into());
    };
    let date = |key: &str| match repeat.get(key) {
        None => Ok(None),
        Some(text) => {
            let date = text.as_str().and_then(|text| text.trim().parse::<Date>().ok());
            date.map(Some).ok_or_else(|| format!("{text} isn't a date: \"YYYY-MM-DD\""))
        }
    };
    let (start, until) = (date("start")?, date("until")?);
    if start.is_some_and(|start| day < start) || until.is_some_and(|until| day > until) {
        return Ok(false);
    }
    // Without a start, the intervals are counted from January 1, 2024, which is a Monday.
    let from = start.unwrap_or(Date::constant(2024, 1, 1));
    let interval = repeat.get("interval").and_then(Json::as_f64).map_or(1, |n| (n.round() as i64).max(1));
    let nth = |count: i64| count.rem_euclid(interval) == 0;
    let days = repeat.get("days").map(|days| days.as_array().cloned().unwrap_or_else(|| vec![days.clone()]));
    let apart = |one: Date, other: Date| i64::from((one - other).get_days());
    let years = |day: Date| i64::from(day.year()) - i64::from(from.year());
    match repeat.get("every").map_or(Some("day"), Json::as_str).unwrap_or_default().to_lowercase().as_str() {
        "day" => Ok(nth(apart(day, from))),
        "week" => {
            let on = match days {
                Some(days) => {
                    let days: Result<Vec<_>, _> = days.iter().map(weekday).collect();
                    days?.contains(&day.weekday())
                }
                None => start.is_none_or(|start| start.weekday() == day.weekday()),
            };
            let monday = |day: Date| {
                day.checked_sub(i64::from(day.weekday().to_monday_zero_offset()).days()).unwrap_or(day)
            };
            Ok(on && nth(apart(monday(day), monday(from)) / 7))
        }
        "month" => {
            let on = match days {
                Some(days) => days.iter().any(|one| one.as_i64() == Some(day.day().into())),
                None => day.day() == from.day(),
            };
            Ok(on && nth(years(day) * 12 + i64::from(day.month()) - i64::from(from.month())))
        }
        "year" => {
            let Some(between) = repeat.get("between") else {
                return Ok((day.month(), day.day()) == (from.month(), from.day()) && nth(years(day)));
            };
            let ends: Option<Vec<_>> =
                between.as_array().and_then(|ends| ends.iter().map(day_of_year).collect());
            let Some([first, last]) = ends.as_deref() else {
                return Err("\"between\" is two days of the year: [\"12-01\", \"02-28\"]".into());
            };
            let on = (day.month(), day.day());
            // The period continues past New Year, and this day is in its last part, so it began the year
            // before.
            let began_before = first > last && on <= *last;
            let is = if first > last { on >= *first || on <= *last } else { (*first..=*last).contains(&on) };
            Ok(is && nth(years(day) - i64::from(began_before)))
        }
        other => Err(format!("\"{other}\" isn't a repeat: day, week, month, year")),
    }
}

fn weekday(text: &Json) -> Result<Weekday, String> {
    let name: String = text.as_str().unwrap_or_default().to_lowercase().chars().take(3).collect();
    let names = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
    let at = names.iter().position(|one| *one == name);
    at.and_then(|at| Weekday::from_monday_zero_offset(at as i8).ok())
        .ok_or_else(|| format!("{text} isn't a weekday: {}", names.join(", ")))
}

/// Reads a day of the year such as "12-01", and returns the month and the day.
fn day_of_year(text: &Json) -> Option<(i8, i8)> {
    let (month, day) = text.as_str()?.trim().split_once('-')?;
    let (month, day) = (month.parse().ok()?, day.parse().ok()?);
    ((1..=12).contains(&month) && (1..=31).contains(&day)).then_some((month, day))
}

/// Finds the current event that the automation asks for. `true` accepts any event that doesn't last all day.
/// A word accepts an event with the word in its title, or in a calendar with that name. If several events
/// match, the one that ends last is returned.
fn event<'a>(one: &Object, now: &'a Now) -> Option<&'a Event> {
    let asked = one.get("event").filter(|event| **event != Json::Bool(false))?;
    let words: Vec<_> = words(asked).iter().map(|word| word.to_lowercase()).collect();
    let is = |event: &&Event| {
        let (title, calendar) = (event.title.to_lowercase(), event.calendar.to_lowercase());
        let named = words.iter().any(|word| title.contains(word) || calendar == *word);
        (event.start..event.end).contains(&now.at) && if *asked == true { !event.all_day } else { named }
    };
    now.events.iter().filter(is).max_by_key(|event| event.end)
}

/// Checks everything but the time. Returns a text that describes the conditions that are met, or `None` if
/// any of them isn't.
fn conditions(one: &Object, now: &Now, event: Option<&Event>) -> Result<Option<String>, String> {
    let mut why = Vec::new();
    let asked = |key: &str| {
        let Some(asked) = one.get(key) else { return Ok(None) };
        let asked: Vec<_> = words(asked).iter().map(|word| word.to_lowercase()).collect();
        match asked.iter().find(|word| !WEATHERS.contains(&word.as_str())) {
            Some(word) => Err(format!("\"{word}\" isn't a weather: {}", WEATHERS.join(", "))),
            None => Ok(Some(asked)),
        }
    };
    if let Some(words) = asked("weather")? {
        why.push(words.contains(&now.weather.condition).then(|| now.weather.condition.clone()));
    }
    if let Some(words) = asked("forecast")? {
        let within = one.get("within").and_then(Json::as_f64).unwrap_or(WITHIN).clamp(1.0, FARTHEST);
        let soon = now.at - HOUR..=now.at + (within * HOUR as f64) as i64;
        let hours = now.weather.hours.iter().filter(|hour| soon.contains(&hour.at));
        let mut all = std::iter::once(&now.weather.condition).chain(hours.map(|hour| &hour.condition));
        why.push(all.find(|one| words.contains(one)).map(|one| format!("forecast {one}")));
    }
    if let Some(asked) = one.get("temperature") {
        let limit = |key: &str| asked.get(key).and_then(Json::as_f64);
        let (below, above) = (limit("below"), limit("above"));
        if below.or(above).is_none() {
            return Err("\"temperature\" is { \"below\": 0 }, { \"above\": 25 } or both, in °C".into());
        }
        let is = |temp: f64| below.is_none_or(|below| temp < below) && above.is_none_or(|above| temp > above);
        // The temperature itself isn't included, because one degree more isn't a new start.
        why.push(now.weather.temperature.filter(|temp| is(*temp)).map(|_| "temperature".into()));
    }
    if one.get("event").is_some_and(|event| *event != false) {
        why.push(event.map(|event| format!("event {}", event.start / MINUTE)));
    }
    if one.contains_key("app") {
        let apps = apps(one);
        if apps.is_empty() {
            return Err("\"app\" is a window's app, or a list of them: \"steam\"".into());
        }
        why.push(now.apps.get(&app_key(&apps)).map(|since| format!("app {}", since / MINUTE)));
    }
    Ok(why.into_iter().collect::<Option<Vec<String>>>().map(|why| why.join(",")))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use serde_json::json;

    /// A made-up moment in Stockholm in winter.
    fn now(at: &str) -> Now {
        let zone = TimeZone::fixed(jiff::tz::offset(1));
        let at = at.parse::<jiff::civil::DateTime>().unwrap().to_zoned_datetime(zone.clone()).unwrap();
        Now {
            at: at.timestamp().as_millisecond(),
            zone,
            place: Some((59.33, 18.07)),
            weather: Weather::default(),
            events: Vec::new(),
            apps: BTreeMap::new(),
        }
    }

    fn is(one: &Json, now: &Now) -> bool {
        holds(0, one.as_object().unwrap(), now).unwrap().is_some()
    }

    #[test]
    fn by_the_clock_and_over_midnight() {
        let night = json!({ "from": "22:00", "to": "06:30" });
        let at = |time: &str| is(&night, &now(&format!("2026-12-19T{time}")));
        assert_eq!(
            ["21:59", "22:00", "23:59", "00:00", "06:29", "06:30"].map(at),
            [false, true, true, true, true, false]
        );
        // The weekday is that of the day when the period starts.
        let fridays =
            json!({ "from": "22:00", "to": "06:00", "repeat": { "every": "week", "days": ["fri"] } });
        assert!(is(&fridays, &now("2026-12-19T05:00")) && !is(&fridays, &now("2026-12-19T23:00")));
    }

    #[test]
    fn by_the_sun() {
        let day = json!({ "from": "sunrise", "to": "sunset-00:30" });
        let at = |time: &str| is(&day, &now(&format!("2026-12-21T{time}")));
        assert_eq!(["08:30", "08:50", "14:10", "14:30"].map(at), [false, true, true, false]);
        let mut north = now("2026-12-21T12:30");
        north.place = Some((69.65, 18.96));
        assert!(!is(&day, &north) && is(&json!({ "from": "sunset", "to": "sunrise" }), &north));
        north.place = None;
        assert!(holds(0, day.as_object().unwrap(), &north).is_err());
    }

    #[test]
    fn times_are_read() {
        let read = |text: &str| When::read(&json!(text)).ok();
        assert_eq!(read("7:05"), Some(When::Clock(425)));
        assert_eq!(read("23:30+01:00"), Some(When::Clock(30)));
        assert_eq!(read("sunset - 90m"), Some(When::Sunset(-90)));
        assert_eq!(read("sunrise+1h"), Some(When::Sunrise(60)));
        assert_eq!(["24:00", "7", "sunset+", "noon", "12:60", "", "å:00"].map(read), [None; 7]);
    }

    #[test]
    fn on_which_days() {
        let on = |repeat: Json, day: &str| repeats_on(Some(&repeat), day.parse().unwrap()).unwrap();
        let other = json!({ "every": "day", "interval": 2, "start": "2026-12-01", "until": "2026-12-05" });
        let days = ["2026-11-29", "2026-12-01", "2026-12-02", "2026-12-05", "2026-12-07"];
        assert_eq!(days.map(|day| on(other.clone(), day)), [false, true, false, true, false]);
        let winter = json!({ "every": "year", "between": ["12-01", "02-28"] });
        let days = ["2026-11-30", "2026-12-01", "2027-02-28", "2027-03-01"];
        assert_eq!(days.map(|day| on(winter.clone(), day)), [false, true, true, false]);
        assert!(on(json!({ "every": "month", "days": [1, 15] }), "2026-12-15"));
        let weeks =
            json!({ "every": "week", "interval": 2, "start": "2026-12-01", "days": ["tue", "Friday"] });
        let days = ["2026-12-01", "2026-12-04", "2026-12-08", "2026-12-15"];
        assert_eq!(days.map(|day| on(weeks.clone(), day)), [true, true, false, true]);
        let wrong = [json!("daily"), json!({ "every": "noon" }), json!({ "start": "2026-02-30" })];
        assert!(wrong.iter().all(|repeat| repeats_on(Some(repeat), Date::constant(2026, 1, 1)).is_err()));
    }

    #[test]
    fn the_weather_the_calendar_and_the_windows() {
        let mut now = now("2026-12-19T12:00");
        let hour =
            |hours: i64, condition: &str| Hour { at: now.at + hours * HOUR, condition: condition.into() };
        let hours = vec![hour(2, "snow"), hour(6, "rain")];
        now.weather = Weather { condition: "cloudy".into(), temperature: Some(-2.0), hours };
        let meeting = |title: &str, all_day| Event {
            title: title.into(),
            start: now.at - HOUR,
            end: now.at + HOUR,
            all_day,
            ..Event::default()
        };
        now.events = vec![meeting("Stand-up meeting", false), meeting("Holiday", true)];
        now.apps = BTreeMap::from([("steam".into(), now.at)]);
        for (one, right) in [
            (json!({ "weather": ["cloudy", "fog"] }), true),
            (json!({ "weather": "clear" }), false),
            (json!({ "forecast": "snow" }), true),
            (json!({ "forecast": "rain" }), false),
            (json!({ "forecast": "rain", "within": 6 }), true),
            (json!({ "temperature": { "below": 0 } }), true),
            (json!({ "temperature": { "below": 0, "above": -1 } }), false),
            (json!({ "event": true }), true),
            (json!({ "event": ["holiday"] }), true),
            (json!({ "event": "dentist" }), false),
            (json!({ "app": "steam" }), true),
            (json!({ "app": "steam", "weather": "rain" }), false),
        ] {
            assert_eq!(is(&one, &now), right, "{one}");
        }
        let held = holds(0, json!({ "event": "meeting" }).as_object().unwrap(), &now).unwrap().unwrap();
        assert_eq!((held.start, held.end), (now.at - HOUR, now.at + HOUR));
        let all = [json!({ "weather": "hail" }), json!({ "from": "10:00" }), json!({ "temperature": 4 })];
        let all = all.map(|one| one.as_object().cloned().unwrap());
        assert_eq!(mistakes(&all, &now).len(), 3);
    }
}
