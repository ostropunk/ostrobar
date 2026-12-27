//! The providers of departures, stops and trips, with a file for each in `provider/`. To add one, write a file
//! there and add a line in [`BUILT_IN_PROVIDERS`]. Follow the provider's terms: how it wants to be credited, and how often
//! it may be asked.
//!
//! The user can also have providers of their own, which are programs.

mod entur;
mod sl;
mod swiss;
mod transitous;
mod user_provider;

use crate::board::{
    DepartureBoard, Destination, FoundJourneys, Goal, Journey, Stop, TransportMode, TripTime, build_journeys,
};
use jiff::{Timestamp, tz::TimeZone};
use ostrobar_pill::{
    Provider,
    web::{self, Request},
};
use serde_json::{Value as Json, json};

/// The shortest time between two fetches that the pill makes by itself, in seconds. `short_seconds` is used while a
/// reminder waits, and after a fetch that went well. `long_seconds` is used otherwise, also after a failed one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MinFetchIntervals {
    pub short_seconds: i64,
    pub long_seconds: i64,
}

impl MinFetchIntervals {
    const USUAL: Self = Self { short_seconds: 60, long_seconds: 180 };
}

/// What the card says about where the data comes from: the text, and the address of its page.
pub type Credit = (&'static str, &'static str);

/// The most stops that are shown for a search.
const MAX_STOPS: usize = 8;

pub trait BuiltInProvider: Sync {
    /// The provider's name in the user's config.
    fn id(&self) -> &'static str;
    fn name(&self) -> &'static str;
    fn credits(&self) -> &'static [Credit];
    fn fetch_intervals(&self) -> MinFetchIntervals {
        MinFetchIntervals::USUAL
    }

    fn board_request(&self, stop_id: &str) -> Request;
    fn read_board(&self, answer: &Json) -> Option<DepartureBoard>;

    fn stops_request(&self, name: &str) -> Request;
    fn read_stops(&self, answer: &Json) -> Option<Vec<Stop>>;

    /// Searches for the stops near a place. This is for providers whose planner can only go to stops.
    fn nearby_stops_request(&self, _lat: f64, _lon: f64) -> Option<Request> {
        None
    }

    /// Asks for up to `count` journeys. The planner may give fewer.
    fn trip_request(&self, start_id: &str, goal: &Goal, trip_time: Option<TripTime>, count: usize)
    -> Request;
    fn read_journeys(&self, answer: &Json) -> Option<FoundJourneys>;
    /// Whether the planner also returns trips that are a little outside the time that was asked for.
    fn returns_trips_outside_time(&self) -> bool {
        false
    }
}

const BUILT_IN_PROVIDERS: [&dyn BuiltInProvider; 4] =
    [&sl::Sl, &swiss::Swiss, &entur::Entur, &transitous::Transitous];

/// The name that the user's own providers write for this pill.
const PILL_NAME: &str = "departures";

