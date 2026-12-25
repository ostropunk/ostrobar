//! What the user has chosen in the card. It is saved, so it is still there after a restart.

use crate::{
    board::{Departure, Destination, Line, Stop, TransportMode},
    live_board::GRACE_MS,
    provider::DepartureProvider,
    reminder::Reminders,
};
use ostrobar_pill::file;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value as Json, json};
use std::path::Path;

pub const MAX_WALK_MINUTES: i64 = 60;
/// How many of the latest destinations are kept.
const MAX_RECENT_DESTINATIONS: usize = 5;

/// A stop, and the provider that it was found with. Its ids mean nothing to another provider.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SavedStop {
    pub provider: String,
    pub id: String,
    pub planner_id: String,
    pub name: String,
}

impl SavedStop {
    pub fn new(provider: DepartureProvider, stop: &Stop) -> Self {
        Self {
            provider: provider.id().into(),
            id: stop.id.clone(),
            planner_id: stop.planner_id.clone(),
            name: stop.name.clone(),
        }
    }

    /// Reads the "stop" setting. Returns None if there is no stop or it belongs to another provider.
    pub fn from_setting(setting: &Json, provider: DepartureProvider) -> Option<Self> {
        let mut saved_stop: Self = serde_json::from_value(setting.clone()).ok()?;
        if saved_stop.provider.is_empty() {
            saved_stop.provider = provider.id().into();
        }
        if saved_stop.planner_id.is_empty() {
            saved_stop.planner_id.clone_from(&saved_stop.id);
        }
        Some(saved_stop)
            .filter(|saved_stop| !saved_stop.id.is_empty() && saved_stop.provider == provider.id())
    }

    pub fn to_setting(&self) -> Json {
        json!({ "provider": self.provider, "id": self.id, "plannerId": self.planner_id, "name": self.name })
    }

    pub fn is_same_stop(&self, other: &Self) -> bool {
        self.provider == other.provider && self.id == other.id
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SavedChoices {
    pub stop: Option<SavedStop>,
    /// The kind whose lines are all shown. `lines` is then empty.
    pub mode: Option<TransportMode>,
    /// The lines to show. If it is empty and there is no `mode`, all lines are shown.
    #[serde(alias = "line", deserialize_with = "one_or_many")]
    pub lines: Vec<String>,
    /// The direction to show, or 0 for both. It is only used when a single line is chosen, because each line
    /// has its own directions.
    pub direction: u32,
    /// The walk to the stop, in minutes.
    pub walk_minutes: i64,
    /// The latest destinations of trips, with the newest first.
    pub recent: Vec<Destination>,
    pub reminders: Reminders,
    /// The home stop and the walk that the settings had last time. When a setting changes, its new value
    /// replaces what was chosen in the card.
    home: Option<SavedStop>,
    home_walk_minutes: Option<i64>,
}

impl SavedChoices {
    pub fn read(file: &Path) -> Self {
        file::read(file)
    }

    /// Takes the home stop and the walk from the settings if they have changed since last time. Returns
    /// whether the board is now at another stop.
    pub fn apply_settings(&mut self, home_stop: Option<SavedStop>, walk_minutes: i64) -> bool {
        if self.home_walk_minutes != Some(walk_minutes) {
            (self.home_walk_minutes, self.walk_minutes) = (Some(walk_minutes), walk_minutes);
        }
        if home_stop.is_none() || self.home == home_stop {
            return false;
        }
        self.home.clone_from(&home_stop);
        home_stop.is_some_and(|home_stop| self.go_to_stop(home_stop))
    }

    /// Goes to another stop and shows all its lines. Returns false if the board is already at that stop.
    pub fn go_to_stop(&mut self, stop: SavedStop) -> bool {
        if self.stop.as_ref().is_some_and(|current_stop| current_stop.is_same_stop(&stop)) {
            return false;
        }
        // The new provider doesn't know the old provider's places.
        if self.stop.as_ref().is_some_and(|current_stop| current_stop.provider != stop.provider) {
            self.recent.clear();
        }
        self.stop = Some(stop);
        self.choose_all_lines();
        true
    }

    pub fn add_recent(&mut self, destination: &Destination) {
        self.recent.retain(|recent| recent.goal != destination.goal);
        self.recent.insert(0, destination.clone());
        self.recent.truncate(MAX_RECENT_DESTINATIONS);
    }

    pub fn choose_all_lines(&mut self) {
        (self.mode, self.direction) = (None, 0);
        self.lines.clear();
    }

    /// Shows all lines of a kind. If that kind was already chosen, all lines are shown again.
    pub fn toggle_mode(&mut self, mode: TransportMode) {
        let previous_mode = self.mode;
        self.choose_all_lines();
        self.mode = (previous_mode != Some(mode)).then_some(mode);
    }

    /// Adds a line to the chosen ones, or removes it if it was chosen. The direction is only kept if a single
    /// line is left and it goes in that direction.
    pub fn toggle_line(&mut self, line: &str, departures: &[Departure]) {
        self.mode = None;
        if self.lines.iter().any(|chosen| chosen == line) {
            self.lines.retain(|chosen| chosen != line);
        } else {
            self.lines.push(line.into());
            self.lines.sort_by_cached_key(|line| number_sort_key(line));
        }
        let has_direction = self.only_chosen_line().is_some_and(|line| {
            directions_of_line(line, departures).iter().any(|(number, _)| *number == self.direction)
        });
        if !has_direction {
            self.direction = 0;
        }
    }

    pub fn has_all_lines(&self) -> bool {
        self.mode.is_none() && self.lines.is_empty()
    }

    /// Returns the chosen line, if there is exactly one.
    pub fn only_chosen_line(&self) -> Option<&str> {
        match self.lines.as_slice() {
            [line] => Some(line),
            _ => None,
        }
    }

    fn is_chosen(&self, departure: &Departure) -> bool {
        let line = &departure.line;
        match self.mode {
            Some(mode) => line.mode == mode,
            None if self.lines.is_empty() => true,
            None => {
                self.lines.contains(&line.name)
                    && (self.direction == 0 || self.direction == departure.direction)
            }
        }
    }

    pub fn change_walk_by(&mut self, minutes: i64) {
        self.walk_minutes = (self.walk_minutes + minutes).clamp(0, MAX_WALK_MINUTES);
    }

    /// Returns the chosen departures that hadn't left at the time `since`.
    pub fn chosen_departures<'a>(
        &'a self,
        departures: &'a [Departure],
        since: i64,
    ) -> impl Iterator<Item = &'a Departure> {
        departures
            .iter()
            .filter(move |departure| departure.expected > since - GRACE_MS && self.is_chosen(departure))
    }

