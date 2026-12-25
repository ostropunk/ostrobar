//! What the calendar does for other pills: it takes events that they send ("calendar.add"), and answers the
//! question "events".

use crate::{agenda::Agenda, change::EventData};
use jiff::{ToSpan, civil::Date};
use ostrobar_pill::{CalendarEvent, date_of, file, minutes_of_day, time_on_date};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use std::{collections::BTreeMap, path::PathBuf};

pub const RECEIVER_ID: &str = "calendar.add";
pub const EVENTS_QUESTION: &str = "events";
/// The most days that a question can be about.
const MAX_DAYS: i64 = 31;
const DAY_MS: i64 = 86_400_000;

/// The events that other pills have sent, by the id that came with each one. If an event is sent again, it
/// replaces the first one. If it is withdrawn, it is deleted from the calendar.
#[derive(Debug, Default)]
pub struct ReceivedEvents {
    file: PathBuf,
    events: BTreeMap<String, ReceivedEvent>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReceivedEvent {
    pub uid: String,
    /// When the event ends, in milliseconds since 1970.
    pub end: i64,
}

impl ReceivedEvents {
    pub fn read(file: PathBuf) -> Self {
        Self { events: file::read(&file), file }
    }

    pub fn get(&self, id: &str) -> Option<&ReceivedEvent> {
        self.events.get(id)
    }

    pub fn set(&mut self, id: &str, event: Option<ReceivedEvent>) {
        match event {
            Some(event) => _ = self.events.insert(id.into(), event),
            None => _ = self.events.remove(id),
        }
        file::save(&self.file, &self.events);
    }
}

/// Turns an event from another pill into a filled-in form. The event is on the day it starts, and ends on
/// that day or the next.
pub fn event_data_from_event(event: &CalendarEvent, no_title: String) -> EventData {
    let title = if event.title.trim().is_empty() { no_title } else { event.title.clone() };
    let times = (!event.is_all_day)
        .then(|| (minutes_of_day(event.start), minutes_of_day(event.end.max(event.start))));
    let (location, alarm) = (event.location.clone(), event.alarm_minutes.map(|minutes| minutes.max(0)));
    EventData { title, day: date_of(event.start), times, location, alarm }
}

/// Reads a question `{ "from": ms, "to": ms }`. Returns the two times and their days, or `None` if the times
/// are wrong or too far apart.
pub fn read_question(data: &Json) -> Option<(i64, i64, Date, Date)> {
    let (range_start, range_end) = (data["from"].as_i64()?, data["to"].as_i64()?);
    (range_start > 0 && range_end > range_start && range_end - range_start <= MAX_DAYS * DAY_MS)
        .then(|| (range_start, range_end, date_of(range_start), date_of(range_end)))
}

/// Returns the events that take place between two times, in the format that automations read.
pub fn answer_events(agenda: &Agenda, range_start: i64, range_end: i64, no_title: &str) -> Json {
    let events = agenda.events().iter().filter_map(|event| {
        let start = time_on_date(event.first_day, event.times.map_or(0, |(start, _)| start));
        let end = match event.times {
            Some((_, end)) => time_on_date(event.last_day, end),
            None => time_on_date(event.last_day.saturating_add(1.day()), 0),
        };
        let title = if event.title.is_empty() { no_title } else { &event.title };
        (end > range_start && start < range_end).then(|| {
            json!({ "title": title, "calendar": event.calendar, "allDay": event.times.is_none(), "start": start, "end": end })
        })
    });
    Json::Array(events.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_about_too_long_isnt_read() {
        assert!(read_question(&json!({ "from": 1, "to": 1 + 31 * DAY_MS })).is_some());
        assert!(read_question(&json!({ "from": 1, "to": 2 + 31 * DAY_MS })).is_none());
        assert!(read_question(&json!({ "from": 5, "to": 4 })).is_none());
    }

    #[test]
    fn the_events_between() {
        let khal_output = include_str!("../samples/khal.txt");
        let (first, last) = ("2026-11-30".parse().unwrap(), "2027-01-10".parse().unwrap());
        let agenda = Agenda::from_khal(khal_output, first, last);
        let day: Date = "2026-12-03".parse().unwrap();
        let answer = answer_events(
            &agenda,
            time_on_date(day, 0),
            time_on_date(day.saturating_add(1.day()), 0),
            "(no title)",
        );
        let titles: Vec<_> =
            answer.as_array().unwrap().iter().map(|event| event["title"].as_str().unwrap()).collect();
        assert_eq!(titles, ["Dentist", "(no title)"]);
        assert_eq!(answer[0]["start"], time_on_date(day, 14 * 60));
    }
}
