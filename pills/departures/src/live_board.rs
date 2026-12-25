//! The current board, and when to ask for a new one. Each fetch is a call to the provider, so it is only done
//! when needed. The minutes left are counted here, without asking.

use crate::{
    board::{Departure, DepartureBoard},
    provider::MinFetchIntervals,
};
use ostrobar_pill::{Settings, keep_order, number_setting};

const SECOND_MS: i64 = 1000;
const MINUTE_MS: i64 = 60 * SECOND_MS;
/// How long a departure stays on the board after it has left. A departure also counts as possible to catch if
/// up to this much of the walk is missing.
pub const GRACE_MS: i64 = MINUTE_MS / 2;

/// The settings for when to fetch the board, in milliseconds.
#[derive(Debug, Clone, Copy)]
pub struct FetchLimits {
    refill_margin_ms: i64,
    max_age_ms: i64,
    pub max_age_when_opened_ms: i64,
    pub max_age_for_lines_ms: i64,
}

impl FetchLimits {
    pub fn new(settings: &Settings) -> Self {
        Self {
            refill_margin_ms: number_setting(settings, "updateWhenMinutesLeft", 5..=120) * MINUTE_MS,
            max_age_ms: number_setting(settings, "updateWhenMinutesOld", 5..=240) * MINUTE_MS,
            max_age_when_opened_ms: number_setting(settings, "maxAgeSecondsOnOpen", 30..=3600) * SECOND_MS,
            max_age_for_lines_ms: number_setting(settings, "maxAgeSecondsOnLine", 30..=3600) * SECOND_MS,
        }
    }
}

/// Who needs the board to be up to date.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FetchNeed {
    Nobody,
    /// The pill is shown, and the user is at the computer.
    Visible,
    /// A reminder is waiting, so delays must be known.
    Reminder,
}

#[derive(Debug, Default)]
pub struct LiveBoard {
    pub board: Option<DepartureBoard>,
    /// When the board arrived.
    pub fetched_at: i64,
    /// The latest fetch failed.
    pub has_failed: bool,
    /// When the board was last asked for, whether an answer came or not.
    asked_at: i64,
    /// A new board is on its way.
    is_loading: bool,
}

impl LiveBoard {
    pub fn departures(&self) -> &[Departure] {
        self.board.as_ref().map_or(&[], |board| &board.departures)
    }

    fn last_departure_at(&self) -> i64 {
        let departures = self.departures().iter().filter(|departure| !departure.is_off_board);
        departures.map(|departure| departure.expected).max().unwrap_or(0)
    }

    /// Returns when to ask for the board next. Returns None if nobody needs it or if it is already on its
    /// way.
    pub fn next_fetch_at(
        &self,
        need: FetchNeed,
        limits: FetchLimits,
        intervals: MinFetchIntervals,
        now: i64,
    ) -> Option<i64> {
        let (short_wait_ms, long_wait_ms) =
            (intervals.short_seconds * SECOND_MS, intervals.long_seconds * SECOND_MS);
        let wanted_at = match need {
            _ if self.is_loading => return None,
            FetchNeed::Nobody => return None,
            _ if self.board.is_none() => 0,
            FetchNeed::Reminder => self.fetched_at + short_wait_ms,
            FetchNeed::Visible => {
                let covered_ms = (self.last_departure_at() - self.fetched_at).max(0);
                // A board that is short when it arrives isn't asked for again at once.
                let runs_low_at = (self.last_departure_at() - limits.refill_margin_ms.min(covered_ms / 2))
                    .max(self.fetched_at + long_wait_ms);
                runs_low_at.min(self.fetched_at + limits.max_age_ms)
            }
        };
        let due_at = wanted_at.max(if self.asked_at == 0 {
            0
        } else {
            self.asked_at + if self.has_failed { long_wait_ms } else { short_wait_ms }
        });
        // The computer's clock has been set back.
        Some(if self.asked_at > now { now } else { due_at })
    }

    pub fn is_older(&self, max_age_ms: i64, now: i64) -> bool {
        self.board.is_none() || now - self.fetched_at > max_age_ms || self.fetched_at > now
    }

    /// Whether the board can't be trusted, because the latest fetch failed or the board is too old.
    pub fn is_stale(&self, limits: FetchLimits, now: i64) -> bool {
        self.board.is_some() && (self.has_failed || now - self.fetched_at > limits.max_age_ms + MINUTE_MS)
    }

    /// Whether all the departures on the board have left. What leaves after them isn't known then, unless the board was
    /// already empty when it came.
    pub fn has_run_out(&self, now: i64) -> bool {
        self.last_departure_at() != 0 && self.departures().iter().all(|departure| departure.has_left(now))
    }

    /// Notes that the board is being asked for now. Returns false if it was already on its way.
    pub fn start_fetch(&mut self, now: i64) -> bool {
        self.asked_at = now;
        !std::mem::replace(&mut self.is_loading, true)
    }

    /// Takes in a new board. None means that the fetch failed, and then the old board stays. `is_open` says that
    /// a card shows the board, so the departures on it must keep their places.
    pub fn handle_board(&mut self, board: Option<DepartureBoard>, is_open: bool, now: i64) {
        self.is_loading = false;
        self.has_failed = board.is_none();
        let Some(mut board) = board else { return };
        if let Some(old_board) = self.board.take().filter(|_| is_open) {
            board.departures =
                keep_order(old_board.departures, board.departures, Departure::key, |departure| {
                    departure.is_off_board = true
                });
        }
        (self.board, self.fetched_at) = (Some(board), now);
    }

