//! When the sun rises and sets, calculated with NOAA's simplified method. It is right to within a minute or
//! two.

use jiff::{Timestamp, civil::Date, tz::TimeZone};

const MINUTE: f64 = 60_000.0;
const DAY: i64 = 24 * 60 * 60_000;

/// The sun on one date at one place. Times are in milliseconds since 1970.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sun {
    Rises {
        rise: i64,
        set: i64,
    },
    /// Midnight sun: the sun is up all day.
    Up,
    /// Polar night: the sun is down all day.
    Down,
}

impl Sun {
    pub fn on(date: Date, lat: f64, lon: f64) -> Self {
        let midnight = date.at(0, 0, 0, 0).to_zoned_datetime(TimeZone::UTC);
        let midnight = midnight.map_or(0, |at| at.timestamp().as_millisecond()) as f64;
        // The day of the year as an angle.
        let g = std::f64::consts::TAU / 365.0 * (f64::from(date.day_of_year()) - 1.0);
        let equation = 229.18
            * (0.000075 + 0.001868 * g.cos()
                - 0.032077 * g.sin()
                - 0.014615 * (2.0 * g).cos()
                - 0.040849 * (2.0 * g).sin());
        let declination = 0.006918 - 0.399912 * g.cos() + 0.070257 * g.sin() - 0.006758 * (2.0 * g).cos()
            + 0.000907 * (2.0 * g).sin()
            - 0.002697 * (3.0 * g).cos()
            + 0.00148 * (3.0 * g).sin();
        let lat = lat.to_radians();
        let hour =
            90.833_f64.to_radians().cos() / (lat.cos() * declination.cos()) - lat.tan() * declination.tan();
        if hour > 1.0 {
            return Self::Down;
        }
        if hour < -1.0 {
            return Self::Up;
        }
        let hour = hour.acos().to_degrees();
        let at = |minutes: f64| (midnight + minutes * MINUTE) as i64;
        Self::Rises {
            rise: at(720.0 - 4.0 * (lon + hour) - equation),
            set: at(720.0 - 4.0 * (lon - hour) - equation),
        }
    }

    /// Whether the sun is down at a moment.
    pub fn is_night(ms: i64, lat: f64, lon: f64) -> bool {
        // Far from Greenwich, a local day overlaps two days in UTC, so the days before and after are checked
        // as well.
        !(-1..=1).any(|days| {
            let date = Timestamp::from_millisecond(ms + days * DAY).unwrap_or_default();
            match Self::on(date.to_zoned_datetime(TimeZone::UTC).date(), lat, lon) {
                Self::Rises { rise, set } => (rise..=set).contains(&ms),
                Self::Up => days == 0,
                Self::Down => false,
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(text: &str) -> i64 {
        text.parse::<Timestamp>().map_or(0, |t| t.as_millisecond())
    }

    #[test]
    fn it_rises_and_sets_when_the_almanac_says() -> Result<(), jiff::Error> {
        // Stockholm in local time: 03:31-22:08 at midsummer, and 08:43-14:48 in December.
        let near = |got: i64, right: &str| (got - ms(right)).abs() < 3 * 60_000;
        for (date, rise, set) in [
            (Date::new(2026, 6, 21)?, "2026-06-21T01:31:00Z", "2026-06-21T20:08:00Z"),
            (Date::new(2026, 12, 21)?, "2026-12-21T07:43:00Z", "2026-12-21T13:48:00Z"),
        ] {
            let sun = Sun::on(date, 59.33, 18.07);
            assert!(
                matches!(sun, Sun::Rises { rise: r, set: s } if near(r, rise) && near(s, set)),
                "{sun:?}"
            );
        }
        assert_eq!(Sun::on(Date::new(2026, 6, 21)?, 69.65, 18.96), Sun::Up);
        assert_eq!(Sun::on(Date::new(2026, 12, 21)?, 69.65, 18.96), Sun::Down);
        // In the south, the seasons are the other way round.
        assert_eq!(Sun::on(Date::new(2026, 12, 21)?, -75.0, 0.0), Sun::Up);
        Ok(())
    }

    #[test]
    fn its_night_where_the_place_is() {
        let night = |at: &str, lat, lon| Sun::is_night(ms(at), lat, lon);
        assert!(night("2026-12-16T15:00:00Z", 59.33, 18.07));
        assert!(!night("2026-12-16T12:00:00Z", 59.33, 18.07));
        // In Tokyo and Auckland, the morning is still the evening of the day before in Greenwich.
        assert!(!night("2026-12-16T23:00:00Z", 35.68, 139.69));
        assert!(night("2026-12-16T12:00:00Z", 35.68, 139.69));
        assert!(!night("2026-12-16T19:00:00Z", -36.85, 174.76));
        assert!(!night("2026-06-21T23:30:00Z", 69.65, 18.96) && night("2026-12-21T12:00:00Z", 69.65, 18.96));
    }
}
