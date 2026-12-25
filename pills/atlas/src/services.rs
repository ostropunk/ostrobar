//! Asks services on the internet about places, with Photon and Nominatim, and about routes, with Valhalla and
//! Transitous. Each is told which program is asking, and nothing about the user except the places themselves.

use crate::{
    chart::Point,
    tiles::{Credit, OSM_CREDIT},
};
use jiff::Timestamp;
pub use ostrobar_pill::places::FoundPlace;
use ostrobar_pill::{
    places, polyline,
    texts::{first_filled, join_filled},
    web,
};
use serde_json::{Value as Json, json};
use std::{
    sync::Mutex,
    thread,
    time::{Duration, Instant},
};

const NOMINATIM: &str = "https://nominatim.openstreetmap.org/reverse";
const VALHALLA: &str = "https://valhalla1.openstreetmap.de/route";
const TRANSITOUS: &str = "https://api.transitous.org/api/v6/plan";
/// The most places that a search returns.
const MAX_PLACES: usize = 8;
/// The shortest time between two questions to Nominatim, which allows one per second.
const MIN_NOMINATIM_INTERVAL: Duration = Duration::from_millis(1100);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TravelMode {
    Car,
    Bike,
    Walk,
    Transit,
}

impl TravelMode {
    pub const ALL: [Self; 4] = [Self::Car, Self::Bike, Self::Walk, Self::Transit];

