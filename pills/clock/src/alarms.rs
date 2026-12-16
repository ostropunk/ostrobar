//! The alarms: each once or every day. Times are milliseconds since 1970, and given, so it can be tried without waiting.

use ostrobar_pill::{minutes, next_at};
use serde::{Deserialize, Serialize};

pub const SNOOZE: i64 = 5 * 60_000;

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Alarm {
    pub id: String,
    /// The time of day, in minutes after midnight.
    pub minutes: u16,
    pub daily: bool,
    pub on: bool,
    /// When it rings next, while it's on.
    pub at: i64,
    pub snoozed: Option<i64>,
    pub label: String,
    /// What other pills call what made it: sent again it's moved, not doubled.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub from: Vec<String>,
}

impl Alarm {
    pub fn due(&self) -> Option<i64> {
        self.snoozed.or(self.on.then_some(self.at))
    }
}

/// In the day's order.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Alarms(pub Vec<Alarm>);

impl Alarms {
    /// The one that rings next.
    pub fn next(&self) -> Option<&Alarm> {
        self.0.iter().filter(|a| a.due().is_some()).min_by_key(|a| a.due())
    }

    fn find(&mut self, id: &str) -> Option<&mut Alarm> {
        self.0.iter_mut().find(|a| a.id == id)
    }

    /// One at that time of day; the one that's there already, turned on, if that's without a label.
    pub fn add(&mut self, minutes: u16, daily: bool, now: i64) {
        let at = next_at(minutes, now);
        match self.0.iter_mut().find(|a| a.minutes == minutes && a.label.is_empty()) {
            Some(there) => {
                there.daily = daily;
                there.on = true;
                there.at = at;
                there.snoozed = None;
            }
            None => self.put(Alarm { minutes, daily, on: true, at, ..Alarm::default() }, now),
        }
    }

    /// Once, at a moment, for what another pill calls `from`. The one made for that moves; and the same thing at the
    /// same moment under another name is the same alarm.
    pub fn add_for(&mut self, from: &str, label: &str, at: i64, now: i64) {
        let same = |a: &Alarm| !a.daily && a.label == label && a.at == at;
        let there = match self.0.iter().position(|a| a.from.iter().any(|f| f == from)) {
            None => self.0.iter().position(same),
            found => found,
        };
        let mut alarm = there.map(|i| self.0.remove(i)).unwrap_or_default();
        if !alarm.from.iter().any(|f| f == from) {
            alarm.from.push(from.into());
        }
        let label = label.into();
        self.put(
            Alarm { minutes: minutes(at), daily: false, on: true, at, snoozed: None, label, ..alarm },
            now,
        );
    }

    fn put(&mut self, mut alarm: Alarm, now: i64) {
        if alarm.id.is_empty() {
            let mut number = now;
            while self.0.iter().any(|a| a.id == number.to_string()) {
                number += 1;
            }
            alarm.id = number.to_string();
        }
        self.0.push(alarm);
        self.0.sort_by_key(|a| a.minutes);
    }

    /// The one another pill made.
    pub fn made_by(&self, from: &str) -> Option<&Alarm> {
        self.0.iter().find(|a| a.from.iter().any(|f| f == from))
    }

    pub fn remove(&mut self, id: &str) {
        self.0.retain(|a| a.id != id);
    }

    pub fn turn(&mut self, id: &str, on: bool, now: i64) {
        if let Some(alarm) = self.find(id) {
            alarm.on = on;
            alarm.snoozed = None;
            if on {
                alarm.at = next_at(alarm.minutes, now);
            }
        }
    }

    pub fn repeat(&mut self, id: &str, daily: bool) {
        if let Some(alarm) = self.find(id) {
            alarm.daily = daily;
        }
    }

    pub fn snooze(&mut self, id: &str, now: i64) {
        if let Some(alarm) = self.find(id) {
            alarm.snoozed = Some(now + SNOOZE);
        }
    }

    /// Those whose time has come, as they were. Each goes on to its next: a daily one to tomorrow, another is
    /// turned off and stays.
    pub fn take_due(&mut self, now: i64) -> Vec<Alarm> {
        self.take(now, |_| true)
    }

