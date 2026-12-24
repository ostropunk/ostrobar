//! Small functions for texts that are put together from parts.

/// Joins the parts that aren't empty, with `separator` between them.
pub fn join_filled<T: AsRef<str>>(parts: impl IntoIterator<Item = T>, separator: &str) -> String {
    let mut joined = String::new();
    for part in parts {
        let part = part.as_ref();
        if !joined.is_empty() && !part.is_empty() {
            joined += separator;
        }
        joined += part;
    }
    joined
}

/// Returns the first text that isn't empty.
pub fn first_filled<'a>(texts: impl IntoIterator<Item = &'a str>) -> &'a str {
    texts.into_iter().find(|text| !text.is_empty()).unwrap_or_default()
}

/// Writes a length of time as "4:05", or as "1:02:05" if it is an hour or more.
pub fn minutes_and_seconds(seconds: i64) -> String {
    let (hours, minutes, seconds) = hours_minutes_seconds(seconds);
    if hours > 0 { format!("{hours}:{minutes:02}:{seconds:02}") } else { format!("{minutes}:{seconds:02}") }
}

/// Writes a length of time as "04:05", or as "1:02:05" if it is an hour or more. The text is as wide after ten
/// minutes as before, so what is beside it doesn't move.
pub fn padded_minutes_and_seconds(seconds: i64) -> String {
    let (hours, minutes, seconds) = hours_minutes_seconds(seconds);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

/// Splits a length of time into hours, minutes and seconds. A negative length counts as nothing.
fn hours_minutes_seconds(seconds: i64) -> (i64, i64, i64) {
    let seconds = seconds.max(0);
    (seconds / 3600, seconds / 60 % 60, seconds % 60)
}
