//! Public transport in Stockholm, from Trafiklab's open services for SL. They need no key. A stop has its
//! site number for departures and another id for trips. The times are in Stockholm's time zone, but the
//! answers don't say so.

use super::{Credit, Source, first, get, in_zone, items, kinds, ms, ms_of, text};
use crate::board::{Board, Departure, Found, Goal, Leg, Line, Mode, Stop, When, direction_of, minutes, thin};
use jiff::{civil::DateTime, tz::TimeZone};
use ostrobar_pill::web::Request;
use serde_json::Value as Json;

pub struct Sl;

const ZONE: &str = "Europe/Stockholm";
const PLANNER: &str = "https://journeyplanner.integration.sl.se/v2";

impl Source for Sl {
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

    fn board(&self, stop: &str) -> Request {
        let site: String = stop.chars().filter(char::is_ascii_digit).collect();
        get(
            &format!("https://transport.integration.sl.se/v1/sites/{site}/departures"),
            &[("forecast", "120")],
        )
    }

    fn read_board(&self, answer: &Json) -> Option<Board> {
        let zone = TimeZone::get(ZONE).ok()?;
        let ms = |of: &Json| {
            let at = of.as_str().and_then(|at| at.parse::<DateTime>().ok());
            at.and_then(|at| at.to_zoned_datetime(zone.clone()).ok())
                .map_or(0, |at| at.timestamp().as_millisecond())
        };
        let one = |x: &Json| {
            let scheduled = ms(&x["scheduled"]);
            let expected = Some(ms(&x["expected"])).filter(|at| *at != 0).unwrap_or(scheduled);
            let cancelled = [&x["state"], &x["journey"]["state"]]
                .iter()
                .any(|state| text(state).to_uppercase().contains("CANCEL"));
            let delay = if scheduled == 0 { 0 } else { minutes(expected - scheduled) };
            let direction_name = first([&x["direction"], &x["destination"]]);
            let direction = x["direction_code"].as_u64().and_then(|code| u32::try_from(code).ok());
            Departure {
                line: line(mode_named(&text(&x["line"]["transport_mode"])), text(&x["line"]["designation"])),
                destination: text(&x["destination"]),
                direction: direction
                    .filter(|code| *code != 0)
                    .unwrap_or_else(|| direction_of(&direction_name)),
                direction_name,
                scheduled,
                expected,
                delay,
                cancelled,
                platform: text(&x["stop_point"]["designation"]),
                notes: messages(&x["deviations"]),
                gone: false,
            }
        };
        let all = answer["departures"].as_array()?;
        Some(Board {
            stop: all
                .iter()
                .map(|x| text(&x["stop_area"]["name"]))
                .find(|n| !n.is_empty())
                .unwrap_or_default(),
            departures: all.iter().map(one).collect(),
            notes: messages(&answer["stop_deviations"]),
        })
    }

    fn stops(&self, name: &str) -> Request {
        get(
            &format!("{PLANNER}/stop-finder"),
            &[("name_sf", name), ("any_obj_filter_sf", "2"), ("type_sf", "any")],
        )
    }

    fn read_stops(&self, answer: &Json) -> Option<Vec<Stop>> {
        let one = |x: &Json| {
            let properties = &x["properties"];
            // Only a stop with a site number has departures, but a trip can go to any stop.
            let site =
                text(&properties["stopId"]).parse::<u64>().ok().and_then(|id| id.checked_sub(18_000_000));
            let (name, locality) = (text(&x["name"]), text(&properties["mainLocality"]));
            let short = name.strip_prefix(&format!("{locality}, ")).filter(|_| !locality.is_empty());
            Stop {
                name: short.unwrap_or(&name).into(),
                locality,
                id: site.filter(|site| *site > 0).map(|site| site.to_string()).unwrap_or_default(),
                trip_id: text(&x["id"]),
                modes: kinds(items(&x["productClasses"]).map(mode)),
            }
        };
        Some(answer["locations"].as_array()?.iter().filter(|x| x["type"] == "stop").map(one).collect())
    }

