//! The events, as khal lists them. khal reads the calendars and works out when repeating events take place.

use jiff::{ToSpan, civil::Date};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, HashSet},
    process::{Command, Stdio},
};

/// The fields that khal is asked for. They are the ones in [`Listed`].
const FIELDS: [&str; 13] = [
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
const HOLIDAYS: [&str; 2] = ["allmän helgdag", "public holiday"];
const TIMEOUT: &str = "30";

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
    pub first: Date,
    /// The last day of the event.
    pub last: Date,
    /// When the event starts on its first day and ends on its last, in minutes after midnight. It is `None`
    /// for an event that lasts all day.
    pub times: Option<(u16, u16)>,
    pub holiday: bool,
    pub repeats: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Agenda {
    events: Vec<Event>,
    days: BTreeMap<Date, Vec<usize>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trouble {
    /// khal isn't installed.
    Missing,
    /// khal couldn't read the calendars.
    Failed,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Listed {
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
pub fn read(from: Date, to: Date) -> Result<Agenda, Trouble> {
    let mut command = Command::new("timeout");
    command.args([TIMEOUT, "khal", "list", "--day-format", ""]);
    FIELDS.iter().for_each(|field| _ = command.args(["--json", field]));
    // khal leaves out the last day that it is given, so it gets the day after.
    let end = to.saturating_add(1.day());
    command.args([from.to_string(), end.to_string()]).stdin(Stdio::null()).stderr(Stdio::inherit());
    let output = command.output().map_err(|_| Trouble::Failed)?;
    match output.status.code() {
        Some(0) => Ok(Agenda::new(&String::from_utf8_lossy(&output.stdout), from, to)),
        // `timeout` ends with this code when the program doesn't exist.
        Some(127) => Err(Trouble::Missing),
        _ => Err(Trouble::Failed),
    }
}

impl Agenda {
    /// Reads khal's answer in `listed`, which has a JSON list on each line.
    pub fn new(listed: &str, from: Date, to: Date) -> Self {
        // khal lists an event that lasts several days once for each day, so the copies are skipped.
        let mut seen = HashSet::new();
        let lists = listed.lines().filter_map(|line| serde_json::from_str::<Vec<Listed>>(line.trim()).ok());
        let mut events: Vec<_> = lists
            .flatten()
            .filter(|one| !one.status.eq_ignore_ascii_case("cancelled"))
            .filter(|one| seen.insert((one.uid.clone(), one.start_date.clone(), one.start_time.clone())))
            .filter_map(Event::new)
            .collect();
        events.sort_by_key(|event| (event.first, event.times));
        let mut days: BTreeMap<Date, Vec<usize>> = BTreeMap::new();
        for (i, event) in events.iter().enumerate() {
            let on = event.first.max(from).series(1.day()).take_while(|day| *day <= event.last.min(to));
            on.for_each(|day| days.entry(day).or_default().push(i));
        }
        for (day, all) in &mut days {
            all.sort_by_key(|i| events[*i].starts_on(*day));
        }
        Self { events, days }
    }

    /// Returns the events on a day. Those that last all day come first, and the others are sorted by time.
    pub fn on(&self, day: Date) -> impl Iterator<Item = &Event> {
        self.days.get(&day).into_iter().flatten().map(|i| &self.events[*i])
    }

    /// Returns the first event that starts after this time, but not a holiday.
    pub fn next(&self, day: Date, minutes: u16) -> Option<&Event> {
        let start = |event: &Event| (event.first, event.times.map_or(0, |(start, _)| start));
        let later = self.events.iter().filter(|event| !event.holiday && start(event) > (day, minutes));
        later.min_by_key(|event| start(event))
    }

    pub fn events(&self) -> &[Event] {
        &self.events
    }
}

impl Event {
    fn new(listed: Listed) -> Option<Self> {
        let about = listed.description.trim();
        let all_day = listed.all_day == "True";
        let times =
            if all_day { None } else { Some((minutes(&listed.start_time)?, minutes(&listed.end_time)?)) };
        Some(Self {
            holiday: HOLIDAYS.iter().any(|start| about.to_lowercase().starts_with(start)),
            color: rgb(listed.calendar_color.as_deref().unwrap_or_default()),
            title: listed.title.trim().into(),
            location: listed.location.trim().into(),
            description: about.into(),
            first: listed.start_date.parse().ok()?,
            last: listed.end_date.parse().ok()?,
            times,
            repeats: !listed.repeat_symbol.trim().is_empty(),
            uid: listed.uid,
            calendar: listed.calendar,
        })
    }

    /// Returns when the event starts on one of its days, in minutes after midnight. It is `None` if the event
    /// lasts all day, and 0 if it began on an earlier day.
    pub fn starts_on(&self, day: Date) -> Option<u16> {
        self.times.map(|(start, _)| if self.first == day { start } else { 0 })
    }
}

/// Reads a time such as "14:05" as minutes after midnight.
fn minutes(time: &str) -> Option<u16> {
    let (hours, minutes) = time.split_once(':')?;
    let (hours, minutes): (u16, u16) = (hours.parse().ok()?, minutes.parse().ok()?);
    (hours < 24 && minutes < 60).then_some(hours * 60 + minutes)
}

/// Reads a colour as "#rrggbb". khal and Google also write "#rrggbbaa", and the last part is then dropped.
/// Anything else gives an empty text.
pub fn rgb(color: &str) -> String {
    let color = color.trim();
    let fine = color.starts_with('#') && [7, 9].contains(&color.len()) && color.is_ascii();
    if fine { color[..7].to_lowercase() } else { String::new() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;
    use serde_json::{Value as Json, json};

    fn one(uid: &str, title: &str, from: (&str, &str), to: (&str, &str)) -> Json {
        json!({ "uid": uid, "title": title, "location": " Here ", "calendar": "Mine", "calendar-color": "#A7C080FF",
            "start-date": from.0, "start-time": from.1, "end-date": to.0, "end-time": to.1,
            "all-day": if from.1.is_empty() { "True" } else { "False" },
            "status": "", "description": "", "repeat-symbol": "" })
    }

    fn titles(agenda: &Agenda, day: Date) -> Vec<&str> {
        agenda.on(day).map(|event| event.title.as_str()).collect()
    }

    #[test]
    fn events_are_on_their_days_all_day_first() {
        let trip = one("trip", "Trip", ("2026-12-02", "22:00"), ("2026-12-04", "08:00"));
        let early = one("early", "Early", ("2026-12-03", "07:00"), ("2026-12-03", "08:00"));
        let late = one("late", "Late", ("2026-12-03", "18:00"), ("2026-12-03", "19:30"));
        let whole = one("whole", "Whole", ("2026-12-03", ""), ("2026-12-03", ""));
        let mut gone = one("gone", "Gone", ("2026-12-03", "10:00"), ("2026-12-03", "11:00"));
        gone["status"] = json!("CANCELLED");
        let listed =
            format!("{}\nnot a list\n{}\n", json!([trip.clone()]), json!([late, trip, whole, gone, early]));
        let agenda = Agenda::new(&listed, date(2026, 12, 1), date(2026, 12, 3));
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
        let listed = include_str!("../samples/khal.txt");
        let right: BTreeMap<String, Vec<String>> =
            serde_json::from_str(include_str!("../samples/days.json")).unwrap();
        let agenda = Agenda::new(listed, date(2026, 11, 30), date(2027, 1, 10));
        let uids = |day: &Date| agenda.on(*day).map(|event| event.uid.clone()).collect::<Vec<_>>();
        let got: BTreeMap<_, _> = agenda.days.keys().map(|day| (day.to_string(), uids(day))).collect();
        assert_eq!(got, right);
        let next =
            |day: i8, minutes| agenda.next(date(2026, 12, day), minutes).map(|event| event.title.as_str());
        assert_eq!([next(3, 839), next(3, 840), next(21, 600)], [Some("Dentist"), Some(""), None]);
        let dentist = agenda.events().iter().find(|event| event.uid == "dentist").unwrap();
        assert_eq!(dentist.description, "Bring the card.\nSecond floor");
        assert_eq!((dentist.times, dentist.location.as_str()), (Some((840, 885)), "Main street 1, Town"));
        let flags = |uid: &str| {
            let event = agenda.events().iter().find(|event| event.uid == uid).unwrap();
            (event.repeats, event.holiday)
        };
        assert_eq!(
            [flags("standup"), flags("xmas"), flags("trip")],
            [(true, false), (false, true), (false, false)]
        );
    }

    #[test]
    fn only_official_holidays_are_red() {
        let mut day = one("a", "Day", ("2026-12-06", ""), ("2026-12-06", ""));
        let mut holiday = |about: &str| {
            day["description"] = json!(about);
            let agenda = Agenda::new(&json!([day]).to_string(), date(2026, 12, 6), date(2026, 12, 6));
            agenda.events()[0].holiday
        };
        assert!(holiday("Allmän helgdag") && holiday("Public holiday in Sweden") && !holiday("Observance"));
    }

    #[test]
    fn what_cant_be_read_is_left_out() {
        let mut bad = one("bad", "Bad", ("2026-13-01", "10:00"), ("2026-12-01", "11:00"));
        let day = date(2026, 12, 1);
        assert_eq!(Agenda::new(&json!([bad]).to_string(), day, day), Agenda::default());
        bad["start-date"] = json!("2026-12-01");
        bad["start-time"] = json!("25:00");
        assert_eq!(Agenda::new(&json!([bad]).to_string(), day, day), Agenda::default());
        assert_eq!(Agenda::new("", day, day), Agenda::default());
        assert_eq!((rgb("#123"), rgb("#ÅÅÅ"), rgb("red")), (String::new(), String::new(), String::new()));
    }

    #[test]
    fn fuzz_the_list() {
        let day = date(2026, 12, 18);
        let one = json!([one("a", "Dentist", ("2026-12-18", "10:00"), ("2026-12-19", "11:00"))]).to_string();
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
        ostrobar_fuzz::fuzz("agenda", &[&one], &words, |input| {
            let agenda = Agenda::new(&String::from_utf8_lossy(input), day, date(2026, 12, 31));
            _ = agenda.on(day).count();
            _ = agenda.next(day, 0);
        });
    }
}
