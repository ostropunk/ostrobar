//! Events added, changed and deleted: their files in the calendars' folders, which khal reads at once and
//! vdirsyncer takes to the server.
//!
//! The server (Google) changes an event a little right after it's uploaded, and vdirsyncer lets that win over
//! a change or a delete made here before it came back. So the event's calendar is synced first, then changed,
//! then synced again.

use jiff::{Timestamp, ToSpan, civil::Date};
use ostrobar_pill::{
    event::{escaped, folded},
    moment,
};
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// How long one sync may take, in seconds.
const SYNC_TIMEOUT: &str = "120";

/// What the form says.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Form {
    pub title: String,
    pub day: Date,
    /// Minutes after midnight; None: all day. An end before the start is the next day.
    pub times: Option<(u16, u16)>,
    pub location: String,
    /// A reminder so many minutes before the start (one from another pill's).
    pub alarm: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// Into this calendar's folder; under its own UID (one sent from another pill), else a new one.
    Add(PathBuf, Option<String>),
    /// The event with this UID.
    Edit(String),
    Delete(String),
}

/// Why it wasn't done. The details are in the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failed {
    /// Repeating: one change would be all of them.
    Repeats,
    /// It isn't there (deleted elsewhere), or it couldn't be written.
    Not,
}

pub fn make(root: &Path, change: &Change, form: &Form) -> Result<(), Failed> {
    match change {
        Change::Add(folder, uid) => {
            let uid = uid.clone().unwrap_or_else(new_uid);
            let text = new(&uid, form, Timestamp::now());
            write(&folder.join(format!("{uid}.ics")), &text).map_err(|e| log("written", folder, &e))?;
            sync(&[folder]);
        }
        Change::Edit(uid) => {
            let path = synced(root, uid)?;
            let text = fs::read_to_string(&path).map_err(|e| log("read", &path, &e))?;
            let text = edited(&text, uid, form, Timestamp::now())?;
            write(&path, &text).map_err(|e| log("written", &path, &e))?;
            sync(&[folder(&path)]);
        }
        Change::Delete(uid) => {
            let path = synced(root, uid)?;
            fs::remove_file(&path).map_err(|e| log("deleted", &path, &e))?;
            sync(&[folder(&path)]);
        }
    }
    Ok(())
}

/// Its file, after its calendar is synced: found again, as the sync may have renamed it.
fn synced(root: &Path, uid: &str) -> Result<PathBuf, Failed> {
    let path = file_of(root, uid).ok_or(Failed::Not)?;
    sync(&[folder(&path)]);
    file_of(root, uid).ok_or(Failed::Not)
}

fn folder(path: &Path) -> &Path {
    path.parent().unwrap_or(path)
}

fn log(done: &str, path: &Path, e: &io::Error) -> Failed {
    eprintln!("{}: can't be {done}: {e}", path.display());
    Failed::Not
}

/// Whole or not at all.
fn write(path: &Path, text: &str) -> io::Result<()> {
    let new = path.with_extension("new");
    fs::write(&new, text)?;
    fs::rename(new, path)
}

/// `<uid>.ics` (as one is written here), else the one whose UID line says it: a server's files aren't named
/// after their events.
pub fn file_of(root: &Path, uid: &str) -> Option<PathBuf> {
    if uid.is_empty() || uid.contains('/') || uid.starts_with('.') {
        return None;
    }
    let folders: Vec<_> =
        fs::read_dir(root).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    if let Some(named) = folders.iter().map(|f| f.join(format!("{uid}.ics"))).find(|p| p.is_file()) {
        return Some(named);
    }
    let files = folders.iter().flat_map(|f| fs::read_dir(f).into_iter().flatten().flatten());
    files.map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "ics")).find(|path| {
        let text = fs::read_to_string(path).unwrap_or_default();
        unfolded(&text).any(|line| line.strip_prefix("UID:").is_some_and(|said| said.trim() == uid))
    })
}

