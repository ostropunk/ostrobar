//! Turns the steps that a service gave into the forecast that is shown: now, the next hours and the week.

use crate::symbol::Symbol;
use jiff::{Timestamp, civil::Date, tz::TimeZone};
use ostrobar_pill::{Settings, SunTimes, number_setting};
use serde::{Deserialize, Serialize};

const HOUR_MS: i64 = 60 * 60_000;

/// The weather at one time, in the same form for all services. The units are degrees Celsius, metres per
/// second, millimetres and per cent.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct ForecastStep {
    /// In milliseconds since 1970.
    pub at: i64,
    pub temperature: f64,
    pub wind: f64,
    pub gust: f64,
    /// The direction that the wind blows from, in degrees.
    pub from: f64,
    /// How much rain or snow falls until the next step.
    pub rain: f64,
    /// How likely the rain or snow is.
    pub chance: f64,
    pub humidity: f64,
    pub symbol: Symbol,
}

impl ForecastStep {
    /// Returns what the temperature feels like. That is the wind chill if it is cold and windy, and otherwise
    /// the temperature itself.
    pub fn feels_like(&self) -> f64 {
        let (temperature, wind_kmh) = (self.temperature, self.wind * 3.6);
        if temperature > 10.0 || wind_kmh < 4.8 {
            return temperature;
        }
        let wind_power = wind_kmh.powf(0.16);
        13.12 + 0.6215 * temperature - 11.37 * wind_power + 0.3965 * temperature * wind_power
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hour {
    pub step: ForecastStep,
    pub is_night: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Day {
    pub date: Date,
    pub low: f64,
    pub high: f64,
    pub rain: f64,
    pub symbol: Symbol,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Forecast {
    pub now: Hour,
    pub hours: Vec<Hour>,
    pub days: Vec<Day>,
    pub sun: SunTimes,
}

/// How much of the forecast is shown.
#[derive(Debug, Clone, Copy)]
pub struct ForecastLength {
    pub hours: usize,
    pub days: usize,
}

impl ForecastLength {
    pub fn new(settings: &Settings) -> Self {
        let count = |key, max| number_setting(settings, key, 1..=max) as usize;
        Self { hours: count("hours", 24), days: count("days", 14) }
    }
}

impl Forecast {
    /// Makes the forecast. Returns None if all the steps are in the past. `time_zone` is the computer's time zone,
    /// which decides when a day begins.
    pub fn new(
        steps: &[ForecastStep],
        (lat, lon): (f64, f64),
        now: i64,
        time_zone: &TimeZone,
        length: ForecastLength,
    ) -> Option<Self> {
        let to_hour =
            |step: &ForecastStep| Hour { step: *step, is_night: SunTimes::is_night(step.at, lat, lon) };
        // The step nearest to now.
        let current_index = steps.iter().position(|s| s.at > now - HOUR_MS / 2)?;
        let (current, later_steps) = steps.get(current_index..)?.split_first()?;
        let later_steps =
            later_steps.iter().take_while(|s| s.at - current.at <= (length.hours as i64 + 1) * HOUR_MS);

        let local_time =
            |ms| Timestamp::from_millisecond(ms).unwrap_or_default().to_zoned_datetime(time_zone.clone());
        let today = local_time(now).date();
        let mut days: Vec<(Date, Vec<(i8, ForecastStep)>)> = Vec::new();
        for step in steps {
            let time = local_time(step.at);
            let is_full = days.len() == length.days;
            match days.last_mut() {
                _ if time.date() < today => {}
                Some((date, day_steps)) if *date == time.date() => day_steps.push((time.hour(), *step)),
                _ if is_full => break,
                _ => days.push((time.date(), vec![(time.hour(), *step)])),
            }
        }
        let days = days.into_iter().map(|(date, steps)| summarize_day(date, &steps)).collect();
        Some(Self {
            now: to_hour(current),
            hours: later_steps.take(length.hours).map(to_hour).collect(),
            days,
            sun: SunTimes::on_date(today, lat, lon),
        })
    }
}

fn summarize_day(date: Date, steps: &[(i8, ForecastStep)]) -> Day {
    let temperatures = || steps.iter().map(|(_, s)| s.temperature);
    // A day's symbol comes from the hours when people are awake, if there are any left of them.
    let daytime_symbols = steps.iter().filter(|(hour, _)| (9..=18).contains(hour)).map(|(_, s)| s.symbol);
    let heaviest_symbol = |symbols: &mut dyn Iterator<Item = Symbol>| {
        // If several are equally heavy, the first one is used.
        symbols.reduce(|heaviest, symbol| if symbol.weight() > heaviest.weight() { symbol } else { heaviest })
    };
    let symbol = heaviest_symbol(&mut daytime_symbols.into_iter())
        .or_else(|| heaviest_symbol(&mut steps.iter().map(|(_, s)| s.symbol)));
    Day {
        date,
        low: temperatures().fold(f64::INFINITY, f64::min),
        high: temperatures().fold(f64::NEG_INFINITY, f64::max),
        rain: steps.iter().map(|(_, s)| s.rain).sum(),
        symbol: symbol.unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_steps_or_with_old_ones_theres_no_forecast() {
        let forecast = |steps: &[ForecastStep], now| {
            Forecast::new(steps, (59.33, 18.07), now, &TimeZone::UTC, ForecastLength { hours: 12, days: 7 })
        };
        assert_eq!(forecast(&[], 0), None);
        let steps = [1, 2].map(|h| ForecastStep { at: h * HOUR_MS, ..ForecastStep::default() });
        assert_eq!(
            forecast(&steps, 2 * HOUR_MS).map(|f| (f.now.step.at, f.hours.len())),
            Some((2 * HOUR_MS, 0))
        );
        assert_eq!(forecast(&steps, 9 * HOUR_MS), None);
    }

    #[test]
    fn as_many_hours_and_days_as_the_settings_say() {
        let steps: Vec<_> =
            (0..240).map(|h| ForecastStep { at: h * HOUR_MS, ..ForecastStep::default() }).collect();
        let lengths = |settings: serde_json::Value| {
            let length = ForecastLength::new(&settings.as_object().cloned().unwrap_or_default());
            let forecast = Forecast::new(&steps, (59.33, 18.07), 0, &TimeZone::UTC, length);
            forecast.map(|f| (f.hours.len(), f.days.len()))
        };
        assert_eq!(lengths(serde_json::json!({ "hours": 18, "days": 3 })), Some((18, 3)));
        assert_eq!(
            lengths(serde_json::json!({ "hours": 0, "days": 99 })),
            Some((1, 10)),
            "held within, and what there is"
        );
    }

    #[test]
    fn wind_makes_the_cold_colder() {
        let feels = |temperature, wind| {
            ForecastStep { temperature, wind, ..ForecastStep::default() }.feels_like().round() as i32
        };
        assert_eq!([feels(-10.0, 10.0), feels(0.0, 1.0), feels(15.0, 10.0)], [-20, 0, 15]);
    }
}