    /// Only some of them.
    pub fn take(&mut self, now: i64, some: impl Fn(&Alarm) -> bool) -> Vec<Alarm> {
        let mut due = Vec::new();
        for alarm in self.0.iter_mut().filter(|a| a.due().is_some_and(|due| due <= now) && some(a)) {
            due.push(alarm.clone());
            alarm.snoozed = None;
            if alarm.at <= now {
                alarm.on &= alarm.daily;
                alarm.at = next_at(alarm.minutes, now);
            }
        }
        due
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const NOW: i64 = 1_797_000_000_000;
    const DAY: i64 = 24 * 60 * 60_000;

    fn one(minutes: u16, daily: bool) -> Alarms {
        let mut alarms = Alarms::default();
        alarms.add(minutes, daily, NOW);
        alarms
    }

    #[test]
    fn the_same_time_again_is_the_same_alarm() {
        let mut alarms = one(420, false);
        let id = alarms.0[0].id.clone();
        alarms.turn(&id, false, NOW);
        assert_eq!(alarms.next(), None);
        alarms.add(420, true, NOW);
        assert_eq!((alarms.0.len(), alarms.0[0].on, alarms.0[0].daily), (1, true, true));
        alarms.add(421, false, NOW);
        alarms.add(0, false, NOW);
        assert_eq!(alarms.0.iter().map(|a| a.minutes).collect::<Vec<_>>(), [0, 420, 421]);
        assert_ne!(alarms.0[0].id, alarms.0[2].id, "made in the same moment");
    }

    #[test]
    fn one_for_another_pill_moves_when_its_sent_again() {
        let mut alarms = one(420, false);
        let at = NOW + 3 * DAY;
        alarms.add_for("calendar:1", "Dentist", at, NOW);
        alarms.add_for("calendar:1", "Dentist, again", at + 60_000, NOW);
        assert_eq!(alarms.0.len(), 2);
        let made = alarms.made_by("calendar:1").cloned().unwrap_or_default();
        assert_eq!(
            (made.label.as_str(), made.at, made.minutes),
            ("Dentist, again", at + 60_000, minutes(at + 60_000))
        );
        // the same event by another way: that alarm; another title, or another day: its own
        alarms.add_for("mail:9", "Dentist, again", at + 60_000, NOW);
        assert_eq!(alarms.0.len(), 2);
        assert_eq!(alarms.made_by("mail:9"), alarms.made_by("calendar:1"));
        alarms.add_for("mail:10", "Lunch", at + 60_000, NOW);
        alarms.add_for("mail:11", "Lunch", at + DAY, NOW);
        assert_eq!(alarms.0.len(), 4);
        // and one of one's own at that time doesn't take it
        alarms.add(minutes(at + 60_000), true, NOW);
        assert_eq!(alarms.0.len(), 5);
    }

    #[test]
    fn once_is_once_and_daily_is_daily() {
        for daily in [false, true] {
            let mut alarms = one(420, daily);
            let at = alarms.0[0].at;
            assert!(at > NOW && at <= NOW + DAY + 60 * 60_000);
            assert!(alarms.take_due(at - 1).is_empty());
            let due = alarms.take_due(at);
            assert_eq!((due.len(), due[0].at), (1, at));
            assert_eq!((alarms.0[0].on, alarms.0[0].due().is_some_and(|d| d > at)), (daily, daily));
            assert!(alarms.take_due(at).is_empty(), "rung once");
        }
    }

    #[test]
    fn snoozed_it_comes_back_and_is_then_as_before() {
        for daily in [false, true] {
            let mut alarms = one(420, daily);
            let at = alarms.0[0].at;
            let id = alarms.take_due(at)[0].id.clone();
            let next = alarms.0[0].at;
            alarms.snooze(&id, at + 1000);
            assert_eq!(alarms.next().and_then(Alarm::due), Some(at + 1000 + SNOOZE));
            assert_eq!(alarms.take_due(at + 1000 + SNOOZE).len(), 1);
            assert_eq!((alarms.0[0].on, alarms.0[0].at, alarms.0[0].snoozed), (daily, next, None));
        }
    }
}
