//! Switzerland, from transport.opendata.ch. It needs no key. Many apps share the service, so it must not be
//! asked more often than its data changes, which is every 30 seconds. A stop has the same id for departures
//! and trips. The planner expects times in Swiss time.

use super::{
    BuiltInProvider, Credit, first_text, first_time, format_in_zone, get_request, read_items, read_text,
    read_time, unique_modes,
};
use crate::board::{
    Departure, DepartureBoard, FoundJourneys, Goal, Leg, Line, Stop, TransportMode, TripTime,
    direction_number, limit_shape_points, ms_to_minutes,
};
use ostrobar_pill::web::Request;
use serde_json::Value as Json;

pub struct Swiss;

const TIME_ZONE: &str = "Europe/Zurich";
const API_ADDRESS: &str = "https://transport.opendata.ch/v1";

impl BuiltInProvider for Swiss {
    fn id(&self) -> &'static str {
        "swiss"
    }

    fn name(&self) -> &'static str {
        "transport.opendata.ch"
    }

    fn credits(&self) -> &'static [Credit] {
        &[("Timetable data: opentransportdata.swiss", "https://opentransportdata.swiss/")]
    }

    fn board_request(&self, stop: &str) -> Request {
        get_request(&format!("{API_ADDRESS}/stationboard"), &[("id", stop), ("limit", "30")])
    }

    fn read_board(&self, answer: &Json) -> Option<DepartureBoard> {
        let read_departure = |entry: &Json| {
            let (stop, destination) = (&entry["stop"], read_text(&entry["to"]));
            let (scheduled, forecast) =
                (read_time(&stop["departure"]), read_time(&stop["prognosis"]["departure"]));
            Departure {
                line: read_line(entry),
                direction: direction_number(&destination),
                direction_name: destination.clone(),
                destination,
                scheduled,
                expected: if forecast == 0 { scheduled } else { forecast },
                delay: stop["delay"].as_i64().unwrap_or_default(),
                cancelled: false,
                platform: first_text([&stop["prognosis"]["platform"], &stop["platform"]]),
                disruptions: Vec::new(),
                is_off_board: false,
            }
        };
        Some(DepartureBoard {
            stop_name: read_text(&answer["station"]["name"]),
            departures: answer["stationboard"].as_array()?.iter().map(read_departure).collect(),
            disruptions: Vec::new(),
        })
    }

    fn stops_request(&self, name: &str) -> Request {
        get_request(&format!("{API_ADDRESS}/locations"), &[("query", name), ("type", "station")])
    }

    fn nearby_stops_request(&self, lat: f64, lon: f64) -> Option<Request> {
        let query = [("x", &*lat.to_string()), ("y", &*lon.to_string()), ("type", "station")];
        Some(get_request(&format!("{API_ADDRESS}/locations"), &query))
    }

    fn read_stops(&self, answer: &Json) -> Option<Vec<Stop>> {
        let read_stop = |location: &Json| {
            let id = read_text(&location["id"]);
            // In "Musterstadt, Zoo" the town comes first and then the stop.
            let name = read_text(&location["name"]);
            let (locality, name) = name.split_once(", ").unwrap_or(("", &name));
            let mode = match location["icon"].as_str() {
                Some("train") => TransportMode::Train,
                Some("tram") => TransportMode::Tram,
                Some("bus") => TransportMode::Bus,
                Some("ship") => TransportMode::Boat,
                _ => TransportMode::Other,
            };
            let stop = Stop {
                name: name.into(),
                locality: locality.into(),
                planner_id: id.clone(),
                id,
                modes: unique_modes([mode].into_iter()),
            };
            Some(stop).filter(|stop| !stop.id.is_empty())
        };
        Some(answer["stations"].as_array()?.iter().filter_map(read_stop).collect())
    }

    fn trip_request(
        &self,
        start_id: &str,
        goal: &Goal,
        trip_time: Option<TripTime>,
        count: usize,
    ) -> Request {
        // A place has already been replaced by the stop nearest to it.
        let destination_id = if let Goal::Stop(id) = goal { id.as_str() } else { "" };
        let count = count.to_string();
        let mut query = vec![("from", start_id), ("to", destination_id), ("limit", &count)];
        let (date, time);
        if let Some(TripTime { wanted_time: requested_at, is_arrival }) = trip_time {
            (date, time) = (
                format_in_zone(requested_at, TIME_ZONE, "%Y-%m-%d"),
                format_in_zone(requested_at, TIME_ZONE, "%H:%M"),
            );
            query.extend([
                ("date", date.as_str()),
                ("time", time.as_str()),
                ("isArrivalTime", if is_arrival { "1" } else { "0" }),
            ]);
        }
        get_request(&format!("{API_ADDRESS}/connections"), &query)
    }

    fn read_journeys(&self, answer: &Json) -> Option<FoundJourneys> {
        let read_leg = |section: &Json| {
            let (journey, departure, arrival) =
                (&section["journey"], &section["departure"], &section["arrival"]);
            let (scheduled, forecast) =
                (read_time(&departure["departure"]), read_time(&departure["prognosis"]["departure"]));
            let read_point = |stop: &Json| {
                let coordinate = &stop["station"]["coordinate"];
                Some((coordinate["x"].as_f64()?, coordinate["y"].as_f64()?))
            };
            // The service doesn't give the exact route, so the line on the map goes straight from stop to
            // stop.
            let passed_stops = journey["passList"].as_array().filter(|stops| !stops.is_empty());
            Leg {
                is_without_transit: journey.is_null(),
                line: if journey.is_null() { Line::default() } else { read_line(journey) },
                from: read_text(&departure["station"]["name"]),
                to: read_text(&arrival["station"]["name"]),
                departs_at: if forecast == 0 { scheduled } else { forecast },
                arrives_at: first_time([&arrival["prognosis"]["arrival"], &arrival["arrival"]]),
                delay_minutes: if forecast == 0 || scheduled == 0 {
                    0
                } else {
                    ms_to_minutes(forecast - scheduled)
                },
                shape: match passed_stops {
                    Some(stops) => limit_shape_points(stops.iter().filter_map(read_point)),
                    None => limit_shape_points([departure, arrival].into_iter().filter_map(read_point)),
                },
            }
        };
        let read_journey = |connection: &Json| {
            (
                read_items(&connection["sections"]).map(read_leg).collect(),
                connection["transfers"].as_u64().map(|count| count as usize),
            )
        };
        Some(answer["connections"].as_array()?.iter().map(read_journey).collect())
    }
}

