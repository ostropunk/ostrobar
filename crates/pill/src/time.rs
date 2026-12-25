//! The time, and how the user wants times and dates written.

use crate::Settings;
use jiff::{Timestamp, ZonedDateTime, civil::Date, tz::TimeZone};
use ostrobar_core::{
    clock,
    dates::{self, DateFormat, Day},
    formats,
};
use ostrobar_protocol::message::Surroundings;
use std::time::{SystemTime, UNIX_EPOCH};

/// Reads a time of day that the user has typed, such as "7:40", "0740" or "7:40 pm". Returns minutes after
/// midnight.
pub use ostrobar_core::clock::read_time;

/// The time now, in milliseconds since 1970.
pub fn now() -> i64 {
    let since_epoch = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    i64::try_from(since_epoch.as_millis()).unwrap_or(i64::MAX)
}

fn zoned_time(ms: i64, zone: TimeZone) -> ZonedDateTime {
    Timestamp::from_millisecond(ms).unwrap_or_default().to_zoned_datetime(zone)
}

/// The time of day in the computer's time zone, in minutes after midnight.
pub fn minutes_of_day(ms: i64) -> u16 {
    let time = zoned_time(ms, TimeZone::system());
    time.hour() as u16 * 60 + time.minute() as u16
}

/// The next time that the clock shows this time of day.
pub fn next_time_of_day(minutes: u16, now: i64) -> i64 {
    next_time_of_day_in_zone(minutes, now, TimeZone::system())
}

/// A time that is skipped when the clocks go forward in spring becomes as much later.
fn next_time_of_day_in_zone(minutes: u16, now: i64, zone: TimeZone) -> i64 {
    let (hour, minute) = ((minutes / 60 % 24) as i8, (minutes % 60) as i8);
    let time_on = |date: Date| {
        let time = date.at(hour, minute, 0, 0).to_zoned_datetime(zone.clone()).ok()?;
        Some(time.timestamp().as_millisecond())
    };
    let mut date = zoned_time(now, zone.clone()).date();
    for _ in 0..3 {
        if let Some(ms) = time_on(date).filter(|ms| *ms > now) {
            return ms;
        }
        date = date.tomorrow().unwrap_or(date);
    }
    now + 24 * 60 * 60 * 1000
}

/// The number of days between two dates: 0 for today, 1 for tomorrow.
pub fn days_ahead(ms: i64, now: i64) -> i64 {
    let day_number = |ms| {
        let date = zoned_time(ms, TimeZone::system()).date();
        let midnight = date.at(0, 0, 0, 0).to_zoned_datetime(TimeZone::UTC);
        midnight.map_or(0, |time| time.timestamp().as_second().div_euclid(24 * 60 * 60))
    };
    day_number(ms) - day_number(now)
}

/// How an entry writes times and dates. It follows the entry's own `"dateTime"`, then the config's, and then
/// the language's.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DateTimeFormat {
    pub is_twelve_hour: bool,
    /// The first day of the week, where 0 is Sunday.
    pub week_start: u8,
    /// Whether to show week numbers.
    pub shows_week_numbers: bool,
    dates: DateFormat,
}

/// How long something is described by its weekday, in milliseconds. After a whole week, the same weekday
/// would seem to mean this week's.
const WEEKDAY_RANGE_MS: i64 = 6 * 24 * 3_600_000;

impl DateTimeFormat {
    pub fn new(surroundings: &Surroundings, settings: &Settings) -> Self {
        let formats = formats::pill_choice_first(settings, "dateTime", &surroundings.date_time);
        Self {
            is_twelve_hour: clock::is_twelve_hour(&formats, &surroundings.locale),
            week_start: dates::week_start(&formats, &surroundings.locale),
            shows_week_numbers: dates::has_week_numbers(&formats),
            dates: DateFormat::new(&formats, &surroundings.locale),
        }
    }

    /// The time of day in the computer's time zone, such as "14:05" or "2:05 PM".
    pub fn time(&self, ms: i64) -> String {
        self.time_of_day(minutes_of_day(ms))
    }

    pub fn time_of_day(&self, minutes: u16) -> String {
        clock::format_time(minutes, self.is_twelve_hour)
    }

    /// Only the hour, such as "18" or "6", for a row of hours. With a 12-hour clock, the first one in the row
    /// and those at noon and midnight also say AM or PM, such as "6PM".
    pub fn hour(&self, ms: i64, is_first: bool) -> String {
        let hour = minutes_of_day(ms) / 60;
        clock::format_hour(hour, self.is_twelve_hour, is_first || hour.is_multiple_of(12))
    }

