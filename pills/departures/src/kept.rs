//! What's chosen in the card, kept between starts.

use crate::{
    board::{Departure, Destination, Line, Stop},
    reminder::Reminders,
    source::Source,
    timetable::GRACE,
};
use ostrobar_pill::file;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use std::path::Path;

pub const LONGEST_WALK: i64 = 60;
/// This many of the last destinations are kept.
const RECENT: usize = 5;

/// A stop, and the provider it was found with: it means nothing to another.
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

    /// The "stop" setting, if it's one of this provider's.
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
    /// Empty: all of them.
    pub line: String,
    /// 0: both.
    pub direction: u32,
    /// To the stop, in minutes.
    pub walk: i64,
    /// The lines, directions and the walk are shown, above the board. (Out of the way at first: the board is what matters.)
    pub filters: bool,
    /// Where trips went last.
    pub recent: Vec<Destination>,
    pub reminders: Reminders,
    /// The settings these came from: another one there is taken.
    home: Option<Place>,
    home_walk: Option<i64>,
}

impl Kept {
    pub fn read(file: &Path) -> Self {
        file::read(file)
    }

    /// The home stop and the walk in the settings, when they're others than last time. True: it's at another stop.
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

    /// To another stop, with all its lines. False: it's there already.
    pub fn go(&mut self, stop: Place) -> bool {
        if self.stop.as_ref().is_some_and(|there| there.is(&stop)) {
            return false;
        }
        // (another provider doesn't know those places)
        if self.stop.as_ref().is_some_and(|there| there.provider != stop.provider) {
            self.recent.clear();
        }
        (self.stop, self.line, self.direction) = (Some(stop), String::new(), 0);
        true
    }

    pub fn went(&mut self, to: &Destination) {
        self.recent.retain(|recent| recent.goal != to.goal);
        self.recent.insert(0, to.clone());
        self.recent.truncate(RECENT);
    }

    /// A direction stays chosen only if the line goes there.
    pub fn choose_line(&mut self, line: &str, departures: &[Departure]) {
        line.clone_into(&mut self.line);
        let goes = directions(line, departures).iter().any(|(code, _)| *code == self.direction);
        if !line.is_empty() && !goes {
            self.direction = 0;
        }
    }

    pub fn change_walk(&mut self, by: i64) {
        self.walk = (self.walk + by).clamp(0, LONGEST_WALK);
    }

    /// Those of the chosen line and direction that hadn't left then.
    pub fn chosen<'a>(
        &'a self,
        departures: &'a [Departure],
        since: i64,
    ) -> impl Iterator<Item = &'a Departure> {
        departures.iter().filter(move |d| {
            d.expected > since - GRACE
                && (self.line.is_empty()
                    || self.line == d.line.name && (self.direction == 0 || self.direction == d.direction))
        })
    }

    /// It can still be made, with the walk.
    pub fn can_make(&self, departure: &Departure, now: i64) -> bool {
        !departure.cancelled && !departure.gone && departure.expected - now >= self.walk * 60_000 - GRACE
    }
}

/// The lines that leave from here, by kind and then by number.
pub fn lines(departures: &[Departure]) -> Vec<&Line> {
    let mut all: Vec<&Line> = Vec::new();
    for departure in departures {
        if !all.iter().any(|line| line.name == departure.line.name) {
            all.push(&departure.line);
        }
    }
    let number = |line: &Line| {
        let digits: String = line.name.chars().take_while(char::is_ascii_digit).collect();
        digits.parse::<u32>().unwrap_or_default()
    };
    all.sort_by(|a, b| (a.mode, number(a), &a.name).cmp(&(b.mode, number(b), &b.name)));
    all
}

/// Where a line goes from here, as it calls it itself.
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
        kept.line = "4".into();
        assert!(place("2").is_some_and(|stop| kept.go(stop)) && kept.line.is_empty());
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
        assert_eq!((kept.direction, kept.chosen(&all, 0).count()), (0, 1));
        kept.choose_line("", &all);
        assert_eq!((kept.chosen(&all, 0).count(), kept.chosen(&all, 200_000).count()), (5, 0));
    }
}
