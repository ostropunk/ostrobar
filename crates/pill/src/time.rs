//! What time it is, and how the user says times and dates.

use crate::Settings;
use jiff::{Timestamp, ZonedDateTime, civil::Date, tz::TimeZone};
use ostrobar_core::{
    clock,
    dates::{self, Dates, Day},
};
use ostrobar_protocol::message::Surroundings;
use std::time::{SystemTime, UNIX_EPOCH};

/// What was typed as a time of day, in minutes after midnight: "7:40", "0740", "7:40 pm".
pub use ostrobar_core::clock::read as read_time;

/// Milliseconds since 1970.
pub fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
}

fn at(ms: i64, zone: TimeZone) -> ZonedDateTime {
    Timestamp::from_millisecond(ms).unwrap_or_default().to_zoned_datetime(zone)
}

/// A time of day where the computer is, in minutes after midnight.
pub fn minutes(ms: i64) -> u16 {
    let at = at(ms, TimeZone::system());
    at.hour() as u16 * 60 + at.minute() as u16
}

/// When it's next that time of day.
pub fn next_at(minutes: u16, now: i64) -> i64 {
    next_in(minutes, now, TimeZone::system())
}

/// (a time that's skipped in spring is as much later)
fn next_in(minutes: u16, now: i64, zone: TimeZone) -> i64 {
    let (hour, minute) = ((minutes / 60 % 24) as i8, (minutes % 60) as i8);
    let on = |date: Date| {
        let at = date.at(hour, minute, 0, 0).to_zoned_datetime(zone.clone()).ok()?;
        Some(at.timestamp().as_millisecond())
    };
    let mut date = at(now, zone.clone()).date();
    for _ in 0..3 {
        if let Some(ms) = on(date).filter(|ms| *ms > now) {
            return ms;
        }
        date = date.tomorrow().unwrap_or(date);
    }
    now + 24 * 60 * 60 * 1000
}

/// How many days from the one to the other, by their dates: 0 today, 1 tomorrow.
pub fn days_ahead(ms: i64, now: i64) -> i64 {
    let number = |ms| {
        let date = at(ms, TimeZone::system()).date();
        let midnight = date.at(0, 0, 0, 0).to_zoned_datetime(TimeZone::UTC);
        midnight.map_or(0, |at| at.timestamp().as_second().div_euclid(24 * 60 * 60))
    };
    number(ms) - number(now)
}

/// How an entry says times and dates: its own `"dateTime"`, else the config's, else the language's.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Clock {
    pub twelve: bool,
    /// The day a week starts on, 0 is Sunday.
    pub week_start: u8,
    /// Whether weeks are numbered.
    pub week_numbers: bool,
    dates: Dates,
}

/// What's told by its weekday, in ms: after a whole week it would be this one's.
const WEEK: i64 = 6 * 24 * 3_600_000;

impl Clock {
    pub fn new(surroundings: &Surroundings, settings: &Settings) -> Self {
        let own = settings.get("dateTime").and_then(|d| d.as_object()).cloned().unwrap_or_default();
        let both = [&own, &surroundings.date_time];
        Self {
            twelve: clock::is_twelve(&both, &surroundings.locale),
            week_start: dates::week_start(&both, &surroundings.locale),
            week_numbers: both.iter().find_map(|d| d.get("weekNumbers")?.as_bool()).unwrap_or(true),
            dates: Dates::new(&both, &surroundings.locale),
        }
    }

    /// The time of day where the computer is: "14:05", "2:05 PM".
    pub fn time(&self, ms: i64) -> String {
        self.time_of_day(minutes(ms))
    }

    pub fn time_of_day(&self, minutes: u16) -> String {
        clock::said(minutes, self.twelve)
    }

    /// The hour alone, for a row of them: "18", "6". `first` of the row, and where it turns, it says which half of
    /// the day: "6PM".
    pub fn hour(&self, ms: i64, first: bool) -> String {
        let hour = minutes(ms) / 60;
        clock::hour(hour, self.twelve, first || hour.is_multiple_of(12))
    }

