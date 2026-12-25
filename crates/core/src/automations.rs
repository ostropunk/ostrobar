//! Works out when an automation in config.json's `"automations"` is active, from its times, its days, the
//! weather, the calendar and the open windows. The bar decides what the automation then does.

use crate::{Object, sun::SunTimes};
use jiff::{
    Timestamp, ToSpan,
    civil::{Date, Weekday},
    tz::TimeZone,
};
use serde::Deserialize;
use serde_json::Value as Json;
use std::collections::BTreeMap;

const MINUTE_MS: i64 = 60_000;
const HOUR_MS: i64 = 60 * MINUTE_MS;
const WEATHER_NAMES: [&str; 8] = ["clear", "partly", "cloudy", "fog", "rain", "sleet", "snow", "thunder"];
/// How many hours ahead the forecast is searched. `DEFAULT_FORECAST_HOURS` is used if the automation doesn't say, and
/// `MAX_FORECAST_HOURS` is the most it can ask for.
const DEFAULT_FORECAST_HOURS: f64 = 3.0;
const MAX_FORECAST_HOURS: f64 = 12.0;

/// The current weather, as a pill answers it.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(default)]
pub struct Weather {
    pub condition: String,
    /// In °C.
    #[serde(alias = "temp")]
    pub temperature: Option<f64>,
    pub hours: Vec<ForecastHour>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ForecastHour {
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
pub struct CurrentState {
    /// The current time, in milliseconds since 1970.
    pub time: i64,
    pub time_zone: TimeZone,
    /// The latitude and longitude of the bar's location, for sunrise and sunset.
    pub location: Option<(f64, f64)>,
    pub weather: Weather,
    pub events: Vec<Event>,
    /// When a window of an `"app"` was first seen open, in milliseconds since 1970. The keys are from
    /// [`app_key`]. An app without an open window isn't here.
    pub open_apps: BTreeMap<String, i64>,
}

/// An automation that is active now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveAutomation {
    /// The place of the automation in the list, from 0.
    pub index: usize,
    pub start: i64,
    pub end: i64,
    /// The conditions other than the time that make the automation active. If they change, such as to another
    /// kind of weather, it counts as a new start.
    conditions_text: String,
}

impl ActiveAutomation {
    /// Identifies the automation and this start of it. What the user sets by hand stays until the stamp
    /// changes.
    pub fn start_id(&self) -> String {
        format!("{}@{}:{}", self.index, self.start / MINUTE_MS, self.conditions_text)
    }
}

/// Returns the first automation that is active now, among those that `is_accepted` accepts. An automation with a
/// mistake in it is never active: see [`problems`].
pub fn first_active(
    automations: &[Object],
    conditions: &CurrentState,
    is_accepted: impl Fn(&Object) -> bool,
) -> Option<ActiveAutomation> {
    automations
        .iter()
        .enumerate()
        .filter(|(_, automation)| is_accepted(automation))
        .find_map(|(i, automation)| active_automation(i, automation, conditions).ok().flatten())
}

/// Describes what is wrong in the automations. Each text starts with the automation's number, from 1.
pub fn problems(automations: &[Object], conditions: &CurrentState) -> Vec<String> {
    let problem_text = |(i, automation)| {
        active_automation(i, automation, conditions).err().map(|problem| format!("{}: {problem}", i + 1))
    };
    automations.iter().enumerate().filter_map(problem_text).collect()
}

/// Returns the patterns in an automation's `"app"`.
pub fn app_patterns(automation: &Object) -> Vec<String> {
    automation.get("app").map(word_list).unwrap_or_default()
}

pub fn app_key(patterns: &[String]) -> String {
    patterns.join("\n")
}

/// Reads a single word or a list of words.
fn word_list(value: &Json) -> Vec<String> {
    let items = value.as_array().map_or(std::slice::from_ref(value), Vec::as_slice);
    items.iter().filter_map(Json::as_str).filter(|word| !word.is_empty()).map(Into::into).collect()
}

pub fn active_automation(
    index: usize,
    automation: &Object,
    conditions: &CurrentState,
) -> Result<Option<ActiveAutomation>, String> {
    let today = date_at(conditions.time, &conditions.time_zone);
    let repeat = automation.get("repeat");
    let current_event = matching_event(automation, conditions);
    // Checked first, so that mistakes in the conditions are reported even when the time is wrong for the
    // automation.
    let conditions_text = met_conditions(automation, conditions, current_event)?;
    let (from, to) = match (automation.get("from"), automation.get("to")) {
        (None, None) => {
            let is_repeat_day = is_repeat_day(repeat, today)?;
            let whole_day =
                (midnight(today, &conditions.time_zone), midnight(day_after(today), &conditions.time_zone));
            let (start, end) = current_event.map_or(whole_day, |event| (event.start, event.end));
            return Ok(conditions_text.filter(|_| is_repeat_day).map(|conditions_text| ActiveAutomation {
                index,
                start,
                end,
                conditions_text,
            }));
        }
        (Some(from), Some(to)) => (TimeOfDay::read(from)?, TimeOfDay::read(to)?),
        _ => return Err("\"from\" and \"to\" go together".into()),
    };
    // Try the period that starts today, and then yesterday's, which may continue past midnight.
    for day in [Some(today), today.yesterday().ok()].into_iter().flatten() {
        if !is_repeat_day(repeat, day)? {
            continue;
        }
        let start = from.on_day(day, conditions)?;
        let mut end = to.on_day(day, conditions)?;
        // If the end isn't after the start, the period continues into the next day. The exception is from
        // sunrise to sunset: with offsets, a short day may have nothing left of it, and that must not become
        // a night.
        let is_sunrise_to_sunset = matches!((from, to), (TimeOfDay::Sunrise(_), TimeOfDay::Sunset(_)));
        if end <= start && !is_sunrise_to_sunset {
            end = to.on_day(day_after(day), conditions)?;
        }
        if (start..end).contains(&conditions.time) {
            let end = current_event.map_or(end, |event| end.min(event.end));
            return Ok(conditions_text.map(|conditions_text| ActiveAutomation {
                index,
                start,
                end,
                conditions_text,
            }));
        }
    }
    Ok(None)
}

fn date_at(ms: i64, zone: &TimeZone) -> Date {
    Timestamp::from_millisecond(ms).unwrap_or_default().to_zoned_datetime(zone.clone()).date()
}

fn day_after(day: Date) -> Date {
    day.tomorrow().unwrap_or(day)
}

fn midnight(day: Date, zone: &TimeZone) -> i64 {
    time_on_day(day, 0, zone)
}

/// Returns the time that is `minutes` after midnight by the clock, in milliseconds since 1970.
fn time_on_day(day: Date, minutes: i64, zone: &TimeZone) -> i64 {
    let time = day.at((minutes / 60) as i8, (minutes % 60) as i8, 0, 0);
    time.to_zoned_datetime(zone.clone()).map_or(0, |zoned| zoned.timestamp().as_millisecond())
}

/// The value of a `"from"` or a `"to"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TimeOfDay {
    /// Minutes after midnight.
    Clock(i64),
    /// Minutes after sunrise. A negative number is before it. `Sunset` works the same way.
    Sunrise(i64),
    Sunset(i64),
}

