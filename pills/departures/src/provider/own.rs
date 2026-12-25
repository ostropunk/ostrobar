//! Reads the answers from one of the user's own providers: docs/reference/providers.md. The values are
//! checked, because the program may be anything.

use super::read_items;
use crate::board::{
    Departure, DepartureBoard, FoundJourneys, Goal, Leg, Line, Stop, TransportMode, TripTime,
    direction_number, limit_shape_points, ms_to_minutes,
};
use serde_json::{Value as Json, json};

/// The most departures, journeys and legs that are read. The bar refuses a card with too many parts.
const MAX_ITEMS: usize = 100;
/// The most letters in a text.
const MAX_TEXT_CHARACTERS: usize = 300;

pub fn read_stops(answer: &Json) -> Option<Vec<Stop>> {
    let read_stop = |value: &Json| {
        let (id, name) = (read_text(&value["id"]), read_text(&value["name"]));
        let modes = super::unique_modes(read_items(&value["modes"]).map(read_mode));
        let stop = Stop { planner_id: id.clone(), id, name, locality: read_text(&value["locality"]), modes };
        Some(stop).filter(|stop| !stop.id.is_empty() && !stop.name.is_empty())
    };
    Some(answer["stops"].as_array()?.iter().filter_map(read_stop).collect())
}

pub fn read_board(answer: &Json) -> Option<DepartureBoard> {
    let mut departures: Vec<_> = answer["departures"].as_array()?.iter().filter_map(read_departure).collect();
    departures.sort_by_key(|departure| departure.expected);
    departures.truncate(MAX_ITEMS);
    Some(DepartureBoard {
        stop_name: read_text(&answer["stop"]),
        departures,
        disruptions: read_disruptions(&answer["disruptions"]),
    })
}

fn read_departure(value: &Json) -> Option<Departure> {
    let scheduled = read_time(&value["at"])?;
    let expected = read_time(&value["expected"]).unwrap_or(scheduled);
    let destination = read_text(&value["destination"]);
    let given_direction_name = read_text(&value["directionName"]);
    let direction_name =
        if given_direction_name.is_empty() { destination.clone() } else { given_direction_name };
    // 0 means both directions in the card.
    let direction = value["direction"]
        .as_u64()
        .and_then(|number| u32::try_from(number).ok())
        .filter(|number| *number > 0);
    Some(Departure {
        line: read_line(&value["line"]),
        direction: direction.unwrap_or_else(|| direction_number(&direction_name)),
        direction_name,
        destination,
        scheduled,
        expected,
        delay: ms_to_minutes(expected - scheduled),
        cancelled: value["cancelled"] == true,
        platform: read_text(&value["platform"]),
        disruptions: read_disruptions(&value["disruptions"]),
        is_off_board: false,
    })
}

/// Returns what the question about a trip is about.
pub fn trip_question(start_id: &str, goal: &Goal, trip_time: Option<TripTime>) -> Json {
    let destination = match goal {
        Goal::Stop(id) => json!({ "stop": id }),
        Goal::Place { lat, lon } => json!({ "lat": lat, "lon": lon }),
    };
    let mut question = json!({ "from": start_id, "to": destination });
    if let Some(TripTime { wanted_time: requested_at, is_arrival }) = trip_time {
        question["at"] = requested_at.into();
        question["arrive"] = is_arrival.into();
    }
    question
}

/// Reads the journeys. One with a leg that can't be read is left out, because it would be wrong without it.
pub fn read_trip(answer: &Json) -> Option<FoundJourneys> {
    let read_journey = |value: &Json| {
        let legs: Option<Vec<_>> = value["legs"].as_array()?.iter().take(MAX_ITEMS).map(read_leg).collect();
        legs.filter(|legs| !legs.is_empty()).map(|legs| (legs, None))
    };
    Some(answer["journeys"].as_array()?.iter().filter_map(read_journey).take(MAX_ITEMS).collect())
}

fn read_leg(value: &Json) -> Option<Leg> {
    let (departs_at, arrives_at) = (read_time(&value["leaves"])?, read_time(&value["arrives"])?);
    if arrives_at < departs_at {
        return None;
    }
    let read_point = |pair: &Json| {
        let (lat, lon) = (pair[0].as_f64()?, pair[1].as_f64()?);
        (lat.abs() <= 90.0 && lon.abs() <= 180.0).then_some((lat, lon))
    };
    Some(Leg {
        is_without_transit: value["walk"] == true,
        line: read_line(&value["line"]),
        from: read_text(&value["from"]),
        to: read_text(&value["to"]),
        departs_at,
        arrives_at,
        delay_minutes: value["delay"].as_i64().filter(|minutes| minutes.abs() < 24 * 60).unwrap_or_default(),
        shape: limit_shape_points(read_items(&value["shape"]).filter_map(read_point)),
    })
}

fn read_text(value: &Json) -> String {
    super::read_text(value).chars().take(MAX_TEXT_CHARACTERS).collect()
}

/// Reads a time in milliseconds since 1970, up to the year 2200.
fn read_time(value: &Json) -> Option<i64> {
    value.as_i64().filter(|time| (1..7_258_118_400_000).contains(time))
}

fn read_line(value: &Json) -> Line {
    let read_color = |key: &str| {
        let hex = value[key].as_str()?.strip_prefix('#')?;
        super::read_color(&hex.into())
    };
    Line {
        name: read_text(&value["name"]),
        mode: read_mode(&value["mode"]),
        theme_color: None,
        color: read_color("color"),
        text_color: read_color("textColor"),
    }
}

