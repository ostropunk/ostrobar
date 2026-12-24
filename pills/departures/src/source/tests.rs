use super::*;
use crate::board::{Leg, Line};

/// 2026-12-17 12:00 UTC.
const NOW: i64 = 1_797_508_800_000;

const SAMPLES: [(&str, &str); 4] = [
    ("sl", include_str!("../../samples/sl.json")),
    ("swiss", include_str!("../../samples/swiss.json")),
    ("entur", include_str!("../../samples/entur.json")),
    ("transitous", include_str!("../../samples/transitous.json")),
];

/// The name of the mode in the expected answers.
fn kind(mode: Mode) -> String {
    if mode == Mode::Other { String::new() } else { format!("{mode:?}").to_uppercase() }
}

fn same_line(got: &Line, right: &Json, at: &str) {
    assert_eq!(got.name, text(&right["line"]), "{at}");
    assert_eq!(kind(got.mode), text(&right["mode"]), "{at}");
    // The expected answers have names such as "metroBlue".
    let theme = text(&right["look"]).replace("metro", "").to_lowercase();
    assert_eq!(got.theme_color.clone().unwrap_or_default(), theme, "{at}");
    assert_eq!(got.color.clone().unwrap_or_default(), text(&right["color"]), "{at}");
    assert_eq!(got.text_color.clone().unwrap_or_default(), text(&right["textColor"]), "{at}");
}

fn same_leg(got: &Leg, right: &Json, at: &str) {
    same_line(&got.line, right, at);
    assert_eq!(right["walk"], got.walk, "{at}");
    assert_eq!((&got.from, &got.to), (&text(&right["from"]), &text(&right["to"])), "{at}");
    assert_eq!(
        serde_json::json!([got.dep, got.arr, got.delay]),
        serde_json::json!([right["dep"], right["arr"], right["delay"]]),
        "{at}"
    );
    let shape: Vec<_> =
        items(&right["shape"]).filter_map(|p| Some((p[0].as_f64()?, p[1].as_f64()?))).collect();
    assert_eq!(got.shape, shape, "{at}");
}

/// Reads made-up answers from every provider and compares the result with `expected.json`.
#[test]
fn every_source_gives_what_the_qml_bar_got() -> Result<(), Box<dyn std::error::Error>> {
    let expected: Json = serde_json::from_str(include_str!("../../samples/expected.json"))?;
    for (name, sample) in SAMPLES {
        let (source, sample) = (built_in(name).ok_or(name)?, serde_json::from_str::<Json>(sample)?);
        let right = &expected[name];

        let mut board = source.read_board(&sample["board"]).ok_or(name)?;
        board.departures.sort_by_key(|d| d.expected);
        assert_eq!(board.stop, text(&right["board"]["stopName"]), "{name}");
        assert_eq!(serde_json::json!(board.notes), right["board"]["stopDeviations"], "{name}");
        let all = right["board"]["departures"].as_array().ok_or("departures")?;
        assert_eq!(board.departures.len(), all.len(), "{name}");
        for (got, right) in board.departures.iter().zip(all) {
            let at = format!("{name}: {}", got.destination);
            same_line(&got.line, right, &at);
            let got = serde_json::json!([
                got.destination,
                got.direction,
                got.direction_name,
                got.scheduled,
                got.expected,
                got.delay,
                got.cancelled,
                got.platform,
                got.notes
            ]);
            let keys = [
                "destination",
                "direction",
                "directionName",
                "scheduled",
                "expected",
                "delay",
                "cancelled",
                "platform",
                "deviations",
            ];
            assert_eq!(got, Json::from(keys.map(|key| right[key].clone()).to_vec()), "{at}");
        }

        let stops = source.read_stops(&sample["stops"]).ok_or(name)?;
        let all = right["stops"].as_array().ok_or("stops")?;
        assert_eq!(stops.len(), all.len(), "{name}");
        for (got, right) in stops.iter().zip(all) {
            let mut modes: Vec<_> = got.modes.iter().map(|mode| kind(*mode)).collect();
            modes.sort();
            let got = serde_json::json!([got.name, got.locality, got.id, got.trip_id, modes]);
            let keys = ["name", "locality", "id", "tripId", "modes"];
            assert_eq!(got, Json::from(keys.map(|key| right[key].clone()).to_vec()), "{name}");
        }

        let found = source.read_trip(&sample["trip"]).ok_or(name)?;
        let trip = journeys(found, None, source.is_loose(), NOW);
        let all = right["trip"].as_array().ok_or("trip")?;
        assert_eq!(trip.len(), all.len(), "{name}");
        for (got, right) in trip.iter().zip(all) {
            let numbers = serde_json::json!([got.dep, got.arr, got.changes, got.takes]);
            assert_eq!(
                numbers,
                serde_json::json!([right["dep"], right["arr"], right["changes"], right["duration"]]),
                "{name}"
            );
            let legs = right["legs"].as_array().ok_or("legs")?;
            assert_eq!(got.legs.len(), legs.len(), "{name}");
            got.legs.iter().zip(legs).for_each(|(got, right)| same_leg(got, right, name));
        }
    }
    Ok(())
}