impl TimeOfDay {
    /// Reads a time such as "22:30", "sunset", "sunrise+01:00", "sunset-30m" or "sunset-1h".
    fn read(value: &Json) -> Result<Self, String> {
        let problem = || {
            format!(
                "{value} isn't a time: \"HH:MM\", \"sunrise\" or \"sunset\", maybe with \"+01:00\" or \"-00:30\""
            )
        };
        let text: String = value.as_str().unwrap_or_default().split_whitespace().collect();
        let (base, offset) = match text.find(['+', '-']) {
            Some(i) => {
                let (base, offset) = text.split_at(i);
                let minutes = read_duration_minutes(&offset[1..]).ok_or_else(problem)?;
                (base, if offset.starts_with('-') { -minutes } else { minutes })
            }
            None => (text.as_str(), 0),
        };
        match base {
            "sunrise" => Ok(Self::Sunrise(offset)),
            "sunset" => Ok(Self::Sunset(offset)),
            clock_text => {
                let minutes = read_clock_minutes(clock_text)
                    .filter(|minutes| *minutes < 24 * 60)
                    .ok_or_else(problem)?;
                Ok(Self::Clock((minutes + offset).rem_euclid(24 * 60)))
            }
        }
    }

    /// Returns the time on a certain day, in milliseconds since 1970.
    fn on_day(self, day: Date, conditions: &CurrentState) -> Result<i64, String> {
        let (is_sunrise, offset) = match self {
            Self::Clock(minutes) => return Ok(time_on_day(day, minutes, &conditions.time_zone)),
            Self::Sunrise(offset) => (true, offset),
            Self::Sunset(offset) => (false, offset),
        };
        let (latitude, longitude) =
            conditions.location.ok_or("sunrise and sunset need the bar's location")?;
        // Where the sun doesn't set, the day lasts from midnight to midnight. Where it doesn't rise, the day
        // is one minute at noon.
        let (rise, set) = match SunTimes::on_date(day, latitude, longitude) {
            SunTimes::RisesAndSets { rise, set } => (rise, set),
            SunTimes::AlwaysUp => (
                time_on_day(day, 0, &conditions.time_zone),
                time_on_day(day, 24 * 60 - 1, &conditions.time_zone),
            ),
            SunTimes::AlwaysDown => (
                time_on_day(day, 12 * 60, &conditions.time_zone),
                time_on_day(day, 12 * 60 + 1, &conditions.time_zone),
            ),
        };
        Ok(if is_sunrise { rise } else { set } + offset * MINUTE_MS)
    }
}