    /// Whether the user can still catch the departure, with the walk to the stop.
    pub fn can_catch(&self, departure: &Departure, now: i64) -> bool {
        !departure.cancelled
            && !departure.is_off_board
            && departure.expected - now >= self.walk_minutes * 60_000 - GRACE_MS
    }
}

/// Reads the chosen lines. Files from before 2026-12-22 have a single line as a text, which is empty if all
/// lines are shown.
fn one_or_many<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum LineOrLines {
        One(String),
        Many(Vec<String>),
    }
    Ok(match LineOrLines::deserialize(deserializer)? {
        LineOrLines::One(line) => Some(line).filter(|line| !line.is_empty()).into_iter().collect(),
        LineOrLines::Many(lines) => lines,
    })
}

/// Returns a sort key that puts lines in the order of their numbers.
fn number_sort_key(line: &str) -> (u32, String) {
    let digits: String = line.chars().take_while(char::is_ascii_digit).collect();
    (digits.parse().unwrap_or_default(), line.into())
}

/// Returns the lines that leave from the stop, sorted by kind and then by number.
pub fn unique_lines(departures: &[Departure]) -> Vec<&Line> {
    let mut lines: Vec<&Line> = Vec::new();
    for departure in departures {
        if !lines.iter().any(|line| line.name == departure.line.name) {
            lines.push(&departure.line);
        }
    }
    lines.sort_by_cached_key(|line| (line.mode, number_sort_key(&line.name)));
    lines
}