    /// The weekday and the day of the month, such as "Thu 17".
    pub fn weekday_and_day(&self, ms: i64) -> String {
        self.dates.format_weekday_and_day(day_of(ms))
    }

    /// When something arrived, for a list. If it was today, it is the time. In the past week, it is the
    /// weekday and the time. Before that, it is the date, with the year if it isn't this year.
    pub fn received_time(&self, ms: i64) -> String {
        let (now, date) = (now(), date_of(ms));
        let today = date_of(now);
        match () {
            () if date == today => self.time(ms),
            () if (0..WEEKDAY_RANGE_MS).contains(&(now - ms)) => {
                format!("{} {}", self.format_date(date, "ddd"), self.time(ms))
            }
            () if date.year() == today.year() => self.format_date(date, "d MMM"),
            () => self.date_with_year_at(ms),
        }
    }

    pub fn date_with_year_at(&self, ms: i64) -> String {
        self.dates.format(day_of(ms))
    }

    /// The date without the year.
    pub fn date_without_year_at(&self, ms: i64) -> String {
        self.dates.format_short(day_of(ms))
    }

    /// Writes a date in a certain pattern, such as "dddd d MMMM", whatever the user's own format is. "LLLL"
    /// is the name of a month that stands alone.
    pub fn format_date(&self, date: Date, pattern: &str) -> String {
        self.dates.format_with(pattern, to_day(date))
    }

    /// The date in the user's format, with the year.
    pub fn date_with_year(&self, date: Date) -> String {
        self.dates.format(to_day(date))
    }

    /// The date in the user's format, without the year.
    pub fn date_without_year(&self, date: Date) -> String {
        self.dates.format_short(to_day(date))
    }

    /// The name of a weekday, where 0 is Sunday.
    pub fn weekday_name(&self, day: u8) -> String {
        self.dates.weekday_name(day)
    }
}

/// The date in the computer's time zone.
fn day_of(ms: i64) -> Day {
    to_day(date_of(ms))
}

/// The date in the computer's time zone.
pub fn date_of(ms: i64) -> Date {
    zoned_time(ms, TimeZone::system()).date()
}

/// Returns when it is this many minutes after midnight on a certain date. A time that is skipped when the
/// clocks go forward in spring becomes as much later.
pub fn time_on_date(date: Date, minutes: u16) -> i64 {
    let time =
        date.at((minutes / 60 % 24) as i8, (minutes % 60) as i8, 0, 0).to_zoned_datetime(TimeZone::system());
    time.map_or(0, |time| time.timestamp().as_millisecond())
}

/// The date and time for the name of a file, such as "2026-12-19_03-20-05".
pub fn time_for_file_name(ms: i64) -> String {
    let time = Timestamp::from_millisecond(ms).unwrap_or_default().to_zoned_datetime(TimeZone::system());
    time.strftime("%Y-%m-%d_%H-%M-%S").to_string()
}

fn to_day(date: Date) -> Day {
    let weekday = date.weekday().to_sunday_zero_offset() as u8;
    Day { year: date.year(), month: date.month() as u8, day: date.day() as u8, weekday }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_time_of_day_is_today_or_tomorrow() -> Result<(), jiff::Error> {
        let zone = TimeZone::get("Europe/Stockholm")?;
        let read_ms = |text: &str| text.parse::<Timestamp>().map(|t| t.as_millisecond());
        let next =
            |minutes, now: &str| read_ms(now).map(|now| next_time_of_day_in_zone(minutes, now, zone.clone()));
        assert_eq!(next(420, "2026-12-16T05:59:59Z")?, read_ms("2026-12-16T06:00:00Z")?);
        assert_eq!(next(420, "2026-12-16T06:00:00Z")?, read_ms("2026-12-17T06:00:00Z")?, "now: the next one");
        assert_eq!(next(0, "2026-12-31T22:30:00Z")?, read_ms("2026-12-31T23:00:00Z")?, "over the year's end");
        // There is no 02:30 the night the clocks go forward, and 7 o'clock comes an hour sooner.
        assert_eq!(next(150, "2027-03-28T00:00:00Z")?, read_ms("2027-03-28T01:30:00Z")?);
        assert_eq!(next(420, "2027-03-27T06:00:00Z")?, read_ms("2027-03-28T05:00:00Z")?);
        Ok(())
    }
}