fn read_mode(value: &Json) -> TransportMode {
    match value.as_str() {
        Some("metro") => TransportMode::Metro,
        Some("train") => TransportMode::Train,
        Some("tram") => TransportMode::Tram,
        Some("bus") => TransportMode::Bus,
        Some("boat") => TransportMode::Boat,
        Some("taxi") => TransportMode::Taxi,
        _ => TransportMode::Other,
    }
}

fn read_disruptions(value: &Json) -> Vec<String> {
    read_items(value).map(read_text).filter(|note| !note.is_empty()).take(5).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEPARTS_AT: i64 = 1_797_508_800_000;

    #[test]
    fn a_board_with_and_without_faults() {
        let answer = json!({ "stop": "Made-up Square", "disruptions": ["Works", 7, ""], "departures": [
            { "line": { "name": "7", "mode": "tram", "color": "#A0B0C0", "textColor": "red" }, "destination": "The Harbour",
              "at": DEPARTS_AT, "expected": DEPARTS_AT + 120_000, "direction": 2, "platform": "B", "disruptions": ["Short"] },
            { "destination": "Nowhere" },
            { "at": DEPARTS_AT, "direction": 0, "cancelled": true },
            "bus",
        ] });
        let board = read_board(&answer).unwrap_or_default();
        assert_eq!((board.stop_name.as_str(), board.disruptions.len()), ("Made-up Square", 1));
        let [plain_departure, full_departure] = board.departures.as_slice() else { panic!("{board:?}") };
        assert_eq!(
            (full_departure.line.mode, full_departure.delay, full_departure.direction),
            (TransportMode::Tram, 2, 2)
        );
        assert_eq!(
            (full_departure.line.color.as_deref(), &full_departure.line.text_color),
            (Some("#a0b0c0"), &None)
        );
        assert_eq!(full_departure.direction_name, "The Harbour");
        assert!(
            plain_departure.direction > 0
                && plain_departure.cancelled
                && plain_departure.expected == DEPARTS_AT
        );
        assert_eq!(super::read_board(&json!({ "stop": "x" })), None);
    }

    #[test]
    fn stops_need_an_id_and_a_name() {
        let answer = json!({ "stops": [{ "id": "a", "name": "A", "modes": ["bus", "bus", "boat", "rocket"] }, { "id": "b" }, 1] });
        let [stop] = &read_stops(&answer).unwrap_or_default()[..] else { panic!("one stop") };
        assert_eq!(
            (stop.planner_id.as_str(), stop.modes.as_slice()),
            ("a", &[TransportMode::Bus, TransportMode::Boat][..])
        );
        assert_eq!(read_stops(&json!({ "stops": "none" })), None);
    }

    #[test]
    fn a_journey_is_whole_or_left_out() {
        let ride = json!({ "from": "A", "to": "B", "leaves": DEPARTS_AT, "arrives": DEPARTS_AT + 60_000, "line": { "name": "7" },
            "shape": [[1.0, 2.0], [100.0, 2.0], [1.5, 2.5]] });
        let answer = json!({ "journeys": [
            { "legs": [ride, { "walk": true, "leaves": DEPARTS_AT + 60_000, "arrives": DEPARTS_AT + 90_000 }] },
            { "legs": [ride, { "walk": true }] },
            { "legs": [] },
            { "legs": [{ "leaves": DEPARTS_AT, "arrives": DEPARTS_AT - 1 }] },
        ] });
        let journeys = read_trip(&answer).unwrap_or_default();
        let [(legs, None)] = journeys.as_slice() else { panic!("{journeys:?}") };
        assert_eq!((legs.len(), legs[0].shape.len(), legs[1].is_without_transit), (2, 2, true));
        assert_eq!(read_trip(&json!({})), None);
    }

    #[test]
    fn a_board_isn_t_too_large() {
        let departure = |i: i64| json!({ "at": DEPARTS_AT - i, "destination": "x".repeat(1000) });
        let board = read_board(&json!({ "departures": (0..500).map(departure).collect::<Vec<_>>() }))
            .unwrap_or_default();
        assert_eq!(
            (board.departures.len(), board.departures[0].scheduled),
            (MAX_ITEMS, DEPARTS_AT - 499),
            "the first ones"
        );
        assert_eq!(board.departures[0].destination.len(), MAX_TEXT_CHARACTERS);
    }

    #[test]
    fn fuzz() {
        let example = r##"{"departures": [{"line": {"name": "7", "mode": "tram", "color": "#a0b0c0"}, "destination": "å", "at": 5, "expected": 9}],
            "stops": [{"id": "a", "name": "A", "modes": ["bus"]}], "journeys": [{"legs": [{"leaves": 1, "arrives": 2, "shape": [[1, 2]]}]}]}"##;
        let words = [r#"{"at": 5}, "#, "-9223372036854775808", "1e308", "[", "null", "#é"];
        ostrobar_fuzz::fuzz("own-departures", &[example], &words, |input| {
            let answer: Json = serde_json::from_slice(input).unwrap_or_default();
            _ = read_stops(&answer);
            _ = read_trip(&answer);
            assert!(read_board(&answer).is_none_or(|board| board.departures.len() <= MAX_ITEMS));
        });
    }

    #[test]
    fn what_is_asked() {
        let trip_time = TripTime { wanted_time: 5, is_arrival: true };
        let question = trip_question("a", &Goal::Place { lat: 1.0, lon: 2.0 }, Some(trip_time));
        assert_eq!(
            question,
            json!({ "from": "a", "to": { "lat": 1.0, "lon": 2.0 }, "at": 5, "arrive": true })
        );
        assert_eq!(
            trip_question("a", &Goal::Stop("b".into()), None),
            json!({ "from": "a", "to": { "stop": "b" } })
        );
    }
}
