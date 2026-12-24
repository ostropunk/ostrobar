//! When the sun rises and sets, calculated with NOAA's simplified method. It is right to within a minute or
//! two.

use jiff::{Timestamp, civil::Date, tz::TimeZone};

const MINUTE_MS: f64 = 60_000.0;
const DAY_MS: i64 = 24 * 60 * 60_000;

/// The sun on one date at one place. Times are in milliseconds since 1970.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SunTimes {
    RisesAndSets {
        rise: i64,
        set: i64,
    },
    /// Midnight sun: the sun is up all day.
    AlwaysUp,
    /// Polar night: the sun is down all day.
    AlwaysDown,
}

impl SunTimes {
    pub fn on_date(date: Date, lat: f64, lon: f64) -> Self {
        let midnight_utc = date.at(0, 0, 0, 0).to_zoned_datetime(TimeZone::UTC);
        let midnight_ms = midnight_utc.map_or(0, |time| time.timestamp().as_millisecond()) as f64;
        // The day of the year as an angle.
        let year_angle = std::f64::consts::TAU / 365.0 * (f64::from(date.day_of_year()) - 1.0);
        let equation_of_time = 229.18
            * (0.000075 + 0.001868 * year_angle.cos()
                - 0.032077 * year_angle.sin()
                - 0.014615 * (2.0 * year_angle).cos()
                - 0.040849 * (2.0 * year_angle).sin());
        let declination = 0.006918 - 0.399912 * year_angle.cos() + 0.070257 * year_angle.sin()
            - 0.006758 * (2.0 * year_angle).cos()
            + 0.000907 * (2.0 * year_angle).sin()
            - 0.002697 * (3.0 * year_angle).cos()
            + 0.00148 * (3.0 * year_angle).sin();
        let latitude = lat.to_radians();
        let hour_angle_cosine = 90.833_f64.to_radians().cos() / (latitude.cos() * declination.cos())
            - latitude.tan() * declination.tan();
        if hour_angle_cosine > 1.0 {
            return Self::AlwaysDown;
        }
        if hour_angle_cosine < -1.0 {
            return Self::AlwaysUp;
        }
        let hour_angle = hour_angle_cosine.acos().to_degrees();
        let time_ms = |minutes: f64| (midnight_ms + minutes * MINUTE_MS) as i64;
        Self::RisesAndSets {
            rise: time_ms(720.0 - 4.0 * (lon + hour_angle) - equation_of_time),
            set: time_ms(720.0 - 4.0 * (lon - hour_angle) - equation_of_time),
        }
    }

    /// Whether the sun is down at a moment.
    pub fn is_night(ms: i64, lat: f64, lon: f64) -> bool {
        // Far from Greenwich, a local day overlaps two days in UTC, so the days before and after are checked
        // as well.
        !(-1..=1).any(|day_offset| {
            let date = Timestamp::from_millisecond(ms + day_offset * DAY_MS).unwrap_or_default();
            match Self::on_date(date.to_zoned_datetime(TimeZone::UTC).date(), lat, lon) {
                Self::RisesAndSets { rise, set } => (rise..=set).contains(&ms),
                Self::AlwaysUp => day_offset == 0,
                Self::AlwaysDown => false,
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn milliseconds(text: &str) -> i64 {
        text.parse::<Timestamp>().map_or(0, |time| time.as_millisecond())
    }

    #[test]
    fn it_rises_and_sets_when_the_almanac_says() -> Result<(), jiff::Error> {
        // Stockholm in local time: 03:31-22:08 at midsummer, and 08:43-14:48 in December.
        let is_near = |actual: i64, expected: &str| (actual - milliseconds(expected)).abs() < 3 * 60_000;
        for (date, expected_rise, expected_set) in [
            (Date::new(2026, 6, 21)?, "2026-06-21T01:31:00Z", "2026-06-21T20:08:00Z"),
            (Date::new(2026, 12, 21)?, "2026-12-21T07:43:00Z", "2026-12-21T13:48:00Z"),
        ] {
            let times = SunTimes::on_date(date, 59.33, 18.07);
            assert!(
                matches!(times, SunTimes::RisesAndSets { rise, set } if is_near(rise, expected_rise) && is_near(set, expected_set)),
                "{times:?}"
            );
        }
        assert_eq!(SunTimes::on_date(Date::new(2026, 6, 21)?, 69.65, 18.96), SunTimes::AlwaysUp);
        assert_eq!(SunTimes::on_date(Date::new(2026, 12, 21)?, 69.65, 18.96), SunTimes::AlwaysDown);
        // In the south, the seasons are the other way round.
        assert_eq!(SunTimes::on_date(Date::new(2026, 12, 21)?, -75.0, 0.0), SunTimes::AlwaysUp);
        Ok(())
    }

    #[test]
    fn its_night_where_the_place_is() {
        let is_night_at = |time: &str, lat, lon| SunTimes::is_night(milliseconds(time), lat, lon);
        assert!(is_night_at("2026-12-16T15:00:00Z", 59.33, 18.07));
        assert!(!is_night_at("2026-12-16T12:00:00Z", 59.33, 18.07));
        // In Tokyo and Auckland, the morning is still the evening of the day before in Greenwich.
        assert!(!is_night_at("2026-12-16T23:00:00Z", 35.68, 139.69));
        assert!(is_night_at("2026-12-16T12:00:00Z", 35.68, 139.69));
        assert!(!is_night_at("2026-12-16T19:00:00Z", -36.85, 174.76));
        assert!(
            !is_night_at("2026-06-21T23:30:00Z", 69.65, 18.96)
                && is_night_at("2026-12-21T12:00:00Z", 69.65, 18.96)
        );
    }
}