/// Returns the directions of a line from this stop, with the names that the line uses for them.
pub fn directions_of_line<'a>(line: &str, departures: &'a [Departure]) -> Vec<(u32, &'a str)> {
    let mut directions: Vec<(u32, &str)> = Vec::new();
    for departure in departures.iter().filter(|departure| departure.line.name == line) {
        if !directions.iter().any(|(number, _)| *number == departure.direction) {
            directions.push((departure.direction, &departure.direction_name));
        }
    }
    directions.sort_unstable();
    directions
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{board::TransportMode, provider::DepartureProvider};

    fn departure(line: &str, mode: TransportMode, direction: u32) -> Departure {
        let line = Line { name: line.into(), mode, ..Line::default() };
        Departure {
            line,
            direction,
            direction_name: format!("to {direction}"),
            expected: 100_000,
            ..Departure::default()
        }
    }

    fn saved_stop(id: &str) -> Option<SavedStop> {
        SavedStop::from_setting(&json!({ "id": id, "name": id }), DepartureProvider::from_id("sl"))
    }

    #[test]
    fn a_stop_that_was_picked_holds_until_the_setting_changes() {
        let mut choices = SavedChoices::default();
        assert!(choices.apply_settings(saved_stop("1"), 5) && !choices.apply_settings(saved_stop("1"), 5));
        choices.lines = vec!["4".into()];
        assert!(saved_stop("2").is_some_and(|stop| choices.go_to_stop(stop)) && choices.lines.is_empty());
        choices.change_walk_by(2);
        assert!(
            !choices.apply_settings(saved_stop("1"), 5)
                && choices.stop == saved_stop("2")
                && choices.walk_minutes == 7
        );
        assert!(!choices.apply_settings(None, 5), "another provider has no home stop");
        assert!(choices.apply_settings(saved_stop("3"), 4) && choices.walk_minutes == 4);
        choices.change_walk_by(-9);
        assert_eq!(choices.walk_minutes, 0);
    }

    #[test]
    fn a_setting_for_another_provider_is_left_alone() {
        let swiss = DepartureProvider::from_id("swiss");
        assert_eq!(SavedStop::from_setting(&json!({ "provider": "sl", "id": "9001" }), swiss), None);
        assert_eq!(SavedStop::from_setting(&json!(""), swiss), None);
        let stop = SavedStop::from_setting(&json!({ "id": "8503000" }), swiss).unwrap_or_default();
        assert_eq!((stop.provider.as_str(), stop.planner_id.as_str()), ("swiss", "8503000"));
    }

    #[test]
    fn lines_go_by_kind_and_number_and_each_has_its_directions() {
        use TransportMode::{Bus, Metro};
        let rows = [("474", Bus, 1), ("4", Bus, 2), ("19", Metro, 2), ("19", Metro, 1), ("4", Bus, 1)];
        let departures = rows.map(|(line, mode, direction)| departure(line, mode, direction));
        let names: Vec<_> = unique_lines(&departures).iter().map(|line| line.name.as_str()).collect();
        assert_eq!(names, ["19", "4", "474"]);
        assert_eq!(directions_of_line("4", &departures), [(1, "to 1"), (2, "to 2")]);
        let mut choices = SavedChoices { direction: 2, ..SavedChoices::default() };
        choices.toggle_line("4", &departures);
        assert_eq!((choices.direction, choices.chosen_departures(&departures, 0).count()), (2, 1));
        choices.toggle_line("474", &departures);
        assert_eq!(
            (choices.direction, choices.chosen_departures(&departures, 0).count()),
            (0, 3),
            "both lines, both ways"
        );
        choices.toggle_line("19", &departures);
        assert_eq!(choices.lines, ["4", "19", "474"]);
        choices.toggle_mode(Metro);
        assert_eq!((choices.lines.len(), choices.chosen_departures(&departures, 0).count()), (0, 2));
        choices.toggle_line("4", &departures);
        assert_eq!((choices.mode, choices.only_chosen_line()), (None, Some("4")));
        choices.toggle_line("4", &departures);
        assert_eq!(
            (
                choices.chosen_departures(&departures, 0).count(),
                choices.chosen_departures(&departures, 200_000).count()
            ),
            (5, 0),
            "none: all"
        );
        choices.toggle_mode(Bus);
        choices.toggle_mode(Bus);
        assert_eq!(choices.chosen_departures(&departures, 0).count(), 5);
    }

    #[test]
    fn the_one_line_that_was_kept_before_is_still_chosen() {
        let read_choices = |json| serde_json::from_value::<SavedChoices>(json).unwrap_or_default();
        let old_choices =
            read_choices(json!({ "line": "4", "direction": 1, "walkMinutes": 5, "filters": true }));
        assert_eq!(
            (old_choices.only_chosen_line(), old_choices.direction, old_choices.walk_minutes),
            (Some("4"), 1, 5)
        );
        assert!(read_choices(json!({ "line": "", "walkMinutes": 5 })).lines.is_empty());
        assert_eq!(read_choices(json!(old_choices)), old_choices);
    }
}
