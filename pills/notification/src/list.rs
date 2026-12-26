//! All the notifications, with the newest first. Some are still known by their apps, and others are from
//! before the pill was restarted.

use crate::{mode::HeldPart, notification::Notification};
use ostrobar_pill::{file, keep_order};
use std::path::{Path, PathBuf};

/// The most notifications that are saved.
const MAX_SAVED: usize = 100;

#[derive(Debug, Default)]
pub struct NotificationList {
    notifications: Vec<Notification>,
    file: PathBuf,
    /// What an open card shows, so that nothing in it changes places by itself. It is `None` when no card is
    /// open.
    frozen_notifications: Option<Vec<Notification>>,
}

impl NotificationList {
    pub fn read(folder: &Path) -> Self {
        let file = folder.join("notifications.json");
        let mut notifications: Vec<Notification> = file::read(&file);
        // No app knows these any more, so they get negative numbers of their own.
        for (index, notification) in notifications.iter_mut().enumerate() {
            notification.id = -1 - index as i64;
            if notification.picture.starts_with('/') && !Path::new(&notification.picture).exists() {
                notification.picture.clear();
            }
        }
        Self { notifications, file, frozen_notifications: None }
    }

    /// Adds a notification. If another one already has the same news, its number is returned, and the new one
    /// shouldn't be shown.
    pub fn add(&mut self, mut notification: Notification) -> Option<i64> {
        let old_notification = self
            .notifications
            .iter()
            .position(|other| other.id == notification.id)
            .map(|index| self.notifications.remove(index));
        if let Some(old_notification) = old_notification {
            notification.live.other_apps = old_notification.live.other_apps;
        }
        notification.live.duplicate_of =
            notification.find_duplicate(&self.notifications).map(|duplicate| duplicate.id);
        let duplicate_id = notification.live.duplicate_of;
        if duplicate_id.is_some() {
            // Those that had the same news as this one before it changed are removed together with the other one now.
            let followers = self
                .notifications
                .iter_mut()
                .filter(|other| other.live.duplicate_of == Some(notification.id));
            followers.for_each(|follower| follower.live.duplicate_of = duplicate_id);
        }
        if let Some(duplicate) = self.notifications.iter_mut().find(|other| Some(other.id) == duplicate_id)
            && !duplicate.live.other_apps.contains(&notification.app)
        {
            duplicate.live.other_apps.push(notification.app.clone());
        }
        self.notifications.insert(0, notification);
        self.save_and_update_card();
        duplicate_id
    }

    /// Removes a notification and those with the same news. Returns all of them.
    pub fn remove(&mut self, id: i64) -> Vec<Notification> {
        let (removed_notifications, remaining_notifications) = std::mem::take(&mut self.notifications)
            .into_iter()
            .partition(|notification| notification.id == id || notification.live.duplicate_of == Some(id));
        self.notifications = remaining_notifications;
        self.save_and_update_card();
        removed_notifications
    }

    /// Makes sure that nothing here now is saved to the file. Notifications that their apps still show stay
    /// in the list, but are left out of the file.
    pub fn stop_saving_current_notifications(&mut self) {
        self.notifications.iter_mut().for_each(|notification| notification.live.is_unsaved = true);
        self.save_and_update_card();
    }

    #[cfg(test)]
    pub fn all_ids(&self) -> Vec<i64> {
        self.notifications.iter().map(|notification| notification.id).collect()
    }

    pub fn get(&self, id: i64) -> Option<&Notification> {
        self.notifications.iter().find(|notification| notification.id == id)
    }

    /// Returns the notifications that count. Left out are those with the same news as another, those that
    /// another pill shows, and those that the bar's mode keeps out of the list.
    pub fn visible_notifications(&self) -> impl Iterator<Item = &Notification> {
        self.without_duplicates().filter(|notification| {
            !notification.is_shown_by_other_pill && notification.live.held_part != HeldPart::Everything
        })
    }

    fn without_duplicates(&self) -> impl Iterator<Item = &Notification> {
        self.notifications.iter().filter(|notification| notification.live.duplicate_of.is_none())
    }

    /// Returns how many notifications the bar's mode keeps out of the list.
    pub fn held_count(&self) -> usize {
        self.without_duplicates()
            .filter(|notification| notification.live.held_part == HeldPart::Everything)
            .count()
    }

    pub fn set_held_part(&mut self, id: i64, held_part: HeldPart) {
        self.notifications
            .iter_mut()
            .filter(|notification| notification.id == id)
            .for_each(|notification| notification.live.held_part = held_part);
        self.save_and_update_card();
    }

    /// Brings back what the bar's mode kept back, because the mode has ended or another has begun. `held_part`
    /// tells what is still kept back of a notification. Returns the numbers of those that nothing is kept back
    /// of any more, with the newest first.
    pub fn release_held_notifications(&mut self, held_part: impl Fn(&Notification) -> HeldPart) -> Vec<i64> {
        let release_notification = |notification: &mut Notification| {
            if notification.live.held_part == HeldPart::Nothing {
                return None;
            }
            notification.live.held_part = held_part(notification);
            (notification.live.held_part == HeldPart::Nothing).then_some(notification.id)
        };
        let held_ids = self.notifications.iter_mut().filter_map(release_notification).collect();
        self.save_and_update_card();
        held_ids
    }

