//! Public transport in Stockholm, from Trafiklab's open services for SL. They need no key. A stop has its
//! site number for departures and another id for trips. The times are in Stockholm's time zone, but the
//! answers don't say so.

use super::{
    BuiltInProvider, Credit, first_text, first_time, format_in_zone, get_request, read_items, read_text,
    read_time, unique_modes,
};
use crate::board::{
    Departure, DepartureBoard, FoundJourneys, Goal, Leg, Line, Stop, TransportMode, TripTime,
    direction_number, limit_shape_points, ms_to_minutes,
};
use jiff::{civil::DateTime, tz::TimeZone};
use ostrobar_pill::web::Request;
use serde_json::Value as Json;

pub struct Sl;

const TIME_ZONE: &str = "Europe/Stockholm";
const PLANNER_ADDRESS: &str = "https://journeyplanner.integration.sl.se/v2";

impl BuiltInProvider for Sl {
    fn id(&self) -> &'static str {
        "sl"
    }

    fn name(&self) -> &'static str {
        "SL"
    }

    /// Trafiklab's terms require this text, with a link.
    fn credits(&self) -> &'static [Credit] {
        &[("Based on information from Trafiklab.se (SL)", "https://www.trafiklab.se/")]
    }

    fn board_request(&self, stop: &str) -> Request {
        let site: String = stop.chars().filter(char::is_ascii_digit).collect();
        get_request(
            &format!("https://transport.integration.sl.se/v1/sites/{site}/departures"),
            &[("forecast", "120")],
        )
    }

    fn read_board(&self, answer: &Json) -> Option<DepartureBoard> {
        let time_zone = TimeZone::get(TIME_ZONE).ok()?;
        let read_local_time = |value: &Json| {
            let date_time = value.as_str().and_then(|text| text.parse::<DateTime>().ok());
            date_time
                .and_then(|date_time| date_time.to_zoned_datetime(time_zone.clone()).ok())
                .map_or(0, |zoned_time| zoned_time.timestamp().as_millisecond())
        };
        let read_departure = |entry: &Json| {
            let scheduled = read_local_time(&entry["scheduled"]);
            let expected =
                Some(read_local_time(&entry["expected"])).filter(|time| *time != 0).unwrap_or(scheduled);
            let cancelled = [&entry["state"], &entry["journey"]["state"]]
                .iter()
                .any(|state| read_text(state).to_uppercase().contains("CANCEL"));
            let delay = if scheduled == 0 { 0 } else { ms_to_minutes(expected - scheduled) };
            let direction_name = first_text([&entry["direction"], &entry["destination"]]);
            let direction = entry["direction_code"].as_u64().and_then(|code| u32::try_from(code).ok());
            Departure {
                line: make_line(
                    mode_from_name(&read_text(&entry["line"]["transport_mode"])),
                    read_text(&entry["line"]["designation"]),
                ),
                destination: read_text(&entry["destination"]),
                direction: direction
                    .filter(|code| *code != 0)
                    .unwrap_or_else(|| direction_number(&direction_name)),
                direction_name,
                scheduled,
                expected,
                delay,
                cancelled,
                platform: read_text(&entry["stop_point"]["designation"]),
                disruptions: read_messages(&entry["deviations"]),
                is_off_board: false,
            }
        };
        let entries = answer["departures"].as_array()?;
        Some(DepartureBoard {
            stop_name: entries
                .iter()
                .map(|entry| read_text(&entry["stop_area"]["name"]))
                .find(|name| !name.is_empty())
                .unwrap_or_default(),
            departures: entries.iter().map(read_departure).collect(),
            disruptions: read_messages(&answer["stop_deviations"]),
        })
    }

    fn stops_request(&self, name: &str) -> Request {
        get_request(
            &format!("{PLANNER_ADDRESS}/stop-finder"),
            &[("name_sf", name), ("any_obj_filter_sf", "2"), ("type_sf", "any")],
        )
    }

    fn read_stops(&self, answer: &Json) -> Option<Vec<Stop>> {
        let read_stop = |location: &Json| {
            let properties = &location["properties"];
            // Only a stop with a site number has departures, but a trip can go to any stop.
            let site = read_text(&properties["stopId"])
                .parse::<u64>()
                .ok()
                .and_then(|id| id.checked_sub(18_000_000));
            let (name, locality) = (read_text(&location["name"]), read_text(&properties["mainLocality"]));
            let short_name = name.strip_prefix(&format!("{locality}, ")).filter(|_| !locality.is_empty());
            Stop {
                name: short_name.unwrap_or(&name).into(),
                locality,
                id: site.filter(|site| *site > 0).map(|site| site.to_string()).unwrap_or_default(),
                planner_id: read_text(&location["id"]),
                modes: unique_modes(read_items(&location["productClasses"]).map(mode_from_class)),
            }
        };
        Some(
            answer["locations"]
                .as_array()?
                .iter()
                .filter(|location| location["type"] == "stop")
                .map(read_stop)
                .collect(),
        )
    }

    fn trip_request(
        &self,
        start_id: &str,
        goal: &Goal,
        trip_time: Option<TripTime>,
        _count: usize,
    ) -> Request {
        let (goal_type, destination) = match goal {
            Goal::Stop(id) => ("any", id.clone()),
            Goal::Place { lat, lon } => ("coord", format!("{lon:.6}:{lat:.6}:WGS84[dd.ddddd]")),
        };
        let mut query = vec![
            ("type_origin", "any".to_owned()),
            ("name_origin", start_id.into()),
            // SL allows no more, so the count isn't used.
            ("calc_number_of_trips", "3".into()),
            // Without this, one of them is outside the time that was asked for.
            ("calc_one_direction", "true".into()),
            ("type_destination", goal_type.into()),
            ("name_destination", destination),
        ];
        if let Some(TripTime { wanted_time: requested_at, is_arrival }) = trip_time {
            query.extend([
                ("itd_date", format_in_zone(requested_at, TIME_ZONE, "%Y%m%d")),
                ("itd_time", format_in_zone(requested_at, TIME_ZONE, "%H%M")),
                ("itd_trip_date_time_dep_arr", if is_arrival { "arr" } else { "dep" }.into()),
            ]);
        }
        let query_pairs: Vec<_> = query.iter().map(|(key, value)| (*key, value.as_str())).collect();
        get_request(&format!("{PLANNER_ADDRESS}/trips"), &query_pairs)
    }

    fn read_journeys(&self, answer: &Json) -> Option<FoundJourneys> {
        let read_leg = |leg: &Json| {
            let (transport, origin, destination) =
                (&leg["transportation"], &leg["origin"], &leg["destination"]);
            let product_class = &transport["product"]["class"];
            let read_name = |place: &Json| {
                first_text([&place["parent"]["disassembledName"], &place["disassembledName"], &place["name"]])
            };
            let (scheduled, expected) =
                (read_time(&origin["departureTimePlanned"]), read_time(&origin["departureTimeEstimated"]));
            let read_point = |point: &Json| Some((point[0].as_f64()?, point[1].as_f64()?));
            Leg {
                is_without_transit: transport.as_object().is_none_or(|transport| transport.is_empty())
                    || matches!(product_class.as_u64(), Some(99 | 100 | 107)),
                line: make_line(
                    mode_from_class(product_class),
                    first_text([&transport["disassembledName"], &transport["number"]]),
                ),
                from: read_name(origin),
                to: read_name(destination),
                departs_at: if expected == 0 { scheduled } else { expected },
                arrives_at: first_time([
                    &destination["arrivalTimeEstimated"],
                    &destination["arrivalTimePlanned"],
                ]),
                delay_minutes: if expected == 0 || scheduled == 0 {
                    0
                } else {
                    ms_to_minutes(expected - scheduled)
                },
                shape: limit_shape_points(read_items(&leg["coords"]).filter_map(read_point)),
            }
        };
        let read_journey = |journey: &Json| (read_items(&journey["legs"]).map(read_leg).collect(), None);
        // If there is no trip, the answer is an error without a list. The place may be too near, or SL
        // doesn't go there.
        if answer["journeys"].is_null()
            && read_items(&answer["systemMessages"]).any(|message| message["type"] == "error")
        {
            return Some(FoundJourneys::default());
        }
        Some(answer["journeys"].as_array()?.iter().map(read_journey).collect())
    }

    fn returns_trips_outside_time(&self) -> bool {
        true
    }
}

