//! What a provider gives, the same from all of them. Moments are milliseconds since 1970.

use crate::timetable::GRACE;
use serde::{Deserialize, Serialize};

/// The kind of transport, in the order lines are listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
pub enum Mode {
    Metro,
    Train,
    Tram,
    Bus,
    Ship,
    Taxi,
    #[default]
    Other,
}

impl Mode {
    /// Its key in the languages, too.
    pub fn name(self) -> Option<&'static str> {
        Some(match self {
            Self::Metro => "metro",
            Self::Train => "train",
            Self::Tram => "tram",
            Self::Bus => "bus",
            Self::Ship => "boat",
            Self::Taxi | Self::Other => return None,
        })
    }

    /// Its platform is called a track, not a stand.
    pub fn is_rail(self) -> bool {
        matches!(self, Self::Metro | Self::Train | Self::Tram)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Line {
    pub name: String,
    pub mode: Mode,
    /// One of the theme's colours, for a line that's known by it (Stockholm's metro).
    pub theme_color: Option<String>,
    /// Its own, "#rrggbb", and that of the text on it.
    pub color: Option<String>,
    pub text_color: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Departure {
    pub line: Line,
    pub destination: String,
    /// The provider's number for it; never 0, which is both.
    pub direction: u32,
    /// What this line calls it.
    pub direction_name: String,
    pub scheduled: i64,
    pub expected: i64,
    /// In minutes.
    pub delay: i64,
    pub cancelled: bool,
    pub platform: String,
    /// Disruptions.
    pub notes: Vec<String>,
    /// It's on the board no more, on a card that's open since it was.
    pub gone: bool,
}

impl Departure {
    pub fn has_left(&self, now: i64) -> bool {
        self.gone || self.expected <= now - GRACE
    }

    /// The same for the same departure each time it's fetched, however late it is.
    pub fn key(&self) -> String {
        format!("{}|{}|{}", self.line.name, self.destination, self.scheduled)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Board {
    /// The provider's name for the stop.
    pub stop: String,
    /// In order of time.
    pub departures: Vec<Departure>,
    /// Disruptions at the stop itself.
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Stop {
    pub name: String,
    pub locality: String,
    /// For its departures; empty: it has none, but a trip can go there.
    pub id: String,
    /// For trips.
    pub trip_id: String,
    pub modes: Vec<Mode>,
}

impl Stop {
    pub fn has_departures(&self) -> bool {
        !self.id.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Leg {
    pub walk: bool,
    pub line: Line,
    pub from: String,
    pub to: String,
    pub dep: i64,
    pub arr: i64,
    /// In minutes.
    pub delay: i64,
    /// Its way on the map, latitude first.
    pub shape: Vec<(f64, f64)>,
}

impl Leg {
    /// "walk", "METRO", "BUS": as other pills are told.
    pub fn kind(&self) -> String {
        match self.line.mode {
            _ if self.walk => "walk".into(),
            Mode::Other => "transit".into(),
            mode => format!("{mode:?}").to_uppercase(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Journey {
    pub dep: i64,
    pub arr: i64,
    pub changes: usize,
    /// In minutes.
    pub takes: i64,
    pub legs: Vec<Leg>,
    /// The last one that's there in time.
    pub best: bool,
}

impl Journey {
    pub fn has_left(&self, now: i64) -> bool {
        self.dep <= now - GRACE
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Goal {
    /// A stop's id for trips.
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

/// A time to leave at, or to arrive by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct When {
    pub at: i64,
    pub arrive: bool,
}

/// What a provider found, each way as its legs and its changes, when it counts those itself.
pub type Found = Vec<(Vec<Leg>, Option<usize>)>;

const MINUTE: i64 = 60_000;

/// Whole minutes, the nearest.
pub fn minutes(ms: i64) -> i64 {
    (ms as f64 / MINUTE as f64).round_ties_even() as i64
}

/// The journeys among what was found, without those that have left. `strict`: for a planner that answers around the
/// time asked for, also without one that arrives after it or leaves well before it.
pub fn journeys(found: Found, when: Option<When>, strict: bool, now: i64) -> Vec<Journey> {
    let one = |(legs, changes): (Vec<Leg>, Option<usize>)| {
        let rides = legs.iter().filter(|leg| !leg.walk).count();
        let (first, last) = (legs.first()?, legs.last()?);
        let dep = legs.iter().find(|leg| !leg.walk).unwrap_or(first).dep;
        let late = match when.filter(|_| strict) {
            Some(When { at, arrive: true }) => last.arr > at,
            Some(When { at, arrive: false }) => dep < at - MINUTE,
            None => false,
        };
        if late || dep < now - MINUTE / 2 {
            return None;
        }
        let changes = changes.unwrap_or_else(|| rides.saturating_sub(1));
        let (arr, takes) = (last.arr, minutes(last.arr - first.dep));
        Some(Journey { dep, arr, changes, takes, legs, best: false })
    };
    let mut all: Vec<_> = found.into_iter().filter_map(one).collect();
    all.sort_by_key(|journey| journey.dep);
    if when.is_some_and(|when| when.arrive)
        && let Some(last) = all.last_mut()
    {
        last.best = true;
    }
    all
}

/// A way on the map with no more points than is needed: every n-th, its ends kept, to the metre.
pub fn thin(shape: impl IntoIterator<Item = (f64, f64)>) -> Vec<(f64, f64)> {
    const MOST: usize = 120;
    let near = |x: f64| (x * 1e5).round() / 1e5;
    let is = |(lat, lon): &(f64, f64)| lat.abs() <= 90.0 && lon.abs() <= 180.0;
    let all: Vec<_> = shape.into_iter().filter(is).map(|(lat, lon)| (near(lat), near(lon))).collect();
    if all.len() <= MOST {
        return all;
    }
    let step = (all.len() - 1) as f64 / (MOST - 1) as f64;
    (0..MOST).map(|i| all[(i as f64 * step).round_ties_even() as usize]).collect()
}

/// A way written as text, Google's way.
pub fn polyline(text: &str, precision: i32) -> Vec<(f64, f64)> {
    let mut bytes = text.bytes();
    let mut number = || {
        let (mut shift, mut read) = (0_u32, 0_i64);
        loop {
            let five = i64::from(bytes.next()?.checked_sub(63)?);
            read |= (five & 0x1f).checked_shl(shift)?;
            shift += 5;
            if five < 0x20 {
                return Some(if read & 1 == 1 { !(read >> 1) } else { read >> 1 });
            }
        }
    };
    let (mut lat, mut lon, mut all) = (0_i64, 0_i64, Vec::new());
    let unit = 10_f64.powi(precision);
    while let (Some(down), Some(along)) = (number(), number()) {
        (lat, lon) = (lat.saturating_add(down), lon.saturating_add(along));
        all.push((lat as f64 / unit, lon as f64 / unit));
    }
    all
}

/// A number for a direction the provider has none for: from its name, so it's the same each time.
pub fn direction_of(name: &str) -> u32 {
    10 + checksum(name) % 1_000_000
}

/// CRC-32.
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
    fn a_way_as_text() {
        let way = polyline("_p~iF~ps|U_ulLnnqC_mqNvxq`@", 5);
        assert_eq!(way, [(38.5, -120.2), (40.7, -120.95), (43.252, -126.453)]);
        assert!(polyline("_p~iF", 5).is_empty() && polyline("é!~~~~~~~~~~~~~~~~~~~~", 5).is_empty());
    }

    #[test]
    fn a_long_way_keeps_its_ends() {
        let way = thin((0..1000).map(|i| (f64::from(i) / 100.0, 0.0)).chain([(91.0, 0.0)]));
        assert_eq!((way.len(), way[0], way[119]), (120, (0.0, 0.0), (9.99, 0.0)));
    }
}
