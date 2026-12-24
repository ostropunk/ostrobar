//! What the calendar does for other pills: it takes events that they send ("calendar.add"), and answers the
//! question "events".

use crate::{agenda::Agenda, change::Form};
use jiff::{ToSpan, civil::Date};
use ostrobar_pill::{Event, date_of, file, minutes_of_day, time_on_date};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use std::{collections::BTreeMap, path::PathBuf};

pub const RECEIVER: &str = "calendar.add";
pub const EVENTS: &str = "events";
/// The most days that a question can be about.
const MOST_DAYS: i64 = 31;
const DAY: i64 = 86_400_000;

/// The events that other pills have sent, by the id that came with each one. If an event is sent again, it
/// replaces the first one. If it is withdrawn, it is deleted from the calendar.
#[derive(Debug, Default)]
pub struct Ledger {
    file: PathBuf,
    sent: BTreeMap<String, Shared>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shared {
    pub uid: String,
    /// When the event ends, in milliseconds since 1970.
    pub end: i64,
}

impl Ledger {
    pub fn read(file: PathBuf) -> Self {
        Self { sent: file::read(&file), file }
    }

    pub fn get(&self, id: &str) -> Option<&Shared> {
        self.sent.get(id)
    }

    pub fn put(&mut self, id: &str, shared: Option<Shared>) {
        match shared {
            Some(shared) => _ = self.sent.insert(id.into(), shared),
            None => _ = self.sent.remove(id),
        }
        file::save(&self.file, &self.sent);
    }
}

/// Turns an event from another pill into a filled-in form. The event is on the day it starts, and ends on
/// that day or the next.
pub fn form(event: &Event, no_title: String) -> Form {
    let title = if event.title.trim().is_empty() { no_title } else { event.title.clone() };
    let times =
        (!event.all_day).then(|| (minutes_of_day(event.start), minutes_of_day(event.end.max(event.start))));
    let (location, alarm) = (event.location.clone(), event.alarm.map(|a| a.max(0)));
    Form { title, day: date_of(event.start), times, location, alarm }
}

/// Reads a question `{ "from": ms, "to": ms }`. Returns the two times and their days, or `None` if the times
/// are wrong or too far apart.
pub fn days(data: &Json) -> Option<(i64, i64, Date, Date)> {
    let (from, to) = (data["from"].as_i64()?, data["to"].as_i64()?);
    (from > 0 && to > from && to - from <= MOST_DAYS * DAY).then(|| (from, to, date_of(from), date_of(to)))
}

/// Returns the events that take place between two times, in the format that automations read.
pub fn events(agenda: &Agenda, from: i64, to: i64, no_title: &str) -> Json {
    let all = agenda.events().iter().filter_map(|event| {
        let start = time_on_date(event.first, event.times.map_or(0, |(start, _)| start));
        let end = match event.times {
            Some((_, end)) => time_on_date(event.last, end),
            None => time_on_date(event.last.saturating_add(1.day()), 0),
        };
        let title = if event.title.is_empty() { no_title } else { &event.title };
        (end > from && start < to).then(|| {
            json!({ "title": title, "calendar": event.calendar, "allDay": event.times.is_none(), "start": start, "end": end })
        })
    });
    Json::Array(all.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_about_too_long_isnt_read() {
        assert!(days(&json!({ "from": 1, "to": 1 + 31 * DAY })).is_some());
        assert!(days(&json!({ "from": 1, "to": 2 + 31 * DAY })).is_none());
        assert!(days(&json!({ "from": 5, "to": 4 })).is_none());
    }

    #[test]
    fn the_events_between() {
        let listed = include_str!("../samples/khal.txt");
        let (first, last) = ("2026-11-30".parse().unwrap(), "2027-01-10".parse().unwrap());
        let agenda = Agenda::new(listed, first, last);
        let day: Date = "2026-12-03".parse().unwrap();
        let answer =
            events(&agenda, time_on_date(day, 0), time_on_date(day.saturating_add(1.day()), 0), "(no title)");
        let titles: Vec<_> =
            answer.as_array().unwrap().iter().map(|e| e["title"].as_str().unwrap()).collect();
        assert_eq!(titles, ["Dentist", "(no title)"]);
        assert_eq!(answer[0]["start"], time_on_date(day, 14 * 60));
    }
}
