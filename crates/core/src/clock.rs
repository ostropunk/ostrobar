//! Times of day, as the user's clock has them.

/// Minutes after midnight in words: "07:40", or "7:40 AM".
pub fn said(minutes: u16, twelve: bool) -> String {
    let (hour, minute) = (minutes / 60 % 24, minutes % 60);
    if !twelve {
        return format!("{hour:02}:{minute:02}");
    }
    let (of_twelve, half) = ((hour + 11) % 12 + 1, if hour < 12 { "AM" } else { "PM" });
    format!("{of_twelve}:{minute:02} {half}")
}

/// What was typed: "7:40", "7.40", "0740", "7", "7:40 pm".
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
