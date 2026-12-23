//! Reads and writes times of day the way the user's clock shows them.

use crate::Object;
use pure_rust_locales::{Locale, locale_match};
use serde_json::Value as Json;

/// Whether the clock has 12 hours. The first `"dateTime"` that says so decides. A pill's own comes first, and
/// then the config's. If none does, it follows the country of the user's language.
pub fn is_twelve(date_time: &[&Object], locale: &str) -> bool {
    let said = date_time.iter().find_map(|d| d.get("clock").and_then(Json::as_str).filter(|c| !c.is_empty()));
    match said {
        Some("12h") => true,
        Some("24h") => false,
        _ => Locale::try_from(locale).is_ok_and(|locale| {
            let format: &str = locale_match!(locale => LC_TIME::T_FMT);
            ["%r", "%I", "%l", "%p"].iter().any(|twelve| format.contains(twelve))
        }),
    }
}

/// Writes a time, given in minutes after midnight, as "07:40" or "7:40 AM".
pub fn said(minutes: u16, twelve: bool) -> String {
    let (hour, minute) = (minutes / 60 % 24, minutes % 60);
    if !twelve {
        return format!("{hour:02}:{minute:02}");
    }
    let (of_twelve, half) = ((hour + 11) % 12 + 1, if hour < 12 { "AM" } else { "PM" });
    format!("{of_twelve}:{minute:02} {half}")
}

/// Writes only the hour, for a row of hours. It is "18" on a 24-hour clock. On a 12-hour clock it is "6", or
/// "6PM" if `with_half` is true.
pub fn hour(hour: u16, twelve: bool, with_half: bool) -> String {
    match (twelve, with_half) {
        (false, _) => format!("{hour:02}"),
        (true, false) => format!("{}", (hour + 11) % 12 + 1),
        (true, true) => format!("{}{}", (hour + 11) % 12 + 1, if hour < 12 { "AM" } else { "PM" }),
    }
}

/// Reads a time that the user typed, such as "7:40", "7.40", "0740", "7" or "7:40 pm". Returns minutes after
/// midnight.
pub fn read(text: &str) -> Option<u16> {
    let text = text.trim().to_lowercase();
    let half =
        [("am", 0), ("pm", 12)].into_iter().find_map(|(end, more)| Some((text.strip_suffix(end)?, more)));
    let (digits, half) = half.map_or((text.as_str(), None), |(before, more)| (before, Some(more)));
    let parts: Vec<_> = digits.split([':', '.', ' ']).filter(|p| !p.is_empty()).collect();
    let number = |s: &str| s.bytes().all(|b| b.is_ascii_digit()).then(|| s.parse::<u16>().ok()).flatten();
    let (hour, minute) = match parts[..] {
        [both] if both.len() > 2 && both.is_ascii() => {
            let (h, m) = both.split_at(both.len() - 2);
            (number(h)?, number(m)?)
        }
        [hour] => (number(hour)?, 0),
        [hour, minute] => (number(hour)?, number(minute)?),
        _ => return None,
    };
    let hour = match half {
        None => hour,
        Some(_) if !(1..=12).contains(&hour) => return None,
        Some(more) => hour % 12 + more,
    };
    (hour < 24 && minute < 60).then_some(hour * 60 + minute)
}
