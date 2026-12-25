//! Adds, changes and deletes events. Each event is a file in its calendar's folder. khal sees a change in it
//! at once, and vdirsyncer sends it to the server.
//!
//! A server such as Google's changes an event a little right after it is uploaded. If the event is changed or
//! deleted here before that has come back, vdirsyncer lets the server's version win. So the calendar is
//! synced first, then changed, and then synced again.

use jiff::{Timestamp, ToSpan, civil::Date};
use ostrobar_pill::{
    calendar_event::{escape_ical, fold_line},
    files,
    home_folder::expand,
    time_on_date,
};
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// The time limit for one sync, in seconds.
const SYNC_TIME_LIMIT_SECONDS: &str = "120";

/// What the user has filled in about an event.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EventData {
    pub title: String,
    pub day: Date,
    /// The start and the end, in minutes after midnight. It is `None` for an event that lasts all day. If the
    /// end isn't after the start, it is on the next day.
    pub times: Option<(u16, u16)>,
    pub location: String,
    /// How many minutes before the start a reminder comes. Only events from other pills have one.
    pub alarm: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// Adds an event to the calendar in this folder. An event from another pill keeps its own UID. With
    /// `None`, it gets a new one.
    Add(PathBuf, Option<String>),
    /// Changes the event with this UID.
    Edit(String),
    Delete(String),
}

/// Why a change wasn't made. The details are in the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeError {
    /// The event repeats, so a change would apply to all of them.
    RepeatingEvent,
    /// The event no longer exists, because it was deleted somewhere else, or the file couldn't be read or
    /// written.
    NotChanged,
}

pub fn make_change(root: &Path, change: &Change, event_data: &EventData) -> Result<(), ChangeError> {
    match change {
        Change::Add(folder, uid) => {
            let uid = uid.clone().unwrap_or_else(new_uid);
            let text = new_calendar_text(&uid, event_data, Timestamp::now());
            files::save(&folder.join(format!("{uid}.ics")), &text)
                .map_err(|e| log_failure("written", folder, &e))?;
            sync_calendars(&[folder]);
        }
        Change::Edit(uid) => {
            let path = sync_and_find_file(root, uid)?;
            let text = fs::read_to_string(&path).map_err(|e| log_failure("read", &path, &e))?;
            let text = edit_calendar_text(&text, uid, event_data, Timestamp::now())?;
            files::save(&path, &text).map_err(|e| log_failure("written", &path, &e))?;
            sync_calendars(&[folder_of(&path)]);
        }
        Change::Delete(uid) => {
            let path = sync_and_find_file(root, uid)?;
            fs::remove_file(&path).map_err(|e| log_failure("deleted", &path, &e))?;
            sync_calendars(&[folder_of(&path)]);
        }
    }
    Ok(())
}

/// Syncs the event's calendar and returns the event's file. The file is looked up again after the sync, which
/// may have renamed it.
fn sync_and_find_file(root: &Path, uid: &str) -> Result<PathBuf, ChangeError> {
    let path = find_event_file(root, uid).ok_or(ChangeError::NotChanged)?;
    sync_calendars(&[folder_of(&path)]);
    find_event_file(root, uid).ok_or(ChangeError::NotChanged)
}

fn folder_of(path: &Path) -> &Path {
    path.parent().unwrap_or(path)
}

fn log_failure(action: &str, path: &Path, e: &io::Error) -> ChangeError {
    eprintln!("{}: can't be {action}: {e}", path.display());
    ChangeError::NotChanged
}

