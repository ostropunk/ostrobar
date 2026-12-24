//! All the notifications, with the newest first. Some are still known by their apps, and others are from
//! before the pill was restarted.

use crate::{mode::HeldPart, note::Note};
use ostrobar_pill::{file, keep_order};
use std::path::{Path, PathBuf};

/// The most notifications that are saved.
const MAX_SAVED: usize = 100;

#[derive(Debug, Default)]
pub struct NoteList {
    notes: Vec<Note>,
    file: PathBuf,
    /// What an open card shows, so that nothing in it changes places by itself. It is `None` when no card is
    /// open.
    frozen_notes: Option<Vec<Note>>,
}

impl NoteList {
    pub fn read(folder: &Path) -> Self {
        let file = folder.join("notifications.json");
        let mut notes: Vec<Note> = file::read(&file);
        // No app knows these any more, so they get negative numbers of their own.
        for (index, note) in notes.iter_mut().enumerate() {
            note.id = -1 - index as i64;
            if note.picture.starts_with('/') && !Path::new(&note.picture).exists() {
                note.picture.clear();
            }
        }
        Self { notes, file, frozen_notes: None }
    }

    /// Adds a notification. If another one already has the same news, its number is returned, and the new one
    /// shouldn't be shown.
    pub fn add(&mut self, mut note: Note) -> Option<i64> {
        let old_note =
            self.notes.iter().position(|other| other.id == note.id).map(|index| self.notes.remove(index));
        if let Some(old_note) = old_note {
            note.live.other_apps = old_note.live.other_apps;
        }
        note.live.duplicate_of = note.find_duplicate(&self.notes).map(|duplicate| duplicate.id);
        let duplicate_id = note.live.duplicate_of;
        if let Some(duplicate) = self.notes.iter_mut().find(|other| Some(other.id) == duplicate_id)
            && !duplicate.live.other_apps.contains(&note.app)
        {
            duplicate.live.other_apps.push(note.app.clone());
        }
        self.notes.insert(0, note);
        self.save_and_update_card();
        duplicate_id
    }

    /// Removes a notification and those with the same news. Returns all of them.
    pub fn remove(&mut self, id: i64) -> Vec<Note> {
        let (removed_notes, remaining_notes) = std::mem::take(&mut self.notes)
            .into_iter()
            .partition(|note| note.id == id || note.live.duplicate_of == Some(id));
        self.notes = remaining_notes;
        self.save_and_update_card();
        removed_notes
    }

    /// Makes sure that nothing here now is saved to the file. Notifications that their apps still show stay
    /// in the list, but are left out of the file.
    pub fn forget_saved(&mut self) {
        self.notes.iter_mut().for_each(|note| note.live.is_unsaved = true);
        self.save_and_update_card();
    }

    pub fn get(&self, id: i64) -> Option<&Note> {
        self.notes.iter().find(|note| note.id == id)
    }

    /// Returns the notifications that count. Left out are those with the same news as another, those that
    /// another pill shows, and those that the bar's mode keeps out of the list.
    pub fn visible_notes(&self) -> impl Iterator<Item = &Note> {
        self.without_duplicates()
            .filter(|note| !note.elsewhere && note.live.held_part != HeldPart::Everything)
    }

    fn without_duplicates(&self) -> impl Iterator<Item = &Note> {
        self.notes.iter().filter(|note| note.live.duplicate_of.is_none())
    }

    /// Returns how many notifications the bar's mode keeps out of the list.
    pub fn held_count(&self) -> usize {
        self.without_duplicates().filter(|note| note.live.held_part == HeldPart::Everything).count()
    }

    pub fn set_held_part(&mut self, id: i64, held_part: HeldPart) {
        self.notes.iter_mut().filter(|note| note.id == id).for_each(|note| note.live.held_part = held_part);
        self.save_and_update_card();
    }

    /// Brings back what the bar's mode kept back, because the mode has ended. Returns the numbers of those
    /// notifications, with the newest first.
    pub fn release_held_notes(&mut self) -> Vec<i64> {
        let release_note = |note: &mut Note| {
            (std::mem::take(&mut note.live.held_part) != HeldPart::Nothing).then_some(note.id)
        };
        let held_ids = self.notes.iter_mut().filter_map(release_note).collect();
        self.save_and_update_card();
        held_ids
    }

