//! Stops searched for by name, as it's typed.

use crate::board::Stop;

/// What's typed is looked for from this many letters on, once nothing more has been typed for a moment.
const SHORTEST: usize = 2;
const LONGEST: usize = 100;
const PAUSE: i64 = 350;

#[derive(Debug, Default, PartialEq)]
pub enum Found {
    /// Too little is typed.
    #[default]
    Nothing,
    Coming,
    Stops(Vec<Stop>),
    Away,
}

#[derive(Debug, Default)]
pub struct Search {
    typed: String,
    /// When to ask.
    pub due: Option<i64>,
    /// Which one it's at: an answer to an earlier one is passed by.
    number: u64,
    /// How many times it's been cleared: its field is another one then, with nothing in it.
    pub round: u64,
    pub found: Found,
}

impl Search {
    pub fn typed(&mut self, text: &str, now: i64) {
        let text: String = text.trim().chars().take(LONGEST).collect();
        if text == self.typed {
            return;
        }
        self.typed = text;
        self.number += 1;
        let enough = self.typed.chars().count() >= SHORTEST;
        self.due = enough.then_some(now + PAUSE);
        self.found = if enough { Found::Coming } else { Found::Nothing };
    }

    /// What to ask for, when it's time: the number its answer has to have, and the name.
    pub fn start(&mut self, now: i64) -> Option<(u64, String)> {
        self.due.take_if(|due| *due <= now)?;
        Some((self.number, self.typed.clone()))
    }

    pub fn came(&mut self, number: u64, stops: Option<Vec<Stop>>) {
        if number == self.number {
            self.found = stops.map_or(Found::Away, Found::Stops);
        }
    }

    pub fn clear(&mut self) {
        let (number, round) = (self.number + 1, self.round + 1);
        *self = Self { number, round, ..Self::default() };
    }

    /// The first from there on that fits.
    pub fn stop(&self, i: usize, fits: impl Fn(&Stop) -> bool) -> Option<&Stop> {
        let Found::Stops(stops) = &self.found else { return None };
        stops.iter().skip(i).find(|stop| fits(stop))
    }

    pub fn is_empty(&self) -> bool {
        self.typed.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_asks_once_after_the_last_letter_and_takes_only_its_answer() {
        let mut search = Search::default();
        search.typed("s", 0);
        assert_eq!((search.due, &search.found), (None, &Found::Nothing));
        search.typed("sl", 0);
        search.typed("slu", 100);
        assert_eq!(search.start(400), None);
        assert_eq!(search.start(450), Some((3, "slu".into())));
        assert_eq!(search.start(900), None);
        search.typed("slus ", 1000);
        search.came(3, Some(vec![Stop::default()]));
        assert_eq!(search.found, Found::Coming);
        search.came(4, Some(vec![Stop::default()]));
        assert!(search.stop(0, |_| true).is_some());
        search.typed("slus", 2000);
        assert!(search.stop(0, |_| true).is_some(), "a space isn't another name");
    }
}
