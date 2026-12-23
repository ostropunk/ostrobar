//! Decides which notifications are popups now and which have to wait. Each stream shows at most four at a
//! time.

use crate::note::Note;

/// The most popups that a stream shows at a time.
const SHOWN: usize = 4;

/// A notification that is a popup, or waits to be one.
#[derive(Debug, Clone, PartialEq)]
struct One {
    id: i64,
    stream: String,
    critical: bool,
}

impl One {
    fn of(note: &Note, stream: String) -> Self {
        Self { id: note.id, stream, critical: note.is_critical() }
    }
}

#[derive(Debug, Default)]
pub struct Popping {
    /// The popups that are shown, with the last one to appear first.
    shown: Vec<One>,
    /// Those that wait for space, with the first in line first.
    waiting: Vec<One>,
    /// Notifications that came back when a mode ended, but that there was no space for. They don't become
    /// popups, but count as "more" as long as the stream shows others.
    in_bell: Vec<One>,
}

impl Popping {
    pub fn add(&mut self, note: &Note, stream: String) {
        let one = One::of(note, stream);
        // If the app has changed a notification that is already shown, it is moved to the top.
        let had = self.shown.iter().any(|o| o.id == one.id);
        self.shown.retain(|o| o.id != one.id);
        self.waiting.retain(|o| o.id != one.id);
        self.in_bell.retain(|o| o.id != one.id);
        if !had && self.of(&one.stream).count() >= SHOWN {
            if !one.critical {
                return self.waiting.push(one);
            }
            // A critical notification doesn't wait. The oldest one that isn't critical has to wait instead.
            let out = self.shown.iter().rposition(|o| o.stream == one.stream && !o.critical);
            if let Some(out) = out {
                self.waiting.insert(0, self.shown.remove(out));
            }
        }
        self.shown.insert(0, one);
    }

    /// Leaves a notification only in the bell's list.
    pub fn leave(&mut self, note: &Note, stream: String) {
        self.in_bell.push(One::of(note, stream));
    }

    /// Removes a notification. Returns whether it was shown.
    pub fn remove(&mut self, id: i64) -> bool {
        self.waiting.retain(|o| o.id != id);
        self.in_bell.retain(|o| o.id != id);
        let Some(at) = self.shown.iter().position(|o| o.id == id) else { return false };
        let gone = self.shown.remove(at);
        if self.of(&gone.stream).count() < SHOWN
            && let Some(next) = self.waiting.iter().position(|o| o.stream == gone.stream)
        {
            self.shown.insert(0, self.waiting.remove(next));
        }
        if self.of(&gone.stream).next().is_none() {
            self.in_bell.retain(|o| o.stream != gone.stream);
        }
        true
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    fn of<'a>(&'a self, stream: &'a str) -> impl Iterator<Item = &'a One> {
        self.shown.iter().filter(move |o| o.stream == stream)
    }

    pub fn shown<'a>(&'a self, stream: &'a str) -> impl Iterator<Item = i64> + 'a {
        self.of(stream).map(|o| o.id)
    }

    pub fn is_shown(&self, id: i64) -> bool {
        self.shown.iter().any(|o| o.id == id)
    }

    /// Returns how many more popups the stream has space for.
    pub fn room(&self, stream: &str) -> usize {
        SHOWN.saturating_sub(self.of(stream).count())
    }

    /// Returns how many notifications the stream has besides those it shows.
    pub fn more(&self, stream: &str) -> usize {
        self.waiting.iter().chain(&self.in_bell).filter(|o| o.stream == stream).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::note::Urgency;

    #[test]
    fn four_at_a_time() {
        let mut all = Popping::default();
        let note = |id, urgency| Note { id, urgency, ..Note::default() };
        let at = |all: &Popping, stream: &str| (all.shown(stream).collect::<Vec<_>>(), all.more(stream));
        (1..=6).for_each(|id| all.add(&note(id, Urgency::Normal), "a".into()));
        all.add(&note(7, Urgency::Normal), "b".into());
        assert_eq!((at(&all, "a"), at(&all, "b")), ((vec![4, 3, 2, 1], 2), (vec![7], 0)));
        all.add(&note(8, Urgency::Critical), "a".into());
        assert_eq!(at(&all, "a"), (vec![8, 4, 3, 2], 3));
        assert!(all.remove(3) && !all.remove(3) && !all.remove(6));
        assert_eq!(at(&all, "a"), (vec![1, 8, 4, 2], 1));
        all.add(&note(2, Urgency::Normal), "a".into());
        assert_eq!(at(&all, "a"), (vec![2, 1, 8, 4], 1));
    }

    #[test]
    fn those_left_in_the_bell_count_while_others_show() {
        let mut all = Popping::default();
        let note = |id| Note { id, ..Note::default() };
        (1..=2).for_each(|id| all.add(&note(id), "a".into()));
        (3..=5).for_each(|id| all.leave(&note(id), "a".into()));
        assert_eq!((all.more("a"), all.more("b")), (3, 0));
        assert!(!all.remove(4) && all.remove(1));
        assert_eq!((all.shown("a").collect::<Vec<_>>(), all.more("a")), (vec![2], 2));
        all.remove(2);
        assert_eq!((all.shown("a").count(), all.more("a")), (0, 0));
    }
}