    fn trip(&self, from: &str, to: &Goal, when: Option<When>) -> Request {
        let (kind, to) = match to {
            Goal::Stop(id) => ("any", id.clone()),
            Goal::Place { lat, lon } => ("coord", format!("{lon:.6}:{lat:.6}:WGS84[dd.ddddd]")),
        };
        let mut asks = vec![
            ("type_origin", "any".to_owned()),
            ("name_origin", from.into()),
            ("calc_number_of_trips", "3".into()),
            ("type_destination", kind.into()),
            ("name_destination", to),
        ];
        if let Some(When { at, arrive }) = when {
            asks.extend([
                ("itd_date", in_zone(at, ZONE, "%Y%m%d")),
                ("itd_time", in_zone(at, ZONE, "%H%M")),
                ("itd_trip_date_time_dep_arr", if arrive { "arr" } else { "dep" }.into()),
            ]);
        }
        let asks: Vec<_> = asks.iter().map(|(key, value)| (*key, value.as_str())).collect();
        get(&format!("{PLANNER}/trips"), &asks)
    }

    fn read_trip(&self, answer: &Json) -> Option<Found> {
        let one = |x: &Json| {
            let (by, from, to) = (&x["transportation"], &x["origin"], &x["destination"]);
            let class = &by["product"]["class"];
            let name =
                |of: &Json| first([&of["parent"]["disassembledName"], &of["disassembledName"], &of["name"]]);
            let (planned, expected) =
                (ms(&from["departureTimePlanned"]), ms(&from["departureTimeEstimated"]));
            let pair = |p: &Json| Some((p[0].as_f64()?, p[1].as_f64()?));
            Leg {
                walk: by.as_object().is_none_or(|by| by.is_empty())
                    || matches!(class.as_u64(), Some(99 | 100 | 107)),
                line: line(mode(class), first([&by["disassembledName"], &by["number"]])),
                from: name(from),
                to: name(to),
                dep: if expected == 0 { planned } else { expected },
                arr: ms_of([&to["arrivalTimeEstimated"], &to["arrivalTimePlanned"]]),
                delay: if expected == 0 || planned == 0 { 0 } else { minutes(expected - planned) },
                shape: thin(items(&x["coords"]).filter_map(pair)),
            }
        };
        let legs = |journey: &Json| (items(&journey["legs"]).map(one).collect(), None);
        // If there is no trip, the answer is an error without a list. The place may be too near, or SL
        // doesn't go there.
        if answer["journeys"].is_null() && items(&answer["systemMessages"]).any(|x| x["type"] == "error") {
            return Some(Found::default());
        }
        Some(answer["journeys"].as_array()?.iter().map(legs).collect())
    }

    fn is_loose(&self) -> bool {
        true
    }
}

/// Makes a line. The metro's lines get the colours that people know them by.
fn line(mode: Mode, name: String) -> Line {
    let color = match name.as_str() {
        _ if mode != Mode::Metro => None,
        "10" | "11" => Some("blue"),
        "13" | "14" => Some("red"),
        _ => Some("green"),
    };
    Line { name, mode, theme_color: color.map(Into::into), ..Line::default() }
}

/// Reads the kind of transport as the departures service writes it.
fn mode_named(name: &str) -> Mode {
    match name {
        "METRO" => Mode::Metro,
        "TRAIN" => Mode::Train,
        "TRAM" => Mode::Tram,
        "BUS" => Mode::Bus,
        "SHIP" | "FERRY" => Mode::Ship,
        "TAXI" => Mode::Taxi,
        _ => Mode::Other,
    }
}

/// Reads the kind of transport as the planner writes it.
fn mode(class: &Json) -> Mode {
    match class.as_u64() {
        Some(0 | 1) => Mode::Train,
        Some(2) => Mode::Metro,
        Some(4) => Mode::Tram,
        Some(5 | 7) => Mode::Bus,
        Some(9) => Mode::Ship,
        Some(10) => Mode::Taxi,
        _ => Mode::Other,
    }
}

/// Returns each message once, because SL can send the same one twice.
fn messages(of: &Json) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for message in items(of).map(|x| text(&x["message"])) {
        if !message.is_empty() && !all.contains(&message) {
            all.push(message);
        }
    }
    all
}