/// A provider that the pill can ask: one of ours, or one of the user's own.
#[derive(Clone, Copy)]
pub enum DepartureProvider {
    BuiltIn(&'static dyn BuiltInProvider),
    Own(&'static Provider),
}

impl DepartureProvider {
    /// Returns the provider that the config names. A name that isn't one of ours belongs to one of the
    /// user's own. If that isn't there, no other provider is asked instead of it.
    pub fn from_id(id: &str) -> Self {
        let own_provider = || Self::Own(Provider::with_id(PILL_NAME, id));
        BUILT_IN_PROVIDERS.into_iter().find(|api| api.id() == id).map_or_else(own_provider, Self::BuiltIn)
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::BuiltIn(api) => api.id(),
            Self::Own(provider) => provider.id(),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::BuiltIn(api) => api.name(),
            Self::Own(provider) => provider.name(),
        }
    }

    pub fn credits(self) -> Vec<Credit> {
        match self {
            Self::BuiltIn(api) => api.credits().to_vec(),
            Self::Own(provider) => provider.credits().collect(),
        }
    }

    pub fn fetch_intervals(self) -> MinFetchIntervals {
        match self {
            Self::BuiltIn(api) => api.fetch_intervals(),
            Self::Own(_) => MinFetchIntervals::USUAL,
        }
    }

    /// Whether it is one of the user's own that isn't there.
    pub fn is_missing(self) -> bool {
        matches!(self, Self::Own(provider) if provider.is_missing())
    }

    pub fn plans_trips(self) -> bool {
        match self {
            Self::BuiltIn(_) => true,
            Self::Own(provider) => provider.can_plan_trips(),
        }
    }
}

/// Asks the provider and reads the answer. Returns None if that failed, and writes the reason to the log.
/// This can take a while.
fn ask_built_in<T>(
    api: &dyn BuiltInProvider,
    request: &Request,
    read_answer: impl Fn(&Json) -> Option<T>,
) -> Option<T> {
    let result = web::send(request, &web::user_agent("departures"));
    let answer_text = result.map_err(|e| eprintln!("{}: {e}", api.name())).ok()?;
    let parsed_answer = serde_json::from_str(&answer_text).ok().and_then(|answer| read_answer(&answer));
    if parsed_answer.is_none() {
        eprintln!("{}: its answer can't be read", api.name());
    }
    parsed_answer
}

pub fn fetch_board(provider: DepartureProvider, stop_id: &str) -> Option<DepartureBoard> {
    let mut board = match provider {
        DepartureProvider::BuiltIn(api) => {
            ask_built_in(api, &api.board_request(stop_id), |answer| api.read_board(answer))
        }
        DepartureProvider::Own(own_provider) => {
            own_provider.ask("board", json!({ "stop": stop_id }), user_provider::read_board).ok()
        }
    }?;
    board.departures.sort_by_key(|departure| departure.expected);
    Some(board)
}

pub fn fetch_stops(provider: DepartureProvider, name: &str) -> Option<Vec<Stop>> {
    let mut stops = match provider {
        DepartureProvider::BuiltIn(api) => {
            ask_built_in(api, &api.stops_request(name), |answer| api.read_stops(answer))
        }
        DepartureProvider::Own(own_provider) => {
            own_provider.ask("stops", json!({ "name": name }), user_provider::read_stops).ok()
        }
    }?;
    stops.truncate(MAX_STOPS);
    Some(stops)
}

/// Searches for journeys, about `count` of them. Returns None if the provider didn't answer or can't plan trips.
pub fn fetch_journeys(
    provider: DepartureProvider,
    start_id: &str,
    destination: &Destination,
    trip_time: Option<TripTime>,
    count: usize,
    now: i64,
) -> Option<Vec<Journey>> {
    let (found_journeys, is_strict) = match provider {
        DepartureProvider::BuiltIn(api) => {
            let mut goal = destination.goal.clone();
            if let Goal::Place { lat, lon } = destination.goal
                && let Some(nearby_request) = api.nearby_stops_request(lat, lon)
            {
                let stops = ask_built_in(api, &nearby_request, |answer| api.read_stops(answer))?;
                let Some(nearest) = stops.into_iter().next() else { return Some(Vec::new()) };
                goal = Goal::Stop(nearest.planner_id);
            }
            let request = api.trip_request(start_id, &goal, trip_time, count);
            let found_journeys = ask_built_in(api, &request, |answer| api.read_journeys(answer))?;
            (found_journeys, api.returns_trips_outside_time())
        }
        DepartureProvider::Own(own_provider) if own_provider.can_plan_trips() => (
            own_provider
                .ask(
                    "trip",
                    user_provider::trip_question(start_id, &destination.goal, trip_time),
                    user_provider::read_trip,
                )
                .ok()?,
            true,
        ),
        DepartureProvider::Own(_) => return None,
    };
    let mut journeys = build_journeys(found_journeys, trip_time, is_strict, now);
    // The trip ends at the place that was chosen. The provider would call it "END" or give a street's name.
    if matches!(destination.goal, Goal::Place { .. }) {
        let last_legs = journeys.iter_mut().filter_map(|journey| journey.legs.last_mut());
        last_legs.for_each(|leg| leg.to.clone_from(&destination.name));
    }
    Some(journeys)
}

// ── for the sources ──

fn get_request(address: &str, query: &[(&str, &str)]) -> Request {
    let query_parts: Vec<_> =
        query.iter().map(|(key, value)| format!("{key}={}", web::percent_encode(value))).collect();
    Request { address: format!("{address}?{}", query_parts.join("&")), ..Request::default() }
}

/// Returns a text, or an empty one if the value isn't a text.
fn read_text(value: &Json) -> String {
    value.as_str().unwrap_or_default().trim().to_owned()
}

/// Returns the first text that isn't empty.
fn first_text<const N: usize>(values: [&Json; N]) -> String {
    values.into_iter().map(read_text).find(|text| !text.is_empty()).unwrap_or_default()
}

/// Returns the items of a list. There are none if the value isn't a list.
fn read_items(value: &Json) -> impl Iterator<Item = &Json> {
    value.as_array().into_iter().flatten()
}

/// Reads a time that is written with its time zone. Returns 0 if there is none.
fn read_time(value: &Json) -> i64 {
    value.as_str().and_then(|text| text.parse::<Timestamp>().ok()).map_or(0, |text| text.as_millisecond())
}

/// Returns the first of the times that exists, or 0.
fn first_time<const N: usize>(values: [&Json; N]) -> i64 {
    values.into_iter().map(read_time).find(|time| *time != 0).unwrap_or_default()
}

/// Reads a colour that is written without "#".
fn read_color(value: &Json) -> Option<String> {
    let hex =
        value.as_str().filter(|text| text.len() == 6 && text.bytes().all(|byte| byte.is_ascii_hexdigit()))?;
    Some(format!("#{}", hex.to_lowercase()))
}

/// Writes a time in the provider's own time zone, for planners that expect that and don't let us say which
/// zone it is.
fn format_in_zone(time: i64, zone: &str, format: &str) -> String {
    let time_zone = TimeZone::get(zone).unwrap_or(TimeZone::UTC);
    let zoned_time = Timestamp::from_millisecond(time).unwrap_or_default().to_zoned_datetime(time_zone);
    zoned_time.strftime(format).to_string()
}

/// Returns each kind of transport once, in the usual order.
fn unique_modes(modes: impl Iterator<Item = TransportMode>) -> Vec<TransportMode> {
    let mut unique_modes: Vec<_> = modes.filter(|mode| *mode != TransportMode::Other).collect();
    unique_modes.sort_unstable();
    unique_modes.dedup();
    unique_modes
}

/// Returns one of our own providers for the tests.
#[cfg(test)]
pub fn built_in_provider(id: &str) -> Option<&'static dyn BuiltInProvider> {
    BUILT_IN_PROVIDERS.into_iter().find(|api| api.id() == id)
}

#[cfg(test)]
mod tests;