    /// Returns the notifications in the list, and also others that are popups right now. `is_popup` tells whether
    /// a notification is a popup.
    pub fn reachable_notes(&self, is_popup: impl Fn(i64) -> bool) -> impl Iterator<Item = &Note> {
        let is_reachable = move |note: &&Note| {
            !note.elsewhere && note.live.held_part != HeldPart::Everything || is_popup(note.id)
        };
        self.without_duplicates().filter(is_reachable)
    }

    /// Marks a notification as shown by another pill, so that it isn't in the list here.
    pub fn mark_as_shown_by_other_pill(&mut self, id: i64) {
        self.notes.iter_mut().filter(|note| note.id == id).for_each(|note| note.elsewhere = true);
        self.save_and_update_card();
    }

    /// Returns the notifications as the card shows them.
    pub fn card_notes(&self) -> Vec<&Note> {
        match &self.frozen_notes {
            Some(frozen_notes) => frozen_notes.iter().collect(),
            None => self.visible_notes().collect(),
        }
    }

    /// With `frozen_notes`, nothing in the card changes places from now on. Without it, everything is put back in
    /// its right order.
    pub fn set_frozen(&mut self, is_frozen: bool) {
        self.frozen_notes = is_frozen
            .then(|| self.frozen_notes.take().unwrap_or_else(|| self.visible_notes().cloned().collect()));
    }

    fn save_and_update_card(&mut self) {
        if let Some(frozen_notes) = self.frozen_notes.take() {
            let current_notes = self.visible_notes().cloned().collect();
            self.frozen_notes = Some(keep_order(
                frozen_notes,
                current_notes,
                |note| note.id,
                |note| note.live.is_removed = true,
            ));
        }
        let saved_notes = self.without_duplicates().filter(|note| !note.elsewhere);
        let saved_notes = saved_notes.filter(|note| !note.live.is_unsaved && !note.live.is_transient);
        file::save(&self.file, &saved_notes.take(MAX_SAVED).collect::<Vec<_>>());
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use ostrobar_pill::now;
    use std::fs;

    #[test]
    fn notes_are_saved_and_the_open_card_is_frozen() {
        let folder = std::env::temp_dir().join(format!("ostrobar-notes-{}", std::process::id()));
        let mut note_list = NoteList::read(&folder);
        let new_note = |id, app: &str, title: &str| Note {
            id,
            app: app.into(),
            title: title.into(),
            body: "Hi".into(),
            time: now(),
            ..Note::default()
        };
        assert_eq!(
            (note_list.add(new_note(1, "Phone", "Anna")), note_list.add(new_note(2, "Mail", "Bo"))),
            (None, None)
        );
        assert_eq!(note_list.add(new_note(3, "Mail", "Anna")), Some(1));
        let shown_ids = |note_list: &NoteList| {
            note_list.card_notes().iter().map(|note| (note.id, note.live.is_removed)).collect::<Vec<_>>()
        };
        assert_eq!(shown_ids(&note_list), [(2, false), (1, false)]);
        assert_eq!(note_list.get(1).unwrap().live.other_apps, ["Mail"]);

        note_list.set_frozen(true);
        note_list.add(new_note(4, "Mail", "Carl"));
        assert_eq!(note_list.remove(1).len(), 2);
        assert_eq!(shown_ids(&note_list), [(2, false), (1, true), (4, false)]);
        note_list.set_frozen(false);
        assert_eq!(shown_ids(&note_list), [(4, false), (2, false)]);

        note_list.add(new_note(6, "Signal", "Dan"));
        note_list.mark_as_shown_by_other_pill(6);
        assert!(
            note_list.visible_notes().all(|note| note.id != 6) && note_list.get(6).is_some(),
            "its popup still shows"
        );
        note_list.add(Note {
            live: crate::note::LiveDetails { is_transient: true, ..Default::default() },
            ..new_note(5, "a", "b")
        });
        assert_eq!(
            NoteList::read(&folder)
                .visible_notes()
                .map(|note| (note.id, note.title.clone()))
                .collect::<Vec<_>>(),
            [(-1, "Carl".into()), (-2, "Bo".into())]
        );
        note_list.forget_saved();
        assert_eq!(
            (NoteList::read(&folder).visible_notes().count(), note_list.visible_notes().count()),
            (0, 3)
        );
        fs::remove_dir_all(folder).unwrap();
    }
}