    /// Returns the name that other pills and this pill's own actions use for it.
    pub fn id(self) -> &'static str {
        match self {
            Self::Car => "car",
            Self::Bike => "bike",
            Self::Walk => "walk",
            Self::Transit => "transit",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.id() == id)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum RouteStep {
    /// An instruction, and for how many metres it holds.
    Turn(String, f64),
    /// Where to walk, and when. The text is empty if it is the destination itself.
    Walk(String, Option<i64>),
    Ride {
        line: String,
        headsign: String,
        from: String,
        to: String,
        starts_at: Option<i64>,
    },
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Route {
    /// In metres. 0 if it isn't known.
    pub distance_metres: f64,
    /// In seconds.
    pub duration_seconds: i64,
    pub shape: Vec<Point>,
    pub steps: Vec<RouteStep>,
    /// When to leave, in milliseconds. None if it isn't known.
    pub starts_at: Option<i64>,
    pub credits: Vec<Credit>,
}

/// The error is a text for the log. The card says it in the user's own language.
type ServiceResult<T> = Result<T, String>;

fn get_json(address: &str) -> ServiceResult<Json> {
    let text = web::get(address, &web::user_agent("atlas")).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|_| "the answer isn't JSON".into())
}

fn text_value(json: &Json) -> &str {
    json.as_str().unwrap_or_default()
}

/// Searches for places by the typed text, with nearby places first.
pub fn search_places(text: &str, near: Point, language: &str) -> ServiceResult<Vec<FoundPlace>> {
    places::search(text, Some(near), language, MAX_PLACES, &web::user_agent("atlas"))
}

/// Returns what is at a point. Returns None if nothing there has a name.
pub fn find_place_at(point: Point, language: &str) -> ServiceResult<Option<FoundPlace>> {
    static LAST_REQUEST_AT: Mutex<Option<Instant>> = Mutex::new(None);
    {
        let mut last_request_at = LAST_REQUEST_AT.lock().unwrap_or_else(|e| e.into_inner());
        let remaining_wait = last_request_at
            .map_or(Duration::ZERO, |time| MIN_NOMINATIM_INTERVAL.saturating_sub(time.elapsed()));
        thread::sleep(remaining_wait);
        *last_request_at = Some(Instant::now());
    }
    let (lat, lon) = point;
    let query = format!(
        "lat={lat}&lon={lon}&format=jsonv2&zoom=18&accept-language={}",
        web::percent_encode(language)
    );
    Ok(place_from_answer(&get_json(&format!("{NOMINATIM}?{query}"))?, point))
}

fn place_from_answer(answer: &Json, point: Point) -> Option<FoundPlace> {
    let address = &answer["address"];
    let address_part = |key: &str| text_value(&address[key]);
    let street = join_filled([address_part("road"), address_part("house_number")], " ");
    let first_part = text_value(&answer["display_name"]).split(',').next().unwrap_or_default();
    let name = first_filled([text_value(&answer["name"]), &street, first_part]).to_owned();
    let street = if text_value(&answer["name"]).is_empty() { "" } else { &street };
    let town = first_filled([address_part("city"), address_part("town"), address_part("village")]);
    let detail = join_filled([street, town, address_part("country")], ", ");
    (!name.is_empty()).then_some(FoundPlace { point, name, detail })
}

/// Finds a route. `arrive_by` is when to be there at the latest, in milliseconds. If the route has no shape,
/// there is no way to get there.
pub fn find_route(
    start: Point,
    destination: Point,
    mode: TravelMode,
    language: &str,
    arrive_by: Option<i64>,
) -> ServiceResult<Route> {
    match mode {
        TravelMode::Transit => {
            let mut address = format!(
                "{TRANSITOUS}?fromPlace={},{}&toPlace={},{}&language={}",
                start.0,
                start.1,
                destination.0,
                destination.1,
                web::percent_encode(language)
            );
            if let Some(latest_arrival) = arrive_by.and_then(|time| Timestamp::from_second(time / 1000).ok())
            {
                address +=
                    &format!("&time={}&arriveBy=true", web::percent_encode(&latest_arrival.to_string()));
            }
            Ok(route_by_transit(&get_json(&address)?, arrive_by))
        }
        _ => {
            let costing = match mode {
                TravelMode::Car => "auto",
                TravelMode::Bike => "bicycle",
                _ => "pedestrian",
            };
            let location = |point: Point| json!({ "lat": point.0, "lon": point.1 });
            let request = json!({
                "locations": [location(start), location(destination)],
                "costing": costing,
                "units": "kilometers",
                "language": instruction_language(language),
            });
            let answer = get_json(&format!("{VALHALLA}?json={}", web::percent_encode(&request.to_string())))?;
            let mut route = route_by_road(&answer);
            route.starts_at = arrive_by.map(|time| time - route.duration_seconds * 1000);
            Ok(route)
        }
    }
}

/// Returns the language that Valhalla writes its instructions in, by Valhalla's own name for it. That is
/// English if it doesn't know the user's language.
fn instruction_language(language: &str) -> &'static str {
    const LANGUAGES: [&str; 13] = [
        "en-US", "sv-SE", "da-DK", "nb-NO", "fi-FI", "de-DE", "fr-FR", "it-IT", "es-ES", "pt-PT", "pl-PL",
        "ro-RO", "ja-JP",
    ];
    LANGUAGES.into_iter().find(|supported| supported.get(..2) == language.get(..2)).unwrap_or(LANGUAGES[0])
}

fn route_by_road(answer: &Json) -> Route {
    let trip = &answer["trip"];
    let mut route = Route {
        distance_metres: trip["summary"]["length"].as_f64().unwrap_or_default() * 1000.0,
        duration_seconds: trip["summary"]["time"].as_f64().unwrap_or_default().round() as i64,
        credits: vec![OSM_CREDIT, ("Routes: Valhalla (FOSSGIS)", "https://valhalla1.openstreetmap.de/")],
        ..Route::default()
    };
    for leg in trip["legs"].as_array().into_iter().flatten() {
        route.shape.extend(polyline::decode(text_value(&leg["shape"]), 6));
        let turns = leg["maneuvers"].as_array().into_iter().flatten();
        route.steps.extend(turns.map(|turn| {
            let metres = turn["length"].as_f64().unwrap_or_default() * 1000.0;
            RouteStep::Turn(text_value(&turn["instruction"]).into(), metres)
        }));
    }
    route
}

fn time_ms(json: &Json) -> Option<i64> {
    json.as_str()?.parse::<Timestamp>().ok().map(Timestamp::as_millisecond)
}

