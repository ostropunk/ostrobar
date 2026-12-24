//! The events, as khal lists them. khal reads the calendars and works out when repeating events take place.

use jiff::{ToSpan, civil::Date};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, HashSet},
    process::{Command, Stdio},
};

/// The fields that khal is asked for. They are the ones in [`ListedEvent`].
const KHAL_FIELDS: [&str; 13] = [
    "uid",
    "title",
    "location",
    "calendar",
    "calendar-color",
    "start-date",
    "end-date",
    "start-time",
    "end-time",
    "all-day",
    "status",
    "description",
    "repeat-symbol",
];
/// How the description of an official holiday starts in Google's calendars. Other special days, such as
/// Father's Day, don't have this.
const HOLIDAY_PREFIXES: [&str; 2] = ["allmän helgdag", "public holiday"];
const KHAL_TIME_LIMIT_SECONDS: &str = "30";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub uid: String,
    pub calendar: String,
    /// The calendar's own colour as "#rrggbb". It is empty if the calendar has none.
    pub color: String,
    /// The title. It is empty if the event has none.
    pub title: String,
    pub location: String,
    pub description: String,
    pub first_day: Date,
    /// The last day of the event.
    pub last_day: Date,
    /// When the event starts on its first day and ends on its last, in minutes after midnight. It is `None`
    /// for an event that lasts all day.
    pub times: Option<(u16, u16)>,
    pub is_holiday: bool,
    pub is_repeating: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Agenda {
    events: Vec<Event>,
    events_by_day: BTreeMap<Date, Vec<usize>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadError {
    /// khal isn't installed.
    KhalMissing,
    /// khal couldn't read the calendars.
    KhalFailed,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct ListedEvent {
    uid: String,
    title: String,
    location: String,
    calendar: String,
    calendar_color: Option<String>,
    start_date: String,
    end_date: String,
    start_time: String,
    end_time: String,
    all_day: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    repeat_symbol: String,
}

/// Reads the events from the first day to the last, including both.
pub fn read_events(first_day: Date, last_day: Date) -> Result<Agenda, ReadError> {
    let mut command = Command::new("timeout");
    command.args([KHAL_TIME_LIMIT_SECONDS, "khal", "list", "--day-format", ""]);
    KHAL_FIELDS.iter().for_each(|field| _ = command.args(["--json", field]));
    // khal leaves out the last day that it is given, so it gets the day after.
    let day_after = last_day.saturating_add(1.day());
    command
        .args([first_day.to_string(), day_after.to_string()])
        .stdin(Stdio::null())
        .stderr(Stdio::inherit());
    let output = command.output().map_err(|_| ReadError::KhalFailed)?;
    match output.status.code() {
        Some(0) => Ok(Agenda::from_khal(&String::from_utf8_lossy(&output.stdout), first_day, last_day)),
        // `timeout` ends with this code when the program doesn't exist.
        Some(127) => Err(ReadError::KhalMissing),
        _ => Err(ReadError::KhalFailed),
    }
}

impl Agenda {
    /// Reads khal's answer in `listed`, which has a JSON list on each line.
    pub fn from_khal(khal_output: &str, first_day: Date, last_day: Date) -> Self {
        // khal lists an event that lasts several days once for each day, so the copies are skipped.
        let mut seen_events = HashSet::new();
        let lists =
            khal_output.lines().filter_map(|line| serde_json::from_str::<Vec<ListedEvent>>(line.trim()).ok());
        let mut events: Vec<_> = lists
            .flatten()
            .filter(|event| !event.status.eq_ignore_ascii_case("cancelled"))
            .filter(|event| {
                seen_events.insert((event.uid.clone(), event.start_date.clone(), event.start_time.clone()))
            })
            .filter_map(Event::from_listed)
            .collect();
        events.sort_by_key(|event| (event.first_day, event.times));
        let mut events_by_day: BTreeMap<Date, Vec<usize>> = BTreeMap::new();
        for (i, event) in events.iter().enumerate() {
            let shown_days = event
                .first_day
                .max(first_day)
                .series(1.day())
                .take_while(|day| *day <= event.last_day.min(last_day));
            shown_days.for_each(|day| events_by_day.entry(day).or_default().push(i));
        }
        for (day, event_indexes) in &mut events_by_day {
            event_indexes.sort_by_key(|i| events[*i].start_on_day(*day));
        }
        Self { events, events_by_day }
    }

    /// Returns the events on a day. Those that last all day come first, and the others are sorted by time.
    pub fn events_on(&self, day: Date) -> impl Iterator<Item = &Event> {
        self.events_by_day.get(&day).into_iter().flatten().map(|i| &self.events[*i])
    }

    /// Returns the first event that starts after this time, but not a holiday.
    pub fn next_event_after(&self, day: Date, minutes: u16) -> Option<&Event> {
        let start_of = |event: &Event| (event.first_day, event.times.map_or(0, |(start, _)| start));
        let later_events =
            self.events.iter().filter(|event| !event.is_holiday && start_of(event) > (day, minutes));
        later_events.min_by_key(|event| start_of(event))
    }

    pub fn events(&self) -> &[Event] {
        &self.events
    }
}

impl Event {
    fn from_listed(listed: ListedEvent) -> Option<Self> {
        let description = listed.description.trim();
        let all_day = listed.all_day == "True";
        let times = if all_day {
            None
        } else {
            Some((read_minutes(&listed.start_time)?, read_minutes(&listed.end_time)?))
        };
        Some(Self {
            is_holiday: HOLIDAY_PREFIXES.iter().any(|prefix| description.to_lowercase().starts_with(prefix)),
            color: normalize_color(listed.calendar_color.as_deref().unwrap_or_default()),
            title: listed.title.trim().into(),
            location: listed.location.trim().into(),
            description: description.into(),
            first_day: listed.start_date.parse().ok()?,
            last_day: listed.end_date.parse().ok()?,
            times,
            is_repeating: !listed.repeat_symbol.trim().is_empty(),
            uid: listed.uid,
            calendar: listed.calendar,
        })
    }

    /// Returns when the event starts on one of its days, in minutes after midnight. It is `None` if the event
    /// lasts all day, and 0 if it began on an earlier day.
    pub fn start_on_day(&self, day: Date) -> Option<u16> {
        self.times.map(|(start, _)| if self.first_day == day { start } else { 0 })
    }
}

/// Reads a time such as "14:05" as minutes after midnight.
fn read_minutes(time: &str) -> Option<u16> {
    let (hours, minutes) = time.split_once(':')?;
    let (hours, minutes): (u16, u16) = (hours.parse().ok()?, minutes.parse().ok()?);
    (hours < 24 && minutes < 60).then_some(hours * 60 + minutes)
}

/// Reads a colour as "#rrggbb". khal and Google also write "#rrggbbaa", and the last part is then dropped.
/// Anything else gives an empty text.
pub fn normalize_color(color: &str) -> String {
    let color = color.trim();
    let is_valid = color.starts_with('#') && [7, 9].contains(&color.len()) && color.is_ascii();
    if is_valid { color[..7].to_lowercase() } else { String::new() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;
    use serde_json::{Value as Json, json};

    fn khal_event(uid: &str, title: &str, start: (&str, &str), end: (&str, &str)) -> Json {
        json!({ "uid": uid, "title": title, "location": " Here ", "calendar": "Mine", "calendar-color": "#A7C080FF",
            "start-date": start.0, "start-time": start.1, "end-date": end.0, "end-time": end.1,
            "all-day": if start.1.is_empty() { "True" } else { "False" },
            "status": "", "description": "", "repeat-symbol": "" })
    }

    fn titles(agenda: &Agenda, day: Date) -> Vec<&str> {
        agenda.events_on(day).map(|event| event.title.as_str()).collect()
    }

    #[test]
    fn events_are_on_their_days_all_day_first() {
        let trip = khal_event("trip", "Trip", ("2026-12-02", "22:00"), ("2026-12-04", "08:00"));
        let early = khal_event("early", "Early", ("2026-12-03", "07:00"), ("2026-12-03", "08:00"));
        let late = khal_event("late", "Late", ("2026-12-03", "18:00"), ("2026-12-03", "19:30"));
        let all_day = khal_event("whole", "Whole", ("2026-12-03", ""), ("2026-12-03", ""));
        let mut cancelled = khal_event("gone", "Gone", ("2026-12-03", "10:00"), ("2026-12-03", "11:00"));
        cancelled["status"] = json!("CANCELLED");
        let khal_output = format!(
            "{}\nnot a list\n{}\n",
            json!([trip.clone()]),
            json!([late, trip, all_day, cancelled, early])
        );
        let agenda = Agenda::from_khal(&khal_output, date(2026, 12, 1), date(2026, 12, 3));
        assert_eq!(titles(&agenda, date(2026, 12, 2)), ["Trip"]);
        assert_eq!(titles(&agenda, date(2026, 12, 3)), ["Whole", "Trip", "Early", "Late"]);
        assert_eq!(titles(&agenda, date(2026, 12, 4)), [""; 0], "after the last day that was asked for");
        assert_eq!(agenda.events().len(), 4);
        let late = agenda.events().last().unwrap();
        assert_eq!(
            (late.times, late.location.as_str(), late.color.as_str()),
            (Some((1080, 1170)), "Here", "#a7c080")
        );
    }

    /// Compares khal's real answer for some made-up calendars with the events that each day should have.
    #[test]
    fn khals_own_answer_is_read_as_before() {
        let khal_output = include_str!("../samples/khal.txt");
        let expected: BTreeMap<String, Vec<String>> =
            serde_json::from_str(include_str!("../samples/days.json")).unwrap();
        let agenda = Agenda::from_khal(khal_output, date(2026, 11, 30), date(2027, 1, 10));
        let uids_on = |day: &Date| agenda.events_on(*day).map(|event| event.uid.clone()).collect::<Vec<_>>();
        let actual: BTreeMap<_, _> =
            agenda.events_by_day.keys().map(|day| (day.to_string(), uids_on(day))).collect();
        assert_eq!(actual, expected);
        let next_title = |day: i8, minutes| {
            agenda.next_event_after(date(2026, 12, day), minutes).map(|event| event.title.as_str())
        };
        assert_eq!(
            [next_title(3, 839), next_title(3, 840), next_title(21, 600)],
            [Some("Dentist"), Some(""), None]
        );
        let dentist = agenda.events().iter().find(|event| event.uid == "dentist").unwrap();
        assert_eq!(dentist.description, "Bring the card.\nSecond floor");
        assert_eq!((dentist.times, dentist.location.as_str()), (Some((840, 885)), "Main street 1, Town"));
        let flags_of = |uid: &str| {
            let event = agenda.events().iter().find(|event| event.uid == uid).unwrap();
            (event.is_repeating, event.is_holiday)
        };
        assert_eq!(
            [flags_of("standup"), flags_of("xmas"), flags_of("trip")],
            [(true, false), (false, true), (false, false)]
        );
    }

    #[test]
    fn only_official_holidays_are_red() {
        let mut event_json = khal_event("a", "Day", ("2026-12-06", ""), ("2026-12-06", ""));
        let mut is_holiday = |description: &str| {
            event_json["description"] = json!(description);
            let agenda =
                Agenda::from_khal(&json!([event_json]).to_string(), date(2026, 12, 6), date(2026, 12, 6));
            agenda.events()[0].is_holiday
        };
        assert!(
            is_holiday("Allmän helgdag")
                && is_holiday("Public holiday in Sweden")
                && !is_holiday("Observance")
        );
    }

    #[test]
    fn what_cant_be_read_is_left_out() {
        let mut bad_event = khal_event("bad", "Bad", ("2026-13-01", "10:00"), ("2026-12-01", "11:00"));
        let day = date(2026, 12, 1);
        assert_eq!(Agenda::from_khal(&json!([bad_event]).to_string(), day, day), Agenda::default());
        bad_event["start-date"] = json!("2026-12-01");
        bad_event["start-time"] = json!("25:00");
        assert_eq!(Agenda::from_khal(&json!([bad_event]).to_string(), day, day), Agenda::default());
        assert_eq!(Agenda::from_khal("", day, day), Agenda::default());
        assert_eq!(
            (normalize_color("#123"), normalize_color("#ÅÅÅ"), normalize_color("red")),
            (String::new(), String::new(), String::new())
        );
    }

    #[test]
    fn fuzz_the_list() {
        let day = date(2026, 12, 18);
        let example_list =
            json!([khal_event("a", "Dentist", ("2026-12-18", "10:00"), ("2026-12-19", "11:00"))]).to_string();
        let words = [
            "[",
            "]",
            "{",
            "}",
            "\"",
            ":",
            ",",
            "\"start-date\":",
            "2026-12-18",
            "-009999-01-01",
            "9999-12-31",
            "24:00",
            "99999999",
            "#",
            "é",
            "\n",
            "True",
        ];
        ostrobar_fuzz::fuzz("agenda", &[&example_list], &words, |input| {
            let agenda = Agenda::from_khal(&String::from_utf8_lossy(input), day, date(2026, 12, 31));
            _ = agenda.events_on(day).count();
            _ = agenda.next_event_after(day, 0);
        });
    }
}
