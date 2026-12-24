//! All the notifications, with the newest first. Some are still known by their apps, and others are from
//! before the pill was restarted.

use crate::{mode::Back, note::Note};
use ostrobar_pill::{file, keep_order};
use std::path::{Path, PathBuf};

/// The most notifications that are saved.
const KEPT: usize = 100;

#[derive(Debug, Default)]
pub struct List {
    all: Vec<Note>,
    file: PathBuf,
    /// What an open card shows, so that nothing in it changes places by itself. It is `None` when no card is
    /// open.
    still: Option<Vec<Note>>,
}

impl List {
    pub fn read(folder: &Path) -> Self {
        let file = folder.join("notifications.json");
        let mut all: Vec<Note> = file::read(&file);
        // No app knows these any more, so they get negative numbers of their own.
        for (i, note) in all.iter_mut().enumerate() {
            note.id = -1 - i as i64;
            if note.picture.starts_with('/') && !Path::new(&note.picture).exists() {
                note.picture.clear();
            }
        }
        Self { all, file, still: None }
    }

    /// Adds a notification. If another one already has the same news, its number is returned, and the new one
    /// shouldn't be shown.
    pub fn add(&mut self, mut note: Note) -> Option<i64> {
        let before = self.all.iter().position(|one| one.id == note.id).map(|at| self.all.remove(at));
        if let Some(before) = before {
            note.live.also = before.live.also;
        }
        note.live.twin_of = note.twin(&self.all).map(|twin| twin.id);
        let twin = note.live.twin_of;
        if let Some(twin) = self.all.iter_mut().find(|one| Some(one.id) == twin)
            && !twin.live.also.contains(&note.app)
        {
            twin.live.also.push(note.app.clone());
        }
        self.all.insert(0, note);
        self.changed();
        twin
    }

    /// Removes a notification and those with the same news. Returns all of them.
    pub fn remove(&mut self, id: i64) -> Vec<Note> {
        let (gone, left) = std::mem::take(&mut self.all)
            .into_iter()
            .partition(|one| one.id == id || one.live.twin_of == Some(id));
        self.all = left;
        self.changed();
        gone
    }

    /// Makes sure that nothing here now is saved to the file. Notifications that their apps still show stay
    /// in the list, but are left out of the file.
    pub fn forget(&mut self) {
        self.all.iter_mut().for_each(|note| note.live.unkept = true);
        self.changed();
    }

    pub fn get(&self, id: i64) -> Option<&Note> {
        self.all.iter().find(|note| note.id == id)
    }

    /// Returns the notifications that count. Left out are those with the same news as another, those that
    /// another pill shows, and those that the bar's mode keeps out of the list.
    pub fn all(&self) -> impl Iterator<Item = &Note> {
        self.one_each().filter(|note| !note.elsewhere && note.live.back != Back::All)
    }

    fn one_each(&self) -> impl Iterator<Item = &Note> {
        self.all.iter().filter(|note| note.live.twin_of.is_none())
    }

    /// Returns how many notifications the bar's mode keeps out of the list.
    pub fn held(&self) -> usize {
        self.one_each().filter(|note| note.live.back == Back::All).count()
    }

    pub fn hold_back(&mut self, id: i64, back: Back) {
        self.all.iter_mut().filter(|note| note.id == id).for_each(|note| note.live.back = back);
        self.changed();
    }

    /// Brings back what the bar's mode kept back, because the mode has ended. Returns the numbers of those
    /// notifications, with the newest first.
    pub fn release(&mut self) -> Vec<i64> {
        let was_back = |note: &mut Note| (std::mem::take(&mut note.live.back) != Back::No).then_some(note.id);
        let back = self.all.iter_mut().filter_map(was_back).collect();
        self.changed();
        back
    }

    /// Returns the notifications in the list, and also others that are popups right now. `pops` tells whether
    /// a notification is a popup.
    pub fn at_hand(&self, pops: impl Fn(i64) -> bool) -> impl Iterator<Item = &Note> {
        let is_here = move |note: &&Note| !note.elsewhere && note.live.back != Back::All || pops(note.id);
        self.one_each().filter(is_here)
    }

    /// Marks a notification as shown by another pill, so that it isn't in the list here.
    pub fn leave_out(&mut self, id: i64) {
        self.all.iter_mut().filter(|note| note.id == id).for_each(|note| note.elsewhere = true);
        self.changed();
    }

    /// Returns the notifications as the card shows them.
    pub fn shown(&self) -> Vec<&Note> {
        match &self.still {
            Some(still) => still.iter().collect(),
            None => self.all().collect(),
        }
    }

    /// With `still`, nothing in the card changes places from now on. Without it, everything is put back in
    /// its right order.
    pub fn hold(&mut self, still: bool) {
        self.still = still.then(|| self.still.take().unwrap_or_else(|| self.all().cloned().collect()));
    }

    fn changed(&mut self) {
        if let Some(still) = self.still.take() {
            let now = self.all().cloned().collect();
            self.still = Some(keep_order(still, now, |note| note.id, |note| note.live.gone = true));
        }
        let kept = self.one_each().filter(|note| !note.elsewhere);
        let kept = kept.filter(|note| !note.live.unkept && !note.live.transient);
        file::save(&self.file, &kept.take(KEPT).collect::<Vec<_>>());
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use ostrobar_pill::now;
    use std::fs;

    #[test]
    fn kept_and_still() {
        let folder = std::env::temp_dir().join(format!("ostrobar-notes-{}", std::process::id()));
        let mut list = List::read(&folder);
        let note = |id, app: &str, title: &str| Note {
            id,
            app: app.into(),
            title: title.into(),
            body: "Hi".into(),
            time: now(),
            ..Note::default()
        };
        assert_eq!((list.add(note(1, "Phone", "Anna")), list.add(note(2, "Mail", "Bo"))), (None, None));
        assert_eq!(list.add(note(3, "Mail", "Anna")), Some(1));
        let ids = |list: &List| list.shown().iter().map(|n| (n.id, n.live.gone)).collect::<Vec<_>>();
        assert_eq!(ids(&list), [(2, false), (1, false)]);
        assert_eq!(list.get(1).unwrap().live.also, ["Mail"]);

        list.hold(true);
        list.add(note(4, "Mail", "Carl"));
        assert_eq!(list.remove(1).len(), 2);
        assert_eq!(ids(&list), [(2, false), (1, true), (4, false)]);
        list.hold(false);
        assert_eq!(ids(&list), [(4, false), (2, false)]);

        list.add(note(6, "Signal", "Dan"));
        list.leave_out(6);
        assert!(list.all().all(|note| note.id != 6) && list.get(6).is_some(), "its popup still shows");
        list.add(Note {
            live: crate::note::Live { transient: true, ..Default::default() },
            ..note(5, "a", "b")
        });
        assert_eq!(
            List::read(&folder).all().map(|n| (n.id, n.title.clone())).collect::<Vec<_>>(),
            [(-1, "Carl".into()), (-2, "Bo".into())]
        );
        list.forget();
        assert_eq!((List::read(&folder).all().count(), list.all().count()), (0, 3));
        fs::remove_dir_all(folder).unwrap();
    }
}
