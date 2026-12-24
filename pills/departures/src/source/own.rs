//! Reads the answers from one of the user's own providers: docs/reference/providers.md. The values are
//! checked, because the program may be anything.

use super::items;
use crate::board::{Board, Departure, Found, Goal, Leg, Line, Mode, Stop, When, direction_of, minutes, thin};
use serde_json::{Value as Json, json};

/// The most departures, journeys and legs that are read. The bar refuses a card with too many parts.
const MOST: usize = 100;
/// The most letters in a text.
const LETTERS: usize = 300;

pub fn stops(answer: &Json) -> Option<Vec<Stop>> {
    let one = |of: &Json| {
        let (id, name) = (text(&of["id"]), text(&of["name"]));
        let modes = super::kinds(items(&of["modes"]).map(mode));
        let stop = Stop { trip_id: id.clone(), id, name, locality: text(&of["locality"]), modes };
        Some(stop).filter(|stop| !stop.id.is_empty() && !stop.name.is_empty())
    };
    Some(answer["stops"].as_array()?.iter().filter_map(one).collect())
}

pub fn board(answer: &Json) -> Option<Board> {
    let mut departures: Vec<_> = answer["departures"].as_array()?.iter().filter_map(departure).collect();
    departures.sort_by_key(|departure| departure.expected);
    departures.truncate(MOST);
    Some(Board { stop: text(&answer["stop"]), departures, notes: notes(&answer["notes"]) })
}

fn departure(of: &Json) -> Option<Departure> {
    let scheduled = time(&of["at"])?;
    let expected = time(&of["expected"]).unwrap_or(scheduled);
    let destination = text(&of["destination"]);
    let named = text(&of["directionName"]);
    let direction_name = if named.is_empty() { destination.clone() } else { named };
    // 0 means both directions in the card.
    let direction = of["direction"].as_u64().and_then(|n| u32::try_from(n).ok()).filter(|n| *n > 0);
    Some(Departure {
        line: line(&of["line"]),
        direction: direction.unwrap_or_else(|| direction_of(&direction_name)),
        direction_name,
        destination,
        scheduled,
        expected,
        delay: minutes(expected - scheduled),
        cancelled: of["cancelled"] == true,
        platform: text(&of["platform"]),
        notes: notes(&of["notes"]),
        gone: false,
    })
}

/// Returns what the question about a trip is about.
pub fn trip_asked(from: &str, to: &Goal, when: Option<When>) -> Json {
    let to = match to {
        Goal::Stop(id) => json!({ "stop": id }),
        Goal::Place { lat, lon } => json!({ "lat": lat, "lon": lon }),
    };
    let mut asked = json!({ "from": from, "to": to });
    if let Some(When { at, arrive }) = when {
        asked["at"] = at.into();
        asked["arrive"] = arrive.into();
    }
    asked
}

/// Reads the journeys. One with a leg that can't be read is left out, because it would be wrong without it.
pub fn trip(answer: &Json) -> Option<Found> {
    let one = |of: &Json| {
        let legs: Option<Vec<_>> = of["legs"].as_array()?.iter().take(MOST).map(leg).collect();
        legs.filter(|legs| !legs.is_empty()).map(|legs| (legs, None))
    };
    Some(answer["journeys"].as_array()?.iter().filter_map(one).take(MOST).collect())
}

fn leg(of: &Json) -> Option<Leg> {
    let (dep, arr) = (time(&of["leaves"])?, time(&of["arrives"])?);
    if arr < dep {
        return None;
    }
    let point = |of: &Json| {
        let (lat, lon) = (of[0].as_f64()?, of[1].as_f64()?);
        (lat.abs() <= 90.0 && lon.abs() <= 180.0).then_some((lat, lon))
    };
    Some(Leg {
        walk: of["walk"] == true,
        line: line(&of["line"]),
        from: text(&of["from"]),
        to: text(&of["to"]),
        dep,
        arr,
        delay: of["delay"].as_i64().filter(|late| late.abs() < 24 * 60).unwrap_or_default(),
        shape: thin(items(&of["shape"]).filter_map(point)),
    })
}

fn text(of: &Json) -> String {
    super::text(of).chars().take(LETTERS).collect()
}

/// Reads a time in milliseconds since 1970, up to the year 2200.
fn time(of: &Json) -> Option<i64> {
    of.as_i64().filter(|at| (1..7_258_118_400_000).contains(at))
}

fn line(of: &Json) -> Line {
    let color = |key: &str| {
        let hex = of[key].as_str()?.strip_prefix('#')?;
        super::color(&hex.into())
    };
    Line {
        name: text(&of["name"]),
        mode: mode(&of["mode"]),
        theme_color: None,
        color: color("color"),
        text_color: color("textColor"),
    }
}

