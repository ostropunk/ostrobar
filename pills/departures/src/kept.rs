//! What the user has chosen in the card. It is saved, so it is still there after a restart.

use crate::{
    board::{Departure, Destination, Line, Mode, Stop},
    reminder::Reminders,
    source::Source,
    timetable::GRACE,
};
use ostrobar_pill::file;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value as Json, json};
use std::path::Path;

pub const LONGEST_WALK: i64 = 60;
/// How many of the latest destinations are kept.
const RECENT: usize = 5;

/// A stop, and the provider that it was found with. Its ids mean nothing to another provider.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Place {
    pub provider: String,
    pub id: String,
    pub trip_id: String,
    pub name: String,
}

impl Place {
    pub fn new(source: &dyn Source, stop: &Stop) -> Self {
        Self {
            provider: source.id().into(),
            id: stop.id.clone(),
            trip_id: stop.trip_id.clone(),
            name: stop.name.clone(),
        }
    }

    /// Reads the "stop" setting. Returns None if there is no stop or it belongs to another provider.
    pub fn read(setting: &Json, source: &dyn Source) -> Option<Self> {
        let mut place: Self = serde_json::from_value(setting.clone()).ok()?;
        if place.provider.is_empty() {
            place.provider = source.id().into();
        }
        if place.trip_id.is_empty() {
            place.trip_id.clone_from(&place.id);
        }
        Some(place).filter(|place| !place.id.is_empty() && place.provider == source.id())
    }

    pub fn setting(&self) -> Json {
        json!({ "provider": self.provider, "id": self.id, "tripId": self.trip_id, "name": self.name })
    }

    pub fn is(&self, other: &Self) -> bool {
        self.provider == other.provider && self.id == other.id
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Kept {
    pub stop: Option<Place>,
    /// The kind whose lines are all shown. `lines` is then empty.
    pub kind: Option<Mode>,
    /// The lines to show. If it is empty and there is no `kind`, all lines are shown.
    #[serde(alias = "line", deserialize_with = "one_or_many")]
    pub lines: Vec<String>,
    /// The direction to show, or 0 for both. It is only used when a single line is chosen, because each line
    /// has its own directions.
    pub direction: u32,
    /// The walk to the stop, in minutes.
    pub walk: i64,
    /// The latest destinations of trips, with the newest first.
    pub recent: Vec<Destination>,
    pub reminders: Reminders,
    /// The home stop and the walk that the settings had last time. When a setting changes, its new value
    /// replaces what was chosen in the card.
    home: Option<Place>,
    home_walk: Option<i64>,
}

impl Kept {
    pub fn read(file: &Path) -> Self {
        file::read(file)
    }

    /// Takes the home stop and the walk from the settings if they have changed since last time. Returns
    /// whether the board is now at another stop.
    pub fn take(&mut self, home: Option<Place>, walk: i64) -> bool {
        if self.home_walk != Some(walk) {
            (self.home_walk, self.walk) = (Some(walk), walk);
        }
        if home.is_none() || self.home == home {
            return false;
        }
        self.home.clone_from(&home);
        home.is_some_and(|home| self.go(home))
    }

    /// Goes to another stop and shows all its lines. Returns false if the board is already at that stop.
    pub fn go(&mut self, stop: Place) -> bool {
        if self.stop.as_ref().is_some_and(|there| there.is(&stop)) {
            return false;
        }
        // The new provider doesn't know the old provider's places.
        if self.stop.as_ref().is_some_and(|there| there.provider != stop.provider) {
            self.recent.clear();
        }
        self.stop = Some(stop);
        self.choose_all();
        true
    }

    pub fn went(&mut self, to: &Destination) {
        self.recent.retain(|recent| recent.goal != to.goal);
        self.recent.insert(0, to.clone());
        self.recent.truncate(RECENT);
    }

    pub fn choose_all(&mut self) {
        (self.kind, self.direction) = (None, 0);
        self.lines.clear();
    }

    /// Shows all lines of a kind. If that kind was already chosen, all lines are shown again.
    pub fn choose_kind(&mut self, kind: Mode) {
        let was = self.kind;
        self.choose_all();
        self.kind = (was != Some(kind)).then_some(kind);
    }

    /// Adds a line to the chosen ones, or removes it if it was chosen. The direction is only kept if a single
    /// line is left and it goes in that direction.
    pub fn choose_line(&mut self, line: &str, departures: &[Departure]) {
        self.kind = None;
        if self.lines.iter().any(|chosen| chosen == line) {
            self.lines.retain(|chosen| chosen != line);
        } else {
            self.lines.push(line.into());
            self.lines.sort_by_cached_key(|line| by_number(line));
        }
        let goes = self
            .line()
            .is_some_and(|line| directions(line, departures).iter().any(|(code, _)| *code == self.direction));
        if !goes {
            self.direction = 0;
        }
    }

    pub fn is_all(&self) -> bool {
        self.kind.is_none() && self.lines.is_empty()
    }

    /// Returns the chosen line, if there is exactly one.
    pub fn line(&self) -> Option<&str> {
        match self.lines.as_slice() {
            [line] => Some(line),
            _ => None,
        }
    }

    fn shows(&self, departure: &Departure) -> bool {
        let line = &departure.line;
        match self.kind {
            Some(kind) => line.mode == kind,
            None if self.lines.is_empty() => true,
            None => {
                self.lines.contains(&line.name)
                    && (self.direction == 0 || self.direction == departure.direction)
            }
        }
    }

    pub fn change_walk(&mut self, by: i64) {
        self.walk = (self.walk + by).clamp(0, LONGEST_WALK);
    }

    /// Returns the chosen departures that hadn't left at the time `since`.
    pub fn chosen<'a>(
        &'a self,
        departures: &'a [Departure],
        since: i64,
    ) -> impl Iterator<Item = &'a Departure> {
        departures.iter().filter(move |d| d.expected > since - GRACE && self.shows(d))
    }

