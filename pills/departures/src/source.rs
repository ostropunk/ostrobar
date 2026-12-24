//! The providers of departures, stops and trips, with a file for each in `source/`. To add one, write a file
//! there and add a line in [`ALL`]. Follow the provider's terms: how it wants to be credited, and how often
//! it may be asked.
//!
//! The user can also have providers of their own, which are programs.

mod entur;
mod own;
mod sl;
mod swiss;
mod transitous;

use crate::board::{Board, Destination, Found, Goal, Journey, Mode, Stop, When, journeys};
use jiff::{Timestamp, tz::TimeZone};
use ostrobar_pill::{
    Provider,
    web::{self, Request},
};
use serde_json::{Value as Json, json};

/// The shortest time between two fetches that the pill makes by itself, in seconds. `near` is used while a
/// reminder waits, and after a fetch that went well. `far` is used otherwise, also after a failed one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rates {
    pub near: i64,
    pub far: i64,
}

impl Rates {
    const USUAL: Self = Self { near: 60, far: 180 };
}

/// What the card says about where the data comes from: the text, and the address of its page.
pub type Credit = (&'static str, &'static str);

/// The most stops that are shown for a search.
const STOPS: usize = 8;

pub trait Source: Sync {
    /// The provider's name in the user's config.
    fn id(&self) -> &'static str;
    fn name(&self) -> &'static str;
    fn credits(&self) -> &'static [Credit];
    fn rates(&self) -> Rates {
        Rates::USUAL
    }

    fn board(&self, stop: &str) -> Request;
    fn read_board(&self, answer: &Json) -> Option<Board>;

    fn stops(&self, name: &str) -> Request;
    fn read_stops(&self, answer: &Json) -> Option<Vec<Stop>>;

    /// Searches for the stops near a place. This is for providers whose planner can only go to stops.
    fn stops_near(&self, _lat: f64, _lon: f64) -> Option<Request> {
        None
    }

    fn trip(&self, from: &str, to: &Goal, when: Option<When>) -> Request;
    fn read_trip(&self, answer: &Json) -> Option<Found>;
    /// Whether the planner also returns trips that are a little outside the time that was asked for.
    fn is_loose(&self) -> bool {
        false
    }
}

const ALL: [&dyn Source; 4] = [&sl::Sl, &swiss::Swiss, &entur::Entur, &transitous::Transitous];

/// The name that the user's own providers write for this pill.
const PILL: &str = "departures";

