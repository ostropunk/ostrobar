//! Decides which notifications are popups now and which have to wait. Each group shows at most four at a
//! time.

use crate::notification::Notification;
use std::collections::BTreeSet;

/// The most popups that a group shows at a time.
const MAX_SHOWN_PER_POPUP_GROUP: usize = 4;

/// A notification that is a popup, or waits to be one.
#[derive(Debug, Clone, PartialEq)]
struct QueuedPopup {
    id: i64,
    popup_group: String,
    is_critical: bool,
}

impl QueuedPopup {
    fn new(notification: &Notification, popup_group: String) -> Self {
        Self { id: notification.id, popup_group, is_critical: notification.is_critical() }
    }
}

#[derive(Debug, Default)]
pub struct PopupQueue {
    /// The popups that are shown, with the last one to appear first.
    shown_popups: Vec<QueuedPopup>,
    /// Those that wait for space, with the first in line first.
    waiting: Vec<QueuedPopup>,
    /// Notifications that came back when a mode ended, but that there was no space for. They don't become
    /// popups, but count as "more" as long as the group shows others.
    in_bell: Vec<QueuedPopup>,
}

impl PopupQueue {
    pub fn add(&mut self, notification: &Notification, popup_group: String) {
        let popup = QueuedPopup::new(notification, popup_group);
        // If the app has changed a notification that is already shown, it is moved to the top.
        let was_shown = self.shown_popups.iter().any(|other| other.id == popup.id);
        self.shown_popups.retain(|other| other.id != popup.id);
        self.waiting.retain(|other| other.id != popup.id);
        self.in_bell.retain(|other| other.id != popup.id);
        if !was_shown && self.shown_in_popup_group(&popup.popup_group).count() >= MAX_SHOWN_PER_POPUP_GROUP {
            if !popup.is_critical {
                return self.waiting.push(popup);
            }
            // A critical notification doesn't wait. The oldest one that isn't critical has to wait instead.
            let replaced_index = self
                .shown_popups
                .iter()
                .rposition(|other| other.popup_group == popup.popup_group && !other.is_critical);
            if let Some(replaced_index) = replaced_index {
                self.waiting.insert(0, self.shown_popups.remove(replaced_index));
            }
        }
        self.shown_popups.insert(0, popup);
    }

    /// Leaves a notification only in the bell's list.
    pub fn keep_in_bell(&mut self, notification: &Notification, popup_group: String) {
        self.in_bell.push(QueuedPopup::new(notification, popup_group));
    }

    /// Removes a notification. Returns whether it was shown.
    pub fn remove(&mut self, id: i64) -> bool {
        self.waiting.retain(|popup| popup.id != id);
        self.in_bell.retain(|popup| popup.id != id);
        let Some(index) = self.shown_popups.iter().position(|popup| popup.id == id) else { return false };
        let removed_popup = self.shown_popups.remove(index);
        self.fill_popup_group(&removed_popup.popup_group);
        true
    }

    /// Shows as many popups as the group has space for, and lets the others wait. A critical one doesn't wait.
    fn fill_popup_group(&mut self, popup_group: &str) {
        while self.shown_in_popup_group(popup_group).count() > MAX_SHOWN_PER_POPUP_GROUP
            && let Some(oldest_index) = self
                .shown_popups
                .iter()
                .rposition(|popup| popup.popup_group == popup_group && !popup.is_critical)
        {
            self.waiting.insert(0, self.shown_popups.remove(oldest_index));
        }
        while self.free_places(popup_group) > 0
            && let Some(next_index) = self.waiting.iter().position(|popup| popup.popup_group == popup_group)
        {
            self.shown_popups.insert(0, self.waiting.remove(next_index));
        }
        if self.shown_in_popup_group(popup_group).next().is_none() {
            self.in_bell.retain(|popup| popup.popup_group != popup_group);
        }
    }

    /// Returns the notifications that wait for space.
    pub fn waiting_ids(&self) -> Vec<i64> {
        self.waiting.iter().map(|popup| popup.id).collect()
    }

    /// Returns all notifications here.
    pub fn ids(&self) -> Vec<i64> {
        let popups = self.shown_popups.iter().chain(&self.waiting).chain(&self.in_bell);
        popups.map(|popup| popup.id).collect()
    }