    /// Whether the user can still catch the departure, with the walk to the stop.
    pub fn can_make(&self, departure: &Departure, now: i64) -> bool {
        !departure.cancelled && !departure.gone && departure.expected - now >= self.walk * 60_000 - GRACE
    }
}

/// Reads the chosen lines. Files from before 2026-12-22 have a single line as a text, which is empty if all
/// lines are shown.
fn one_or_many<'de, D: Deserializer<'de>>(given: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Given {
        One(String),
        Many(Vec<String>),
    }
    Ok(match Given::deserialize(given)? {
        Given::One(line) => Some(line).filter(|line| !line.is_empty()).into_iter().collect(),
        Given::Many(lines) => lines,
    })
}

/// Returns a sort key that puts lines in the order of their numbers.
fn by_number(line: &str) -> (u32, String) {
    let digits: String = line.chars().take_while(char::is_ascii_digit).collect();
    (digits.parse().unwrap_or_default(), line.into())
}

/// Returns the lines that leave from the stop, sorted by kind and then by number.
pub fn lines(departures: &[Departure]) -> Vec<&Line> {
    let mut all: Vec<&Line> = Vec::new();
    for departure in departures {
        if !all.iter().any(|line| line.name == departure.line.name) {
            all.push(&departure.line);
        }
    }
    all.sort_by_cached_key(|line| (line.mode, by_number(&line.name)));
    all
}

