//! Which notifications pop up now, and which wait: at most four of a stream.

use crate::note::Note;

/// So many of a stream show.
const SHOWN: usize = 4;

/// One that pops up: its number, its stream and whether it's critical.
#[derive(Debug, Clone, PartialEq)]
struct One {
    id: i64,
    stream: String,
    critical: bool,
}

#[derive(Debug, Default)]
pub struct Popping {
    /// The newest first.
    shown: Vec<One>,
    /// The oldest first.
    waiting: Vec<One>,
}

impl Popping {
    pub fn add(&mut self, note: &Note, stream: String) {
        let one = One { id: note.id, stream, critical: note.is_critical() };
        // (changed: on top again)
        let had = self.shown.iter().any(|o| o.id == one.id);
        self.shown.retain(|o| o.id != one.id);
        self.waiting.retain(|o| o.id != one.id);
        if !had && self.of(&one.stream).count() >= SHOWN {
            if !one.critical {
                return self.waiting.push(one);
            }
            // one that's critical doesn't wait: the oldest that isn't does
            let out = self.shown.iter().rposition(|o| o.stream == one.stream && !o.critical);
            if let Some(out) = out {
                self.waiting.insert(0, self.shown.remove(out));
            }
        }
        self.shown.insert(0, one);
    }

    /// True if it was shown.
    pub fn remove(&mut self, id: i64) -> bool {
        self.waiting.retain(|o| o.id != id);
        let Some(at) = self.shown.iter().position(|o| o.id == id) else { return false };
        let gone = self.shown.remove(at);
        if self.of(&gone.stream).count() < SHOWN
            && let Some(next) = self.waiting.iter().position(|o| o.stream == gone.stream)
        {
            self.shown.insert(0, self.waiting.remove(next));
        }
        true
    }

    pub fn clear(&mut self) {
        (self.shown, self.waiting) = Default::default();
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

    /// How many more of a stream there's room for.
    pub fn room(&self, stream: &str) -> usize {
        SHOWN.saturating_sub(self.of(stream).count())
    }

    pub fn waiting(&self, stream: &str) -> usize {
        self.waiting.iter().filter(|o| o.stream == stream).count()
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
        let at = |all: &Popping, stream: &str| (all.shown(stream).collect::<Vec<_>>(), all.waiting(stream));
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
}
