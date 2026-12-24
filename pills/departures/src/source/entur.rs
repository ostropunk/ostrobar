//! Norway, from the national journey planner Entur. It needs no key. Its terms say that the app must give its
//! name in a special header, and that Entur must be credited, under the licence NLOD. A stop has the same id
//! for departures and trips.

use super::{Credit, Source, color, get, items, kinds, ms, ms_of, text};
use crate::board::{Board, Departure, Found, Goal, Leg, Line, Mode, Stop, When, direction_of, minutes, thin};
use jiff::Timestamp;
use ostrobar_pill::{polyline, web::Request};
use serde_json::{Value as Json, json};

pub struct Entur;

const CLIENT: &str = "ET-Client-Name: ostrobar-departures";

const BOARD: &str = "query ($id: String!) { stopPlace(id: $id) { name situations { summary { value } } \
    estimatedCalls(timeRange: 7200, numberOfDepartures: 30) { realtime cancellation aimedDepartureTime \
    expectedDepartureTime destinationDisplay { frontText } quay { publicCode } situations { summary { value } } \
    serviceJourney { journeyPattern { directionType } \
    line { publicCode transportMode presentation { colour textColour } } } } } }";

const TRIP: &str = "query ($from: Location!, $to: Location!, $when: DateTime, $arriveBy: Boolean) { \
    trip(from: $from, to: $to, dateTime: $when, arriveBy: $arriveBy, numTripPatterns: 3) { tripPatterns { legs { \
    mode realtime aimedStartTime expectedStartTime expectedEndTime fromPlace { name } toPlace { name } \
    line { publicCode presentation { colour } } pointsOnLink { points } } } } }";

fn query(query: &str, variables: &Json) -> Request {
    Request {
        address: "https://api.entur.io/journey-planner/v3/graphql".into(),
        headers: vec![CLIENT.into()],
        body: Some(json!({ "query": query, "variables": variables }).to_string()),
        ..Request::default()
    }
}

impl Source for Entur {
    fn id(&self) -> &'static str {
        "entur"
    }

    fn name(&self) -> &'static str {
        "Entur"
    }

    fn credits(&self) -> &'static [Credit] {
        &[("Data: Entur (NLOD)", "https://data.norge.no/nlod/no/2.0")]
    }

    fn board(&self, stop: &str) -> Request {
        query(BOARD, &json!({ "id": stop }))
    }

    fn read_board(&self, answer: &Json) -> Option<Board> {
        let stop = &answer["data"]["stopPlace"];
        let notes = summaries(&stop["situations"]);
        let one = |x: &Json| {
            let (journey, live) = (&x["serviceJourney"], x["realtime"] == true);
            let (line, to) = (&journey["line"], text(&x["destinationDisplay"]["frontText"]));
            let scheduled = ms(&x["aimedDepartureTime"]);
            let expected = ms_of([&x["expectedDepartureTime"], &x["aimedDepartureTime"]]);
            let mut own = summaries(&x["situations"]);
            own.retain(|note| !notes.contains(note));
            Departure {
                line: Line {
                    name: text(&line["publicCode"]),
                    mode: mode(&line["transportMode"]),
                    theme_color: None,
                    color: color(&line["presentation"]["colour"]),
                    text_color: color(&line["presentation"]["textColour"]),
                },
                direction: match journey["journeyPattern"]["directionType"].as_str() {
                    Some("outbound") => 1,
                    Some("inbound") => 2,
                    _ => direction_of(&to),
                },
                direction_name: to.clone(),
                destination: to,
                scheduled,
                expected,
                delay: if live { minutes(expected - scheduled) } else { 0 },
                cancelled: x["cancellation"] == true,
                platform: text(&x["quay"]["publicCode"]),
                notes: own,
                gone: false,
            }
        };
        // If the stop doesn't exist, it is null, but there is still a "data" object.
        answer["data"].as_object()?;
        let departures = items(&stop["estimatedCalls"]).map(one).collect();
        Some(Board { stop: text(&stop["name"]), departures, notes })
    }

    fn stops(&self, name: &str) -> Request {
        let asks = [("text", name), ("size", "8"), ("layers", "venue"), ("lang", "no")];
        let request = get("https://api.entur.io/geocoder/v1/autocomplete", &asks);
        Request { headers: vec![CLIENT.into()], ..request }
    }

    fn read_stops(&self, answer: &Json) -> Option<Vec<Stop>> {
        let one = |x: &Json| {
            let x = &x["properties"];
            let id = text(&x["id"]);
            let kind = |category: &Json| {
                let category = text(category).to_lowercase();
                let has = |part| category.contains(part);
                match () {
                    () if has("rail") => Mode::Train,
                    () if has("metro") => Mode::Metro,
                    () if has("tram") => Mode::Tram,
                    () if has("ferry") || has("harbour") => Mode::Ship,
                    () if has("bus") => Mode::Bus,
                    () => Mode::Other,
                }
            };
            id.starts_with("NSR:StopPlace").then(|| Stop {
                name: text(&x["name"]),
                locality: super::first([&x["locality"], &x["county"]]),
                trip_id: id.clone(),
                id,
                modes: kinds(items(&x["category"]).map(kind)),
            })
        };
        Some(answer["features"].as_array()?.iter().filter_map(one).collect())
    }

    fn trip(&self, from: &str, to: &Goal, when: Option<When>) -> Request {
        let to = match to {
            Goal::Stop(id) => json!({ "place": id }),
            Goal::Place { lat, lon } => json!({ "coordinates": { "latitude": lat, "longitude": lon } }),
        };
        let mut variables = json!({ "from": { "place": from }, "to": to });
        if let Some(When { at, arrive }) = when {
            variables["when"] = json!(Timestamp::from_millisecond(at).unwrap_or_default().to_string());
            variables["arriveBy"] = json!(arrive);
        }
        query(TRIP, &variables)
    }

    fn read_trip(&self, answer: &Json) -> Option<Found> {
        let one = |x: &Json| {
            let walk = matches!(x["mode"].as_str(), Some("foot" | "bicycle" | "car"));
            let line = Line {
                name: text(&x["line"]["publicCode"]),
                mode: mode(&x["mode"]),
                color: color(&x["line"]["presentation"]["colour"]),
                ..Line::default()
            };
            let (planned, dep) = (ms(&x["aimedStartTime"]), ms(&x["expectedStartTime"]));
            Leg {
                walk,
                line: if walk { Line::default() } else { line },
                from: text(&x["fromPlace"]["name"]),
                to: text(&x["toPlace"]["name"]),
                dep,
                arr: ms(&x["expectedEndTime"]),
                delay: if x["realtime"] == true && planned != 0 { minutes(dep - planned) } else { 0 },
                shape: thin(polyline::decode(x["pointsOnLink"]["points"].as_str().unwrap_or_default(), 5)),
            }
        };
        let legs = |pattern: &Json| (items(&pattern["legs"]).map(one).collect(), None);
        Some(answer["data"]["trip"]["tripPatterns"].as_array()?.iter().map(legs).collect())
    }
}

fn mode(name: &Json) -> Mode {
    match name.as_str() {
        Some("metro") => Mode::Metro,
        Some("rail") => Mode::Train,
        Some("tram" | "funicular" | "cableway") => Mode::Tram,
        Some("bus" | "coach") => Mode::Bus,
        Some("water") => Mode::Ship,
        _ => Mode::Other,
    }
}

fn summaries(of: &Json) -> Vec<String> {
    items(of).map(|x| text(&x["summary"][0]["value"])).filter(|note| !note.is_empty()).collect()
}
