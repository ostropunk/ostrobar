//! A calendar event that one pill gives to another, as `text/calendar` (RFC 5545). Only the first event in
//! the text is read.

use crate::time::date_of;
use jiff::{Span, Timestamp, civil::Date, tz::TimeZone};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CalendarEvent {
    pub uid: String,
    pub title: String,
    /// Milliseconds since 1970. An event that lasts all day starts at midnight.
    pub start: i64,
    pub end: i64,
    pub is_all_day: bool,
    pub location: String,
    /// How many minutes before the start the reminder comes.
    pub alarm_minutes: Option<i64>,
}

/// The most bytes that are read of a calendar text.
const MAX_READ_BYTES: usize = 65_536;
/// The most characters that are read of a line, such as a title.
const MAX_TEXT_CHARACTERS: usize = 500;
/// A day, in seconds.
const DAY_SECONDS: i64 = 24 * 60 * 60;

struct IcalLine<'a> {
    name: String,
    params: &'a str,
    value: &'a str,
}

impl CalendarEvent {
    pub fn from_ical(text: &str) -> Option<Self> {
        let read_end = (0..=MAX_READ_BYTES.min(text.len())).rev().find(|i| text.is_char_boundary(*i))?;
        let unfolded = text[..read_end].replace("\r\n", "\n").replace("\n ", "").replace("\n\t", "");
        let mut event = Self::default();
        let (mut start_time, mut end_time, mut duration_seconds) = (None, None, None);
        // Skip the properties of the alarm inside an event, which have the same names as the event's own.
        let (mut in_event, mut inner_components) = (false, Vec::new());
        for line in unfolded.lines().filter_map(read_line) {
            let value = line.value.trim();
            match (line.name.as_str(), in_event) {
                ("BEGIN", false) => in_event = value.eq_ignore_ascii_case("VEVENT"),
                (_, false) => {}
                ("BEGIN", _) => inner_components.push(value.to_uppercase()),
                ("END", _) if inner_components.pop().is_none() => {
                    let (start_ms, is_all_day) = start_time?;
                    event.start = start_ms;
                    event.is_all_day = is_all_day;
                    let end_ms = end_time.map(|(ms, _): (i64, bool)| ms);
                    event.end = end_ms
                        .or_else(|| end_after(start_ms, duration_seconds?, is_all_day))
                        .unwrap_or(start_ms)
                        .max(start_ms);
                    return is_uid(&event.uid).then_some(event);
                }
                ("TRIGGER", _) if inner_components == ["VALARM"] && event.alarm_minutes.is_none() => {
                    let is_relative_to_end = line.params.to_uppercase().contains("RELATED=END");
                    event.alarm_minutes = minutes_before(value).filter(|_| !is_relative_to_end);
                }
                _ if !inner_components.is_empty() => {}
                ("UID", _) => event.uid = value.into(),
                ("SUMMARY", _) => event.title = unescape_ical(line.value),
                ("LOCATION", _) => event.location = unescape_ical(line.value),
                ("DTSTART", _) => start_time = read_date_time(&line),
                ("DTEND", _) => end_time = read_date_time(&line),
                ("DURATION", _) => duration_seconds = read_duration(value),
                _ => {}
            }
        }
        None
    }

    /// Writes the event as a calendar text. The times are in UTC, except for an event that lasts all day.
    /// `now` is when the text is written.
    pub fn to_ical(&self, now: i64) -> String {
        let format_utc = |ms: i64| {
            let timestamp = Timestamp::from_millisecond(ms).unwrap_or_default();
            timestamp.strftime("%Y%m%dT%H%M%SZ").to_string()
        };
        let time_property = |name: &str, ms: i64| match self.is_all_day {
            true => format!("{name};VALUE=DATE:{}", date_of(ms).strftime("%Y%m%d")),
            false => format!("{name}:{}", format_utc(ms)),
        };
        let title = escape_ical(&self.title);
        let mut lines = vec![
            "BEGIN:VCALENDAR".to_owned(),
            "VERSION:2.0".into(),
            "PRODID:-//ostrobar//share//EN".into(),
            "BEGIN:VEVENT".into(),
            format!("UID:{}", self.uid),
            format!("DTSTAMP:{}", format_utc(now)),
            time_property("DTSTART", self.start),
            format!("SUMMARY:{title}"),
        ];
        // A whole day without an end is one day long. It may not end on the day it starts.
        if !self.is_all_day || date_of(self.end) > date_of(self.start) {
            lines.push(time_property("DTEND", self.end));
        }
        if !self.location.is_empty() {
            lines.push(format!("LOCATION:{}", escape_ical(&self.location)));
        }
        if let Some(minutes) = self.alarm_minutes {
            let sign = if minutes > 0 { "-" } else { "" };
            let trigger = format!("{sign}PT{}M", minutes.unsigned_abs());
            lines.extend([
                "BEGIN:VALARM".into(),
                "ACTION:DISPLAY".into(),
                format!("DESCRIPTION:{title}"),
                format!("TRIGGER:{trigger}"),
                "END:VALARM".into(),
            ]);
        }
        lines.extend(["END:VEVENT".into(), "END:VCALENDAR".into()]);
        lines.iter().map(|line| fold_line(line) + "\r\n").collect()
    }
}

