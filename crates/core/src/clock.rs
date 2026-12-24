//! Reads and writes times of day the way the user's clock shows them.

use crate::Object;
use pure_rust_locales::{Locale, locale_match};
use serde_json::Value as Json;

/// Whether the clock has 12 hours. The first `"dateTime"` that says so decides. A pill's own comes first, and
/// then the config's. If none does, it follows the country of the user's language.
pub fn is_twelve_hour(date_time: &[&Object], locale: &str) -> bool {
    let user_choice =
        date_time.iter().find_map(|d| d.get("clock").and_then(Json::as_str).filter(|c| !c.is_empty()));
    match user_choice {
        Some("12h") => true,
        Some("24h") => false,
        _ => Locale::try_from(locale).is_ok_and(|locale| {
            let format: &str = locale_match!(locale => LC_TIME::T_FMT);
            ["%r", "%I", "%l", "%p"].iter().any(|twelve_hour_sign| format.contains(twelve_hour_sign))
        }),
    }
}

/// Writes a time, given in minutes after midnight, as "07:40" or "7:40 AM".
pub fn format_time(minutes: u16, is_twelve_hour: bool) -> String {
    let (hour, minute) = (minutes / 60 % 24, minutes % 60);
    if !is_twelve_hour {
        return format!("{hour:02}:{minute:02}");
    }
    let (shown_hour, am_or_pm) = ((hour + 11) % 12 + 1, if hour < 12 { "AM" } else { "PM" });
    format!("{shown_hour}:{minute:02} {am_or_pm}")
}

/// Writes only the hour, for a row of hours. It is "18" on a 24-hour clock. On a 12-hour clock it is "6", or
/// "6PM" if `with_am_pm` is true.
pub fn format_hour(hour: u16, is_twelve_hour: bool, with_am_pm: bool) -> String {
    match (is_twelve_hour, with_am_pm) {
        (false, _) => format!("{hour:02}"),
        (true, false) => format!("{}", (hour + 11) % 12 + 1),
        (true, true) => format!("{}{}", (hour + 11) % 12 + 1, if hour < 12 { "AM" } else { "PM" }),
    }
}

/// Reads a time that the user typed, such as "7:40", "7.40", "0740", "7" or "7:40 pm". Returns minutes after
/// midnight.
pub fn read_time(text: &str) -> Option<u16> {
    let text = text.trim().to_lowercase();
    let am_pm = [("am", 0), ("pm", 12)]
        .into_iter()
        .find_map(|(suffix, added_hours)| Some((text.strip_suffix(suffix)?, added_hours)));
    let (digits, added_hours) = am_pm.map_or((text.as_str(), None), |(before, more)| (before, Some(more)));
    let parts: Vec<_> = digits.split([':', '.', ' ']).filter(|p| !p.is_empty()).collect();
    let read_number =
        |s: &str| s.bytes().all(|b| b.is_ascii_digit()).then(|| s.parse::<u16>().ok()).flatten();
    let (hour, minute) = match parts[..] {
        [hour_and_minute] if hour_and_minute.len() > 2 && hour_and_minute.is_ascii() => {
            let (h, m) = hour_and_minute.split_at(hour_and_minute.len() - 2);
            (read_number(h)?, read_number(m)?)
        }
        [hour] => (read_number(hour)?, 0),
        [hour, minute] => (read_number(hour)?, read_number(minute)?),
        _ => return None,
    };
    let hour = match added_hours {
        None => hour,
        Some(_) if !(1..=12).contains(&hour) => return None,
        Some(added_hours) => hour % 12 + added_hours,
    };
    (hour < 24 && minute < 60).then_some(hour * 60 + minute)
}
