//! Turns the steps that a service gave into the forecast that is shown: now, the next hours and the week.

use crate::symbol::Symbol;
use jiff::{Timestamp, civil::Date, tz::TimeZone};
use ostrobar_pill::{Settings, Sun, number_setting};
use serde::{Deserialize, Serialize};

const HOUR: i64 = 60 * 60_000;

/// The weather at one time, in the same form for all services. The units are degrees Celsius, metres per
/// second, millimetres and per cent.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Step {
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

impl Step {
    /// Returns what the temperature feels like. That is the wind chill if it is cold and windy, and otherwise
    /// the temperature itself.
    pub fn feels(&self) -> f64 {
        let (t, wind) = (self.temperature, self.wind * 3.6);
        if t > 10.0 || wind < 4.8 {
            return t;
        }
        let wind = wind.powf(0.16);
        13.12 + 0.6215 * t - 11.37 * wind + 0.3965 * t * wind
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hour {
    pub step: Step,
    pub night: bool,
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
    pub sun: Sun,
}

/// How much of the forecast is shown.
#[derive(Debug, Clone, Copy)]
pub struct Shown {
    pub hours: usize,
    pub days: usize,
}

impl Shown {
    pub fn new(settings: &Settings) -> Self {
        let many = |key, most| number_setting(settings, key, 1..=most) as usize;
        Self { hours: many("hours", 24), days: many("days", 14) }
    }
}

impl Forecast {
    /// Makes the forecast. Returns None if all the steps are in the past. `zone` is the computer's time zone,
    /// which decides when a day begins.
    pub fn new(
        steps: &[Step],
        (lat, lon): (f64, f64),
        now: i64,
        zone: &TimeZone,
        shown: Shown,
    ) -> Option<Self> {
        let hour = |step: &Step| Hour { step: *step, night: Sun::is_night(step.at, lat, lon) };
        // The step nearest to now.
        let first = steps.iter().position(|s| s.at > now - HOUR / 2)?;
        let (current, next) = steps.get(first..)?.split_first()?;
        let next = next.iter().take_while(|s| s.at - current.at <= (shown.hours as i64 + 1) * HOUR);

        let local = |ms| Timestamp::from_millisecond(ms).unwrap_or_default().to_zoned_datetime(zone.clone());
        let today = local(now).date();
        let mut days: Vec<(Date, Vec<(i8, Step)>)> = Vec::new();
        for step in steps {
            let at = local(step.at);
            let full = days.len() == shown.days;
            match days.last_mut() {
                _ if at.date() < today => {}
                Some((date, all)) if *date == at.date() => all.push((at.hour(), *step)),
                _ if full => break,
                _ => days.push((at.date(), vec![(at.hour(), *step)])),
            }
        }
        let days = days.into_iter().map(|(date, steps)| day(date, &steps)).collect();
        Some(Self {
            now: hour(current),
            hours: next.take(shown.hours).map(hour).collect(),
            days,
            sun: Sun::on(today, lat, lon),
        })
    }
}

fn day(date: Date, steps: &[(i8, Step)]) -> Day {
    let temperatures = || steps.iter().map(|(_, s)| s.temperature);
    // A day's symbol comes from the hours when people are awake, if there are any left of them.
    let up = steps.iter().filter(|(hour, _)| (9..=18).contains(hour)).map(|(_, s)| s.symbol);
    let heaviest = |symbols: &mut dyn Iterator<Item = Symbol>| {
        // If several are equally heavy, the first one is used.
        symbols.reduce(|most, s| if s.weight() > most.weight() { s } else { most })
    };
    let symbol = heaviest(&mut up.into_iter()).or_else(|| heaviest(&mut steps.iter().map(|(_, s)| s.symbol)));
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
        let forecast = |steps: &[Step], now| {
            Forecast::new(steps, (59.33, 18.07), now, &TimeZone::UTC, Shown { hours: 12, days: 7 })
        };
        assert_eq!(forecast(&[], 0), None);
        let steps = [1, 2].map(|h| Step { at: h * HOUR, ..Step::default() });
        assert_eq!(forecast(&steps, 2 * HOUR).map(|f| (f.now.step.at, f.hours.len())), Some((2 * HOUR, 0)));
        assert_eq!(forecast(&steps, 9 * HOUR), None);
    }

    #[test]
    fn as_many_hours_and_days_as_the_settings_say() {
        let steps: Vec<_> = (0..240).map(|h| Step { at: h * HOUR, ..Step::default() }).collect();
        let long = |settings: serde_json::Value| {
            let shown = Shown::new(&settings.as_object().cloned().unwrap_or_default());
            let forecast = Forecast::new(&steps, (59.33, 18.07), 0, &TimeZone::UTC, shown);
            forecast.map(|f| (f.hours.len(), f.days.len()))
        };
        assert_eq!(long(serde_json::json!({ "hours": 18, "days": 3 })), Some((18, 3)));
        assert_eq!(
            long(serde_json::json!({ "hours": 0, "days": 99 })),
            Some((1, 10)),
            "held within, and what there is"
        );
    }

    #[test]
    fn wind_makes_the_cold_colder() {
        let feels = |temperature, wind| Step { temperature, wind, ..Step::default() }.feels().round() as i32;
        assert_eq!([feels(-10.0, 10.0), feels(0.0, 1.0), feels(15.0, 10.0)], [-20, 0, 15]);
    }
}