/// Makes a line. The metro's lines get the colours that people know them by.
fn make_line(mode: TransportMode, name: String) -> Line {
    let color = match name.as_str() {
        _ if mode != TransportMode::Metro => None,
        "10" | "11" => Some("blue"),
        "13" | "14" => Some("red"),
        _ => Some("green"),
    };
    Line { name, mode, theme_color: color.map(Into::into), ..Line::default() }
}

/// Reads the kind of transport as the departures service writes it.
fn mode_from_name(name: &str) -> TransportMode {
    match name {
        "METRO" => TransportMode::Metro,
        "TRAIN" => TransportMode::Train,
        "TRAM" => TransportMode::Tram,
        "BUS" => TransportMode::Bus,
        "SHIP" | "FERRY" => TransportMode::Boat,
        "TAXI" => TransportMode::Taxi,
        _ => TransportMode::Other,
    }
}

/// Reads the kind of transport as the planner writes it.
fn mode_from_class(class: &Json) -> TransportMode {
    match class.as_u64() {
        Some(0 | 1) => TransportMode::Train,
        Some(2) => TransportMode::Metro,
        Some(4) => TransportMode::Tram,
        Some(5 | 7) => TransportMode::Bus,
        Some(9) => TransportMode::Boat,
        Some(10) => TransportMode::Taxi,
        _ => TransportMode::Other,
    }
}

/// Returns each message once, because SL can send the same one twice.
fn read_messages(value: &Json) -> Vec<String> {
    let mut messages: Vec<String> = Vec::new();
    for message in read_items(value).map(|entry| read_text(&entry["message"])) {
        if !message.is_empty() && !messages.contains(&message) {
            messages.push(message);
        }
    }
    messages
}
