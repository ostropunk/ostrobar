//! The board there is, and when to ask for a new one. Each fetch is a call to the provider, so only when it's needed:
//! the minutes that are left are counted here.

use crate::{
    board::{Board, Departure},
    source::Rates,
};
use ostrobar_pill::{Settings, number, steady};

const SECOND: i64 = 1000;
const MINUTE: i64 = 60 * SECOND;
/// A departure stays on the board this long after it has left, and can be made with this much less than the walk.
pub const GRACE: i64 = MINUTE / 2;

/// The settings about it, in milliseconds.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    low: i64,
    old: i64,
    pub open: i64,
    pub line: i64,
}

impl Limits {
    pub fn new(settings: &Settings) -> Self {
        Self {
            low: number(settings, "boardLow", 5..=120) * MINUTE,
            old: number(settings, "boardOld", 5..=240) * MINUTE,
            open: number(settings, "openAfter", 30..=3600) * SECOND,
            line: number(settings, "lineAfter", 30..=3600) * SECOND,
        }
    }
}

/// Who needs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Need {
    Nobody,
    /// The pill is seen.
    Seen,
    /// A reminder waits: it has to know of delays.
    Reminder,
}

#[derive(Debug, Default)]
pub struct Timetable {
    pub board: Option<Board>,
    /// When it came.
    pub at: i64,
    /// The last time it was asked for, nothing came of it.
    pub failed: bool,
    /// When it was asked for last, answered or not.
    tried: i64,
    runs: bool,
}

impl Timetable {
    pub fn departures(&self) -> &[Departure] {
        self.board.as_ref().map_or(&[], |board| &board.departures)
    }

    fn last(&self) -> i64 {
        let all = self.departures().iter().filter(|departure| !departure.gone);
        all.map(|departure| departure.expected).max().unwrap_or(0)
    }

    /// When to ask next.
    pub fn due(&self, need: Need, limits: Limits, rates: Rates, now: i64) -> Option<i64> {
        let (near, far) = (rates.near * SECOND, rates.far * SECOND);
        let wanted = match need {
            _ if self.runs => return None,
            Need::Nobody => return None,
            _ if self.board.is_none() => 0,
            Need::Reminder => self.at + near,
            Need::Seen => {
                let span = (self.last() - self.at).max(0);
                // (one that's short when it comes isn't asked for again at once)
                let low = (self.last() - limits.low.min(span / 2)).max(self.at + far);
                low.min(self.at + limits.old)
            }
        };
        let due =
            wanted.max(if self.tried == 0 { 0 } else { self.tried + if self.failed { far } else { near } });
        // (the clock was set back)
        Some(if self.tried > now { now } else { due })
    }

    pub fn is_older(&self, age: i64, now: i64) -> bool {
        self.board.is_none() || now - self.at > age || self.at > now
    }

    /// It can't be relied on: a newer one couldn't be had.
    pub fn is_stale(&self, limits: Limits, now: i64) -> bool {
        self.board.is_some() && (self.failed || now - self.at > limits.old + MINUTE)
    }

    /// It's asked for now; false: it's on its way already.
    pub fn ask(&mut self, now: i64) -> bool {
        self.tried = now;
        !std::mem::replace(&mut self.runs, true)
    }

    /// None: nothing came of it. What there was stays. `open`: on a card, so nothing there changes places.
    pub fn came(&mut self, board: Option<Board>, open: bool, now: i64) {
        self.runs = false;
        self.failed = board.is_none();
        let Some(mut board) = board else { return };
        if let Some(before) = self.board.take().filter(|_| open) {
            board.departures =
                steady(before.departures, board.departures, Departure::key, |one| one.gone = true);
        }
        (self.board, self.at) = (Some(board), now);
    }

    /// No card shows it any more: those that are gone go, and it's in order of time again.
    pub fn closed(&mut self) {
        if let Some(board) = &mut self.board {
            board.departures.retain(|departure| !departure.gone);
            board.departures.sort_by_key(|departure| departure.expected);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_797_508_800_000;
    const RATES: Rates = Rates { open: 30, near: 60, far: 180 };
    const LIMITS: Limits = Limits { low: 30 * MINUTE, old: 60 * MINUTE, open: 0, line: 0 };

    /// One that covers so many minutes.
    fn came(minutes: i64) -> Timetable {
        let mut table = Timetable::default();
        assert!(table.ask(NOW));
        let last = Departure { expected: NOW + minutes * MINUTE, ..Departure::default() };
        table.came(Some(Board { departures: vec![last], ..Board::default() }), false, NOW);
        table
    }

    fn due(table: &Timetable, need: Need) -> Option<i64> {
        table.due(need, LIMITS, RATES, NOW).map(|due| (due - NOW) / MINUTE)
    }

    #[test]
    fn its_asked_for_when_it_runs_low_or_gets_old() {
        assert_eq!(
            Timetable::default().due(Need::Seen, LIMITS, RATES, NOW),
            Some(0),
            "at once the first time"
        );
        assert_eq!(due(&came(20), Need::Seen), Some(10), "half of it left");
        assert_eq!(due(&came(80), Need::Seen), Some(50), "half an hour of it left");
        assert_eq!(due(&came(300), Need::Seen), Some(60), "an hour old");
        assert_eq!(due(&came(2), Need::Seen), Some(3), "a short one, at the far rate");
        assert_eq!(due(&came(80), Need::Reminder), Some(1));
        assert_eq!(due(&came(80), Need::Nobody), None);
    }

    #[test]
    fn on_an_open_card_nothing_changes_places() {
        let one = |to: &str, minutes: i64| Departure {
            destination: to.into(),
            expected: NOW + minutes * MINUTE,
            ..Departure::default()
        };
        let mut table = Timetable::default();
        let board =
            |departures: &[Departure]| Some(Board { departures: departures.into(), ..Board::default() });
        table.came(board(&[one("a", 1), one("b", 5), one("c", 6)]), true, NOW);
        table.came(board(&[one("d", 3), one("c", 6), one("b", 9)]), true, NOW);
        let said = |table: &Timetable| -> Vec<_> {
            table.departures().iter().map(|one| (one.destination.clone(), one.has_left(NOW))).collect()
        };
        let all =
            |all: &[(&str, bool)]| all.iter().map(|(to, left)| ((*to).to_owned(), *left)).collect::<Vec<_>>();
        assert_eq!(said(&table), all(&[("a", true), ("b", false), ("c", false), ("d", false)]));
        assert_eq!(table.last(), NOW + 9 * MINUTE);
        table.closed();
        assert_eq!(said(&table), all(&[("d", false), ("c", false), ("b", false)]));
    }

    #[test]
    fn without_an_answer_it_waits_and_keeps_what_there_was() {
        let mut table = came(80);
        assert!(table.ask(NOW) && !table.ask(NOW));
        assert_eq!(due(&table, Need::Reminder), None, "one at a time");
        table.came(None, false, NOW);
        assert_eq!(due(&table, Need::Reminder), Some(3));
        assert!(table.is_stale(LIMITS, NOW) && table.board.is_some());
        assert!(!came(80).is_stale(LIMITS, NOW + 60 * MINUTE));
        assert!(came(80).is_stale(LIMITS, NOW + 62 * MINUTE));
        assert!(
            !came(80).is_older(2 * MINUTE, NOW + MINUTE) && came(80).is_older(2 * MINUTE, NOW + 3 * MINUTE)
        );
    }
}
