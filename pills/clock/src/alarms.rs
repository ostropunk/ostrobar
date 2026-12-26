//! The alarms. Each one rings once or every day. Times are in milliseconds since 1970. The functions are
//! given the current time, so that the tests don't have to wait.

use ostrobar_pill::{minutes_of_day, next_time_of_day};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Alarm {
    pub id: String,
    /// The time of day, in minutes after midnight.
    pub minutes: u16,
    pub daily: bool,
    pub on: bool,
    /// When the alarm rings next, if it is on. A snooze doesn't change it.
    pub at: i64,
    pub snoozed: Option<i64>,
    pub label: String,
    /// The ids that other pills have given the events this alarm was made for. If an event is sent again, its
    /// alarm is moved instead of added twice.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub event_ids: Vec<String>,
}

impl Alarm {
    pub fn due_at(&self) -> Option<i64> {
        self.snoozed.or(self.on.then_some(self.at))
    }
}

/// The alarms, sorted by the time of day.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Alarms(pub Vec<Alarm>);

impl Alarms {
    /// Returns the alarm that rings next.
    pub fn next_alarm(&self) -> Option<&Alarm> {
        self.0.iter().filter(|alarm| alarm.due_at().is_some()).min_by_key(|alarm| alarm.due_at())
    }

    fn find_mut(&mut self, id: &str) -> Option<&mut Alarm> {
        self.0.iter_mut().find(|alarm| alarm.id == id)
    }

    /// Adds an alarm at a time of day. If there already is one at that time without a label, it is turned on
    /// instead.
    pub fn add(&mut self, minutes: u16, is_daily: bool, now: i64) {
        let rings_at = next_time_of_day(minutes, now);
        match self.0.iter_mut().find(|alarm| alarm.minutes == minutes && alarm.label.is_empty()) {
            Some(existing_alarm) => {
                existing_alarm.daily = is_daily;
                existing_alarm.on = true;
                existing_alarm.at = rings_at;
                existing_alarm.snoozed = None;
            }
            None => self.insert_sorted(
                Alarm { minutes, daily: is_daily, on: true, at: rings_at, ..Alarm::default() },
                now,
            ),
        }
    }

    /// Adds an alarm that rings once, for something that another pill calls `event_id`. If there already is
    /// an alarm for it, that alarm is moved. If another alarm has the same label and the same time, the two
    /// are the same thing under different names, and share that alarm.
    pub fn add_for_event(&mut self, event_id: &str, label: &str, rings_at: i64, now: i64) {
        let is_same = |alarm: &Alarm| !alarm.daily && alarm.label == label && alarm.at == rings_at;
        let index = match self.0.iter().position(|alarm| alarm.event_ids.iter().any(|id| id == event_id)) {
            None => self.0.iter().position(is_same),
            index => index,
        };
        let mut alarm = index.map(|index| self.0.remove(index)).unwrap_or_default();
        if !alarm.event_ids.iter().any(|id| id == event_id) {
            alarm.event_ids.push(event_id.into());
        }
        let label = label.into();
        self.insert_sorted(
            Alarm {
                minutes: minutes_of_day(rings_at),
                daily: false,
                on: true,
                at: rings_at,
                snoozed: None,
                label,
                ..alarm
            },
            now,
        );
    }

    fn insert_sorted(&mut self, mut alarm: Alarm, now: i64) {
        if alarm.id.is_empty() {
            let mut id_number = now;
            while self.0.iter().any(|other| other.id == id_number.to_string()) {
                id_number += 1;
            }
            alarm.id = id_number.to_string();
        }
        self.0.push(alarm);
        self.0.sort_by_key(|listed_alarm| listed_alarm.minutes);
    }

    /// Returns the alarm that was made for something from another pill.
    pub fn for_event(&self, event_id: &str) -> Option<&Alarm> {
        self.0.iter().find(|alarm| alarm.event_ids.iter().any(|id| id == event_id))
    }

    pub fn remove(&mut self, id: &str) {
        self.0.retain(|alarm| alarm.id != id);
    }

    pub fn set_on(&mut self, id: &str, is_on: bool, now: i64) {
        if let Some(alarm) = self.find_mut(id) {
            alarm.on = is_on;
            alarm.snoozed = None;
            // An alarm for an event keeps the event's day, which can be further away.
            let is_event_ahead = !alarm.event_ids.is_empty() && alarm.at > now;
            if is_on && !is_event_ahead {
                alarm.at = next_time_of_day(alarm.minutes, now);
            }
        }
    }

    pub fn set_daily(&mut self, id: &str, is_daily: bool) {
        if let Some(alarm) = self.find_mut(id) {
            alarm.daily = is_daily;
        }
    }

    pub fn snooze(&mut self, id: &str, until: i64) {
        if let Some(alarm) = self.find_mut(id) {
            alarm.snoozed = Some(until);
        }
    }

