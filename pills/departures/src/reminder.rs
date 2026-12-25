//! Reminders to leave for a departure. A reminder is either a notification from this pill, or an event that
//! is sent to other pills, such as an alarm clock or a calendar.

use ostrobar_pill::CalendarEvent;
use ostrobar_protocol::message::{Parcel, ParcelState};
use serde::{Deserialize, Serialize};

/// How long after its departure a reminder is kept, in milliseconds.
const MAX_AGE_MS: i64 = 60 * 60_000;

/// What a reminder can be about: a departure or a trip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReminderSubject {
    /// The same each time the departure is fetched, however late it is.
    pub key: String,
    pub departs_at: i64,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Receipt {
    /// The id of the receiver.
    pub to: String,
    pub id: String,
    pub icon: String,
    /// The receiver has said that what it was sent is done or gone.
    #[serde(default)]
    pub over: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reminder {
    pub key: String,
    /// When it leaves.
    pub depart: i64,
    pub label: String,
    /// The receivers that it was sent to. If there are none, the reminder is a notification.
    #[serde(default)]
    pub receipts: Vec<Receipt>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Reminders(Vec<Reminder>);

impl Reminders {
    pub fn get(&self, key: &str) -> Option<&Reminder> {
        self.0.iter().find(|reminder| reminder.key == key)
    }

    pub fn as_slice(&self) -> &[Reminder] {
        &self.0
    }

    pub fn remove(&mut self, key: &str) -> Option<Reminder> {
        let index = self.0.iter().position(|reminder| reminder.key == key)?;
        Some(self.0.remove(index))
    }

    fn replace(&mut self, subject: &ReminderSubject, receipts: Vec<Receipt>) {
        self.0.retain(|reminder| reminder.key != subject.key);
        let ReminderSubject { key, departs_at, label } = subject.clone();
        self.0.push(Reminder { key, depart: departs_at, label, receipts });
    }

    pub fn remind_by_notification(&mut self, subject: &ReminderSubject) {
        self.replace(subject, Vec::new());
    }

    /// Notes that a receiver has taken the reminder. Several receivers can have the same one.
    pub fn add_receipt(&mut self, subject: &ReminderSubject, receipt: Receipt) {
        let mut receipts =
            self.get(&subject.key).map(|reminder| reminder.receipts.clone()).unwrap_or_default();
        receipts.retain(|other| other.to != receipt.to);
        receipts.push(receipt);
        self.replace(subject, receipts);
    }

    /// Notes what has become of a reminder that was sent. When all its receivers say that it is over, it is
    /// removed.
    pub fn set_receipt_state(&mut self, receiver_id: &str, id: &str, state: ParcelState) {
        let is_over = matches!(state, ParcelState::Done | ParcelState::Gone);
        for receipt in self.0.iter_mut().flat_map(|reminder| &mut reminder.receipts) {
            if receipt.to == receiver_id && receipt.id == id {
                receipt.over = is_over;
            }
        }
        self.0.retain(|reminder| {
            reminder.receipts.is_empty() || reminder.receipts.iter().any(|receipt| !receipt.over)
        });
    }

    /// Moves the notification for a departure that has another time now.
    pub fn update_departure_time(&mut self, key: &str, departs_at: i64) {
        let is_match = |reminder: &&mut Reminder| reminder.key == key && reminder.receipts.is_empty();
        if let Some(reminder) = self.0.iter_mut().find(is_match) {
            reminder.depart = departs_at;
        }
    }

    /// Takes out the notifications whose time has come, and returns them. `walk_ms` is the walk to the stop, in
    /// milliseconds.
    pub fn take_due(&mut self, walk_ms: i64, now: i64) -> Vec<Reminder> {
        let is_due = |reminder: &Reminder| reminder.receipts.is_empty() && reminder.depart - walk_ms <= now;
        let due_reminders = self.0.iter().filter(|reminder| is_due(reminder)).cloned().collect();
        self.0.retain(|reminder| !is_due(reminder) && reminder.depart > now - MAX_AGE_MS);
        due_reminders
    }

    /// Returns when the next notification is due.
    pub fn next_due_at(&self, walk_ms: i64) -> Option<i64> {
        let notifications = self.0.iter().filter(|reminder| reminder.receipts.is_empty());
        notifications.map(|reminder| reminder.depart - walk_ms).min()
    }

    /// Whether there is a reminder whose time to leave hasn't come yet. The board is then fetched more often,
    /// to know about delays.
    pub fn has_waiting(&self, walk_ms: i64, now: i64) -> bool {
        self.0.iter().any(|reminder| reminder.depart - walk_ms > now)
    }
}

impl ReminderSubject {
    /// Makes an event for other pills. It lasts from when to leave until the departure, with an alarm at
    /// its start.
    pub fn to_parcel(&self, time_text: &str, walk_ms: i64, now: i64) -> Parcel {
        let key_checksum: u32 = crate::board::checksum(&self.key);
        let event = CalendarEvent {
            uid: format!("ostrobar-departure-{key_checksum:08x}"),
            title: format!("🚆 {} {time_text}", self.label),
            start: self.departs_at - walk_ms,
            end: self.departs_at,
            alarm_minutes: Some(0),
            ..CalendarEvent::default()
        };
        Parcel {
            kind: "text/calendar".into(),
            data: event.to_ical(now),
            label: event.title,
            key: Some(self.key.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE_MS: i64 = 60_000;
    const NOW_MS: i64 = 1_797_508_800_000;

    fn subject() -> ReminderSubject {
        ReminderSubject {
            key: "19|There|1".into(),
            departs_at: NOW_MS + 20 * MINUTE_MS,
            label: "19 towards There".into(),
        }
    }

    #[test]
    fn a_notification_comes_once_when_its_time_to_go() {
        let mut reminders = Reminders::default();
        reminders.remind_by_notification(&subject());
        reminders.update_departure_time("19|There|1", NOW_MS + 22 * MINUTE_MS);
        assert_eq!(reminders.next_due_at(5 * MINUTE_MS), Some(NOW_MS + 17 * MINUTE_MS));
        assert!(
            reminders.has_waiting(5 * MINUTE_MS, NOW_MS)
                && reminders.take_due(5 * MINUTE_MS, NOW_MS + 16 * MINUTE_MS).is_empty()
        );
        assert_eq!(reminders.take_due(5 * MINUTE_MS, NOW_MS + 17 * MINUTE_MS).len(), 1);
        assert_eq!(reminders, Reminders::default());
    }

    #[test]
    fn one_thats_sent_is_there_until_all_say_its_over() {
        let mut reminders = Reminders::default();
        let receipt = |receiver_id: &str| Receipt {
            to: receiver_id.into(),
            id: "1".into(),
            icon: String::new(),
            over: false,
        };
        reminders.remind_by_notification(&subject());
        reminders.add_receipt(&subject(), receipt("clock.alarm"));
        reminders.add_receipt(&subject(), receipt("calendar.add"));
        reminders.add_receipt(&subject(), receipt("calendar.add"));
        assert_eq!(reminders.get("19|There|1").map(|reminder| reminder.receipts.len()), Some(2));
        assert_eq!(reminders.next_due_at(0), None, "others remind of it");
        reminders.set_receipt_state("clock.alarm", "1", ParcelState::Done);
        reminders.set_receipt_state("clock.alarm", "1", ParcelState::Unknown);
        reminders.set_receipt_state("calendar.add", "1", ParcelState::Gone);
        assert!(reminders.get("19|There|1").is_some());
        reminders.set_receipt_state("clock.alarm", "1", ParcelState::Done);
        assert_eq!(reminders, Reminders::default());
        reminders.add_receipt(&subject(), receipt("calendar.add"));
        assert!(reminders.take_due(0, NOW_MS + 79 * MINUTE_MS).is_empty() && reminders.as_slice().len() == 1);
        assert!(reminders.take_due(0, NOW_MS + 80 * MINUTE_MS).is_empty() && reminders.as_slice().is_empty());
    }

    #[test]
    fn the_event_is_the_walk() {
        let parcel = subject().to_parcel("13:20", 5 * MINUTE_MS, NOW_MS);
        let event = CalendarEvent::from_ical(&parcel.data).unwrap_or_default();
        assert_eq!(event.title, "🚆 19 towards There 13:20");
        assert_eq!(
            (event.start, event.end, event.alarm_minutes),
            (NOW_MS + 15 * MINUTE_MS, NOW_MS + 20 * MINUTE_MS, Some(0))
        );
        assert_eq!(parcel.key.as_deref(), Some("19|There|1"));
    }
}
