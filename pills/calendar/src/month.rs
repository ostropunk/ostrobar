//! Which days a month shows: six weeks, from the week its first day is in.

use jiff::{ToSpan, civil::Date};

pub const WEEKS: usize = 6;

/// `start`: the day weeks start on, 0 is Sunday.
pub fn week_of(day: Date, start: u8) -> Date {
    let since = (day.weekday().to_sunday_zero_offset() - start as i8).rem_euclid(7);
    day.saturating_sub(i64::from(since).days())
}

pub fn days(month: Date, start: u8) -> Vec<Date> {
    week_of(month.first_of_month(), start).series(1.day()).take(WEEKS * 7).collect()
}

/// The number of the week that starts then. Weeks from Monday: ISO 8601 (the first has the year's first Thursday);
/// others: the first has 1 January.
pub fn number(first: Date, start: u8) -> i32 {
    if start == 1 {
        return i32::from(first.iso_week_date().week());
    }
    let last = first.saturating_add(6.days());
    let one = week_of(last.first_of_year(), start);
    (first - one).get_days() / 7 + 1
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    #[test]
    fn six_weeks_from_the_first_days_week() {
        let monday = days(date(2026, 12, 17), 1);
        assert_eq!((monday[0], monday[41], monday.len()), (date(2026, 11, 30), date(2027, 1, 10), 42));
        assert_eq!(days(date(2026, 12, 17), 0)[0], date(2026, 11, 29));
        assert_eq!(week_of(date(2026, 12, 18), 6), date(2026, 12, 12));
    }

    #[test]
    fn weeks_are_numbered_as_the_country_does() {
        assert_eq!(number(date(2026, 12, 28), 1), 53);
        assert_eq!(number(date(2027, 1, 4), 1), 1);
        assert_eq!(number(date(2026, 12, 27), 0), 1, "it has 1 January");
        assert_eq!(number(date(2026, 12, 20), 0), 52);
    }
}