    /// Moves the notifications to the groups that they have after a change of the settings.
    pub fn move_to_popup_groups(&mut self, find_popup_group: impl Fn(i64) -> Option<String>) {
        let mut popup_groups = BTreeSet::new();
        for popup in self.shown_popups.iter_mut().chain(&mut self.waiting).chain(&mut self.in_bell) {
            popup.popup_group = find_popup_group(popup.id).unwrap_or_default();
            popup_groups.insert(popup.popup_group.clone());
        }
        popup_groups.iter().for_each(|popup_group| self.fill_popup_group(popup_group));
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    fn shown_in_popup_group<'a>(&'a self, popup_group: &'a str) -> impl Iterator<Item = &'a QueuedPopup> {
        self.shown_popups.iter().filter(move |popup| popup.popup_group == popup_group)
    }

    pub fn shown_ids<'a>(&'a self, popup_group: &'a str) -> impl Iterator<Item = i64> + 'a {
        self.shown_in_popup_group(popup_group).map(|popup| popup.id)
    }

    pub fn is_shown(&self, id: i64) -> bool {
        self.shown_popups.iter().any(|popup| popup.id == id)
    }

    /// Returns how many more popups the group has space for.
    pub fn free_places(&self, popup_group: &str) -> usize {
        MAX_SHOWN_PER_POPUP_GROUP.saturating_sub(self.shown_in_popup_group(popup_group).count())
    }

    /// Returns how many notifications the group has besides those it shows.
    pub fn hidden_count(&self, popup_group: &str) -> usize {
        self.waiting.iter().chain(&self.in_bell).filter(|popup| popup.popup_group == popup_group).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notification::Urgency;

    #[test]
    fn four_are_shown_at_a_time() {
        let mut popup_queue = PopupQueue::default();
        let new_notification = |id, urgency| Notification { id, urgency, ..Notification::default() };
        let shown_and_hidden = |popup_queue: &PopupQueue, popup_group: &str| {
            (popup_queue.shown_ids(popup_group).collect::<Vec<_>>(), popup_queue.hidden_count(popup_group))
        };
        (1..=6).for_each(|id| popup_queue.add(&new_notification(id, Urgency::Normal), "a".into()));
        popup_queue.add(&new_notification(7, Urgency::Normal), "b".into());
        assert_eq!(
            (shown_and_hidden(&popup_queue, "a"), shown_and_hidden(&popup_queue, "b")),
            ((vec![4, 3, 2, 1], 2), (vec![7], 0))
        );
        popup_queue.add(&new_notification(8, Urgency::Critical), "a".into());
        assert_eq!(shown_and_hidden(&popup_queue, "a"), (vec![8, 4, 3, 2], 3));
        assert!(popup_queue.remove(3) && !popup_queue.remove(3) && !popup_queue.remove(6));
        assert_eq!(shown_and_hidden(&popup_queue, "a"), (vec![1, 8, 4, 2], 1));
        popup_queue.add(&new_notification(2, Urgency::Normal), "a".into());
        assert_eq!(shown_and_hidden(&popup_queue, "a"), (vec![2, 1, 8, 4], 1));
    }

    #[test]
    fn notifications_kept_in_the_bell_count_while_others_show() {
        let mut popup_queue = PopupQueue::default();
        let new_notification = |id| Notification { id, ..Notification::default() };
        (1..=2).for_each(|id| popup_queue.add(&new_notification(id), "a".into()));
        (3..=5).for_each(|id| popup_queue.keep_in_bell(&new_notification(id), "a".into()));
        assert_eq!((popup_queue.hidden_count("a"), popup_queue.hidden_count("b")), (3, 0));
        assert!(!popup_queue.remove(4) && popup_queue.remove(1));
        assert_eq!(
            (popup_queue.shown_ids("a").collect::<Vec<_>>(), popup_queue.hidden_count("a")),
            (vec![2], 2)
        );
        popup_queue.remove(2);
        assert_eq!((popup_queue.shown_ids("a").count(), popup_queue.hidden_count("a")), (0, 0));
    }

    #[test]
    fn nothing_waits_while_there_is_space() {
        #[derive(Debug, Clone, Copy)]
        enum QueueEvent {
            Add(i64),
            Remove(i64),
            /// The settings now have these groups. If there are two, "b" has the notifications with odd numbers.
            HaveGroups(&'static [&'static str]),
        }
        let mut events: Vec<_> =
            (1..=6).flat_map(|id| [QueueEvent::Add(id), QueueEvent::Remove(id)]).collect();
        events.extend([QueueEvent::HaveGroups(&["a"]), QueueEvent::HaveGroups(&["a", "b"])]);
        let group_of = |groups: &[&str], id: i64| groups[id as usize % groups.len()].to_owned();
        ostrobar_fuzz::explore(&events, |events| {
            let mut popup_queue = PopupQueue::default();
            let mut groups: &[&str] = &["a"];
            for event in events {
                match *event {
                    QueueEvent::Add(id) => {
                        let urgency = if id > 4 { Urgency::Critical } else { Urgency::Normal };
                        popup_queue.add(
                            &Notification { id, urgency, ..Notification::default() },
                            group_of(groups, id),
                        );
                    }
                    QueueEvent::Remove(id) => _ = popup_queue.remove(id),
                    QueueEvent::HaveGroups(new_groups) => {
                        groups = new_groups;
                        popup_queue.move_to_popup_groups(|id| Some(group_of(groups, id)));
                    }
                }
            }
            for group in groups {
                let shown_count = popup_queue.shown_ids(group).count();
                assert!(shown_count <= MAX_SHOWN_PER_POPUP_GROUP, "{events:?}");
                let has_space = shown_count < MAX_SHOWN_PER_POPUP_GROUP;
                assert!(!has_space || popup_queue.hidden_count(group) == 0, "{events:?}");
            }
            let waiting_ids = popup_queue.waiting_ids();
            assert!(waiting_ids.iter().all(|id| *id <= 4), "a critical one never waits: {events:?}");
            let mut ids = popup_queue.ids();
            ids.sort_unstable();
            assert!(ids.is_sorted_by(|id, next_id| id < next_id), "one of them is there twice: {events:?}");
            (popup_queue.ids(), waiting_ids, groups)
        });
    }
}