    /// Returns the notifications in the list, and also others that are popups right now. `is_popup` tells whether
    /// a notification is a popup.
    pub fn reachable_notifications(
        &self,
        is_popup: impl Fn(i64) -> bool,
    ) -> impl Iterator<Item = &Notification> {
        let is_reachable = move |notification: &&Notification| {
            !notification.is_shown_by_other_pill && notification.live.held_part != HeldPart::Everything
                || is_popup(notification.id)
        };
        self.without_duplicates().filter(is_reachable)
    }

    /// Marks a notification as shown by another pill, so that it isn't in the list here.
    pub fn mark_as_shown_by_other_pill(&mut self, id: i64) {
        self.notifications
            .iter_mut()
            .filter(|notification| notification.id == id)
            .for_each(|notification| notification.is_shown_by_other_pill = true);
        self.save_and_update_card();
    }

    /// Returns the notifications as the card shows them.
    pub fn card_notifications(&self) -> Vec<&Notification> {
        match &self.frozen_notifications {
            Some(frozen_notifications) => frozen_notifications.iter().collect(),
            None => self.visible_notifications().collect(),
        }
    }

    /// With `frozen_notifications`, nothing in the card changes places from now on. Without it, everything is
    /// put back in its right order.
    pub fn set_frozen(&mut self, is_frozen: bool) {
        self.frozen_notifications = is_frozen.then(|| {
            self.frozen_notifications
                .take()
                .unwrap_or_else(|| self.visible_notifications().cloned().collect())
        });
    }

    fn save_and_update_card(&mut self) {
        if let Some(frozen_notifications) = self.frozen_notifications.take() {
            let current_notifications = self.visible_notifications().cloned().collect();
            self.frozen_notifications = Some(keep_order(
                frozen_notifications,
                current_notifications,
                |notification| notification.id,
                |notification| notification.live.is_removed = true,
            ));
        }
        let saved_notifications =
            self.without_duplicates().filter(|notification| !notification.is_shown_by_other_pill);
        let saved_notifications = saved_notifications
            .filter(|notification| !notification.live.is_unsaved && !notification.live.is_transient);
        file::save(&self.file, &saved_notifications.take(MAX_SAVED).collect::<Vec<_>>());
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use ostrobar_pill::now;
    use std::fs;

    #[test]
    fn notifications_are_saved_and_the_open_card_is_frozen() {
        let folder = std::env::temp_dir().join(format!("ostrobar-notifications-{}", std::process::id()));
        let mut notification_list = NotificationList::read(&folder);
        let new_notification = |id, app: &str, title: &str| Notification {
            id,
            app: app.into(),
            title: title.into(),
            body: "Hi".into(),
            time: now(),
            ..Notification::default()
        };
        assert_eq!(
            (
                notification_list.add(new_notification(1, "Phone", "Anna")),
                notification_list.add(new_notification(2, "Mail", "Bo"))
            ),
            (None, None)
        );
        assert_eq!(notification_list.add(new_notification(3, "Mail", "Anna")), Some(1));
        let shown_ids = |notification_list: &NotificationList| {
            notification_list
                .card_notifications()
                .iter()
                .map(|notification| (notification.id, notification.live.is_removed))
                .collect::<Vec<_>>()
        };
        assert_eq!(shown_ids(&notification_list), [(2, false), (1, false)]);
        assert_eq!(notification_list.get(1).unwrap().live.other_apps, ["Mail"]);

        notification_list.set_frozen(true);
        notification_list.add(new_notification(4, "Mail", "Carl"));
        assert_eq!(notification_list.remove(1).len(), 2);
        assert_eq!(shown_ids(&notification_list), [(2, false), (1, true), (4, false)]);
        notification_list.set_frozen(false);
        assert_eq!(shown_ids(&notification_list), [(4, false), (2, false)]);

        notification_list.add(new_notification(6, "Signal", "Dan"));
        notification_list.mark_as_shown_by_other_pill(6);
        assert!(
            notification_list.visible_notifications().all(|notification| notification.id != 6)
                && notification_list.get(6).is_some(),
            "its popup still shows"
        );
        notification_list.add(Notification {
            live: crate::notification::LiveDetails { is_transient: true, ..Default::default() },
            ..new_notification(5, "a", "b")
        });
        assert_eq!(
            NotificationList::read(&folder)
                .visible_notifications()
                .map(|notification| (notification.id, notification.title.clone()))
                .collect::<Vec<_>>(),
            [(-1, "Carl".into()), (-2, "Bo".into())]
        );
        notification_list.stop_saving_current_notifications();
        assert_eq!(
            (
                NotificationList::read(&folder).visible_notifications().count(),
                notification_list.visible_notifications().count()
            ),
            (0, 3)
        );
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn those_with_the_same_news_are_all_removed_when_one_of_them_has_changed() {
        let mut notification_list = NotificationList::default();
        let new_notification = |id, title: &str| Notification {
            id,
            title: title.into(),
            body: "Hi".into(),
            time: now(),
            ..Notification::default()
        };
        assert_eq!(notification_list.add(new_notification(1, "Anna")), None);
        assert_eq!(notification_list.add(new_notification(2, "Bo")), None);
        assert_eq!(notification_list.add(new_notification(3, "Bo")), Some(2));
        assert_eq!(notification_list.add(new_notification(2, "Anna")), Some(1));
        assert_eq!(notification_list.remove(1).len(), 3);
    }
}