fn unfolded(text: &str) -> impl Iterator<Item = &str> {
    // (folded lines are only ever looked at for their first part: UID lines are short)
    text.lines().map(|line| line.trim_end_matches('\r')).filter(|line| !line.starts_with([' ', '\t']))
}

/// A new event, alone in its calendar text.
fn new(uid: &str, form: &Form, now: Timestamp) -> String {
    let mut lines = vec![
        "BEGIN:VCALENDAR".to_owned(),
        "VERSION:2.0".into(),
        "PRODID:-//ostrobar//calendar//EN".into(),
        "BEGIN:VEVENT".into(),
        format!("UID:{uid}"),
    ];
    lines.extend(said(form, now, 0));
    if let Some(minutes) = form.alarm {
        let trigger = if minutes > 0 { format!("-PT{minutes}M") } else { "PT0S".into() };
        let title = escaped(form.title.trim());
        lines.extend([
            "BEGIN:VALARM".into(),
            "ACTION:DISPLAY".into(),
            format!("DESCRIPTION:{title}"),
            format!("TRIGGER:{trigger}"),
            "END:VALARM".into(),
        ]);
    }
    lines.extend(["END:VEVENT".into(), "END:VCALENDAR".into()]);
    lines.iter().map(|line| folded(line) + "\r\n").collect()
}

/// What the form says, as an event's lines; the times in UTC, so no time zone has to be written along.
fn said(form: &Form, now: Timestamp, sequence: u32) -> Vec<String> {
    let utc = |at: Timestamp| at.strftime("%Y%m%dT%H%M%SZ").to_string();
    let (start, end) = match form.times {
        None => {
            // (the day after: the end isn't part of it)
            let date = |day: Date| day.strftime("%Y%m%d").to_string();
            (
                format!("DTSTART;VALUE=DATE:{}", date(form.day)),
                format!("DTEND;VALUE=DATE:{}", date(form.day.tomorrow().unwrap_or(form.day))),
            )
        }
        Some((start, end)) => {
            let at = |minutes| Timestamp::from_millisecond(moment(form.day, minutes)).unwrap_or(now);
            let (from, mut to) = (at(start), at(end));
            if to <= from {
                // (23:00–01:00 ends the next day)
                to = to.checked_add(24.hours()).unwrap_or(to);
            }
            (format!("DTSTART:{}", utc(from)), format!("DTEND:{}", utc(to)))
        }
    };
    let mut lines = vec![format!("SUMMARY:{}", escaped(form.title.trim())), start, end];
    if !form.location.trim().is_empty() {
        lines.push(format!("LOCATION:{}", escaped(form.location.trim())));
    }
    lines.extend([format!("DTSTAMP:{}", utc(now)), format!("LAST-MODIFIED:{}", utc(now))]);
    if sequence > 0 {
        lines.push(format!("SEQUENCE:{sequence}"));
    }
    lines
}