/// Reads a time such as "01:30", and returns it in minutes.
fn read_clock_minutes(text: &str) -> Option<i64> {
    let (hours, minutes) = text.split_once(':')?;
    let read_number = |text: &str, max_digits| {
        let is_valid = (1..=max_digits).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit());
        text.parse::<i64>().ok().filter(|_| is_valid)
    };
    let minutes = read_number(minutes, 2).filter(|m| *m < 60 && minutes.len() == 2)?;
    Some(read_number(hours, 2)? * 60 + minutes)
}

/// Reads a length of time such as "01:30", "90", "90m" or "1h", and returns it in minutes.
fn read_duration_minutes(text: &str) -> Option<i64> {
    if text.contains(':') {
        return read_clock_minutes(text);
    }
    let (number, unit_minutes) = match text.strip_suffix('h') {
        Some(number) => (number, 60),
        None => (text.strip_suffix('m').unwrap_or(text), 1),
    };
    number.parse::<u16>().ok().map(|n| i64::from(n) * unit_minutes)
}

/// Whether a `"repeat"` includes a certain day. Without a `"repeat"`, every day is included.
fn is_repeat_day(repeat: Option<&Json>, day: Date) -> Result<bool, String> {
    let Some(repeat) = repeat.filter(|repeat| !repeat.is_null()) else { return Ok(true) };
    let Some(repeat) = repeat.as_object() else {
        return Err("\"repeat\" is like { \"every\": \"week\", \"days\": [\"mon\"] }".into());
    };
    let read_date = |key: &str| match repeat.get(key) {
        None => Ok(None),
        Some(text) => {
            let date = text.as_str().and_then(|text| text.trim().parse::<Date>().ok());
            date.map(Some).ok_or_else(|| format!("{text} isn't a date: \"YYYY-MM-DD\""))
        }
    };
    let (start, until) = (read_date("start")?, read_date("until")?);
    if start.is_some_and(|start| day < start) || until.is_some_and(|until| day > until) {
        return Ok(false);
    }
    // Without a start, the intervals are counted from January 1, 2024, which is a Monday.
    let first_day = start.unwrap_or(Date::constant(2024, 1, 1));
    let interval = repeat.get("interval").and_then(Json::as_f64).map_or(1, |n| (n.round() as i64).max(1));
    let is_in_interval = |elapsed: i64| elapsed.rem_euclid(interval) == 0;
    let days = repeat.get("days").map(|days| days.as_array().cloned().unwrap_or_else(|| vec![days.clone()]));
    let days_between = |later: Date, earlier: Date| i64::from((later - earlier).get_days());
    let years_since_start = |day: Date| i64::from(day.year()) - i64::from(first_day.year());
    match repeat.get("every").map_or(Some("day"), Json::as_str).unwrap_or_default().to_lowercase().as_str() {
        "day" => Ok(is_in_interval(days_between(day, first_day))),
        "week" => {
            let is_weekday_included = match days {
                Some(days) => {
                    let days: Result<Vec<_>, _> = days.iter().map(read_weekday).collect();
                    days?.contains(&day.weekday())
                }
                None => start.is_none_or(|start| start.weekday() == day.weekday()),
            };
            let monday_of = |day: Date| {
                day.checked_sub(i64::from(day.weekday().to_monday_zero_offset()).days()).unwrap_or(day)
            };
            Ok(is_weekday_included && is_in_interval(days_between(monday_of(day), monday_of(first_day)) / 7))
        }
        "month" => {
            let is_day_included = match days {
                Some(days) => days.iter().any(|number| number.as_i64() == Some(day.day().into())),
                None => day.day() == first_day.day(),
            };
            Ok(is_day_included
                && is_in_interval(
                    years_since_start(day) * 12 + i64::from(day.month()) - i64::from(first_day.month()),
                ))
        }
        "year" => {
            let Some(between) = repeat.get("between") else {
                return Ok((day.month(), day.day()) == (first_day.month(), first_day.day())
                    && is_in_interval(years_since_start(day)));
            };
            let ends: Option<Vec<_>> =
                between.as_array().and_then(|ends| ends.iter().map(read_month_and_day).collect());
            let Some([first, last]) = ends.as_deref() else {
                return Err("\"between\" is two days of the year: [\"12-01\", \"02-28\"]".into());
            };
            let month_and_day = (day.month(), day.day());
            // The period continues past New Year, and this day is in its last part, so it began the year
            // before.
            let began_last_year = first > last && month_and_day <= *last;
            let is_in_period = if first > last {
                month_and_day >= *first || month_and_day <= *last
            } else {
                (*first..=*last).contains(&month_and_day)
            };
            Ok(is_in_period && is_in_interval(years_since_start(day) - i64::from(began_last_year)))
        }
        other => Err(format!("\"{other}\" isn't a repeat: day, week, month, year")),
    }
}