    /// Tidies the board when no card shows it any more. Departures that are gone are removed, and the rest
    /// are sorted by time again.
    pub fn tidy_after_close(&mut self) {
        if let Some(board) = &mut self.board {
            board.departures.retain(|departure| !departure.is_off_board);
            board.departures.sort_by_key(|departure| departure.expected);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW_MS: i64 = 1_797_508_800_000;
    const INTERVALS: MinFetchIntervals = MinFetchIntervals { short_seconds: 60, long_seconds: 180 };
    const LIMITS: FetchLimits = FetchLimits {
        refill_margin_ms: 30 * MINUTE_MS,
        max_age_ms: 60 * MINUTE_MS,
        max_age_when_opened_ms: 0,
        max_age_for_lines_ms: 0,
    };

    /// Returns a timetable whose board covers this many minutes.
    fn fetched_timetable(minutes: i64) -> LiveBoard {
        let mut timetable = LiveBoard::default();
        assert!(timetable.start_fetch(NOW_MS));
        let last_departure = Departure { expected: NOW_MS + minutes * MINUTE_MS, ..Departure::default() };
        timetable.handle_board(
            Some(DepartureBoard { departures: vec![last_departure], ..DepartureBoard::default() }),
            false,
            NOW_MS,
        );
        timetable
    }

    fn due_minutes(timetable: &LiveBoard, need: FetchNeed) -> Option<i64> {
        timetable.next_fetch_at(need, LIMITS, INTERVALS, NOW_MS).map(|due_at| (due_at - NOW_MS) / MINUTE_MS)
    }

    #[test]
    fn its_asked_for_when_it_runs_low_or_gets_old() {
        assert_eq!(
            LiveBoard::default().next_fetch_at(FetchNeed::Visible, LIMITS, INTERVALS, NOW_MS),
            Some(0),
            "at once the first time"
        );
        assert_eq!(due_minutes(&fetched_timetable(20), FetchNeed::Visible), Some(10), "half of it left");
        assert_eq!(
            due_minutes(&fetched_timetable(80), FetchNeed::Visible),
            Some(50),
            "half an hour of it left"
        );
        assert_eq!(due_minutes(&fetched_timetable(300), FetchNeed::Visible), Some(60), "an hour old");
        assert_eq!(
            due_minutes(&fetched_timetable(2), FetchNeed::Visible),
            Some(3),
            "it is long until the next one, so it is asked for seldom"
        );
        assert_eq!(due_minutes(&fetched_timetable(80), FetchNeed::Reminder), Some(1));
        assert_eq!(due_minutes(&fetched_timetable(80), FetchNeed::Nobody), None);
    }

    #[test]
    fn on_an_open_card_nothing_changes_places() {
        let departure = |destination: &str, minutes: i64| Departure {
            destination: destination.into(),
            expected: NOW_MS + minutes * MINUTE_MS,
            ..Departure::default()
        };
        let mut timetable = LiveBoard::default();
        let board_of = |departures: &[Departure]| {
            Some(DepartureBoard { departures: departures.into(), ..DepartureBoard::default() })
        };
        timetable.handle_board(
            board_of(&[departure("a", 1), departure("b", 5), departure("c", 6)]),
            true,
            NOW_MS,
        );
        timetable.handle_board(
            board_of(&[departure("d", 3), departure("c", 6), departure("b", 9)]),
            true,
            NOW_MS,
        );
        let shown_departures = |timetable: &LiveBoard| -> Vec<_> {
            timetable
                .departures()
                .iter()
                .map(|departure| (departure.destination.clone(), departure.has_left(NOW_MS)))
                .collect()
        };
        let expected_departures = |expected: &[(&str, bool)]| {
            expected
                .iter()
                .map(|(destination, has_left)| ((*destination).to_owned(), *has_left))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            shown_departures(&timetable),
            expected_departures(&[("a", true), ("b", false), ("c", false), ("d", false)])
        );
        assert_eq!(timetable.last_departure_at(), NOW_MS + 9 * MINUTE_MS);
        timetable.tidy_after_close();
        assert_eq!(
            shown_departures(&timetable),
            expected_departures(&[("d", false), ("c", false), ("b", false)])
        );
    }

    #[test]
    fn without_an_answer_it_waits_and_keeps_what_there_was() {
        let mut timetable = fetched_timetable(80);
        assert!(timetable.start_fetch(NOW_MS) && !timetable.start_fetch(NOW_MS));
        assert_eq!(due_minutes(&timetable, FetchNeed::Reminder), None, "one at a time");
        timetable.handle_board(None, false, NOW_MS);
        assert_eq!(due_minutes(&timetable, FetchNeed::Reminder), Some(3));
        assert!(timetable.is_stale(LIMITS, NOW_MS) && timetable.board.is_some());
        assert!(!fetched_timetable(80).is_stale(LIMITS, NOW_MS + 60 * MINUTE_MS));
        assert!(fetched_timetable(80).is_stale(LIMITS, NOW_MS + 62 * MINUTE_MS));
        assert!(
            !fetched_timetable(80).is_older(2 * MINUTE_MS, NOW_MS + MINUTE_MS)
                && fetched_timetable(80).is_older(2 * MINUTE_MS, NOW_MS + 3 * MINUTE_MS)
        );
    }
}