/// The event changed in place: what the form doesn't have (its alarms, its guests) stays as it was.
fn edited(text: &str, uid: &str, form: &Form, now: Timestamp) -> Result<String, Failed> {
    // (a line and those folded under it, as one)
    let mut lines: Vec<String> = Vec::new();
    for line in text.lines().map(|line| line.trim_end_matches('\r')) {
        match (line.strip_prefix([' ', '\t']), lines.last_mut()) {
            (Some(rest), Some(last)) => last.push_str(rest),
            _ => lines.push(line.into()),
        }
    }
    let name = |line: &str| line.split([':', ';']).next().unwrap_or_default().to_uppercase();
    let value = |line: &str| line.split_once(':').map_or("", |(_, v)| v).trim().to_owned();
    // the events with its UID, and where they start and end
    let (mut depth, mut at) = (0, None);
    let mut found = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        match (name(line).as_str(), value(line).to_uppercase().as_str()) {
            ("BEGIN", "VEVENT") if depth == 0 => (at, depth) = (Some(i), 1),
            ("BEGIN", _) if at.is_some() => depth += 1,
            ("END", "VEVENT") if depth == 1 => {
                found.extend(at.take().map(|start| (start, i)));
                depth = 0;
            }
            ("END", _) if at.is_some() => depth -= 1,
            _ => {}
        }
    }
    let own = |(start, end): &(usize, usize)| {
        lines[*start..*end].iter().any(|line| name(line) == "UID" && value(line) == uid)
    };
    let mine: Vec<_> = found.into_iter().filter(own).collect();
    let [(start, end)] = mine[..] else {
        return Err(if mine.is_empty() { Failed::Not } else { Failed::Repeats });
    };
    // its own lines, not its alarms'
    let (mut depth, mut sequence, mut keep) = (0, 0, Vec::new());
    for line in &lines[start + 1..end] {
        let here = depth == 0;
        match name(line).as_str() {
            "BEGIN" => depth += 1,
            "END" => depth -= 1,
            "RRULE" | "RECURRENCE-ID" if here => return Err(Failed::Repeats),
            "SEQUENCE" if here => {
                sequence = value(line).parse().unwrap_or(0);
                continue;
            }
            "SUMMARY" | "LOCATION" | "DTSTART" | "DTEND" | "DURATION" | "DTSTAMP" | "LAST-MODIFIED"
                if here =>
            {
                continue;
            }
            _ => {}
        }
        keep.push(line.clone());
    }
    let mut out: Vec<String> = lines[..=start].to_vec();
    out.extend(keep);
    out.extend(said(form, now, sequence + 1));
    out.extend(lines[end..].iter().cloned());
    Ok(out.iter().map(|line| folded(line) + "\r\n").collect())
}

/// Random, in a UUID's shape.
fn new_uid() -> String {
    let mut bytes = [0u8; 16];
    if let Ok(mut random) = fs::File::open("/dev/urandom") {
        _ = io::Read::read_exact(&mut random, &mut bytes);
    }
    // (version 4, its variant)
    bytes[6] = bytes[6] & 0x0f | 0x40;
    bytes[8] = bytes[8] & 0x3f | 0x80;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..])
}

/// These calendars with their server now, through each vdirsyncer pair that keeps them. One that fails is
/// logged; the change stays, and goes with the next sync.
fn sync(folders: &[&Path]) {
    for folder in folders {
        let (Some(root), Some(name)) = (folder.parent(), folder.file_name()) else { continue };
        for pair in pairs(root) {
            let mut command = Command::new("timeout");
            command
                .args([SYNC_TIMEOUT, "vdirsyncer", "sync"])
                .arg(format!("{pair}/{}", name.to_string_lossy()));
            let done = command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).output();
            match done {
                Ok(out) if out.status.success() => {}
                Ok(out) => {
                    let said = String::from_utf8_lossy(&out.stderr);
                    eprintln!("vdirsyncer sync {pair}: {}", said.lines().last().unwrap_or("failed"));
                }
                Err(e) => eprintln!("vdirsyncer can't be started: {e}"),
            }
        }
    }
}

/// The pairs in vdirsyncer's config that keep the calendars in `root`: those with a storage there; all
/// of them if none says where.
fn pairs(root: &Path) -> Vec<String> {
    let text = fs::read_to_string(vdirsyncers_config()).unwrap_or_default();
    pairs_in(&text, root, &std::env::home_dir().unwrap_or_default())
}

/// Where vdirsyncer looks for it: the first that's there, else where a new one goes.
pub fn vdirsyncers_config() -> PathBuf {
    let home = std::env::home_dir().unwrap_or_default();
    let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|folder| folder.is_absolute());
    let usual = config.unwrap_or_else(|| home.join(".config")).join("vdirsyncer/config");
    let own = std::env::var_os("VDIRSYNCER_CONFIG").map(PathBuf::from);
    own.into_iter().chain([home.join(".vdirsyncer/config")]).find(|file| file.exists()).unwrap_or(usual)
}