#[test]
fn an_answer_to_something_else_is_none() {
    for source in ALL {
        for answer in ["{}", "null", "[]", r#"{"errors": [{"message": "no"}]}"#] {
            let answer = serde_json::from_str(answer).unwrap_or_default();
            let name = source.id();
            assert_eq!(source.read_board(&answer), None, "{name}: {answer}");
            assert_eq!(source.read_trip(&answer), None, "{name}: {answer}");
            // Transitous answers with a plain list of stops, so an empty list is a valid answer there.
            assert!(source.read_stops(&answer).is_none_or(|stops| stops.is_empty()), "{name}: {answer}");
        }
    }
}

#[test]
fn no_way_there_is_an_answer_too() {
    let said = |code: i32, text: &str| {
        let message = serde_json::json!({ "type": "error", "module": "BROKER", "code": code, "text": text });
        sl::Sl.read_trip(&serde_json::json!({ "systemMessages": [message] }))
    };
    assert_eq!(said(-4007, "origin too close to destination"), Some(Vec::new()));
    assert_eq!(said(-303, "destination: no it connection"), Some(Vec::new()));
    assert_eq!(sl::Sl.read_trip(&serde_json::json!({ "systemMessages": [] })), None);
}

#[test]
fn a_trip_is_asked_for_in_the_planners_own_time() {
    let place = Goal::Place { lat: 59.3, lon: 18.1 };
    let when = Some(When { at: NOW, arrive: true });
    let asked = |source: &dyn Source, to: &Goal| {
        let request = source.trip("a b&c", to, when);
        assert!(request.address.starts_with("https://") && !request.address.contains(' '));
        request
    };
    let sl = asked(&sl::Sl, &place).address;
    assert!(
        sl.contains("name_origin=a%20b%26c&")
            && sl.contains("name_destination=18%2E100000%3A59%2E300000%3AWGS84"),
        "{sl}"
    );
    assert!(sl.ends_with("&itd_date=20261217&itd_time=1300&itd_trip_date_time_dep_arr=arr"), "{sl}");
    let swiss = asked(&swiss::Swiss, &Goal::Stop("8503000".into())).address;
    assert!(swiss.ends_with("&to=8503000&limit=3&date=2026-12-17&time=13%3A00&isArrivalTime=1"), "{swiss}");
    let transitous = asked(&transitous::Transitous, &place).address;
    assert!(
        transitous.contains("toPlace=59%2E3,18%2E1&")
            && transitous.ends_with("&time=2026-12-17T12%3A00%3A00Z&arriveBy=true"),
        "{transitous}"
    );
    let entur = asked(&entur::Entur, &place);
    assert_eq!(entur.headers, ["ET-Client-Name: ostrobar-departures"]);
    let body: Json = serde_json::from_str(&entur.body.unwrap_or_default()).unwrap_or_default();
    assert_eq!(body["variables"]["to"]["coordinates"]["latitude"], 59.3);
    assert_eq!(body["variables"]["when"], "2026-12-17T12:00:00Z");
}

#[test]
fn only_trips_that_can_be_taken() {
    let minute = 60_000;
    let way = |dep: i64, arr: i64| {
        (vec![Leg { dep: NOW + dep * minute, arr: NOW + arr * minute, ..Leg::default() }], None)
    };
    let found = || vec![way(30, 50), way(-5, 20), way(10, 40), way(5, 35)];
    let given = |when, strict| {
        let all = journeys(found(), when, strict, NOW);
        all.iter().map(|j| ((j.dep - NOW) / minute, j.best)).collect::<Vec<_>>()
    };
    let at = |minutes: i64, arrive| Some(When { at: NOW + minutes * minute, arrive });
    assert_eq!(given(None, true), [(5, false), (10, false), (30, false)]);
    assert_eq!(given(at(40, true), true), [(5, false), (10, true)]);
    assert_eq!(given(at(10, false), true), [(10, false), (30, false)]);
    assert_eq!(given(at(40, true), false), [(5, false), (10, false), (30, true)]);
}

#[test]
fn a_departure_always_has_a_direction() {
    let all = serde_json::json!({ "departures": [
        { "destination": "North", "direction_code": 2 },
        { "destination": "North" },
        { "destination": "North", "direction_code": 0 },
        { "destination": "South" },
    ] });
    let board = sl::Sl.read_board(&all).expect("a board");
    let all: Vec<_> = board.departures.iter().map(|departure| departure.direction).collect();
    assert_eq!(all[0], 2);
    assert!(all[1] > 2 && all[1] == all[2] && all[1] != all[3], "made from the name: {all:?}");
}
