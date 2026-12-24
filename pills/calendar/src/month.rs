//! The days that are shown for a month: six weeks, starting with the week that has the first day of the
//! month.

use jiff::{ToSpan, civil::Date};

pub const WEEKS_SHOWN: usize = 6;

/// Returns the first day of the week that a day is in. `week_start` is the day that weeks start on, where 0 is
/// Sunday.
pub fn first_day_of_week(day: Date, week_start: u8) -> Date {
    let days_into_week = (day.weekday().to_sunday_zero_offset() - week_start as i8).rem_euclid(7);
    day.saturating_sub(i64::from(days_into_week).days())
}

pub fn shown_days(month: Date, week_start: u8) -> Vec<Date> {
    first_day_of_week(month.first_of_month(), week_start).series(1.day()).take(WEEKS_SHOWN * 7).collect()
}

/// Returns the number of the week that starts on `first_day`. If weeks start on Monday, it follows ISO 8601,
/// where the first week of the year is the one with the first Thursday. Otherwise, the first week is the one
/// with 1 January.
pub fn week_number(first_day: Date, week_start: u8) -> i32 {
    if week_start == 1 {
        return i32::from(first_day.iso_week_date().week());
    }
    let last_day = first_day.saturating_add(6.days());
    let first_week_start = first_day_of_week(last_day.first_of_year(), week_start);
    (first_day - first_week_start).get_days() / 7 + 1
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    #[test]
    fn six_weeks_from_the_first_days_week() {
        let december_days = shown_days(date(2026, 12, 17), 1);
        assert_eq!(
            (december_days[0], december_days[41], december_days.len()),
            (date(2026, 11, 30), date(2027, 1, 10), 42)
        );
        assert_eq!(shown_days(date(2026, 12, 17), 0)[0], date(2026, 11, 29));
        assert_eq!(first_day_of_week(date(2026, 12, 18), 6), date(2026, 12, 12));
    }

    #[test]
    fn weeks_are_numbered_as_the_country_does() {
        assert_eq!(week_number(date(2026, 12, 28), 1), 53);
        assert_eq!(week_number(date(2027, 1, 4), 1), 1);
        assert_eq!(week_number(date(2026, 12, 27), 0), 1, "it has 1 January");
        assert_eq!(week_number(date(2026, 12, 20), 0), 52);
    }
}