    /// "Thu 17".
    pub fn weekday_and_day(&self, ms: i64) -> String {
        self.dates.weekday_and_day(day(ms))
    }

    /// When something came, for a list: today the time, the past week the weekday too, else the date; without its year
    /// in this one.
    pub fn when(&self, ms: i64) -> String {
        let (now, date) = (now(), today(ms));
        let this_day = today(now);
        match () {
            () if date == this_day => self.time(ms),
            () if (0..WEEK).contains(&(now - ms)) => {
                format!("{} {}", self.written(date, "ddd"), self.time(ms))
            }
            () if date.year() == this_day.year() => self.written(date, "d MMM"),
            () => self.date(ms),
        }
    }

    pub fn date(&self, ms: i64) -> String {
        self.dates.said(day(ms))
    }

    /// The date without its year.
    pub fn short_date(&self, ms: i64) -> String {
        self.dates.short(day(ms))
    }

    /// A date as a pattern has it, whatever the user's dates look like: "dddd d MMMM"; "LLLL" is a month by itself.
    pub fn written(&self, date: Date, pattern: &str) -> String {
        self.dates.filled(pattern, whole(date))
    }

    /// As the user's dates are, with the year.
    pub fn whole_day(&self, date: Date) -> String {
        self.dates.said(whole(date))
    }

    /// Without it.
    pub fn day(&self, date: Date) -> String {
        self.dates.short(whole(date))
    }

    /// A weekday's name, 0 is Sunday.
    pub fn weekday(&self, day: u8) -> String {
        self.dates.weekday(day)
    }
}

/// Its date where the computer is.
fn day(ms: i64) -> Day {
    whole(today(ms))
}

/// The date it is then, where the computer is.
pub fn today(ms: i64) -> Date {
    at(ms, TimeZone::system()).date()
}

/// When a day's minute is (one that's skipped in spring is as much later).
pub fn moment(date: Date, minutes: u16) -> i64 {
    let at =
        date.at((minutes / 60 % 24) as i8, (minutes % 60) as i8, 0, 0).to_zoned_datetime(TimeZone::system());
    at.map_or(0, |at| at.timestamp().as_millisecond())
}

/// For a file's name: "2026-12-19_03-20-05".
pub fn stamp(ms: i64) -> String {
    let at = Timestamp::from_millisecond(ms).unwrap_or_default().to_zoned_datetime(TimeZone::system());
    at.strftime("%Y-%m-%d_%H-%M-%S").to_string()
}

fn whole(date: Date) -> Day {
    let weekday = date.weekday().to_sunday_zero_offset() as u8;
    Day { year: date.year(), month: date.month() as u8, day: date.day() as u8, weekday }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_time_of_day_is_today_or_tomorrow() -> Result<(), jiff::Error> {
        let zone = TimeZone::get("Europe/Stockholm")?;
        let ms = |text: &str| text.parse::<Timestamp>().map(|t| t.as_millisecond());
        let next = |minutes, now: &str| ms(now).map(|now| next_in(minutes, now, zone.clone()));
        assert_eq!(next(420, "2026-12-16T05:59:59Z")?, ms("2026-12-16T06:00:00Z")?);
        assert_eq!(next(420, "2026-12-16T06:00:00Z")?, ms("2026-12-17T06:00:00Z")?, "now: the next one");
        assert_eq!(next(0, "2026-12-31T22:30:00Z")?, ms("2026-12-31T23:00:00Z")?, "over the year's end");
        // the night the clock goes forward there's no 02:30, and 7 is an hour sooner
        assert_eq!(next(150, "2027-03-28T00:00:00Z")?, ms("2027-03-28T01:30:00Z")?);
        assert_eq!(next(420, "2027-03-27T06:00:00Z")?, ms("2027-03-28T05:00:00Z")?);
        Ok(())
    }
}
