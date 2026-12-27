//! What the providers' answers are turned into, which is the same for all of them. Times are in milliseconds
//! since 1970.

use crate::live_board::GRACE_MS;
use ostrobar_pill::gpx;
use serde::{Deserialize, Serialize};

/// The kind of transport. Lines are listed in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
pub enum TransportMode {
    Metro,
    Train,
    Tram,
    Bus,
    Boat,
    Taxi,
    #[default]
    Other,
}

impl TransportMode {
    /// Returns the mode's name, which is also the key of its translated name. Returns None for a mode that
    /// isn't shown by name.
    pub fn name(self) -> Option<&'static str> {
        Some(match self {
            Self::Metro => "metro",
            Self::Train => "train",
            Self::Tram => "tram",
            Self::Bus => "bus",
            Self::Boat => "boat",
            Self::Taxi | Self::Other => return None,
        })
    }

    /// Whether the place it leaves from is called a track. For other modes it is called a stand.
    pub fn is_rail(self) -> bool {
        matches!(self, Self::Metro | Self::Train | Self::Tram)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Line {
    pub name: String,
    pub mode: TransportMode,
    /// One of the theme's colours, for a line that people know by its colour, as in Stockholm's metro.
    pub theme_color: Option<String>,
    /// The provider's own colour for the line, as "#rrggbb". `text_color` is the colour of the text on it.
    pub color: Option<String>,
    pub text_color: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Departure {
    pub line: Line,
    pub destination: String,
    /// The provider's number for the direction. It should never be 0, because the card uses 0 for both
    /// directions.
    pub direction: u32,
    /// What the line calls this direction.
    pub direction_name: String,
    pub scheduled: i64,
    pub expected: i64,
    /// In minutes.
    pub delay: i64,
    pub cancelled: bool,
    pub platform: String,
    /// Messages about disruptions.
    pub disruptions: Vec<String>,
    /// The departure is no longer on the provider's board. It stays in the list because a card that shows it
    /// is still open.
    pub is_off_board: bool,
}

impl Departure {
    pub fn has_left(&self, now: i64) -> bool {
        self.is_off_board || self.expected <= now - GRACE_MS
    }

    /// Returns a key that is the same each time this departure is fetched, however late it is.
    pub fn key(&self) -> String {
        format!("{}|{}|{}", self.line.name, self.destination, self.scheduled)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DepartureBoard {
    /// The provider's name for the stop.
    pub stop_name: String,
    /// In order of time.
    pub departures: Vec<Departure>,
    /// Messages about disruptions at the stop itself.
    pub disruptions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Stop {
    pub name: String,
    pub locality: String,
    /// The id to ask for departures with. If it is empty, the stop has no departures to show, but a trip can
    /// still go there.
    pub id: String,
    /// The id to use for trips.
    pub planner_id: String,
    pub modes: Vec<TransportMode>,
}

impl Stop {
    pub fn has_departures(&self) -> bool {
        !self.id.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Leg {
    pub is_without_transit: bool,
    pub line: Line,
    pub from: String,
    pub to: String,
    pub departs_at: i64,
    pub arrives_at: i64,
    /// In minutes.
    pub delay_minutes: i64,
    /// The route on the map, as latitudes and longitudes.
    pub shape: Vec<(f64, f64)>,
}

impl Leg {
    /// Returns the kind of transport as other pills are told it, such as "walk", "METRO" or "BUS".
    pub fn mode_for_other_pills(&self) -> String {
        match self.line.mode {
            _ if self.is_without_transit => "walk".into(),
            TransportMode::Other => "transit".into(),
            mode => format!("{mode:?}").to_uppercase(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Journey {
    pub departs_at: i64,
    pub arrives_at: i64,
    pub change_count: usize,
    /// In minutes.
    pub duration_minutes: i64,
    pub legs: Vec<Leg>,
    /// This journey leaves last of those that arrive in time.
    pub is_best: bool,
}

impl Journey {
    pub fn has_left(&self, now: i64) -> bool {
        self.departs_at <= now - GRACE_MS
    }

    /// Whether it is the same journey, found by two questions. The planned times are compared, since a delay can
    /// have changed in between. A walk all the way can start at any time, so it is always the same one.
    pub fn is_same_trip(&self, other: &Self) -> bool {
        fn rides(journey: &Journey) -> Vec<&Leg> {
            journey.legs.iter().filter(|leg| !leg.is_without_transit).collect()
        }
        // The delay is in whole minutes, so the planned time isn't exact.
        let planned_at = |leg: &Leg| leg.departs_at - leg.delay_minutes * MINUTE_MS;
        let is_same_ride = |(ride, other): (&&Leg, &&Leg)| {
            (&ride.line.name, &ride.from) == (&other.line.name, &other.from)
                && (planned_at(ride) - planned_at(other)).abs() < MINUTE_MS
        };
        let (rides, other_rides) = (rides(self), rides(other));
        rides.len() == other_rides.len() && rides.iter().zip(&other_rides).all(is_same_ride)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Goal {
    /// The stop's id for trips.
    Stop(String),
    Place {
        lat: f64,
        lon: f64,
    },
}

/// Where a trip goes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Destination {
    pub name: String,
    #[serde(flatten)]
    pub goal: Goal,
}

/// A time to leave at or to arrive by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TripTime {
    pub wanted_time: i64,
    pub is_arrival: bool,
}

/// The journeys that a provider found. Each has its legs, and the number of changes if the provider counts
/// them itself.
pub type FoundJourneys = Vec<(Vec<Leg>, Option<usize>)>;

pub const MINUTE_MS: i64 = 60_000;

/// Converts milliseconds to the nearest whole minute.
pub fn ms_to_minutes(ms: i64) -> i64 {
    (ms as f64 / MINUTE_MS as f64).round_ties_even() as i64
}

/// Turns what a provider found into journeys in order of time, without those that have left. Some planners
/// answer with journeys around the time that was asked for. With `is_strict`, those that arrive too late or
/// leave well before that time are left out too.
pub fn build_journeys(
    found_journeys: FoundJourneys,
    trip_time: Option<TripTime>,
    is_strict: bool,
    now: i64,
) -> Vec<Journey> {
    let to_journey = |(legs, changes): (Vec<Leg>, Option<usize>)| {
        let ride_count = legs.iter().filter(|leg| !leg.is_without_transit).count();
        let (first, last) = (legs.first()?, legs.last()?);
        let departs_at = legs.iter().find(|leg| !leg.is_without_transit).unwrap_or(first).departs_at;
        let is_outside_time = match trip_time.filter(|_| is_strict) {
            Some(TripTime { wanted_time: requested_at, is_arrival: true }) => last.arrives_at > requested_at,
            Some(TripTime { wanted_time: requested_at, is_arrival: false }) => {
                departs_at < requested_at - MINUTE_MS
            }
            None => false,
        };
        if is_outside_time || departs_at < now - MINUTE_MS / 2 {
            return None;
        }
        let change_count = changes.unwrap_or_else(|| ride_count.saturating_sub(1));
        let (arrives_at, duration_minutes) =
            (last.arrives_at, ms_to_minutes(last.arrives_at - first.departs_at));
        Some(Journey { departs_at, arrives_at, change_count, duration_minutes, legs, is_best: false })
    };
    let mut journeys: Vec<_> = found_journeys.into_iter().filter_map(to_journey).collect();
    journeys.sort_by_key(|journey| journey.departs_at);
    if trip_time.is_some_and(|trip_time| trip_time.is_arrival)
        && let Some(last_journey) = journeys.last_mut()
    {
        last_journey.is_best = true;
    }
    journeys
}

/// The most points that are kept of a leg's way on the map.
const MAX_SHAPE_POINTS: usize = 120;

/// Keeps no more points of a leg's way on the map than are needed.
pub fn limit_shape_points(shape: impl IntoIterator<Item = (f64, f64)>) -> Vec<(f64, f64)> {
    gpx::limit_points(shape, MAX_SHAPE_POINTS)
}

/// Makes up a number for a direction when the provider has none. It is made from the direction's name, so it
/// is the same each time.
pub fn direction_number(name: &str) -> u32 {
    10 + checksum(name) % 1_000_000
}

/// Returns the CRC-32 checksum of a text.
pub fn checksum(text: &str) -> u32 {
    let mut crc = u32::MAX;
    for byte in text.bytes() {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 * (crc & 1));
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_way_keeps_its_ends() {
        let shape = limit_shape_points((0..1000).map(|i| (f64::from(i) / 100.0, 0.0)).chain([(91.0, 0.0)]));
        assert_eq!((shape.len(), shape[0], shape[119]), (120, (0.0, 0.0), (9.99, 0.0)));
    }
}
