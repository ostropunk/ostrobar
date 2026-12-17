//! Where departures, stops and trips come from: a file each in `source/`. A new one is a file there and a line in
//! [`ALL`], with its terms kept: what they want to be named, and how often they may be asked.

mod entur;
mod sl;
mod swiss;
mod transitous;

use crate::board::{Board, Destination, Found, Goal, Journey, Mode, Stop, When, journeys};
use jiff::{Timestamp, tz::TimeZone};
use ostrobar_pill::web::{self, Request};
use serde_json::Value as Json;

/// How often the board may be asked for, in seconds: with the card open, with a reminder set, otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rates {
    pub open: i64,
    pub near: i64,
    pub far: i64,
}

/// What the card says about where the data is from: the text, and its page.
pub type Credit = (&'static str, &'static str);

/// Most stops that are shown for a search.
const STOPS: usize = 8;

pub trait Source: Sync {
    /// What the config calls it.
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

    /// The stops near a place, for a planner that doesn't go to one that isn't a stop.
    fn stops_near(&self, _lat: f64, _lon: f64) -> Option<Request> {
        None
    }

    fn trip(&self, from: &str, to: &Goal, when: Option<When>) -> Request;
    fn read_trip(&self, answer: &Json) -> Option<Found>;
    /// Its planner also gives trips a little outside of the time that was asked for.
    fn is_loose(&self) -> bool {
        false
    }
}

pub const ALL: [&dyn Source; 4] = [&sl::Sl, &swiss::Swiss, &entur::Entur, &transitous::Transitous];

pub fn named(id: &str) -> Option<&'static dyn Source> {
    ALL.into_iter().find(|source| source.id() == id)
}

/// Asks, and reads the answer. None: nothing came of it, and the log says why. It takes a while.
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
    // (it ends at the place, not at "END" or a street's name)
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

/// A text there; "" when there's none.
fn text(of: &Json) -> String {
    of.as_str().unwrap_or_default().trim().to_owned()
}

/// The first of them that says something.
fn first<const N: usize>(of: [&Json; N]) -> String {
    of.into_iter().map(text).find(|text| !text.is_empty()).unwrap_or_default()
}

/// The items of a list; none when it isn't one.
fn items(of: &Json) -> impl Iterator<Item = &Json> {
    of.as_array().into_iter().flatten()
}

/// A moment with its zone written; 0 when there's none.
fn ms(of: &Json) -> i64 {
    of.as_str().and_then(|at| at.parse::<Timestamp>().ok()).map_or(0, |at| at.as_millisecond())
}

/// The first of them there is.
fn ms_of<const N: usize>(of: [&Json; N]) -> i64 {
    of.into_iter().map(ms).find(|at| *at != 0).unwrap_or_default()
}

/// A colour without its "#".
fn color(of: &Json) -> Option<String> {
    let hex = of.as_str().filter(|c| c.len() == 6 && c.bytes().all(|b| b.is_ascii_hexdigit()))?;
    Some(format!("#{}", hex.to_lowercase()))
}

/// A moment as a planner reads it that takes times of its own zone, without saying which.
fn in_zone(at: i64, zone: &str, format: &str) -> String {
    let zone = TimeZone::get(zone).unwrap_or(TimeZone::UTC);
    let at = Timestamp::from_millisecond(at).unwrap_or_default().to_zoned_datetime(zone);
    at.strftime(format).to_string()
}

/// Each once, in their order.
fn kinds(modes: impl Iterator<Item = Mode>) -> Vec<Mode> {
    let mut all: Vec<_> = modes.filter(|mode| *mode != Mode::Other).collect();
    all.sort_unstable();
    all.dedup();
    all
}

#[cfg(test)]
mod tests;