/// Makes a line. Trains are named by category and number, such as "S 12", and trams and buses by their
/// number. A number with five digits or more belongs to the single train and not to a line, so it is left
/// out.
fn read_line(journey: &Json) -> Line {
    let (category, number) = (read_text(&journey["category"]), read_text(&journey["number"]));
    let is_trip_number = number.len() >= 5 && number.bytes().all(|byte| byte.is_ascii_digit());
    let line_number = if is_trip_number { "" } else { number.as_str() };
    let mode = mode_of_category(&category);
    let name = match mode {
        TransportMode::Train | TransportMode::Other => format!("{category} {line_number}").trim().to_owned(),
        _ if line_number.is_empty() => category,
        _ => line_number.into(),
    };
    Line { name, mode, ..Line::default() }
}

fn mode_of_category(category: &str) -> TransportMode {
    match category.to_uppercase().as_str() {
        "S" | "SN" | "R" | "RE" | "IR" | "IC" | "ICE" | "EC" | "EN" | "NJ" | "TGV" | "RJ" | "RJX" | "PE"
        | "IRE" | "D" | "EXT" | "TER" => TransportMode::Train,
        "T" | "TRAM" | "FUN" | "CC" => TransportMode::Tram,
        "B" | "BUS" | "NFB" | "NFO" | "BN" | "EV" => TransportMode::Bus,
        "M" => TransportMode::Metro,
        "BAT" | "BAV" | "FAE" => TransportMode::Boat,
        _ => TransportMode::Other,
    }
}