/// Escapes the characters that have a meaning in iCalendar.
pub fn escape_ical(text: &str) -> String {
    text.replace('\\', "\\\\").replace(';', "\\;").replace(',', "\\,").replace('\n', "\\n")
}

/// Breaks up a long line, because iCalendar allows at most 75 bytes on one.
pub fn fold_line(line: &str) -> String {
    const MAX_LINE_BYTES: usize = 72;
    let (mut folded, mut length) = (String::new(), 0);
    for character in line.chars() {
        if length + character.len_utf8() > MAX_LINE_BYTES {
            folded += "\r\n ";
            length = 0;
        }
        folded.push(character);
        length += character.len_utf8();
    }
    folded
}

/// Splits a line written as `NAME;PARAM=…:value`. A colon inside quotes belongs to the parameter.
fn read_line(line: &str) -> Option<IcalLine<'_>> {
    let mut quoted = false;
    let colon = line.char_indices().find_map(|(i, c)| {
        quoted ^= c == '"';
        (c == ':' && !quoted).then_some(i)
    })?;
    let (name, value) = (&line[..colon], &line[colon + 1..]);
    let (name, params) = name.split_once(';').unwrap_or((name, ""));
    Some(IcalLine { name: name.to_uppercase(), params, value })
}

fn is_uid(uid: &str) -> bool {
    let is_allowed = |c: char| c.is_ascii_alphanumeric() || "_.@+=-".contains(c);
    (1..=200).contains(&uid.len()) && !uid.starts_with('.') && uid.chars().all(is_allowed)
}

fn unescape_ical(value: &str) -> String {
    let mut plain = String::new();
    let mut characters = value.chars();
    while let Some(character) = characters.next() {
        match character {
            '\\' => match characters.next() {
                Some('n' | 'N') => plain.push('\n'),
                Some(other) => plain.push(other),
                None => {}
            },
            _ => plain.push(character),
        }
    }
    plain
        .replace('\t', " ")
        .chars()
        .filter(|c| *c == '\n' || !c.is_control())
        .take(MAX_TEXT_CHARACTERS)
        .collect()
}

/// Reads a time, and whether it is a whole day. The time is in the time zone that the line names, or in the
/// computer's if it names none or an unknown one.
fn read_date_time(line: &IcalLine<'_>) -> Option<(i64, bool)> {
    let value = line.value.trim();
    let (text, is_utc) = value.strip_suffix('Z').map_or((value, false), |text| (text, true));
    let (date_text, time_text) =
        text.split_once('T').map_or((text, None), |(date, clock)| (date, Some(clock)));
    let read_number = |text: &str| -> Option<i16> {
        text.bytes().all(|b| b.is_ascii_digit()).then(|| text.parse().ok()).flatten()
    };
    let read_two_digits = |text: &str, index: usize| Some(read_number(text.get(index..index + 2)?)? as i8);
    if date_text.len() != 8 || time_text.is_some_and(|c| c.len() != 6) || (is_utc && time_text.is_none()) {
        return None;
    }
    let date = Date::new(
        read_number(date_text.get(..4)?)?,
        read_two_digits(date_text, 4)?,
        read_two_digits(date_text, 6)?,
    )
    .ok()?;
    let [hour, minute, second] = match time_text {
        Some(clock) => [read_two_digits(clock, 0)?, read_two_digits(clock, 2)?, read_two_digits(clock, 4)?],
        None => [0; 3],
    };
    if !(0..24).contains(&hour) || !(0..60).contains(&minute) || !(0..=60).contains(&second) {
        return None;
    }
    let zone_name = line.params.split(';').find_map(|p| p.strip_prefix("TZID="));
    let zone = match zone_name {
        _ if is_utc => TimeZone::UTC,
        Some(name) => TimeZone::get(name.trim_matches('"')).unwrap_or_else(|_| TimeZone::system()),
        None => TimeZone::system(),
    };
    let date_time = date.at(hour, minute, second.min(59), 0).to_zoned_datetime(zone).ok()?;
    Some((date_time.timestamp().as_millisecond(), time_text.is_none()))
}