fn read_weekday(text: &Json) -> Result<Weekday, String> {
    let name: String = text.as_str().unwrap_or_default().to_lowercase().chars().take(3).collect();
    let names = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
    let index = names.iter().position(|known_name| *known_name == name);
    index
        .and_then(|index| Weekday::from_monday_zero_offset(index as i8).ok())
        .ok_or_else(|| format!("{text} isn't a weekday: {}", names.join(", ")))
}

/// Reads a day of the year such as "12-01", and returns the month and the day.
fn read_month_and_day(text: &Json) -> Option<(i8, i8)> {
    let (month, day) = text.as_str()?.trim().split_once('-')?;
    let (month, day) = (month.parse().ok()?, day.parse().ok()?);
    ((1..=12).contains(&month) && (1..=31).contains(&day)).then_some((month, day))
}

/// Finds the current event that the automation asks for. `true` accepts any event that doesn't last all day.
/// A word accepts an event with the word in its title, or in a calendar with that name. If several events
/// match, the one that ends last is returned.
fn matching_event<'a>(automation: &Object, conditions: &'a CurrentState) -> Option<&'a Event> {
    let event_condition = automation.get("event").filter(|event| **event != Json::Bool(false))?;
    let words: Vec<_> = word_list(event_condition).iter().map(|word| word.to_lowercase()).collect();
    let is_match = |event: &&Event| {
        let (title, calendar) = (event.title.to_lowercase(), event.calendar.to_lowercase());
        let is_named = words.iter().any(|word| title.contains(word) || calendar == *word);
        (event.start..event.end).contains(&conditions.time)
            && if *event_condition == true { !event.all_day } else { is_named }
    };
    conditions.events.iter().filter(is_match).max_by_key(|event| event.end)
}