/// Finds an event's file. It is `<uid>.ics` if it was written here. Files from a server have other names, so
/// otherwise it is the file with this UID in it.
pub fn find_event_file(root: &Path, uid: &str) -> Option<PathBuf> {
    if uid.is_empty() || uid.contains('/') || uid.starts_with('.') {
        return None;
    }
    let folders: Vec<_> =
        fs::read_dir(root).ok()?.flatten().map(|entry| entry.path()).filter(|path| path.is_dir()).collect();
    if let Some(file_by_name) =
        folders.iter().map(|folder| folder.join(format!("{uid}.ics"))).find(|path| path.is_file())
    {
        return Some(file_by_name);
    }
    let files = folders.iter().flat_map(|folder| fs::read_dir(folder).into_iter().flatten().flatten());
    files
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "ics"))
        .find(|path| {
            let text = fs::read_to_string(path).unwrap_or_default();
            lines_without_continuations(&text)
                .any(|line| line.strip_prefix("UID:").is_some_and(|value| value.trim() == uid))
        })
}

fn lines_without_continuations(text: &str) -> impl Iterator<Item = &str> {
    // A long line is continued on lines that start with a space. Those are skipped, because a line with a UID
    // is short.
    text.lines().map(|line| line.trim_end_matches('\r')).filter(|line| !line.starts_with([' ', '\t']))
}

