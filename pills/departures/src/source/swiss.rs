//! Switzerland, from transport.opendata.ch. It needs no key. Many apps share the service, so it must not be
//! asked more often than its data changes, which is every 30 seconds. A stop has the same id for departures
//! and trips. The planner expects times in Swiss time.

use super::{Credit, Source, first, get, in_zone, items, kinds, ms, ms_of, text};
use crate::board::{Board, Departure, Found, Goal, Leg, Line, Mode, Stop, When, direction_of, minutes, thin};
use ostrobar_pill::web::Request;
use serde_json::Value as Json;

pub struct Swiss;

const ZONE: &str = "Europe/Zurich";
const API: &str = "https://transport.opendata.ch/v1";

impl Source for Swiss {
    fn id(&self) -> &'static str {
        "swiss"
    }

    fn name(&self) -> &'static str {
        "transport.opendata.ch"
    }

    fn credits(&self) -> &'static [Credit] {
        &[("Timetable data: opentransportdata.swiss", "https://opentransportdata.swiss/")]
    }

    fn board(&self, stop: &str) -> Request {
        get(&format!("{API}/stationboard"), &[("id", stop), ("limit", "30")])
    }

    fn read_board(&self, answer: &Json) -> Option<Board> {
        let one = |x: &Json| {
            let (stop, to) = (&x["stop"], text(&x["to"]));
            let (scheduled, forecast) = (ms(&stop["departure"]), ms(&stop["prognosis"]["departure"]));
            Departure {
                line: line(x),
                direction: direction_of(&to),
                direction_name: to.clone(),
                destination: to,
                scheduled,
                expected: if forecast == 0 { scheduled } else { forecast },
                delay: stop["delay"].as_i64().unwrap_or_default(),
                cancelled: false,
                platform: first([&stop["prognosis"]["platform"], &stop["platform"]]),
                notes: Vec::new(),
                gone: false,
            }
        };
        Some(Board {
            stop: text(&answer["station"]["name"]),
            departures: answer["stationboard"].as_array()?.iter().map(one).collect(),
            notes: Vec::new(),
        })
    }

    fn stops(&self, name: &str) -> Request {
        get(&format!("{API}/locations"), &[("query", name), ("type", "station")])
    }

    fn stops_near(&self, lat: f64, lon: f64) -> Option<Request> {
        let asks = [("x", &*lat.to_string()), ("y", &*lon.to_string()), ("type", "station")];
        Some(get(&format!("{API}/locations"), &asks))
    }

    fn read_stops(&self, answer: &Json) -> Option<Vec<Stop>> {
        let one = |x: &Json| {
            let id = text(&x["id"]);
            // In "Zürich, Zoo" the town comes first and then the stop.
            let name = text(&x["name"]);
            let (locality, name) = name.split_once(", ").unwrap_or(("", &name));
            let mode = match x["icon"].as_str() {
                Some("train") => Mode::Train,
                Some("tram") => Mode::Tram,
                Some("bus") => Mode::Bus,
                Some("ship") => Mode::Ship,
                _ => Mode::Other,
            };
            let stop = Stop {
                name: name.into(),
                locality: locality.into(),
                trip_id: id.clone(),
                id,
                modes: kinds([mode].into_iter()),
            };
            Some(stop).filter(|stop| !stop.id.is_empty())
        };
        Some(answer["stations"].as_array()?.iter().filter_map(one).collect())
    }

    fn trip(&self, from: &str, to: &Goal, when: Option<When>) -> Request {
        // A place has already been replaced by the stop nearest to it.
        let to = if let Goal::Stop(id) = to { id.as_str() } else { "" };
        let mut asks = vec![("from", from), ("to", to), ("limit", "3")];
        let (date, time);
        if let Some(When { at, arrive }) = when {
            (date, time) = (in_zone(at, ZONE, "%Y-%m-%d"), in_zone(at, ZONE, "%H:%M"));
            asks.extend([
                ("date", date.as_str()),
                ("time", time.as_str()),
                ("isArrivalTime", if arrive { "1" } else { "0" }),
            ]);
        }
        get(&format!("{API}/connections"), &asks)
    }

    fn read_trip(&self, answer: &Json) -> Option<Found> {
        let one = |x: &Json| {
            let (by, from, to) = (&x["journey"], &x["departure"], &x["arrival"]);
            let (planned, forecast) = (ms(&from["departure"]), ms(&from["prognosis"]["departure"]));
            let point = |stop: &Json| {
                let at = &stop["station"]["coordinate"];
                Some((at["x"].as_f64()?, at["y"].as_f64()?))
            };
            // The service doesn't give the exact route, so the line on the map goes straight from stop to
            // stop.
            let passed = by["passList"].as_array().filter(|all| !all.is_empty());
            Leg {
                walk: by.is_null(),
                line: if by.is_null() { Line::default() } else { line(by) },
                from: text(&from["station"]["name"]),
                to: text(&to["station"]["name"]),
                dep: if forecast == 0 { planned } else { forecast },
                arr: ms_of([&to["prognosis"]["arrival"], &to["arrival"]]),
                delay: if forecast == 0 || planned == 0 { 0 } else { minutes(forecast - planned) },
                shape: match passed {
                    Some(all) => thin(all.iter().filter_map(point)),
                    None => thin([from, to].into_iter().filter_map(point)),
                },
            }
        };
        let legs = |x: &Json| {
            (items(&x["sections"]).map(one).collect(), x["transfers"].as_u64().map(|n| n as usize))
        };
        Some(answer["connections"].as_array()?.iter().map(legs).collect())
    }
}

/// Makes a line. Trains are named by category and number, such as "S 12", and trams and buses by their
/// number. A number with five digits or more belongs to the single train and not to a line, so it is left
/// out.
fn line(of: &Json) -> Line {
    let (category, number) = (text(&of["category"]), text(&of["number"]));
    let own = number.len() >= 5 && number.bytes().all(|b| b.is_ascii_digit());
    let number = if own { "" } else { number.as_str() };
    let mode = mode(&category);
    let name = match mode {
        Mode::Train | Mode::Other => format!("{category} {number}").trim().to_owned(),
        _ if number.is_empty() => category,
        _ => number.into(),
    };
    Line { name, mode, ..Line::default() }
}

fn mode(category: &str) -> Mode {
    match category.to_uppercase().as_str() {
        "S" | "SN" | "R" | "RE" | "IR" | "IC" | "ICE" | "EC" | "EN" | "NJ" | "TGV" | "RJ" | "RJX" | "PE"
        | "IRE" | "D" | "EXT" | "TER" => Mode::Train,
        "T" | "TRAM" | "FUN" | "CC" => Mode::Tram,
        "B" | "BUS" | "NFB" | "NFO" | "BN" | "EV" => Mode::Bus,
        "M" => Mode::Metro,
        "BAT" | "BAV" | "FAE" => Mode::Ship,
        _ => Mode::Other,
    }
}
