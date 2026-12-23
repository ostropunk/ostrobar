//! The providers of departures, stops and trips, with a file for each in `source/`. To add one, write a file
//! there and add a line in [`ALL`]. Follow the provider's terms: how it wants to be credited, and how often
//! it may be asked.

mod entur;
mod sl;
mod swiss;
mod transitous;

use crate::board::{Board, Destination, Found, Goal, Journey, Mode, Stop, When, journeys};
use jiff::{Timestamp, tz::TimeZone};
use ostrobar_pill::web::{self, Request};
use serde_json::Value as Json;

/// The shortest time between two fetches that the pill makes by itself, in seconds. `near` is used while a
/// reminder waits, and after a fetch that went well. `far` is used otherwise, also after a failed one. `open`
/// is meant for when the card is open, but nothing uses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rates {
    pub open: i64,
    pub near: i64,
    pub far: i64,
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
        Rates { open: 30, near: 60, far: 180 }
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

pub const ALL: [&dyn Source; 4] = [&sl::Sl, &swiss::Swiss, &entur::Entur, &transitous::Transitous];

pub fn named(id: &str) -> Option<&'static dyn Source> {
    ALL.into_iter().find(|source| source.id() == id)
}

/// Asks the provider and reads the answer. Returns None if that failed, and writes the reason to the log.
/// This can take a while.
fn ask<T>(source: &dyn Source, request: &Request, read: impl Fn(&Json) -> Option<T>) -> Option<T> {
    let said = web::ask(request, &web::agent("departures"));
    let said = said.map_err(|e| eprintln!("{}: {e}", source.name())).ok()?;
    let given = serde_json::from_str(&said).ok().and_then(|answer| read(&answer));
    if given.is_none() {
        eprintln!("{}: its answer can't be read", source.name());
    }
    given
}

pub fn board(source: &dyn Source, stop: &str) -> Option<Board> {
    ask(source, &source.board(stop), |answer| source.read_board(answer)).map(|mut board| {
        board.departures.sort_by_key(|departure| departure.expected);
        board
    })
}

pub fn stops(source: &dyn Source, name: &str) -> Option<Vec<Stop>> {
    ask(source, &source.stops(name), |answer| source.read_stops(answer)).map(|mut stops| {
        stops.truncate(STOPS);
        stops
    })
}

pub fn trip(
    source: &dyn Source,
    from: &str,
    to: &Destination,
    when: Option<When>,
    now: i64,
) -> Option<Vec<Journey>> {
    let mut goal = to.goal.clone();
    if let Goal::Place { lat, lon } = to.goal
        && let Some(near) = source.stops_near(lat, lon)
    {
        let stops = ask(source, &near, |answer| source.read_stops(answer))?;
        let Some(nearest) = stops.into_iter().next() else { return Some(Vec::new()) };
        goal = Goal::Stop(nearest.trip_id);
    }
    let found = ask(source, &source.trip(from, &goal, when), |answer| source.read_trip(answer))?;
    let mut all = journeys(found, when, source.is_loose(), now);
    // The trip ends at the place that was chosen. The provider would call it "END" or give a street's name.
    if matches!(to.goal, Goal::Place { .. }) {
        let last = all.iter_mut().filter_map(|journey| journey.legs.last_mut());
        last.for_each(|leg| leg.to.clone_from(&to.name));
    }
    Some(all)
}

// ── for the sources ──

fn get(address: &str, asks: &[(&str, &str)]) -> Request {
    let asks: Vec<_> = asks.iter().map(|(key, value)| format!("{key}={}", web::escaped(value))).collect();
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

#[cfg(test)]
mod tests;