    /// Returns the alarms whose time has come, as they were before this call. A daily alarm is moved to the
    /// next day. Any other alarm is turned off, but stays in the list.
    pub fn take_due_alarms(&mut self, now: i64) -> Vec<Alarm> {
        self.take_due_where(now, |_| true)
    }

    /// Does the same as `take_due_alarms`, but only for the alarms that `is_wanted` accepts.
    pub fn take_due_where(&mut self, now: i64, is_wanted: impl Fn(&Alarm) -> bool) -> Vec<Alarm> {
        let mut due_alarms = Vec::new();
        for alarm in self
            .0
            .iter_mut()
            .filter(|alarm| alarm.due_at().is_some_and(|due_at| due_at <= now) && is_wanted(alarm))
        {
            due_alarms.push(alarm.clone());
            alarm.snoozed = None;
            if alarm.at <= now {
                alarm.on &= alarm.daily;
                alarm.at = next_time_of_day(alarm.minutes, now);
            }
        }
        due_alarms
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const NOW_MS: i64 = 1_797_000_000_000;
    const DAY_MS: i64 = 24 * 60 * 60_000;

    fn alarms_with_one(minutes: u16, is_daily: bool) -> Alarms {
        let mut alarms = Alarms::default();
        alarms.add(minutes, is_daily, NOW_MS);
        alarms
    }

    #[test]
    fn the_same_time_again_is_the_same_alarm() {
        let mut alarms = alarms_with_one(420, false);
        let id = alarms.0[0].id.clone();
        alarms.set_on(&id, false, NOW_MS);
        assert_eq!(alarms.next_alarm(), None);
        alarms.add(420, true, NOW_MS);
        assert_eq!((alarms.0.len(), alarms.0[0].on, alarms.0[0].daily), (1, true, true));
        alarms.add(421, false, NOW_MS);
        alarms.add(0, false, NOW_MS);
        assert_eq!(alarms.0.iter().map(|alarm| alarm.minutes).collect::<Vec<_>>(), [0, 420, 421]);
        assert_ne!(alarms.0[0].id, alarms.0[2].id, "made in the same moment");
    }

    #[test]
    fn one_for_another_pill_moves_when_its_sent_again() {
        let mut alarms = alarms_with_one(420, false);
        let rings_at = NOW_MS + 3 * DAY_MS;
        alarms.add_for_event("calendar:1", "Dentist", rings_at, NOW_MS);
        alarms.add_for_event("calendar:1", "Dentist, again", rings_at + 60_000, NOW_MS);
        assert_eq!(alarms.0.len(), 2);
        let moved_alarm = alarms.for_event("calendar:1").cloned().unwrap_or_default();
        assert_eq!(
            (moved_alarm.label.as_str(), moved_alarm.at, moved_alarm.minutes),
            ("Dentist, again", rings_at + 60_000, minutes_of_day(rings_at + 60_000))
        );
        // The same event from another pill shares the alarm. Another title or another day gets an alarm of
        // its own.
        alarms.add_for_event("mail:9", "Dentist, again", rings_at + 60_000, NOW_MS);
        assert_eq!(alarms.0.len(), 2);
        assert_eq!(alarms.for_event("mail:9"), alarms.for_event("calendar:1"));
        alarms.add_for_event("mail:10", "Lunch", rings_at + 60_000, NOW_MS);
        alarms.add_for_event("mail:11", "Lunch", rings_at + DAY_MS, NOW_MS);
        assert_eq!(alarms.0.len(), 4);
        // An alarm that the user adds at the same time doesn't replace the event's alarm.
        alarms.add(minutes_of_day(rings_at + 60_000), true, NOW_MS);
        assert_eq!(alarms.0.len(), 5);
    }

    #[test]
    fn once_is_once_and_daily_is_daily() {
        for is_daily in [false, true] {
            let mut alarms = alarms_with_one(420, is_daily);
            let rings_at = alarms.0[0].at;
            assert!(rings_at > NOW_MS && rings_at <= NOW_MS + DAY_MS + 60 * 60_000);
            assert!(alarms.take_due_alarms(rings_at - 1).is_empty());
            let due_alarms = alarms.take_due_alarms(rings_at);
            assert_eq!((due_alarms.len(), due_alarms[0].at), (1, rings_at));
            assert_eq!(
                (alarms.0[0].on, alarms.0[0].due_at().is_some_and(|due_at| due_at > rings_at)),
                (is_daily, is_daily)
            );
            assert!(alarms.take_due_alarms(rings_at).is_empty(), "rung once");
        }
    }

    #[test]
    fn snoozed_it_comes_back_and_is_then_as_before() {
        for is_daily in [false, true] {
            let mut alarms = alarms_with_one(420, is_daily);
            let rings_at = alarms.0[0].at;
            let id = alarms.take_due_alarms(rings_at)[0].id.clone();
            let next_rings_at = alarms.0[0].at;
            alarms.snooze(&id, rings_at + 2000);
            assert_eq!(alarms.next_alarm().and_then(Alarm::due_at), Some(rings_at + 2000));
            assert_eq!(alarms.take_due_alarms(rings_at + 2000).len(), 1);
            assert_eq!(
                (alarms.0[0].on, alarms.0[0].at, alarms.0[0].snoozed),
                (is_daily, next_rings_at, None)
            );
        }
    }

    #[test]
    fn an_alarm_for_an_event_keeps_its_day_when_its_turned_on_again() {
        let mut alarms = Alarms::default();
        let rings_at = NOW_MS + 3 * DAY_MS;
        alarms.add_for_event("calendar:1", "Dentist", rings_at, NOW_MS);
        let id = alarms.0[0].id.clone();
        alarms.set_on(&id, false, NOW_MS);
        alarms.set_on(&id, true, NOW_MS);
        assert_eq!(alarms.0[0].due_at(), Some(rings_at));
        // The event is over, so the next time is as good as any.
        alarms.set_on(&id, false, NOW_MS);
        let day_after = rings_at + DAY_MS / 2;
        alarms.set_on(&id, true, day_after);
        assert!(alarms.0[0].due_at().is_some_and(|due_at| due_at > day_after && due_at < day_after + DAY_MS));
    }

    #[derive(Debug, Clone, Copy)]
    enum AlarmEvent {
        SendEvent,
        AddAtSameTime,
        TurnOn,
        TurnOff,
        MakeDaily,
        MakeSingle,
        Delete,
        /// What is due rings, and the user stops it.
        DayPasses,
        /// What is due rings, and the user snoozes it.
        DayPassesAndIsSnoozed,
        SnoozeEnds,
    }

    #[test]
    fn whatever_the_user_does_an_event_rings_on_its_own_day() {
        use AlarmEvent::{
            AddAtSameTime, DayPasses, DayPassesAndIsSnoozed, Delete, MakeDaily, MakeSingle, SendEvent,
            SnoozeEnds, TurnOff, TurnOn,
        };
        // It is this long so that there are few states: the same time of day comes back.
        const SNOOZE_MS: i64 = DAY_MS / 2;
        let event_at = NOW_MS + 3 * DAY_MS + 60 * 60_000;
        let all_events = [
            SendEvent,
            AddAtSameTime,
            TurnOn,
            TurnOff,
            MakeDaily,
            MakeSingle,
            Delete,
            DayPasses,
            DayPassesAndIsSnoozed,
            SnoozeEnds,
        ];
        let run = |events: &[AlarmEvent]| {
            let (mut alarms, mut now) = (Alarms::default(), NOW_MS);
            for event in events {
                let id = alarms.for_event("calendar:1").map(|alarm| alarm.id.clone()).unwrap_or_default();
                match event {
                    SendEvent if now < event_at => {
                        alarms.add_for_event("calendar:1", "Dentist", event_at, now);
                    }
                    SendEvent => {}
                    AddAtSameTime => alarms.add(minutes_of_day(event_at), false, now),
                    TurnOn => alarms.set_on(&id, true, now),
                    TurnOff => alarms.set_on(&id, false, now),
                    MakeDaily => alarms.set_daily(&id, true),
                    MakeSingle => alarms.set_daily(&id, false),
                    Delete => alarms.remove(&id),
                    DayPasses | DayPassesAndIsSnoozed | SnoozeEnds => {
                        now += if matches!(event, SnoozeEnds) { SNOOZE_MS } else { DAY_MS };
                        let due_alarms = alarms.take_due_alarms(now);
                        if matches!(event, DayPassesAndIsSnoozed) {
                            due_alarms.iter().for_each(|alarm| alarms.snooze(&alarm.id, now + SNOOZE_MS));
                        }
                    }
                }
                if let Some(alarm) = alarms.for_event("calendar:1").filter(|alarm| alarm.on && now < event_at)
                {
                    assert_eq!(alarm.due_at(), Some(event_at), "{events:?}");
                }
                assert!(alarms.0.iter().all(|alarm| alarm.due_at().is_none_or(|due_at| due_at > now)));
                assert!(alarms.0.len() <= 2, "{events:?}");
            }
            // How long ago something was doesn't change anything.
            let time_left = |time: i64| (time - now).max(0);
            let listed_alarms = alarms
                .0
                .iter()
                .map(|alarm| {
                    let is_for_event = !alarm.event_ids.is_empty();
                    (is_for_event, alarm.daily, alarm.on, time_left(alarm.at), alarm.snoozed.map(time_left))
                })
                .collect::<Vec<_>>();
            (time_left(event_at), listed_alarms)
        };
        ostrobar_fuzz::explore(&all_events, run);
    }
}