/// Writes a calendar text with one new event.
fn new_calendar_text(uid: &str, event_data: &EventData, now: Timestamp) -> String {
    let mut lines = vec![
        "BEGIN:VCALENDAR".to_owned(),
        "VERSION:2.0".into(),
        "PRODID:-//ostrobar//calendar//EN".into(),
        "BEGIN:VEVENT".into(),
        format!("UID:{uid}"),
    ];
    lines.extend(event_lines(event_data, now, 0));
    if let Some(minutes) = event_data.alarm {
        let trigger = if minutes > 0 { format!("-PT{minutes}M") } else { "PT0S".into() };
        let title = escape_ical(event_data.title.trim());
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

/// Writes what the user has filled in as lines of an event. The times are in UTC, so that no time zone has to
/// be described.
fn event_lines(event_data: &EventData, now: Timestamp, sequence: u32) -> Vec<String> {
    let format_utc = |time: Timestamp| time.strftime("%Y%m%dT%H%M%SZ").to_string();
    let (start_line, end_line) = match event_data.times {
        None => {
            // The end is the day after, because the end isn't part of the event.
            let format_date = |day: Date| day.strftime("%Y%m%d").to_string();
            (
                format!("DTSTART;VALUE=DATE:{}", format_date(event_data.day)),
                format!(
                    "DTEND;VALUE=DATE:{}",
                    format_date(event_data.day.tomorrow().unwrap_or(event_data.day))
                ),
            )
        }
        Some((start, end)) => {
            let time_at =
                |minutes| Timestamp::from_millisecond(time_on_date(event_data.day, minutes)).unwrap_or(now);
            let (starts_at, mut ends_at) = (time_at(start), time_at(end));
            if ends_at <= starts_at {
                // An event at 23:00–01:00 ends on the next day.
                ends_at = ends_at.checked_add(24.hours()).unwrap_or(ends_at);
            }
            (format!("DTSTART:{}", format_utc(starts_at)), format!("DTEND:{}", format_utc(ends_at)))
        }
    };
    let mut lines = vec![format!("SUMMARY:{}", escape_ical(event_data.title.trim())), start_line, end_line];
    if !event_data.location.trim().is_empty() {
        lines.push(format!("LOCATION:{}", escape_ical(event_data.location.trim())));
    }
    lines.extend([format!("DTSTAMP:{}", format_utc(now)), format!("LAST-MODIFIED:{}", format_utc(now))]);
    if sequence > 0 {
        lines.push(format!("SEQUENCE:{sequence}"));
    }
    lines
}

/// Changes the event in its text. Everything that the user can't fill in here, such as reminders and guests,
/// stays as it was.
fn edit_calendar_text(
    text: &str,
    uid: &str,
    event_data: &EventData,
    now: Timestamp,
) -> Result<String, ChangeError> {
    // Joins each line with those that continue it.
    let mut lines: Vec<String> = Vec::new();
    for line in text.lines().map(|line| line.trim_end_matches('\r')) {
        match (line.strip_prefix([' ', '\t']), lines.last_mut()) {
            (Some(rest), Some(last)) => last.push_str(rest),
            _ => lines.push(line.into()),
        }
    }
    let line_name = |line: &str| line.split([':', ';']).next().unwrap_or_default().to_uppercase();
    let line_value = |line: &str| line.split_once(':').map_or("", |(_, value)| value).trim().to_owned();
    // Finds the events in the text, with the lines where they start and end, and picks those with this UID.
    let (mut depth, mut event_start) = (0, None);
    let mut event_ranges = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        match (line_name(line).as_str(), line_value(line).to_uppercase().as_str()) {
            ("BEGIN", "VEVENT") if depth == 0 => (event_start, depth) = (Some(i), 1),
            ("BEGIN", _) if event_start.is_some() => depth += 1,
            ("END", "VEVENT") if depth == 1 => {
                event_ranges.extend(event_start.take().map(|start| (start, i)));
                depth = 0;
            }
            ("END", _) if event_start.is_some() => depth -= 1,
            _ => {}
        }
    }
    let has_uid = |(start, end): &(usize, usize)| {
        lines[*start..*end].iter().any(|line| line_name(line) == "UID" && line_value(line) == uid)
    };
    let matching_ranges: Vec<_> = event_ranges.into_iter().filter(has_uid).collect();
    let [(start, end)] = matching_ranges[..] else {
        return Err(if matching_ranges.is_empty() {
            ChangeError::NotChanged
        } else {
            ChangeError::RepeatingEvent
        });
    };
    // Only the event's own lines are changed, and not those of its reminders.
    let (mut depth, mut sequence, mut kept_lines) = (0, 0_u32, Vec::new());
    for line in &lines[start + 1..end] {
        let is_own_line = depth == 0;
        match line_name(line).as_str() {
            "BEGIN" => depth += 1,
            "END" => depth -= 1,
            "RRULE" | "RECURRENCE-ID" if is_own_line => return Err(ChangeError::RepeatingEvent),
            "SEQUENCE" if is_own_line => {
                sequence = line_value(line).parse().unwrap_or(0);
                continue;
            }
            "SUMMARY" | "LOCATION" | "DTSTART" | "DTEND" | "DURATION" | "DTSTAMP" | "LAST-MODIFIED"
                if is_own_line =>
            {
                continue;
            }
            _ => {}
        }
        kept_lines.push(line.clone());
    }
    let mut new_lines: Vec<String> = lines[..=start].to_vec();
    new_lines.extend(kept_lines);
    new_lines.extend(event_lines(event_data, now, sequence.saturating_add(1)));
    new_lines.extend(lines[end..].iter().cloned());
    Ok(new_lines.iter().map(|line| fold_line(line) + "\r\n").collect())
}

/// Creates a random UUID.
fn new_uid() -> String {
    let mut bytes = [0u8; 16];
    if let Ok(mut random) = fs::File::open("/dev/urandom") {
        _ = io::Read::read_exact(&mut random, &mut bytes);
    }
    // These bits say that it is a random UUID (version 4).
    bytes[6] = bytes[6] & 0x0f | 0x40;
    bytes[8] = bytes[8] & 0x3f | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..])
}

/// Syncs these calendars with their servers now, using each vdirsyncer pair that they belong to. If it fails,
/// that is written to the log. The change is still saved, and is sent with the next sync.
fn sync_calendars(folders: &[&Path]) {
    for folder in folders {
        let (Some(root), Some(name)) = (folder.parent(), folder.file_name()) else { continue };
        for pair in pairs_syncing(root) {
            let mut command = Command::new("timeout");
            command
                .args([SYNC_TIME_LIMIT_SECONDS, "vdirsyncer", "sync"])
                .arg(format!("{pair}/{}", name.to_string_lossy()));
            let result = command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).output();
            match result {
                Ok(output) if output.status.success() => {}
                Ok(output) => {
                    let errors = String::from_utf8_lossy(&output.stderr);
                    eprintln!("vdirsyncer sync {pair}: {}", errors.lines().last().unwrap_or("failed"));
                }
                Err(e) => eprintln!("vdirsyncer can't be started: {e}"),
            }
        }
    }
}

