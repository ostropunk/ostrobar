//! Reminders to leave for a departure. A reminder is either a notification from this pill, or an event that
//! is sent to other pills, such as an alarm clock or a calendar.

use ostrobar_pill::Event;
use ostrobar_protocol::message::{Parcel, ParcelState};
use serde::{Deserialize, Serialize};

/// How long after its departure a reminder is kept, in milliseconds.
const OVER: i64 = 60 * 60_000;

/// What a reminder can be about: a departure or a trip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subject {
    /// The same each time the departure is fetched, however late it is.
    pub key: String,
    pub depart: i64,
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

    pub fn all(&self) -> &[Reminder] {
        &self.0
    }

    pub fn take(&mut self, key: &str) -> Option<Reminder> {
        let at = self.0.iter().position(|reminder| reminder.key == key)?;
        Some(self.0.remove(at))
    }

    fn set(&mut self, subject: &Subject, receipts: Vec<Receipt>) {
        self.0.retain(|reminder| reminder.key != subject.key);
        let Subject { key, depart, label } = subject.clone();
        self.0.push(Reminder { key, depart, label, receipts });
    }

    pub fn notify(&mut self, subject: &Subject) {
        self.set(subject, Vec::new());
    }

    /// Notes that a receiver has taken the reminder. Several receivers can have the same one.
    pub fn sent(&mut self, subject: &Subject, receipt: Receipt) {
        let mut receipts = self.get(&subject.key).map(|there| there.receipts.clone()).unwrap_or_default();
        receipts.retain(|there| there.to != receipt.to);
        receipts.push(receipt);
        self.set(subject, receipts);
    }

    /// Notes what has become of a reminder that was sent. When all its receivers say that it is over, it is
    /// removed.
    pub fn state(&mut self, to: &str, id: &str, state: ParcelState) {
        let over = matches!(state, ParcelState::Done | ParcelState::Gone);
        for receipt in self.0.iter_mut().flat_map(|reminder| &mut reminder.receipts) {
            if receipt.to == to && receipt.id == id {
                receipt.over = over;
            }
        }
        self.0.retain(|reminder| {
            reminder.receipts.is_empty() || reminder.receipts.iter().any(|receipt| !receipt.over)
        });
    }

    /// Moves the notification for a departure that has another time now.
    pub fn moved(&mut self, key: &str, depart: i64) {
        let own = |reminder: &&mut Reminder| reminder.key == key && reminder.receipts.is_empty();
        if let Some(reminder) = self.0.iter_mut().find(own) {
            reminder.depart = depart;
        }
    }

    /// Takes out the notifications whose time has come, and returns them. `walk` is the walk to the stop, in
    /// milliseconds.
    pub fn due(&mut self, walk: i64, now: i64) -> Vec<Reminder> {
        let due = |reminder: &Reminder| reminder.receipts.is_empty() && reminder.depart - walk <= now;
        let all = self.0.iter().filter(|reminder| due(reminder)).cloned().collect();
        self.0.retain(|reminder| !due(reminder) && reminder.depart > now - OVER);
        all
    }

    /// Returns when the next notification is due.
    pub fn next(&self, walk: i64) -> Option<i64> {
        let own = self.0.iter().filter(|reminder| reminder.receipts.is_empty());
        own.map(|reminder| reminder.depart - walk).min()
    }

    /// Whether there is a reminder whose time to leave hasn't come yet. The board is then fetched more often,
    /// to know about delays.
    pub fn waits(&self, walk: i64, now: i64) -> bool {
        self.0.iter().any(|reminder| reminder.depart - walk > now)
    }
}

impl Subject {
    /// Makes an event for other pills. It lasts from when to leave until the departure, with an alarm at
    /// its start.
    pub fn parcel(&self, time: &str, walk: i64, now: i64) -> Parcel {
        let name: u32 = crate::board::checksum(&self.key);
        let event = Event {
            uid: format!("ostrobar-departure-{name:08x}"),
            title: format!("🚆 {} {time}", self.label),
            start: self.depart - walk,
            end: self.depart,
            alarm: Some(0),
            ..Event::default()
        };
        Parcel {
            kind: "text/calendar".into(),
            data: event.write(now),
            label: event.title,
            key: Some(self.key.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: i64 = 60_000;
    const NOW: i64 = 1_797_508_800_000;

    fn subject() -> Subject {
        Subject { key: "19|There|1".into(), depart: NOW + 20 * MINUTE, label: "19 towards There".into() }
    }

    #[test]
    fn a_notification_comes_once_when_its_time_to_go() {
        let mut all = Reminders::default();
        all.notify(&subject());
        all.moved("19|There|1", NOW + 22 * MINUTE);
        assert_eq!(all.next(5 * MINUTE), Some(NOW + 17 * MINUTE));
        assert!(all.waits(5 * MINUTE, NOW) && all.due(5 * MINUTE, NOW + 16 * MINUTE).is_empty());
        assert_eq!(all.due(5 * MINUTE, NOW + 17 * MINUTE).len(), 1);
        assert_eq!(all, Reminders::default());
    }

    #[test]
    fn one_thats_sent_is_there_until_all_say_its_over() {
        let mut all = Reminders::default();
        let receipt = |to: &str| Receipt { to: to.into(), id: "1".into(), icon: String::new(), over: false };
        all.notify(&subject());
        all.sent(&subject(), receipt("clock.alarm"));
        all.sent(&subject(), receipt("calendar.add"));
        all.sent(&subject(), receipt("calendar.add"));
        assert_eq!(all.get("19|There|1").map(|reminder| reminder.receipts.len()), Some(2));
        assert_eq!(all.next(0), None, "others remind of it");
        all.state("clock.alarm", "1", ParcelState::Done);
        all.state("clock.alarm", "1", ParcelState::Unknown);
        all.state("calendar.add", "1", ParcelState::Gone);
        assert!(all.get("19|There|1").is_some());
        all.state("clock.alarm", "1", ParcelState::Done);
        assert_eq!(all, Reminders::default());
        all.sent(&subject(), receipt("calendar.add"));
        assert!(all.due(0, NOW + 79 * MINUTE).is_empty() && all.all().len() == 1);
        assert!(all.due(0, NOW + 80 * MINUTE).is_empty() && all.all().is_empty());
    }

    #[test]
    fn the_event_is_the_walk() {
        let parcel = subject().parcel("13:20", 5 * MINUTE, NOW);
        let event = Event::read(&parcel.data).unwrap_or_default();
        assert_eq!(event.title, "🚆 19 towards There 13:20");
        assert_eq!((event.start, event.end, event.alarm), (NOW + 15 * MINUTE, NOW + 20 * MINUTE, Some(0)));
        assert_eq!(parcel.key.as_deref(), Some("19|There|1"));
    }
}
