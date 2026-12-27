//! Norway, from the national journey planner Entur. It needs no key. Its terms say that the app must give its
//! name in a special header, and that Entur must be credited, under the licence NLOD. A stop has the same id
//! for departures and trips.

use super::{
    BuiltInProvider, Credit, first_time, get_request, read_color, read_items, read_text, read_time,
    unique_modes,
};
use crate::board::{
    Departure, DepartureBoard, FoundJourneys, Goal, Leg, Line, Stop, TransportMode, TripTime,
    direction_number, limit_shape_points, ms_to_minutes,
};
use jiff::Timestamp;
use ostrobar_pill::{polyline, web::Request};
use serde_json::{Value as Json, json};

pub struct Entur;

const CLIENT_HEADER: &str = "ET-Client-Name: ostrobar-departures";

const BOARD_QUERY: &str = "query ($id: String!) { stopPlace(id: $id) { name situations { summary { value } } \
    estimatedCalls(timeRange: 7200, numberOfDepartures: 30) { realtime cancellation aimedDepartureTime \
    expectedDepartureTime destinationDisplay { frontText } quay { publicCode } situations { summary { value } } \
    serviceJourney { journeyPattern { directionType } \
    line { publicCode transportMode presentation { colour textColour } } } } } }";

const TRIP_QUERY: &str = "query ($from: Location!, $to: Location!, $when: DateTime, $arriveBy: Boolean, $count: Int) { \
    trip(from: $from, to: $to, dateTime: $when, arriveBy: $arriveBy, numTripPatterns: $count) { tripPatterns { legs { \
    mode realtime aimedStartTime expectedStartTime expectedEndTime fromPlace { name } toPlace { name } \
    line { publicCode presentation { colour } } pointsOnLink { points } } } } }";

fn graphql_request(query: &str, variables: &Json) -> Request {
    Request {
        address: "https://api.entur.io/journey-planner/v3/graphql".into(),
        headers: vec![CLIENT_HEADER.into()],
        body: Some(json!({ "query": query, "variables": variables }).to_string()),
        ..Request::default()
    }
}

