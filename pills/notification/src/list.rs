//! Every notification there is, the newest first: those whose apps know them, and those from before a restart.

use crate::{mode::Back, note::Note};
use ostrobar_pill::{file, steady};
use std::path::{Path, PathBuf};

/// So many are kept.
const KEPT: usize = 100;

#[derive(Debug, Default)]
pub struct List {
    all: Vec<Note>,
    file: PathBuf,
    /// What an open card shows: it doesn't change places by itself. None: no card is open.
    still: Option<Vec<Note>>,
}

impl List {
    pub fn read(folder: &Path) -> Self {
        let file = folder.join("notifications.json");
        let mut all: Vec<Note> = file::read(&file);
        // (no app knows them by their numbers now)
        for (i, note) in all.iter_mut().enumerate() {
            note.id = -1 - i as i64;
            if note.picture.starts_with('/') && !Path::new(&note.picture).exists() {
                note.picture.clear();
            }
        }
        Self { all, file, still: None }
    }

    /// The number of the one that's there with the same news, if any: this one isn't shown then.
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

    /// It, and those with the same news, that go with it.
    pub fn remove(&mut self, id: i64) -> Vec<Note> {
        let (gone, left) = std::mem::take(&mut self.all)
            .into_iter()
            .partition(|one| one.id == id || one.live.twin_of == Some(id));
        self.all = left;
        self.changed();
        gone
    }

    /// Nothing is kept of what's there now. Those whose app still shows them stay, out of what's written.
    pub fn forget(&mut self) {
        self.all.iter_mut().for_each(|note| note.live.unkept = true);
        self.changed();
    }

    pub fn get(&self, id: i64) -> Option<&Note> {
        self.all.iter().find(|note| note.id == id)
    }

    /// Those that count: not the same news twice, nor what another pill shows, nor what a mode keeps back.
    pub fn all(&self) -> impl Iterator<Item = &Note> {
        self.one_each().filter(|note| !note.elsewhere && note.live.back != Back::All)
    }

    fn one_each(&self) -> impl Iterator<Item = &Note> {
        self.all.iter().filter(|note| note.live.twin_of.is_none())
    }

    /// How many a mode keeps out of the list.
    pub fn held(&self) -> usize {
        self.one_each().filter(|note| note.live.back == Back::All).count()
    }

    pub fn hold_back(&mut self, id: i64, back: Back) {
        self.all.iter_mut().filter(|note| note.id == id).for_each(|note| note.live.back = back);
        self.changed();
    }

    /// The mode has ended: what it kept back is here again. Their numbers, the newest first.
    pub fn release(&mut self) -> Vec<i64> {
        let was_back = |note: &mut Note| (std::mem::take(&mut note.live.back) != Back::No).then_some(note.id);
        let back = self.all.iter_mut().filter_map(was_back).collect();
        self.changed();
        back
    }

    /// Those, and what another pill shows while it's popping up.
    pub fn at_hand(&self, pops: impl Fn(i64) -> bool) -> impl Iterator<Item = &Note> {
        let is_here = move |note: &&Note| !note.elsewhere && note.live.back != Back::All || pops(note.id);
        self.one_each().filter(is_here)
    }

    /// Another pill shows it.
    pub fn leave_out(&mut self, id: i64) {
        self.all.iter_mut().filter(|note| note.id == id).for_each(|note| note.elsewhere = true);
        self.changed();
    }

    /// As the card has them.
    pub fn shown(&self) -> Vec<&Note> {
        match &self.still {
            Some(still) => still.iter().collect(),
            None => self.all().collect(),
        }
    }

    /// From now on nothing changes places, or everything is where it belongs again.
    pub fn hold(&mut self, still: bool) {
        self.still = still.then(|| self.still.take().unwrap_or_else(|| self.all().cloned().collect()));
    }

    fn changed(&mut self) {
        if let Some(still) = self.still.take() {
            let now = self.all().cloned().collect();
            self.still = Some(steady(still, now, |note| note.id, |note| note.live.gone = true));
        }
        let kept = self.one_each().filter(|note| !note.elsewhere);
        let kept = kept.filter(|note| !note.live.unkept && !note.live.transient);
        file::keep(&self.file, &kept.take(KEPT).collect::<Vec<_>>());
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