/// Returns the first trip in the answer, or with `arrive_by` the one that leaves last of those that are there in
/// time.
fn route_by_transit(answer: &Json, arrive_by: Option<i64>) -> Route {
    let trips = answer["itineraries"].as_array().into_iter().flatten();
    let trip = match arrive_by {
        None => trips.into_iter().next(),
        Some(latest_arrival) => trips
            .filter(|trip| time_ms(&trip["endTime"]).is_some_and(|end| end <= latest_arrival))
            .max_by_key(|trip| time_ms(&trip["startTime"])),
    };
    let Some(trip) = trip else { return Route::default() };
    let mut route = Route {
        duration_seconds: trip["duration"].as_f64().unwrap_or_default().round() as i64,
        starts_at: time_ms(&trip["startTime"]),
        credits: vec![("Data: Transitous", "https://transitous.org/sources/"), OSM_CREDIT],
        ..Route::default()
    };
    // The two ends of the trip have no real names in the answer.
    let stop_name = |json: &Json| match text_value(&json["name"]) {
        "START" | "END" => String::new(),
        name => name.into(),
    };
    for leg in trip["legs"].as_array().into_iter().flatten() {
        let shape = &leg["legGeometry"];
        let precision = shape["precision"].as_u64().unwrap_or(6);
        route.shape.extend(polyline::decode(text_value(&shape["points"]), precision as i32));
        let (to, starts_at) = (stop_name(&leg["to"]), time_ms(&leg["startTime"]));
        route.steps.push(if text_value(&leg["mode"]) == "WALK" {
            RouteStep::Walk(to, starts_at)
        } else {
            RouteStep::Ride {
                line: first_filled([text_value(&leg["routeShortName"]), text_value(&leg["displayName"])])
                    .into(),
                headsign: text_value(&leg["headsign"]).into(),
                from: stop_name(&leg["from"]),
                to,
                starts_at,
            }
        });
    }
    route
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_without_a_name_is_no_place() {
        assert_eq!(place_from_answer(&json!({ "error": "Unable to geocode" }), (0.0, 0.0)), None);
    }

    #[test]
    fn the_last_trip_that_arrives_in_time_is_chosen() {
        let make_trip = |start: &str, end: &str| {
            json!({ "startTime": start, "endTime": end, "duration": 600, "legs": [
            { "mode": "WALK", "from": { "name": "START" }, "to": { "name": "Stop" }, "startTime": start },
            { "mode": "BUS", "routeShortName": "4", "headsign": "Centre", "from": { "name": "Stop" }, "to": { "name": "END" } },
        ] })
        };
        let answer = json!({ "itineraries": [
            make_trip("2026-12-04T07:00:00Z", "2026-12-04T07:10:00Z"),
            make_trip("2026-12-04T07:20:00Z", "2026-12-04T07:30:00Z"),
            make_trip("2026-12-04T07:40:00Z", "2026-12-04T07:50:00Z"),
        ] });
        let latest_arrival = "2026-12-04T07:35:00Z".parse::<Timestamp>().expect("a time").as_millisecond();
        let route = route_by_transit(&answer, Some(latest_arrival));
        assert_eq!(route.starts_at, time_ms(&json!("2026-12-04T07:20:00Z")));
        assert!(matches!(&route.steps[0], RouteStep::Walk(to, Some(_)) if to == "Stop"));
        assert!(matches!(&route.steps[1], RouteStep::Ride { line, to, .. } if line == "4" && to.is_empty()));
        assert_eq!(route_by_transit(&answer, Some(0)), Route::default());
    }

    #[test]
    fn a_route_by_road() {
        let answer = json!({ "trip": { "summary": { "length": 1.2, "time": 300.4 }, "legs": [
            { "shape": "_p~iF~ps|U", "maneuvers": [{ "instruction": "Turn left", "length": 0.3 }] } ] } });
        let route = route_by_road(&answer);
        assert_eq!((route.distance_metres, route.duration_seconds, route.shape.len()), (1200.0, 300, 1));
        assert_eq!(route.steps, [RouteStep::Turn("Turn left".into(), 300.0)]);
        assert_eq!((instruction_language("sv"), instruction_language("is")), ("sv-SE", "en-US"));
    }
}