impl BuiltInProvider for Entur {
    fn id(&self) -> &'static str {
        "entur"
    }

    fn name(&self) -> &'static str {
        "Entur"
    }

    fn credits(&self) -> &'static [Credit] {
        &[("Data: Entur (NLOD)", "https://data.norge.no/nlod/no/2.0")]
    }

    fn board_request(&self, stop: &str) -> Request {
        graphql_request(BOARD_QUERY, &json!({ "id": stop }))
    }

    fn read_board(&self, answer: &Json) -> Option<DepartureBoard> {
        let stop = &answer["data"]["stopPlace"];
        let disruptions = read_disruptions(&stop["situations"]);
        let read_departure = |call: &Json| {
            let (journey, is_live) = (&call["serviceJourney"], call["realtime"] == true);
            let (line, destination) = (&journey["line"], read_text(&call["destinationDisplay"]["frontText"]));
            let scheduled = read_time(&call["aimedDepartureTime"]);
            let expected = first_time([&call["expectedDepartureTime"], &call["aimedDepartureTime"]]);
            let mut departure_disruptions = read_disruptions(&call["situations"]);
            departure_disruptions.retain(|disruption| !disruptions.contains(disruption));
            Departure {
                line: Line {
                    name: read_text(&line["publicCode"]),
                    mode: read_mode(&line["transportMode"]),
                    theme_color: None,
                    color: read_color(&line["presentation"]["colour"]),
                    text_color: read_color(&line["presentation"]["textColour"]),
                },
                direction: match journey["journeyPattern"]["directionType"].as_str() {
                    Some("outbound") => 1,
                    Some("inbound") => 2,
                    _ => direction_number(&destination),
                },
                direction_name: destination.clone(),
                destination,
                scheduled,
                expected,
                delay: if is_live { ms_to_minutes(expected - scheduled) } else { 0 },
                cancelled: call["cancellation"] == true,
                platform: read_text(&call["quay"]["publicCode"]),
                disruptions: departure_disruptions,
                is_off_board: false,
            }
        };
        // If the stop doesn't exist, it is null, but there is still a "data" object.
        answer["data"].as_object()?;
        let departures = read_items(&stop["estimatedCalls"]).map(read_departure).collect();
        Some(DepartureBoard { stop_name: read_text(&stop["name"]), departures, disruptions })
    }

    fn stops_request(&self, name: &str) -> Request {
        let query = [("text", name), ("size", "8"), ("layers", "venue"), ("lang", "no")];
        let request = get_request("https://api.entur.io/geocoder/v1/autocomplete", &query);
        Request { headers: vec![CLIENT_HEADER.into()], ..request }
    }

    fn read_stops(&self, answer: &Json) -> Option<Vec<Stop>> {
        let read_stop = |feature: &Json| {
            let properties = &feature["properties"];
            let id = read_text(&properties["id"]);
            let mode_of_category = |category: &Json| {
                let category_name = read_text(category).to_lowercase();
                let contains = |part| category_name.contains(part);
                match () {
                    () if contains("rail") => TransportMode::Train,
                    () if contains("metro") => TransportMode::Metro,
                    () if contains("tram") => TransportMode::Tram,
                    () if contains("ferry") || contains("harbour") => TransportMode::Boat,
                    () if contains("bus") => TransportMode::Bus,
                    () => TransportMode::Other,
                }
            };
            id.starts_with("NSR:StopPlace").then(|| Stop {
                name: read_text(&properties["name"]),
                locality: super::first_text([&properties["locality"], &properties["county"]]),
                planner_id: id.clone(),
                id,
                modes: unique_modes(read_items(&properties["category"]).map(mode_of_category)),
            })
        };
        Some(answer["features"].as_array()?.iter().filter_map(read_stop).collect())
    }

    fn trip_request(
        &self,
        start_id: &str,
        goal: &Goal,
        trip_time: Option<TripTime>,
        count: usize,
    ) -> Request {
        let destination = match goal {
            Goal::Stop(id) => json!({ "place": id }),
            Goal::Place { lat, lon } => json!({ "coordinates": { "latitude": lat, "longitude": lon } }),
        };
        let mut variables = json!({ "from": { "place": start_id }, "to": destination, "count": count });
        if let Some(TripTime { wanted_time: requested_at, is_arrival }) = trip_time {
            variables["when"] =
                json!(Timestamp::from_millisecond(requested_at).unwrap_or_default().to_string());
            variables["arriveBy"] = json!(is_arrival);
        }
        graphql_request(TRIP_QUERY, &variables)
    }

    fn read_journeys(&self, answer: &Json) -> Option<FoundJourneys> {
        let read_leg = |leg: &Json| {
            let is_walk = matches!(leg["mode"].as_str(), Some("foot" | "bicycle" | "car"));
            let line = Line {
                name: read_text(&leg["line"]["publicCode"]),
                mode: read_mode(&leg["mode"]),
                color: read_color(&leg["line"]["presentation"]["colour"]),
                ..Line::default()
            };
            let (scheduled, departs_at) =
                (read_time(&leg["aimedStartTime"]), read_time(&leg["expectedStartTime"]));
            Leg {
                is_without_transit: is_walk,
                line: if is_walk { Line::default() } else { line },
                from: read_text(&leg["fromPlace"]["name"]),
                to: read_text(&leg["toPlace"]["name"]),
                departs_at,
                arrives_at: read_time(&leg["expectedEndTime"]),
                delay_minutes: if leg["realtime"] == true && scheduled != 0 {
                    ms_to_minutes(departs_at - scheduled)
                } else {
                    0
                },
                shape: limit_shape_points(polyline::decode(
                    leg["pointsOnLink"]["points"].as_str().unwrap_or_default(),
                    5,
                )),
            }
        };
        let read_journey = |pattern: &Json| (read_items(&pattern["legs"]).map(read_leg).collect(), None);
        Some(answer["data"]["trip"]["tripPatterns"].as_array()?.iter().map(read_journey).collect())
    }
}

fn read_mode(value: &Json) -> TransportMode {
    match value.as_str() {
        Some("metro") => TransportMode::Metro,
        Some("rail") => TransportMode::Train,
        Some("tram" | "funicular" | "cableway") => TransportMode::Tram,
        Some("bus" | "coach") => TransportMode::Bus,
        Some("water") => TransportMode::Boat,
        _ => TransportMode::Other,
    }
}

fn read_disruptions(situations: &Json) -> Vec<String> {
    read_items(situations)
        .map(|situation| read_text(&situation["summary"][0]["value"]))
        .filter(|note| !note.is_empty())
        .collect()
}
