//! Writes dates the way the user's config says: with a preset, in the way of the user's language, or with a
//! pattern such as `ddd d MMM`.

use crate::Object;
use pure_rust_locales::{Locale, locale_match};
use serde_json::Value as Json;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Day {
    pub year: i16,
    /// 1 is January.
    pub month: u8,
    pub day: u8,
    /// 0 is Sunday.
    pub weekday: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DateFormat {
    pattern: String,
    locale: Locale,
}

impl Default for DateFormat {
    fn default() -> Self {
        Self::new(&[], "")
    }
}

impl DateFormat {
    /// Uses the first `"dateTime"` that has a `"date"`. A pill's own comes first, and then the config's. If
    /// none has one, dates are written as 2026-11-25.
    pub fn new(date_time: &[&Object], locale: &str) -> Self {
        let chosen =
            date_time.iter().find_map(|d| d.get("date").and_then(Json::as_str).filter(|d| !d.is_empty()));
        let locale = Locale::try_from(locale).unwrap_or(Locale::en_GB);
        let pattern = match chosen {
            None | Some("iso") => "yyyy-MM-dd".into(),
            Some("dmy") => "dd/MM/yyyy".into(),
            Some("mdy") => "MM/dd/yyyy".into(),
            Some("dots") => "dd.MM.yyyy".into(),
            Some("long") => "d MMM yyyy".into(),
            Some("language") => pattern_from_c(locale_match!(locale => LC_TIME::D_FMT)),
            Some(own_pattern) => own_pattern.into(),
        };
        Self { pattern, locale }
    }

    /// Returns the pattern, even if the config has the name of a preset.
    pub fn pattern(&self) -> &str {
        &self.pattern
    }

    pub fn format(&self, day: Day) -> String {
        self.format_with(&self.pattern, day)
    }

    /// Writes a date without the year.
    pub fn format_short(&self, day: Day) -> String {
        let is_date_sign = |c: char| matches!(c, 'd' | 'M' | 'y');
        let mut pattern = self.pattern.as_str();
        if pattern.starts_with('y') {
            pattern = pattern.trim_start_matches('y').trim_start_matches(|c| !is_date_sign(c));
        }
        if pattern.ends_with('y') {
            pattern = pattern.trim_end_matches('y').trim_end_matches(|c| !is_date_sign(c));
        }
        self.format_with(&pattern.replace('y', ""), day)
    }

    /// Writes a date as "Thu 17", whatever format the user has chosen for dates.
    pub fn format_weekday_and_day(&self, day: Day) -> String {
        self.format_with("ddd d", day)
    }

    /// Returns the name of a weekday. 0 is Sunday.
    pub fn weekday_name(&self, weekday: u8) -> String {
        self.format_weekday("dddd", weekday)
    }

    pub fn format_weekday(&self, pattern: &str, weekday: u8) -> String {
        self.format_with(pattern, Day { year: 0, month: 1, day: 1, weekday })
    }

    /// Writes the name of a month with `pattern`. 1 is January.
    pub fn format_month(&self, pattern: &str, month: u8) -> String {
        self.format_with(pattern, Day { year: 0, month, day: 1, weekday: 0 })
    }

    /// Fills in a pattern for a day. `LLLL` is the name of the month when it stands by itself, which some
    /// languages write in another way.
    pub fn format_with(&self, pattern: &str, day: Day) -> String {
        let locale = self.locale;
        let name_at =
            |names: &[&str], index: u8| names.get(usize::from(index)).map_or("", |n| n.trim()).to_owned();
        let month_index = day.month.saturating_sub(1);
        let mut text = String::new();
        let mut rest = pattern;
        while let Some(sign) = rest.chars().next() {
            // Text in single quotes, such as 'of', is copied as it is. This follows Qt's date patterns.
            if sign == '\'' {
                let after_quote = &rest[1..];
                let (quoted, after_quoted) = after_quote.split_once('\'').unwrap_or((after_quote, ""));
                text.push_str(if quoted.is_empty() { "'" } else { quoted });
                rest = after_quoted;
                continue;
            }
            let max_length = match sign {
                'd' | 'M' | 'L' | 'y' => 4,
                _ => 1,
            };
            let length = rest.chars().take(max_length).take_while(|c| *c == sign).count();
            text += &match (sign, length) {
                ('d', 1) => day.day.to_string(),
                ('d', 2) => format!("{:02}", day.day),
                ('d', 3) => name_at(locale_match!(locale => LC_TIME::ABDAY), day.weekday),
                ('d', _) => name_at(locale_match!(locale => LC_TIME::DAY), day.weekday),
                ('M', 1) => day.month.to_string(),
                ('M', 2) => format!("{:02}", day.month),
                ('M', 3) => name_at(locale_match!(locale => LC_TIME::ABMON), month_index),
                ('M', _) => name_at(locale_match!(locale => LC_TIME::MON), month_index),
                ('L', _) => {
                    let standalone_names: Option<&[&str]> = locale_match!(locale => LC_TIME::ALT_MON);
                    name_at(standalone_names.unwrap_or(locale_match!(locale => LC_TIME::MON)), month_index)
                }
                ('y', 2) => format!("{:02}", day.year.rem_euclid(100)),
                ('y', 3 | 4) => day.year.to_string(),
                _ => rest.chars().take(length).collect(),
            };
            rest = &rest[length * sign.len_utf8()..];
        }
        text
    }
}

/// The names that `"weekStart"` accepts.
pub const WEEKDAYS: [&str; 7] =
    ["sunday", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday"];

/// Whether week numbers are shown. The first `"dateTime"` that says so decides, and without one they are.
pub fn has_week_numbers(date_time: &[&Object]) -> bool {
    date_time.iter().find_map(|d| d.get("weekNumbers")?.as_bool()).unwrap_or(true)
}

/// Returns the day that a week starts on, where 0 is Sunday. The first `"dateTime"` that says so decides. If
/// none does, it follows the country of the user's language.
pub fn week_start(date_time: &[&Object], locale: &str) -> u8 {
    let weekday_index =
        |name: &str| (0..7).zip(WEEKDAYS).find(|(_, weekday)| *weekday == name).map(|(index, _)| index);
    let user_choice =
        date_time.iter().find_map(|d| d.get("weekStart").and_then(Json::as_str).and_then(weekday_index));
    user_choice.unwrap_or_else(|| {
        let locale = Locale::try_from(locale).unwrap_or(Locale::en_GB);
        let first_weekday: Option<i64> = locale_match!(locale => LC_TIME::FIRST_WEEKDAY);
        let week_facts: Option<&[i64]> = locale_match!(locale => LC_TIME::WEEK);
        // The locale counts the first weekday from 1. Day 1 is the weekday of a date that the locale gives,
        // which is either a Monday or a Sunday.
        let day_one_weekday = i64::from(week_facts.and_then(|w| w.get(1)) == Some(&19_971_201));
        u8::try_from((day_one_weekday + first_weekday.unwrap_or(1) - 1).rem_euclid(7)).unwrap_or(1)
    })
}

/// Converts a date pattern from the form that C uses to ours.
fn pattern_from_c(format: &str) -> String {
    let mut pattern = String::new();
    let mut rest = format.chars();
    while let Some(sign) = rest.next() {
        if sign != '%' {
            pattern.push(sign);
            continue;
        }
        // `%-d` means the number without a leading zero.
        let (sign, is_without_zero) = match rest.next() {
            Some('-') => (rest.next(), true),
            sign => (sign, false),
        };
        pattern += match sign {
            Some('Y') => "yyyy",
            Some('y') => "yy",
            Some('m') if is_without_zero => "M",
            Some('m') => "MM",
            Some('b' | 'h') => "MMM",
            Some('B') => "MMMM",
            Some('e') => "d",
            Some('d') if is_without_zero => "d",
            Some('d') => "dd",
            Some('a') => "ddd",
            Some('A') => "dddd",
            _ => "",
        };
    }
    pattern
}
