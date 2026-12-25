//! Searches for stops by name while the user types.

use crate::board::Stop;

/// How many letters are needed before the search starts.
const MIN_CHARACTERS: usize = 2;
/// The most letters that are searched for.
const MAX_CHARACTERS: usize = 100;
/// How long after the last letter the search starts, in milliseconds.
const SEARCH_DELAY_MS: i64 = 350;

#[derive(Debug, Default, PartialEq)]
pub enum SearchState {
    /// Not enough has been typed.
    #[default]
    TooShort,
    Searching,
    Found(Vec<Stop>),
    Failed,
}

#[derive(Debug, Default)]
pub struct StopSearch {
    typed_text: String,
    /// When to ask the provider.
    pub due_at: Option<i64>,
    /// The number of the current search. Answers to earlier ones are ignored.
    search_number: u64,
    /// How many times the search has been cleared. It is part of the field's id, so each time gives the card
    /// a new, empty field.
    pub clear_count: u64,
    pub state: SearchState,
}

impl StopSearch {
    pub fn update_text(&mut self, text: &str, now: i64) {
        let text: String = text.trim().chars().take(MAX_CHARACTERS).collect();
        if text == self.typed_text {
            return;
        }
        self.typed_text = text;
        self.search_number += 1;
        let is_long_enough = self.typed_text.chars().count() >= MIN_CHARACTERS;
        self.due_at = is_long_enough.then_some(now + SEARCH_DELAY_MS);
        self.state = if is_long_enough { SearchState::Searching } else { SearchState::TooShort };
    }

    /// Returns what to ask for if it is time: the number that the answer must have, and the name.
    pub fn take_due_search(&mut self, now: i64) -> Option<(u64, String)> {
        self.due_at.take_if(|due_at| *due_at <= now)?;
        Some((self.search_number, self.typed_text.clone()))
    }

    pub fn handle_result(&mut self, search_number: u64, stops: Option<Vec<Stop>>) {
        if search_number == self.search_number {
            self.state = stops.map_or(SearchState::Failed, SearchState::Found);
        }
    }

    pub fn clear(&mut self) {
        let (search_number, clear_count) = (self.search_number + 1, self.clear_count + 1);
        *self = Self { search_number, clear_count, ..Self::default() };
    }

    /// Returns the first stop that fits, starting from number `first_index`.
    pub fn find_stop(&self, first_index: usize, is_match: impl Fn(&Stop) -> bool) -> Option<&Stop> {
        let SearchState::Found(stops) = &self.state else { return None };
        stops.iter().skip(first_index).find(|stop| is_match(stop))
    }

    pub fn is_empty(&self) -> bool {
        self.typed_text.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_asks_once_after_the_last_letter_and_takes_only_its_answer() {
        let mut search = StopSearch::default();
        search.update_text("s", 0);
        assert_eq!((search.due_at, &search.state), (None, &SearchState::TooShort));
        search.update_text("sl", 0);
        search.update_text("slu", 100);
        assert_eq!(search.take_due_search(400), None);
        assert_eq!(search.take_due_search(450), Some((3, "slu".into())));
        assert_eq!(search.take_due_search(900), None);
        search.update_text("slus ", 1000);
        search.handle_result(3, Some(vec![Stop::default()]));
        assert_eq!(search.state, SearchState::Searching);
        search.handle_result(4, Some(vec![Stop::default()]));
        assert!(search.find_stop(0, |_| true).is_some());
        search.update_text("slus", 2000);
        assert!(search.find_stop(0, |_| true).is_some(), "a space isn't another name");
    }
}