/// Returns when something that starts at `start` and lasts this many seconds ends. Whole days are counted in
/// the calendar, because a day isn't always 24 hours.
fn end_after(start: i64, seconds: i64, all_day: bool) -> Option<i64> {
    if !all_day {
        return start.checked_add(seconds.checked_mul(1000)?);
    }
    let days = Span::new().try_days(seconds / DAY_SECONDS).ok()?;
    let date = date_of(start).checked_add(days).ok()?;
    Some(date.at(0, 0, 0, 0).to_zoned_datetime(TimeZone::system()).ok()?.timestamp().as_millisecond())
}

/// Reads how many minutes before the start a reminder comes. "-PT15M" gives 15. "PT5M" is after the start,
/// and gives -5.
fn minutes_before(trigger: &str) -> Option<i64> {
    read_duration(trigger).map(|seconds| -(seconds / 60))
}

/// Reads a length of time, such as "PT1H30M" or "-P1D", in seconds.
fn read_duration(text: &str) -> Option<i64> {
    let (sign, unsigned_text) = match text.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, text.strip_prefix('+').unwrap_or(text)),
    };
    let (mut seconds, mut number) = (0_i64, String::new());
    for character in unsigned_text.strip_prefix('P')?.chars() {
        let unit_seconds = match character {
            '0'..='9' => {
                number.push(character);
                continue;
            }
            'T' => continue,
            'W' => 7 * DAY_SECONDS,
            'D' => DAY_SECONDS,
            'H' => 60 * 60,
            'M' => 60,
            'S' => 1,
            _ => return None,
        };
        let count: i64 = number.parse().ok()?;
        seconds = seconds.checked_add(count.checked_mul(unit_seconds)?)?;
        number.clear();
    }
    number.is_empty().then_some(sign * seconds)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_event(lines: &str) -> Option<CalendarEvent> {
        let event_lines = lines.replace('|', "\r\n");
        CalendarEvent::from_ical(&format!(
            "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\n{event_lines}\r\nEND:VEVENT\r\nEND:VCALENDAR"
        ))
    }

    #[test]
    fn an_event_is_read() {
        let event = read_event(
            "UID:a-1@x|DTSTART:20261204T073000Z|DTEND:20261204T075200Z|SUMMARY:🚆 17\\, with \\\\ and \\nmore|\
             LOCATION:Provbyn|BEGIN:VALARM|SUMMARY:not this|TRIGGER:-PT1H5M30S|END:VALARM",
        );
        let start = 1_796_369_400_000;
        assert_eq!(
            event,
            Some(CalendarEvent {
                uid: "a-1@x".into(),
                title: "🚆 17, with \\ and \nmore".into(),
                start,
                end: start + 22 * 60_000,
                is_all_day: false,
                location: "Provbyn".into(),
                alarm_minutes: Some(65),
            })
        );
    }

    #[test]
    fn what_is_written_is_read_again() {
        let event = CalendarEvent {
            uid: "ostrobar-1".into(),
            title:
                "🚆 18, towards \\Åttabyn;\nand on and on and on and on and on and on and on and on and on"
                    .into(),
            start: 1_796_369_400_000,
            end: 1_796_369_700_000,
            is_all_day: false,
            location: "Provbyn".into(),
            alarm_minutes: Some(0),
        };
        let ical_text = event.to_ical(event.start);
        assert!(ical_text.lines().all(|line| line.len() <= 75));
        assert_eq!(CalendarEvent::from_ical(&ical_text), Some(event));
    }

    #[test]
    fn a_whole_day_stays_one() {
        let write_and_read_back = |lines: &str| {
            let event = read_event(&format!("UID:a|{lines}")).expect("an event");
            let ical_text = event.to_ical(0);
            assert_eq!(CalendarEvent::from_ical(&ical_text), Some(event));
            ical_text
        };
        let two_days_text = write_and_read_back("DTSTART;VALUE=DATE:20261204|DTEND;VALUE=DATE:20261206");
        assert!(
            two_days_text.contains("DTSTART;VALUE=DATE:20261204\r\n")
                && two_days_text.contains("DTEND;VALUE=DATE:20261206\r\n")
        );
        assert!(!write_and_read_back("DTSTART;VALUE=DATE:20261204").contains("DTEND"));
        write_and_read_back("DTSTART:20261204T073000Z|BEGIN:VALARM|TRIGGER:PT5M|END:VALARM");
    }

    #[test]
    fn a_length_gives_the_end() {
        let read_lines = |lines: &str| read_event(&format!("UID:a|{lines}")).expect("an event");
        let timed_event = read_lines("DTSTART:20261204T073000Z|DURATION:PT1H30M");
        assert_eq!(timed_event.end - timed_event.start, 90 * 60_000);
        // The clocks go back during these days in much of Europe.
        assert_eq!(
            read_lines("DTSTART;VALUE=DATE:20261024|DURATION:P3D"),
            read_lines("DTSTART;VALUE=DATE:20261024|DTEND;VALUE=DATE:20261027")
        );
        let backward_event = read_lines("DTSTART:20261204T073000Z|DURATION:-PT5M");
        assert_eq!(backward_event.end, backward_event.start);
    }

    #[test]
    fn its_time_is_in_its_own_zone() {
        let read_start = |line: &str| read_event(&format!("UID:a|{line}")).map(|e| (e.start, e.is_all_day));
        assert_eq!(
            read_start("DTSTART;TZID=America/New_York:20261204T023000"),
            Some((1_796_369_400_000, false))
        );
        assert_eq!(
            read_start("DTSTART;TZID=\"Europe/Stockholm\":20261204T083000"),
            Some((1_796_369_400_000, false))
        );
        assert!(read_start("DTSTART;VALUE=DATE:20261204").is_some_and(|(_, all_day)| all_day));
    }

    #[test]
    fn long_lines_are_put_together() {
        let event = read_event("UID:a|DTSTART:20261204T073000Z|SUMMARY:one | two|\tthree");
        assert_eq!(event.map(|e| e.title), Some("one twothree".into()));
    }

    #[test]
    fn a_reminder_is_before_or_after_the_start() {
        let read_alarm = |trigger: &str| {
            read_event(&format!("UID:a|DTSTART:20261204T073000Z|BEGIN:VALARM|{trigger}|END:VALARM"))?
                .alarm_minutes
        };
        assert_eq!(
            ["-P1D", "-P1WT1M", "PT5M", "-PT0S"].map(|t| read_alarm(&format!("TRIGGER:{t}"))),
            [Some(1440), Some(10_081), Some(-5), Some(0)]
        );
        assert_eq!(read_alarm("TRIGGER;RELATED=END:-PT5M"), None);
        assert_eq!(read_alarm("TRIGGER;VALUE=DATE-TIME:20261204T070000Z"), None);
    }

    #[test]
    fn what_is_no_event_is_not_read() {
        let time = "DTSTART:20261204T073000Z";
        let invalid_events =
            ["UID:a".into(), time.to_owned(), format!("UID:../x|{time}"), "UID:a|DTSTART:20261304".into()];
        assert!(invalid_events.iter().all(|lines| read_event(lines).is_none()));
        assert!(
            ["", "hello", "BEGIN:VEVENT\nUID:a\nDTSTART:20261204", "BEGIN:VEVENT"]
                .iter()
                .all(|t| CalendarEvent::from_ical(t).is_none())
        );
        assert_eq!(read_event("UID:a|DTSTART:２0261204|DTSTART:2026é204"), None);
    }

    #[test]
    fn fuzz_an_event() {
        let example_text = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:a-1@x\r\nDTSTART;TZID=Europe/Stockholm:20261204T073000\r\n\
            DTEND:20261204T075200Z\r\nSUMMARY:🚆 17\\, on\r\nBEGIN:VALARM\r\nTRIGGER:-PT1H5M\r\nEND:VALARM\r\nEND:VEVENT\r\n";
        let words = [
            "BEGIN:VEVENT\n",
            "END:VEVENT\n",
            "BEGIN:VALARM\n",
            "END:VALARM\n",
            "UID:a\n",
            "DTSTART:",
            "DTEND:",
            "TRIGGER:",
            "DURATION:",
            "SUMMARY:",
            ";TZID=",
            "\"",
            "\\",
            "\n ",
            "-P",
            "PT",
            "99999999999999999999",
            "W",
            "M",
            "00010101",
            "99991231T235960Z",
            "20260329T023000",
            "é",
            ":",
            ";",
            "\n",
        ];
        ostrobar_fuzz::fuzz("event", &[example_text], &words, |input| {
            if let Some(event) = CalendarEvent::from_ical(&String::from_utf8_lossy(input)) {
                assert!(CalendarEvent::from_ical(&event.to_ical(0)).is_some(), "what is written can be read");
            }
        });
    }
}