/// A provider that the pill can ask: one of ours, or one of the user's own.
#[derive(Clone, Copy)]
pub enum Service {
    BuiltIn(&'static dyn Source),
    Own(&'static Provider),
}

impl Service {
    /// Returns the provider that the config names. A name that isn't one of ours belongs to one of the
    /// user's own. If that isn't there, no other provider is asked instead of it.
    pub fn named(id: &str) -> Self {
        let own = || Self::Own(Provider::chosen(PILL, id));
        ALL.into_iter().find(|source| source.id() == id).map_or_else(own, Self::BuiltIn)
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::BuiltIn(source) => source.id(),
            Self::Own(provider) => provider.id(),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::BuiltIn(source) => source.name(),
            Self::Own(provider) => provider.name(),
        }
    }

    pub fn credits(self) -> Vec<Credit> {
        match self {
            Self::BuiltIn(source) => source.credits().to_vec(),
            Self::Own(provider) => provider.credits().collect(),
        }
    }

    pub fn rates(self) -> Rates {
        match self {
            Self::BuiltIn(source) => source.rates(),
            Self::Own(_) => Rates::USUAL,
        }
    }

    /// Whether it is one of the user's own that isn't there.
    pub fn is_missing(self) -> bool {
        matches!(self, Self::Own(provider) if provider.is_missing())
    }

    pub fn plans_trips(self) -> bool {
        match self {
            Self::BuiltIn(_) => true,
            Self::Own(provider) => provider.plans_trips(),
        }
    }
}

/// Asks the provider and reads the answer. Returns None if that failed, and writes the reason to the log.
/// This can take a while.
fn ask<T>(source: &dyn Source, request: &Request, read: impl Fn(&Json) -> Option<T>) -> Option<T> {
    let said = web::send(request, &web::user_agent("departures"));
    let said = said.map_err(|e| eprintln!("{}: {e}", source.name())).ok()?;
    let given = serde_json::from_str(&said).ok().and_then(|answer| read(&answer));
    if given.is_none() {
        eprintln!("{}: its answer can't be read", source.name());
    }
    given
}

pub fn board(service: Service, stop: &str) -> Option<Board> {
    let mut board = match service {
        Service::BuiltIn(source) => ask(source, &source.board(stop), |answer| source.read_board(answer)),
        Service::Own(provider) => provider.ask("board", json!({ "stop": stop }), own::board).ok(),
    }?;
    board.departures.sort_by_key(|departure| departure.expected);
    Some(board)
}

pub fn stops(service: Service, name: &str) -> Option<Vec<Stop>> {
    let mut stops = match service {
        Service::BuiltIn(source) => ask(source, &source.stops(name), |answer| source.read_stops(answer)),
        Service::Own(provider) => provider.ask("stops", json!({ "name": name }), own::stops).ok(),
    }?;
    stops.truncate(STOPS);
    Some(stops)
}

/// Searches for journeys. Returns None if the provider didn't answer or can't plan trips.
pub fn trip(
    service: Service,
    from: &str,
    to: &Destination,
    when: Option<When>,
    now: i64,
) -> Option<Vec<Journey>> {
    let (found, strict) = match service {
        Service::BuiltIn(source) => {
            let mut goal = to.goal.clone();
            if let Goal::Place { lat, lon } = to.goal
                && let Some(near) = source.stops_near(lat, lon)
            {
                let stops = ask(source, &near, |answer| source.read_stops(answer))?;
                let Some(nearest) = stops.into_iter().next() else { return Some(Vec::new()) };
                goal = Goal::Stop(nearest.trip_id);
            }
            let found = ask(source, &source.trip(from, &goal, when), |answer| source.read_trip(answer))?;
            (found, source.is_loose())
        }
        Service::Own(provider) if provider.plans_trips() => {
            (provider.ask("trip", own::trip_asked(from, &to.goal, when), own::trip).ok()?, true)
        }
        Service::Own(_) => return None,
    };
    let mut all = journeys(found, when, strict, now);
    // The trip ends at the place that was chosen. The provider would call it "END" or give a street's name.
    if matches!(to.goal, Goal::Place { .. }) {
        let last = all.iter_mut().filter_map(|journey| journey.legs.last_mut());
        last.for_each(|leg| leg.to.clone_from(&to.name));
    }
    Some(all)
}

// ── for the sources ──

fn get(address: &str, asks: &[(&str, &str)]) -> Request {
    let asks: Vec<_> =
        asks.iter().map(|(key, value)| format!("{key}={}", web::percent_encode(value))).collect();
    Request { address: format!("{address}?{}", asks.join("&")), ..Request::default() }
}

/// Returns a text, or an empty one if the value isn't a text.
fn text(of: &Json) -> String {
    of.as_str().unwrap_or_default().trim().to_owned()
}

/// Returns the first text that isn't empty.
fn first<const N: usize>(of: [&Json; N]) -> String {
    of.into_iter().map(text).find(|text| !text.is_empty()).unwrap_or_default()
}

/// Returns the items of a list. There are none if the value isn't a list.
fn items(of: &Json) -> impl Iterator<Item = &Json> {
    of.as_array().into_iter().flatten()
}

/// Reads a time that is written with its time zone. Returns 0 if there is none.
fn ms(of: &Json) -> i64 {
    of.as_str().and_then(|at| at.parse::<Timestamp>().ok()).map_or(0, |at| at.as_millisecond())
}

/// Returns the first of the times that exists, or 0.
fn ms_of<const N: usize>(of: [&Json; N]) -> i64 {
    of.into_iter().map(ms).find(|at| *at != 0).unwrap_or_default()
}

/// Reads a colour that is written without "#".
fn color(of: &Json) -> Option<String> {
    let hex = of.as_str().filter(|c| c.len() == 6 && c.bytes().all(|b| b.is_ascii_hexdigit()))?;
    Some(format!("#{}", hex.to_lowercase()))
}

/// Writes a time in the provider's own time zone, for planners that expect that and don't let us say which
/// zone it is.
fn in_zone(at: i64, zone: &str, format: &str) -> String {
    let zone = TimeZone::get(zone).unwrap_or(TimeZone::UTC);
    let at = Timestamp::from_millisecond(at).unwrap_or_default().to_zoned_datetime(zone);
    at.strftime(format).to_string()
}

/// Returns each kind of transport once, in the usual order.
fn kinds(modes: impl Iterator<Item = Mode>) -> Vec<Mode> {
    let mut all: Vec<_> = modes.filter(|mode| *mode != Mode::Other).collect();
    all.sort_unstable();
    all.dedup();
    all
}

/// Returns one of our own providers for the tests.
#[cfg(test)]
pub fn built_in(id: &str) -> Option<&'static dyn Source> {
    ALL.into_iter().find(|source| source.id() == id)
}

#[cfg(test)]
mod tests;
