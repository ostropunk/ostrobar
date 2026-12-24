//! Decides which notifications are popups now and which have to wait. Each stream shows at most four at a
//! time.

use crate::note::Note;

/// The most popups that a stream shows at a time.
const MAX_SHOWN_PER_STREAM: usize = 4;

/// A notification that is a popup, or waits to be one.
#[derive(Debug, Clone, PartialEq)]
struct QueuedPopup {
    id: i64,
    stream: String,
    is_critical: bool,
}

impl QueuedPopup {
    fn new(note: &Note, stream: String) -> Self {
        Self { id: note.id, stream, is_critical: note.is_critical() }
    }
}

#[derive(Debug, Default)]
pub struct PopupQueue {
    /// The popups that are shown, with the last one to appear first.
    shown: Vec<QueuedPopup>,
    /// Those that wait for space, with the first in line first.
    waiting: Vec<QueuedPopup>,
    /// Notifications that came back when a mode ended, but that there was no space for. They don't become
    /// popups, but count as "more" as long as the stream shows others.
    in_bell: Vec<QueuedPopup>,
}

impl PopupQueue {
    pub fn add(&mut self, note: &Note, stream: String) {
        let popup = QueuedPopup::new(note, stream);
        // If the app has changed a notification that is already shown, it is moved to the top.
        let was_shown = self.shown.iter().any(|other| other.id == popup.id);
        self.shown.retain(|other| other.id != popup.id);
        self.waiting.retain(|other| other.id != popup.id);
        self.in_bell.retain(|other| other.id != popup.id);
        if !was_shown && self.shown_in_stream(&popup.stream).count() >= MAX_SHOWN_PER_STREAM {
            if !popup.is_critical {
                return self.waiting.push(popup);
            }
            // A critical notification doesn't wait. The oldest one that isn't critical has to wait instead.
            let replaced_index =
                self.shown.iter().rposition(|other| other.stream == popup.stream && !other.is_critical);
            if let Some(replaced_index) = replaced_index {
                self.waiting.insert(0, self.shown.remove(replaced_index));
            }
        }
        self.shown.insert(0, popup);
    }

    /// Leaves a notification only in the bell's list.
    pub fn keep_in_bell(&mut self, note: &Note, stream: String) {
        self.in_bell.push(QueuedPopup::new(note, stream));
    }

    /// Removes a notification. Returns whether it was shown.
    pub fn remove(&mut self, id: i64) -> bool {
        self.waiting.retain(|popup| popup.id != id);
        self.in_bell.retain(|popup| popup.id != id);
        let Some(index) = self.shown.iter().position(|popup| popup.id == id) else { return false };
        let removed_popup = self.shown.remove(index);
        if self.shown_in_stream(&removed_popup.stream).count() < MAX_SHOWN_PER_STREAM
            && let Some(next_index) =
                self.waiting.iter().position(|popup| popup.stream == removed_popup.stream)
        {
            self.shown.insert(0, self.waiting.remove(next_index));
        }
        if self.shown_in_stream(&removed_popup.stream).next().is_none() {
            self.in_bell.retain(|popup| popup.stream != removed_popup.stream);
        }
        true
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    fn shown_in_stream<'a>(&'a self, stream: &'a str) -> impl Iterator<Item = &'a QueuedPopup> {
        self.shown.iter().filter(move |popup| popup.stream == stream)
    }

    pub fn shown_ids<'a>(&'a self, stream: &'a str) -> impl Iterator<Item = i64> + 'a {
        self.shown_in_stream(stream).map(|popup| popup.id)
    }

    pub fn is_shown(&self, id: i64) -> bool {
        self.shown.iter().any(|popup| popup.id == id)
    }

    /// Returns how many more popups the stream has space for.
    pub fn free_places(&self, stream: &str) -> usize {
        MAX_SHOWN_PER_STREAM.saturating_sub(self.shown_in_stream(stream).count())
    }

    /// Returns how many notifications the stream has besides those it shows.
    pub fn hidden_count(&self, stream: &str) -> usize {
        self.waiting.iter().chain(&self.in_bell).filter(|popup| popup.stream == stream).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::note::Urgency;

    #[test]
    fn four_are_shown_at_a_time() {
        let mut popup_queue = PopupQueue::default();
        let new_note = |id, urgency| Note { id, urgency, ..Note::default() };
        let shown_and_hidden = |popup_queue: &PopupQueue, stream: &str| {
            (popup_queue.shown_ids(stream).collect::<Vec<_>>(), popup_queue.hidden_count(stream))
        };
        (1..=6).for_each(|id| popup_queue.add(&new_note(id, Urgency::Normal), "a".into()));
        popup_queue.add(&new_note(7, Urgency::Normal), "b".into());
        assert_eq!(
            (shown_and_hidden(&popup_queue, "a"), shown_and_hidden(&popup_queue, "b")),
            ((vec![4, 3, 2, 1], 2), (vec![7], 0))
        );
        popup_queue.add(&new_note(8, Urgency::Critical), "a".into());
        assert_eq!(shown_and_hidden(&popup_queue, "a"), (vec![8, 4, 3, 2], 3));
        assert!(popup_queue.remove(3) && !popup_queue.remove(3) && !popup_queue.remove(6));
        assert_eq!(shown_and_hidden(&popup_queue, "a"), (vec![1, 8, 4, 2], 1));
        popup_queue.add(&new_note(2, Urgency::Normal), "a".into());
        assert_eq!(shown_and_hidden(&popup_queue, "a"), (vec![2, 1, 8, 4], 1));
    }

    #[test]
    fn notes_kept_in_the_bell_count_while_others_show() {
        let mut popup_queue = PopupQueue::default();
        let new_note = |id| Note { id, ..Note::default() };
        (1..=2).for_each(|id| popup_queue.add(&new_note(id), "a".into()));
        (3..=5).for_each(|id| popup_queue.keep_in_bell(&new_note(id), "a".into()));
        assert_eq!((popup_queue.hidden_count("a"), popup_queue.hidden_count("b")), (3, 0));
        assert!(!popup_queue.remove(4) && popup_queue.remove(1));
        assert_eq!(
            (popup_queue.shown_ids("a").collect::<Vec<_>>(), popup_queue.hidden_count("a")),
            (vec![2], 2)
        );
        popup_queue.remove(2);
        assert_eq!((popup_queue.shown_ids("a").count(), popup_queue.hidden_count("a")), (0, 0));
    }
}