/// Returns the directions of a line from this stop, with the names that the line uses for them.
pub fn directions<'a>(line: &str, departures: &'a [Departure]) -> Vec<(u32, &'a str)> {
    let mut all: Vec<(u32, &str)> = Vec::new();
    for departure in departures.iter().filter(|departure| departure.line.name == line) {
        if !all.iter().any(|(code, _)| *code == departure.direction) {
            all.push((departure.direction, &departure.direction_name));
        }
    }
    all.sort_unstable();
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{board::Mode, source::named};

    fn departure(line: &str, mode: Mode, direction: u32) -> Departure {
        let line = Line { name: line.into(), mode, ..Line::default() };
        Departure {
            line,
            direction,
            direction_name: format!("to {direction}"),
            expected: 100_000,
            ..Departure::default()
        }
    }

    fn place(id: &str) -> Option<Place> {
        named("sl").and_then(|sl| Place::read(&json!({ "id": id, "name": id }), sl))
    }

    #[test]
    fn a_stop_that_was_picked_holds_until_the_setting_changes() {
        let mut kept = Kept::default();
        assert!(kept.take(place("1"), 5) && !kept.take(place("1"), 5));
        kept.lines = vec!["4".into()];
        assert!(place("2").is_some_and(|stop| kept.go(stop)) && kept.lines.is_empty());
        kept.change_walk(2);
        assert!(!kept.take(place("1"), 5) && kept.stop == place("2") && kept.walk == 7);
        assert!(!kept.take(None, 5), "another provider has no home stop");
        assert!(kept.take(place("3"), 4) && kept.walk == 4);
        kept.change_walk(-9);
        assert_eq!(kept.walk, 0);
    }

    #[test]
    fn a_setting_for_another_provider_is_left_alone() {
        let Some(swiss) = named("swiss") else { return };
        assert_eq!(Place::read(&json!({ "provider": "sl", "id": "9001" }), swiss), None);
        assert_eq!(Place::read(&json!(""), swiss), None);
        let stop = Place::read(&json!({ "id": "8503000" }), swiss).unwrap_or_default();
        assert_eq!((stop.provider.as_str(), stop.trip_id.as_str()), ("swiss", "8503000"));
    }

    #[test]
    fn lines_go_by_kind_and_number_and_each_has_its_directions() {
        use Mode::{Bus, Metro};
        let all = [("474", Bus, 1), ("4", Bus, 2), ("19", Metro, 2), ("19", Metro, 1), ("4", Bus, 1)];
        let all = all.map(|(line, mode, direction)| departure(line, mode, direction));
        let names: Vec<_> = lines(&all).iter().map(|line| line.name.as_str()).collect();
        assert_eq!(names, ["19", "4", "474"]);
        assert_eq!(directions("4", &all), [(1, "to 1"), (2, "to 2")]);
        let mut kept = Kept { direction: 2, ..Kept::default() };
        kept.choose_line("4", &all);
        assert_eq!((kept.direction, kept.chosen(&all, 0).count()), (2, 1));
        kept.choose_line("474", &all);
        assert_eq!((kept.direction, kept.chosen(&all, 0).count()), (0, 3), "both lines, both ways");
        kept.choose_line("19", &all);
        assert_eq!(kept.lines, ["4", "19", "474"]);
        kept.choose_kind(Metro);
        assert_eq!((kept.lines.len(), kept.chosen(&all, 0).count()), (0, 2));
        kept.choose_line("4", &all);
        assert_eq!((kept.kind, kept.line()), (None, Some("4")));
        kept.choose_line("4", &all);
        assert_eq!((kept.chosen(&all, 0).count(), kept.chosen(&all, 200_000).count()), (5, 0), "none: all");
        kept.choose_kind(Bus);
        kept.choose_kind(Bus);
        assert_eq!(kept.chosen(&all, 0).count(), 5);
    }

    #[test]
    fn the_one_line_that_was_kept_before_is_still_chosen() {
        let read = |kept| serde_json::from_value::<Kept>(kept).unwrap_or_default();
        let old = read(json!({ "line": "4", "direction": 1, "walk": 5, "filters": true }));
        assert_eq!((old.line(), old.direction, old.walk), (Some("4"), 1, 5));
        assert!(read(json!({ "line": "", "walk": 5 })).lines.is_empty());
        assert_eq!(read(json!(old)), old);
    }
}
