//! Dates, as the user's config has them: a preset, the language's own way, or a pattern like `ddd d MMM`.

use crate::Object;
use pure_rust_locales::{Locale, locale_match};
use serde_json::Value as Json;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Day {
    pub year: i16,
    /// From 1.
    pub month: u8,
    pub day: u8,
    /// 0 is Sunday.
    pub weekday: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dates {
    pattern: String,
    locale: Locale,
}

impl Default for Dates {
    fn default() -> Self {
        Self::new(&[], "")
    }
}

impl Dates {
    /// The first `"dateTime"` with a `"date"` (a pill's own, then the config's); none: 2026-11-25.
    pub fn new(date_time: &[&Object], locale: &str) -> Self {
        let said =
            date_time.iter().find_map(|d| d.get("date").and_then(Json::as_str).filter(|d| !d.is_empty()));
        let locale = Locale::try_from(locale).unwrap_or(Locale::en_GB);
        let pattern = match said {
            None | Some("iso") => "yyyy-MM-dd".into(),
            Some("dmy") => "dd/MM/yyyy".into(),
            Some("mdy") => "MM/dd/yyyy".into(),
            Some("dots") => "dd.MM.yyyy".into(),
            Some("long") => "d MMM yyyy".into(),
            Some("language") => from_c(locale_match!(locale => LC_TIME::D_FMT)),
            Some(own) => own.into(),
        };
        Self { pattern, locale }
    }

    /// As a pattern, whatever it was called.
    pub fn pattern(&self) -> &str {
        &self.pattern
    }

    pub fn said(&self, day: Day) -> String {
        self.filled(&self.pattern, day)
    }

    /// Without the year.
    pub fn short(&self, day: Day) -> String {
        let part = |c: char| matches!(c, 'd' | 'M' | 'y');
        let mut pattern = self.pattern.as_str();
        if pattern.starts_with('y') {
            pattern = pattern.trim_start_matches('y').trim_start_matches(|c| !part(c));
        }
        if pattern.ends_with('y') {
            pattern = pattern.trim_end_matches('y').trim_end_matches(|c| !part(c));
        }
        self.filled(&pattern.replace('y', ""), day)
    }

    /// "Thu 17", whatever the user's dates look like.
    pub fn weekday_and_day(&self, day: Day) -> String {
        self.filled("ddd d", day)
    }

    /// A weekday's name, 0 is Sunday.
    pub fn weekday(&self, day: u8) -> String {
        self.of_weekday("dddd", day)
    }

    pub fn of_weekday(&self, pattern: &str, day: u8) -> String {
        self.filled(pattern, Day { year: 0, month: 1, day: 1, weekday: day })
    }

    /// From 1.
    pub fn of_month(&self, pattern: &str, month: u8) -> String {
        self.filled(pattern, Day { year: 0, month, day: 1, weekday: 0 })
    }

    /// As a pattern has it. `LLLL`: the month's name by itself, which some languages write in another way.
    pub fn filled(&self, pattern: &str, day: Day) -> String {
        let locale = self.locale;
        let of = |names: &[&str], at: u8| names.get(usize::from(at)).map_or("", |n| n.trim()).to_owned();
        let month = day.month.saturating_sub(1);
        let mut out = String::new();
        let mut rest = pattern;
        while let Some(first) = rest.chars().next() {
            // (as Qt reads them: 'of' is said as it is)
            if first == '\'' {
                let inside = &rest[1..];
                let (said, after) = inside.split_once('\'').unwrap_or((inside, ""));
                out.push_str(if said.is_empty() { "'" } else { said });
                rest = after;
                continue;
            }
            let most = match first {
                'd' | 'M' | 'L' | 'y' => 4,
                _ => 1,
            };
            let length = rest.chars().take(most).take_while(|c| *c == first).count();
            out += &match (first, length) {
                ('d', 1) => day.day.to_string(),
                ('d', 2) => format!("{:02}", day.day),
                ('d', 3) => of(locale_match!(locale => LC_TIME::ABDAY), day.weekday),
                ('d', _) => of(locale_match!(locale => LC_TIME::DAY), day.weekday),
                ('M', 1) => day.month.to_string(),
                ('M', 2) => format!("{:02}", day.month),
                ('M', 3) => of(locale_match!(locale => LC_TIME::ABMON), month),
                ('M', _) => of(locale_match!(locale => LC_TIME::MON), month),
                ('L', _) => {
                    let alone: Option<&[&str]> = locale_match!(locale => LC_TIME::ALT_MON);
                    of(alone.unwrap_or(locale_match!(locale => LC_TIME::MON)), month)
                }
                ('y', 2) => format!("{:02}", day.year.rem_euclid(100)),
                ('y', 3 | 4) => day.year.to_string(),
                _ => rest.chars().take(length).collect(),
            };
            rest = &rest[length * first.len_utf8()..];
        }
        out
    }
}

/// As `"weekStart"` has them.
pub const WEEKDAYS: [&str; 7] =
    ["sunday", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday"];

/// Whether weeks are numbered: the first `"dateTime"` that says so.
pub fn week_numbers(date_time: &[&Object]) -> bool {
    date_time.iter().find_map(|d| d.get("weekNumbers")?.as_bool()).unwrap_or(true)
}

/// The day a week starts on, 0 is Sunday: the first `"dateTime"` that says so, else as the language's country has it.
pub fn week_start(date_time: &[&Object], locale: &str) -> u8 {
    let day = |said: &str| (0..7).zip(WEEKDAYS).find(|(_, day)| *day == said).map(|(at, _)| at);
    let said = date_time.iter().find_map(|d| d.get("weekStart").and_then(Json::as_str).and_then(day));
    said.unwrap_or_else(|| {
        let locale = Locale::try_from(locale).unwrap_or(Locale::en_GB);
        let first: Option<i64> = locale_match!(locale => LC_TIME::FIRST_WEEKDAY);
        let week: Option<&[i64]> = locale_match!(locale => LC_TIME::WEEK);
        // (counted from 1, from the weekday of the date there: a Monday, or a Sunday)
        let from = i64::from(week.and_then(|w| w.get(1)) == Some(&19_971_201));
        u8::try_from((from + first.unwrap_or(1) - 1).rem_euclid(7)).unwrap_or(1)
    })
}

/// C's way to write a pattern, in ours.
fn from_c(format: &str) -> String {
    let mut out = String::new();
    let mut signs = format.chars();
    while let Some(sign) = signs.next() {
        if sign != '%' {
            out.push(sign);
            continue;
        }
        // (%-d: without a zero before it)
        let (sign, bare) = match signs.next() {
            Some('-') => (signs.next(), true),
            sign => (sign, false),
        };
        out += match sign {
            Some('Y') => "yyyy",
            Some('y') => "yy",
            Some('m') if bare => "M",
            Some('m') => "MM",
            Some('b' | 'h') => "MMM",
            Some('B') => "MMMM",
            Some('e') => "d",
            Some('d') if bare => "d",
            Some('d') => "dd",
            Some('a') => "ddd",
            Some('A') => "dddd",
            _ => "",
        };
    }
    out
}