/// Returns the pairs in vdirsyncer's config that sync the calendars in `root`. These are the pairs with a
/// storage there. If there are none, all pairs are returned.
fn pairs_syncing(root: &Path) -> Vec<String> {
    let text = fs::read_to_string(vdirsyncer_config_path()).unwrap_or_default();
    read_pairs(&text, root, &std::env::home_dir().unwrap_or_default())
}

/// Returns the path of vdirsyncer's config. It is the first one that exists of those that vdirsyncer looks
/// for. If there is none, it is where a new one should be.
pub fn vdirsyncer_config_path() -> PathBuf {
    let home = std::env::home_dir().unwrap_or_default();
    let config_folder =
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|folder| folder.is_absolute());
    let default_path = config_folder.unwrap_or_else(|| home.join(".config")).join("vdirsyncer/config");
    let custom_path = std::env::var_os("VDIRSYNCER_CONFIG").map(PathBuf::from);
    custom_path
        .into_iter()
        .chain([home.join(".vdirsyncer/config")])
        .find(|file| file.exists())
        .unwrap_or(default_path)
}

/// Reads the pairs from the text of a config. It has sections such as `[pair calendar]`, with values in JSON
/// such as `a = "google"`.
fn read_pairs(text: &str, root: &Path, home: &Path) -> Vec<String> {
    let mut sections: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with(['#', ';'])) {
        if let Some(name) = line.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
            sections.push((name.trim().into(), Vec::new()));
        } else if let (Some((key, value)), Some((_, values))) = (line.split_once('='), sections.last_mut()) {
            let value = serde_json::from_str(value.trim()).unwrap_or_else(|_| value.trim().to_owned());
            values.push((key.trim().into(), value));
        }
    }
    let get_value = |section: &str, key: &str| {
        let values = sections.iter().find(|(name, _)| name == section).map(|(_, values)| values)?;
        values.iter().find(|(name, _)| name == key).map(|(_, value)| value.clone())
    };
    let is_in_root = |path: String| {
        let path = expand(&path, home);
        path.components().eq(root.components())
    };
    let all_pairs: Vec<String> = sections
        .iter()
        .filter_map(|(name, _)| name.strip_prefix("pair "))
        .map(|pair| pair.trim().to_owned())
        .collect();
    let syncs_root = |pair: &&String| {
        ["a", "b"].iter().any(|side| {
            let storage = get_value(&format!("pair {pair}"), side);
            storage.and_then(|name| get_value(&format!("storage {name}"), "path")).is_some_and(is_in_root)
        })
    };
    let matching_pairs: Vec<_> = all_pairs.iter().filter(syncs_root).cloned().collect();
    if matching_pairs.is_empty() { all_pairs } else { matching_pairs }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: &str = "2026-12-17T12:00:00Z";

    fn example_event(times: Option<(u16, u16)>) -> EventData {
        EventData {
            title: "Dentist, again".into(),
            day: "2026-12-18".parse().unwrap(),
            times,
            location: "Main street 1".into(),
            alarm: Some(15),
        }
    }

    #[test]
    fn a_new_event_as_text() {
        let text = new_calendar_text("abc", &example_event(None), NOW.parse().unwrap());
        assert!(text.contains("UID:abc\r\n"));
        assert!(text.contains("SUMMARY:Dentist\\, again\r\n"));
        assert!(text.contains("DTSTART;VALUE=DATE:20261218\r\nDTEND;VALUE=DATE:20261219\r\n"));
        assert!(!text.contains("SEQUENCE"));
        assert!(text.contains(
            "BEGIN:VALARM\r\nACTION:DISPLAY\r\nDESCRIPTION:Dentist\\, again\r\nTRIGGER:-PT15M\r\n"
        ));
        let uid = new_uid();
        assert_eq!((uid.len(), &uid[14..15]), (36, "4"));
    }

    #[test]
    fn past_midnight_is_the_next_day() {
        let lines = event_lines(&example_event(Some((23 * 60, 60))), NOW.parse().unwrap(), 0);
        let (start, end) = (&lines[1][8..], &lines[2][6..]);
        let parse_time = |text: &str| jiff::civil::DateTime::strptime("%Y%m%dT%H%M%SZ", text).unwrap();
        assert_eq!(parse_time(end) - parse_time(start), 2.hours().fieldwise());
    }

    #[test]
    fn an_event_is_changed_in_its_text() {
        let text = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:x1\r\nSUMMARY:Old\r\nSEQUENCE:2\r\nDTSTART:20261201T100000Z\r\nDURATION:PT1H\r\nATTENDEE:mailto:a@b.c\r\nBEGIN:VALARM\r\nTRIGGER:-PT15M\r\nDESCRIPTION:Old\r\nEND:VALARM\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        let edited_text =
            edit_calendar_text(text, "x1", &example_event(Some((14 * 60, 15 * 60))), NOW.parse().unwrap())
                .unwrap();
        assert!(edited_text.contains("SEQUENCE:3\r\n") && edited_text.contains("ATTENDEE:mailto:a@b.c\r\n"));
        assert!(edited_text.contains("DESCRIPTION:Old\r\n"), "the alarm's own stays");
        assert!(
            !edited_text.contains("SUMMARY:Old")
                && !edited_text.contains("DURATION")
                && !edited_text.contains("SEQUENCE:2")
        );
        assert!(edited_text.contains("SUMMARY:Dentist\\, again\r\n"));
        assert_eq!(
            edit_calendar_text(text, "x2", &example_event(None), NOW.parse().unwrap()),
            Err(ChangeError::NotChanged)
        );
        let repeating_text = text.replace("SEQUENCE:2", "RRULE:FREQ=WEEKLY");
        assert_eq!(
            edit_calendar_text(&repeating_text, "x1", &example_event(None), NOW.parse().unwrap()),
            Err(ChangeError::RepeatingEvent)
        );
    }

    #[test]
    fn the_pairs_that_sync_a_folder() {
        let config = r#"
[general]
status_path = "~/.local/share/vdirsyncer/status/"
[pair calendar]
a = "google"
b = "local"
[storage local]
type = "filesystem"
path = "~/.local/share/calendars/"
[pair contacts]
a = "c1"
b = "c2"
[storage c2]
path = "~/.local/share/contacts/"
"#;
        let home = Path::new("/home/u");
        assert_eq!(read_pairs(config, Path::new("/home/u/.local/share/calendars"), home), ["calendar"]);
        assert_eq!(read_pairs(config, Path::new("/elsewhere"), home), ["calendar", "contacts"]);
    }

    #[test]
    fn fuzz_a_change() {
        let example = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:x1\r\nSUMMARY:Old\r\nSEQUENCE:2\r\nDTSTART:20261201T100000Z\r\n\
            BEGIN:VALARM\r\nTRIGGER:-PT15M\r\nEND:VALARM\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        let words = [
            "BEGIN:VEVENT\n",
            "END:VEVENT\n",
            "BEGIN:VALARM\n",
            "END:VALARM\n",
            "END:",
            "UID:x1\n",
            "SUMMARY:",
            "SEQUENCE:",
            "SEQUENCE:4294967295\n",
            "SEQUENCE:-1\n",
            "\n ",
            "\n",
            ":",
            ";",
            "é",
        ];
        ostrobar_fuzz::fuzz("change", &[example], &words, |input| {
            _ = edit_calendar_text(
                &String::from_utf8_lossy(input),
                "x1",
                &example_event(None),
                NOW.parse().unwrap(),
            );
        });
    }
}