fn mode(of: &Json) -> Mode {
    match of.as_str() {
        Some("metro") => Mode::Metro,
        Some("train") => Mode::Train,
        Some("tram") => Mode::Tram,
        Some("bus") => Mode::Bus,
        Some("boat") => Mode::Ship,
        Some("taxi") => Mode::Taxi,
        _ => Mode::Other,
    }
}

fn notes(of: &Json) -> Vec<String> {
    items(of).map(text).filter(|note| !note.is_empty()).take(5).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: i64 = 1_797_508_800_000;

    #[test]
    fn a_board_with_and_without_faults() {
        let answer = json!({ "stop": "Made-up Square", "notes": ["Works", 7, ""], "departures": [
            { "line": { "name": "7", "mode": "tram", "color": "#A0B0C0", "textColor": "red" }, "destination": "The Harbour",
              "at": AT, "expected": AT + 120_000, "direction": 2, "platform": "B", "notes": ["Short"] },
            { "destination": "Nowhere" },
            { "at": AT, "direction": 0, "cancelled": true },
            "bus",
        ] });
        let board = board(&answer).unwrap_or_default();
        assert_eq!((board.stop.as_str(), board.notes.len()), ("Made-up Square", 1));
        let [bare, first] = board.departures.as_slice() else { panic!("{board:?}") };
        assert_eq!((first.line.mode, first.delay, first.direction), (Mode::Tram, 2, 2));
        assert_eq!((first.line.color.as_deref(), &first.line.text_color), (Some("#a0b0c0"), &None));
        assert_eq!(first.direction_name, "The Harbour");
        assert!(bare.direction > 0 && bare.cancelled && bare.expected == AT);
        assert_eq!(super::board(&json!({ "stop": "x" })), None);
    }

    #[test]
    fn stops_need_an_id_and_a_name() {
        let answer = json!({ "stops": [{ "id": "a", "name": "A", "modes": ["bus", "bus", "boat", "rocket"] }, { "id": "b" }, 1] });
        let [stop] = &stops(&answer).unwrap_or_default()[..] else { panic!("one stop") };
        assert_eq!((stop.trip_id.as_str(), stop.modes.as_slice()), ("a", &[Mode::Bus, Mode::Ship][..]));
        assert_eq!(stops(&json!({ "stops": "none" })), None);
    }

    #[test]
    fn a_journey_is_whole_or_left_out() {
        let ride = json!({ "from": "A", "to": "B", "leaves": AT, "arrives": AT + 60_000, "line": { "name": "7" },
            "shape": [[1.0, 2.0], [100.0, 2.0], [1.5, 2.5]] });
        let answer = json!({ "journeys": [
            { "legs": [ride, { "walk": true, "leaves": AT + 60_000, "arrives": AT + 90_000 }] },
            { "legs": [ride, { "walk": true }] },
            { "legs": [] },
            { "legs": [{ "leaves": AT, "arrives": AT - 1 }] },
        ] });
        let found = trip(&answer).unwrap_or_default();
        let [(legs, None)] = found.as_slice() else { panic!("{found:?}") };
        assert_eq!((legs.len(), legs[0].shape.len(), legs[1].walk), (2, 2, true));
        assert_eq!(trip(&json!({})), None);
    }

    #[test]
    fn a_board_isn_t_too_large() {
        let one = |i: i64| json!({ "at": AT - i, "destination": "x".repeat(1000) });
        let board =
            board(&json!({ "departures": (0..500).map(one).collect::<Vec<_>>() })).unwrap_or_default();
        assert_eq!(
            (board.departures.len(), board.departures[0].scheduled),
            (MOST, AT - 499),
            "the first ones"
        );
        assert_eq!(board.departures[0].destination.len(), LETTERS);
    }

    #[test]
    fn fuzz() {
        let example = r##"{"departures": [{"line": {"name": "7", "mode": "tram", "color": "#a0b0c0"}, "destination": "å", "at": 5, "expected": 9}],
            "stops": [{"id": "a", "name": "A", "modes": ["bus"]}], "journeys": [{"legs": [{"leaves": 1, "arrives": 2, "shape": [[1, 2]]}]}]}"##;
        let words = [r#"{"at": 5}, "#, "-9223372036854775808", "1e308", "[", "null", "#é"];
        ostrobar_fuzz::fuzz("own-departures", &[example], &words, |input| {
            let answer: Json = serde_json::from_slice(input).unwrap_or_default();
            _ = stops(&answer);
            _ = trip(&answer);
            assert!(board(&answer).is_none_or(|board| board.departures.len() <= MOST));
        });
    }

    #[test]
    fn what_is_asked() {
        let when = When { at: 5, arrive: true };
        let asked = trip_asked("a", &Goal::Place { lat: 1.0, lon: 2.0 }, Some(when));
        assert_eq!(asked, json!({ "from": "a", "to": { "lat": 1.0, "lon": 2.0 }, "at": 5, "arrive": true }));
        assert_eq!(
            trip_asked("a", &Goal::Stop("b".into()), None),
            json!({ "from": "a", "to": { "stop": "b" } })
        );
    }
}