/// Sections and their values, as vdirsyncer writes them: `[pair calendar]`, `a = "google"` (JSON).
fn pairs_in(text: &str, root: &Path, home: &Path) -> Vec<String> {
    let mut sections: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with(['#', ';'])) {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            sections.push((name.trim().into(), Vec::new()));
        } else if let (Some((key, value)), Some((_, values))) = (line.split_once('='), sections.last_mut()) {
            let value = serde_json::from_str(value.trim()).unwrap_or_else(|_| value.trim().to_owned());
            values.push((key.trim().into(), value));
        }
    }
    let get = |section: &str, key: &str| {
        let values = sections.iter().find(|(name, _)| name == section).map(|(_, v)| v)?;
        values.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
    };
    let here = |path: String| {
        let path = path.strip_prefix("~/").map_or_else(|| PathBuf::from(&path), |rest| home.join(rest));
        path.components().eq(root.components())
    };
    let all: Vec<String> = sections
        .iter()
        .filter_map(|(name, _)| name.strip_prefix("pair "))
        .map(|p| p.trim().to_owned())
        .collect();
    let into = |pair: &&String| {
        ["a", "b"].iter().any(|side| {
            let storage = get(&format!("pair {pair}"), side);
            storage.and_then(|s| get(&format!("storage {s}"), "path")).is_some_and(here)
        })
    };
    let into_root: Vec<_> = all.iter().filter(into).cloned().collect();
    if into_root.is_empty() { all } else { into_root }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: &str = "2026-12-17T12:00:00Z";

    fn form(times: Option<(u16, u16)>) -> Form {
        Form {
            title: "Dentist, again".into(),
            day: "2026-12-18".parse().unwrap(),
            times,
            location: "Main street 1".into(),
            alarm: Some(15),
        }
    }

    #[test]
    fn a_new_one() {
        let text = new("abc", &form(None), NOW.parse().unwrap());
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
        let lines = said(&form(Some((23 * 60, 60))), NOW.parse().unwrap(), 0);
        let (start, end) = (&lines[1][8..], &lines[2][6..]);
        let at = |s: &str| jiff::civil::DateTime::strptime("%Y%m%dT%H%M%SZ", s).unwrap();
        assert_eq!(at(end) - at(start), 2.hours().fieldwise());
    }

    #[test]
    fn changed_in_place() {
        let text = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:x1\r\nSUMMARY:Old\r\nSEQUENCE:2\r\nDTSTART:20261201T100000Z\r\nDURATION:PT1H\r\nATTENDEE:mailto:a@b.c\r\nBEGIN:VALARM\r\nTRIGGER:-PT15M\r\nDESCRIPTION:Old\r\nEND:VALARM\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        let out = edited(text, "x1", &form(Some((14 * 60, 15 * 60))), NOW.parse().unwrap()).unwrap();
        assert!(out.contains("SEQUENCE:3\r\n") && out.contains("ATTENDEE:mailto:a@b.c\r\n"));
        assert!(out.contains("DESCRIPTION:Old\r\n"), "the alarm's own stays");
        assert!(!out.contains("SUMMARY:Old") && !out.contains("DURATION") && !out.contains("SEQUENCE:2"));
        assert!(out.contains("SUMMARY:Dentist\\, again\r\n"));
        assert_eq!(edited(text, "x2", &form(None), NOW.parse().unwrap()), Err(Failed::Not));
        let repeats = text.replace("SEQUENCE:2", "RRULE:FREQ=WEEKLY");
        assert_eq!(edited(&repeats, "x1", &form(None), NOW.parse().unwrap()), Err(Failed::Repeats));
    }

    #[test]
    fn the_pairs_that_keep_them() {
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
        assert_eq!(pairs_in(config, Path::new("/home/u/.local/share/calendars"), home), ["calendar"]);
        assert_eq!(pairs_in(config, Path::new("/elsewhere"), home), ["calendar", "contacts"]);
    }
}