/// Checks everything but the time. Returns a text that describes the conditions that are met, or `None` if
/// any of them isn't.
fn met_conditions(
    automation: &Object,
    current: &CurrentState,
    event: Option<&Event>,
) -> Result<Option<String>, String> {
    let mut met = Vec::new();
    let read_weathers = |key: &str| {
        let Some(value) = automation.get(key) else { return Ok(None) };
        let weathers: Vec<_> = word_list(value).iter().map(|word| word.to_lowercase()).collect();
        match weathers.iter().find(|word| !WEATHER_NAMES.contains(&word.as_str())) {
            Some(word) => Err(format!("\"{word}\" isn't a weather: {}", WEATHER_NAMES.join(", "))),
            None => Ok(Some(weathers)),
        }
    };
    if let Some(weathers) = read_weathers("weather")? {
        met.push(weathers.contains(&current.weather.condition).then(|| current.weather.condition.clone()));
    }
    if let Some(weathers) = read_weathers("forecast")? {
        let hours_ahead = automation
            .get("within")
            .and_then(Json::as_f64)
            .unwrap_or(DEFAULT_FORECAST_HOURS)
            .clamp(1.0, MAX_FORECAST_HOURS);
        let time_range = current.time - HOUR_MS..=current.time + (hours_ahead * HOUR_MS as f64) as i64;
        let hours = current.weather.hours.iter().filter(|hour| time_range.contains(&hour.at));
        let mut all_weathers =
            std::iter::once(&current.weather.condition).chain(hours.map(|hour| &hour.condition));
        met.push(
            all_weathers
                .find(|weather| weathers.contains(weather))
                .map(|weather| format!("forecast {weather}")),
        );
    }
    if let Some(temperature) = automation.get("temperature") {
        let limit = |key: &str| temperature.get(key).and_then(Json::as_f64);
        let (below, above) = (limit("below"), limit("above"));
        if below.or(above).is_none() {
            return Err("\"temperature\" is { \"below\": 0 }, { \"above\": 25 } or both, in °C".into());
        }
        let is_within_limits = |degrees: f64| {
            below.is_none_or(|below| degrees < below) && above.is_none_or(|above| degrees > above)
        };
        // The temperature itself isn't included, because one degree more isn't a new start.
        met.push(
            current
                .weather
                .temperature
                .filter(|degrees| is_within_limits(*degrees))
                .map(|_| "temperature".into()),
        );
    }
    if automation.get("event").is_some_and(|event| *event != false) {
        met.push(event.map(|event| format!("event {}", event.start / MINUTE_MS)));
    }
    if automation.contains_key("app") {
        let patterns = app_patterns(automation);
        if patterns.is_empty() {
            return Err("\"app\" is a window's app, or a list of them: \"steam\"".into());
        }
        met.push(
            current.open_apps.get(&app_key(&patterns)).map(|since| format!("app {}", since / MINUTE_MS)),
        );
    }
    Ok(met.into_iter().collect::<Option<Vec<String>>>().map(|reasons| reasons.join(",")))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use serde_json::json;

    /// A made-up moment in Stockholm in winter.
    fn conditions_at(time: &str) -> CurrentState {
        let zone = TimeZone::fixed(jiff::tz::offset(1));
        let zoned = time.parse::<jiff::civil::DateTime>().unwrap().to_zoned_datetime(zone.clone()).unwrap();
        CurrentState {
            time: zoned.timestamp().as_millisecond(),
            time_zone: zone,
            location: Some((59.33, 18.07)),
            weather: Weather::default(),
            events: Vec::new(),
            open_apps: BTreeMap::new(),
        }
    }

    fn is_active(automation: &Json, conditions: &CurrentState) -> bool {
        active_automation(0, automation.as_object().unwrap(), conditions).unwrap().is_some()
    }

    #[test]
    fn by_the_clock_and_over_midnight() {
        let night = json!({ "from": "22:00", "to": "06:30" });
        let is_active_at = |time: &str| is_active(&night, &conditions_at(&format!("2026-12-19T{time}")));
        assert_eq!(
            ["21:59", "22:00", "23:59", "00:00", "06:29", "06:30"].map(is_active_at),
            [false, true, true, true, true, false]
        );
        // The weekday is that of the day when the period starts.
        let fridays =
            json!({ "from": "22:00", "to": "06:00", "repeat": { "every": "week", "days": ["fri"] } });
        assert!(
            is_active(&fridays, &conditions_at("2026-12-19T05:00"))
                && !is_active(&fridays, &conditions_at("2026-12-19T23:00"))
        );
    }

    #[test]
    fn by_the_sun() {
        let day = json!({ "from": "sunrise", "to": "sunset-00:30" });
        let is_active_at = |time: &str| is_active(&day, &conditions_at(&format!("2026-12-21T{time}")));
        assert_eq!(["08:30", "08:50", "14:10", "14:30"].map(is_active_at), [false, true, true, false]);
        let mut far_north = conditions_at("2026-12-21T12:30");
        far_north.location = Some((69.65, 18.96));
        assert!(
            !is_active(&day, &far_north)
                && is_active(&json!({ "from": "sunset", "to": "sunrise" }), &far_north)
        );
        far_north.location = None;
        assert!(active_automation(0, day.as_object().unwrap(), &far_north).is_err());
    }

    #[test]
    fn times_are_read() {
        let read = |text: &str| TimeOfDay::read(&json!(text)).ok();
        assert_eq!(read("7:05"), Some(TimeOfDay::Clock(425)));
        assert_eq!(read("23:30+01:00"), Some(TimeOfDay::Clock(30)));
        assert_eq!(read("sunset - 90m"), Some(TimeOfDay::Sunset(-90)));
        assert_eq!(read("sunrise+1h"), Some(TimeOfDay::Sunrise(60)));
        assert_eq!(["24:00", "7", "sunset+", "noon", "12:60", "", "å:00"].map(read), [None; 7]);
    }

    #[test]
    fn on_which_days() {
        let repeats_on =
            |repeat: Json, day: &str| is_repeat_day(Some(&repeat), day.parse().unwrap()).unwrap();
        let every_other_day =
            json!({ "every": "day", "interval": 2, "start": "2026-12-01", "until": "2026-12-05" });
        let days = ["2026-11-29", "2026-12-01", "2026-12-02", "2026-12-05", "2026-12-07"];
        assert_eq!(
            days.map(|day| repeats_on(every_other_day.clone(), day)),
            [false, true, false, true, false]
        );
        let winter = json!({ "every": "year", "between": ["12-01", "02-28"] });
        let days = ["2026-11-30", "2026-12-01", "2027-02-28", "2027-03-01"];
        assert_eq!(days.map(|day| repeats_on(winter.clone(), day)), [false, true, true, false]);
        assert!(repeats_on(json!({ "every": "month", "days": [1, 15] }), "2026-12-15"));
        let every_other_week =
            json!({ "every": "week", "interval": 2, "start": "2026-12-01", "days": ["tue", "Friday"] });
        let days = ["2026-12-01", "2026-12-04", "2026-12-08", "2026-12-15"];
        assert_eq!(days.map(|day| repeats_on(every_other_week.clone(), day)), [true, true, false, true]);
        let bad_repeats = [json!("daily"), json!({ "every": "noon" }), json!({ "start": "2026-02-30" })];
        assert!(
            bad_repeats.iter().all(|repeat| is_repeat_day(Some(repeat), Date::constant(2026, 1, 1)).is_err())
        );
    }

    #[test]
    fn the_weather_the_calendar_and_the_windows() {
        let mut conditions = conditions_at("2026-12-19T12:00");
        let forecast_hour = |hours_ahead: i64, condition: &str| ForecastHour {
            at: conditions.time + hours_ahead * HOUR_MS,
            condition: condition.into(),
        };
        let hours = vec![forecast_hour(2, "snow"), forecast_hour(6, "rain")];
        conditions.weather = Weather { condition: "cloudy".into(), temperature: Some(-2.0), hours };
        let new_event = |title: &str, all_day| Event {
            title: title.into(),
            start: conditions.time - HOUR_MS,
            end: conditions.time + HOUR_MS,
            all_day,
            ..Event::default()
        };
        conditions.events = vec![new_event("Stand-up meeting", false), new_event("Holiday", true)];
        conditions.open_apps = BTreeMap::from([("steam".into(), conditions.time)]);
        for (automation, is_expected) in [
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
            assert_eq!(is_active(&automation, &conditions), is_expected, "{automation}");
        }
        let active = active_automation(0, json!({ "event": "meeting" }).as_object().unwrap(), &conditions)
            .unwrap()
            .unwrap();
        assert_eq!((active.start, active.end), (conditions.time - HOUR_MS, conditions.time + HOUR_MS));
        let bad_automations =
            [json!({ "weather": "hail" }), json!({ "from": "10:00" }), json!({ "temperature": 4 })];
        let bad_automations = bad_automations.map(|automation| automation.as_object().cloned().unwrap());
        assert_eq!(problems(&bad_automations, &conditions).len(), 3);
    }
}
