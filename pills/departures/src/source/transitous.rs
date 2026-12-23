//! Many countries, from Transitous, where volunteers run a planner on the transport companies' open data. Its
//! terms say that every request must name the app and a contact, that its sources and OpenStreetMap must be
//! linked to, and that it must not be asked too often. A stop has the same id for departures and trips.

use super::{Credit, Rates, Source, color, first, get, items, kinds, ms, ms_of, text};
use crate::board::{
    Board, Departure, Found, Goal, Leg, Line, Mode, Stop, When, direction_of, minutes, polyline, thin,
};
use jiff::Timestamp;
use ostrobar_pill::web::Request;
use serde_json::Value as Json;

pub struct Transitous;

const API: &str = "https://api.transitous.org/api";

impl Source for Transitous {
    fn id(&self) -> &'static str {
        "transitous"
    }

    fn name(&self) -> &'static str {
        "Transitous"
    }

    fn credits(&self) -> &'static [Credit] {
        &[
            ("Data: Transitous", "https://transitous.org/sources/"),
            ("© OpenStreetMap contributors", "https://www.openstreetmap.org/copyright"),
        ]
    }

    fn rates(&self) -> Rates {
        Rates { open: 60, near: 120, far: 300 }
    }

    fn board(&self, stop: &str) -> Request {
        get(&format!("{API}/v6/stoptimes"), &[("stopId", stop), ("n", "30"), ("withAlerts", "true")])
    }

    fn read_board(&self, answer: &Json) -> Option<Board> {
        let one = |x: &Json| {
            let (place, live) = (&x["place"], x["realTime"] == true);
            let to = first([&x["headsign"], &x["tripTo"]["name"]]);
            let scheduled = ms(&place["scheduledDeparture"]);
            let expected = ms_of([&place["departure"], &place["scheduledDeparture"]]);
            // The direction is "0" or "1", and some countries' data has none.
            let direction = x["directionId"].as_str().and_then(|id| id.parse::<u32>().ok());
            Departure {
                line: line(x),
                direction: direction.map_or_else(|| direction_of(&to), |id| id.saturating_add(1)),
                direction_name: to.clone(),
                destination: to,
                scheduled,
                expected,
                delay: if live && scheduled != 0 { minutes(expected - scheduled) } else { 0 },
                cancelled: x["cancelled"] == true || x["tripCancelled"] == true,
                platform: first([&place["track"], &place["scheduledTrack"]]),
                notes: alerts(&place["alerts"]),
                gone: false,
            }
        };
        let all = answer["stopTimes"].as_array()?;
        let mut departures: Vec<_> = all.iter().map(one).collect();
        // A message that more than two departures have is about the stop itself.
        let mut notes: Vec<String> = Vec::new();
        for note in departures.iter().flat_map(|d| &d.notes) {
            if !notes.contains(note) && departures.iter().filter(|d| d.notes.contains(note)).count() > 2 {
                notes.push(note.clone());
            }
        }
        departures.iter_mut().for_each(|d| d.notes.retain(|note| !notes.contains(note)));
        let stop = all.iter().map(|x| text(&x["place"]["name"])).find(|name| !name.is_empty());
        Some(Board { stop: stop.unwrap_or_default(), departures, notes })
    }

    fn stops(&self, name: &str) -> Request {
        get(&format!("{API}/v1/geocode"), &[("text", name), ("type", "STOP")])
    }

    fn read_stops(&self, answer: &Json) -> Option<Vec<Stop>> {
        let one = |x: &Json| {
            let id = text(&x["id"]);
            // The locality is the area that the answer marks as the default. If there is none, it is the area
            // whose level is nearest to 7, which is a municipality.
            let areas = || items(&x["areas"]).filter(|area| !text(&area["name"]).is_empty());
            let near = |area: &&Json| (area["adminLevel"].as_f64().unwrap_or_default() as i64 - 7).abs();
            let area = areas().find(|area| area["default"] == true).or_else(|| areas().min_by_key(near));
            let stop = Stop {
                name: text(&x["name"]),
                locality: area.map(|area| text(&area["name"])).unwrap_or_default(),
                trip_id: id.clone(),
                id,
                modes: kinds(items(&x["modes"]).map(mode)),
            };
            Some(stop).filter(|stop| x["type"] == "STOP" && !stop.id.is_empty())
        };
        Some(answer.as_array()?.iter().filter_map(one).collect())
    }

    fn trip(&self, from: &str, to: &Goal, when: Option<When>) -> Request {
        let to = match to {
            Goal::Stop(id) => id.clone(),
            Goal::Place { lat, lon } => format!("{lat},{lon}"),
        };
        let mut asks = vec![
            ("fromPlace", from),
            ("toPlace", &to),
            ("numItineraries", "3"),
            ("detailedTransfers", "false"),
        ];
        let time;
        if let Some(When { at, arrive }) = when {
            time = Timestamp::from_millisecond(at).unwrap_or_default().to_string();
            asks.extend([("time", time.as_str()), ("arriveBy", if arrive { "true" } else { "false" })]);
        }
        get(&format!("{API}/v6/plan"), &asks)
    }

    fn read_trip(&self, answer: &Json) -> Option<Found> {
        let one = |x: &Json| {
            let walk = matches!(x["mode"].as_str(), Some("WALK" | "BIKE" | "CAR" | "RENTAL"));
            let (planned, dep) = (ms(&x["scheduledStartTime"]), ms(&x["startTime"]));
            let way = &x["legGeometry"];
            let precision = way["precision"].as_i64().unwrap_or(6).clamp(1, 9) as i32;
            Leg {
                walk,
                line: if walk { Line::default() } else { Line { text_color: None, ..line(x) } },
                from: text(&x["from"]["name"]),
                to: text(&x["to"]["name"]),
                dep,
                arr: ms(&x["endTime"]),
                delay: if x["realTime"] == true && planned != 0 { minutes(dep - planned) } else { 0 },
                shape: thin(polyline(way["points"].as_str().unwrap_or_default(), precision)),
            }
        };
        let legs = |way: &Json| (items(&way["legs"]).map(one).collect(), None);
        Some(answer["itineraries"].as_array()?.iter().map(legs).collect())
    }
}

fn line(of: &Json) -> Line {
    Line {
        name: first([&of["routeShortName"], &of["displayName"], &of["tripShortName"]]),
        mode: mode(&of["mode"]),
        theme_color: None,
        color: color(&of["routeColor"]),
        text_color: color(&of["routeTextColor"]),
    }
}

fn mode(name: &Json) -> Mode {
    match name.as_str() {
        Some("SUBWAY" | "METRO") => Mode::Metro,
        Some(
            "RAIL" | "SUBURBAN" | "REGIONAL_RAIL" | "REGIONAL_FAST_RAIL" | "LONG_DISTANCE" | "HIGHSPEED_RAIL"
            | "NIGHT_RAIL",
        ) => Mode::Train,
        Some("TRAM" | "FUNICULAR") => Mode::Tram,
        Some("BUS" | "COACH") => Mode::Bus,
        Some("FERRY") => Mode::Ship,
        _ => Mode::Other,
    }
}

fn alerts(of: &Json) -> Vec<String> {
    items(of).map(|x| first([&x["headerText"], &x["descriptionText"]])).filter(|a| !a.is_empty()).collect()
}
