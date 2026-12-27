use super::*;
use crate::board::{Leg, Line};

/// 2026-12-17 12:00 UTC.
const NOW_MS: i64 = 1_797_508_800_000;

const SAMPLES: [(&str, &str); 4] = [
    ("sl", include_str!("../../samples/sl.json")),
    ("swiss", include_str!("../../samples/swiss.json")),
    ("entur", include_str!("../../samples/entur.json")),
    ("transitous", include_str!("../../samples/transitous.json")),
];

/// The name of the mode in the expected answers.
fn expected_mode_name(mode: TransportMode) -> String {
    if mode == TransportMode::Other { String::new() } else { format!("{mode:?}").to_uppercase() }
}

fn assert_same_line(line: &Line, expected: &Json, context: &str) {
    assert_eq!(line.name, read_text(&expected["line"]), "{context}");
    assert_eq!(expected_mode_name(line.mode), read_text(&expected["mode"]), "{context}");
    // The expected answers have names such as "metroBlue".
    let expected_color = read_text(&expected["look"]).replace("metro", "").to_lowercase();
    assert_eq!(line.theme_color.clone().unwrap_or_default(), expected_color, "{context}");
    assert_eq!(line.color.clone().unwrap_or_default(), read_text(&expected["color"]), "{context}");
    assert_eq!(line.text_color.clone().unwrap_or_default(), read_text(&expected["textColor"]), "{context}");
}

fn assert_same_leg(leg: &Leg, expected: &Json, context: &str) {
    assert_same_line(&leg.line, expected, context);
    assert_eq!(expected["walk"], leg.is_without_transit, "{context}");
    assert_eq!(
        (&leg.from, &leg.to),
        (&read_text(&expected["from"]), &read_text(&expected["to"])),
        "{context}"
    );
    assert_eq!(
        serde_json::json!([leg.departs_at, leg.arrives_at, leg.delay_minutes]),
        serde_json::json!([expected["dep"], expected["arr"], expected["delay"]]),
        "{context}"
    );
    let shape: Vec<_> = read_items(&expected["shape"])
        .filter_map(|point| Some((point[0].as_f64()?, point[1].as_f64()?)))
        .collect();
    assert_eq!(leg.shape, shape, "{context}");
}

/// Reads made-up answers from every provider and compares the result with `expected.json`.
#[test]
fn every_provider_gives_the_expected_answers() -> Result<(), Box<dyn std::error::Error>> {
    let all_expected: Json = serde_json::from_str(include_str!("../../samples/expected.json"))?;
    for (name, sample) in SAMPLES {
        let (api, sample) = (built_in_provider(name).ok_or(name)?, serde_json::from_str::<Json>(sample)?);
        let expected = &all_expected[name];

        let mut board = api.read_board(&sample["board"]).ok_or(name)?;
        board.departures.sort_by_key(|departure| departure.expected);
        assert_eq!(board.stop_name, read_text(&expected["board"]["stopName"]), "{name}");
        assert_eq!(serde_json::json!(board.disruptions), expected["board"]["stopDeviations"], "{name}");
        let expected_departures = expected["board"]["departures"].as_array().ok_or("departures")?;
        assert_eq!(board.departures.len(), expected_departures.len(), "{name}");
        for (departure, expected_departure) in board.departures.iter().zip(expected_departures) {
            let context = format!("{name}: {}", departure.destination);
            assert_same_line(&departure.line, expected_departure, &context);
            let values = serde_json::json!([
                departure.destination,
                departure.direction,
                departure.direction_name,
                departure.scheduled,
                departure.expected,
                departure.delay,
                departure.cancelled,
                departure.platform,
                departure.disruptions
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
            assert_eq!(
                values,
                Json::from(keys.map(|key| expected_departure[key].clone()).to_vec()),
                "{context}"
            );
        }

        let stops = api.read_stops(&sample["stops"]).ok_or(name)?;
        let expected_stops = expected["stops"].as_array().ok_or("stops")?;
        assert_eq!(stops.len(), expected_stops.len(), "{name}");
        for (stop, expected_stop) in stops.iter().zip(expected_stops) {
            let mut modes: Vec<_> = stop.modes.iter().map(|mode| expected_mode_name(*mode)).collect();
            modes.sort();
            let values = serde_json::json!([stop.name, stop.locality, stop.id, stop.planner_id, modes]);
            let keys = ["name", "locality", "id", "plannerId", "modes"];
            assert_eq!(values, Json::from(keys.map(|key| expected_stop[key].clone()).to_vec()), "{name}");
        }

        let found_journeys = api.read_journeys(&sample["trip"]).ok_or(name)?;
        let journeys = build_journeys(found_journeys, None, api.returns_trips_outside_time(), NOW_MS);
        let expected_journeys = expected["trip"].as_array().ok_or("trip")?;
        assert_eq!(journeys.len(), expected_journeys.len(), "{name}");
        for (journey, expected_journey) in journeys.iter().zip(expected_journeys) {
            let numbers = serde_json::json!([
                journey.departs_at,
                journey.arrives_at,
                journey.change_count,
                journey.duration_minutes
            ]);
            assert_eq!(
                numbers,
                serde_json::json!([
                    expected_journey["dep"],
                    expected_journey["arr"],
                    expected_journey["changes"],
                    expected_journey["duration"]
                ]),
                "{name}"
            );
            let expected_legs = expected_journey["legs"].as_array().ok_or("legs")?;
            assert_eq!(journey.legs.len(), expected_legs.len(), "{name}");
            journey
                .legs
                .iter()
                .zip(expected_legs)
                .for_each(|(leg, expected_leg)| assert_same_leg(leg, expected_leg, name));
        }
    }
    Ok(())
}

#[test]
fn an_answer_to_something_else_is_none() {
    for api in BUILT_IN_PROVIDERS {
        for answer in ["{}", "null", "[]", r#"{"errors": [{"message": "no"}]}"#] {
            let answer = serde_json::from_str(answer).unwrap_or_default();
            let name = api.id();
            assert_eq!(api.read_board(&answer), None, "{name}: {answer}");
            assert_eq!(api.read_journeys(&answer), None, "{name}: {answer}");
            // Transitous answers with a plain list of stops, so an empty list is a valid answer there.
            assert!(api.read_stops(&answer).is_none_or(|stops| stops.is_empty()), "{name}: {answer}");
        }
    }
}

#[test]
fn no_way_there_is_an_answer_too() {
    let journeys_for_error = |code: i32, text: &str| {
        let message = serde_json::json!({ "type": "error", "module": "BROKER", "code": code, "text": text });
        sl::Sl.read_journeys(&serde_json::json!({ "systemMessages": [message] }))
    };
    assert_eq!(journeys_for_error(-4007, "origin too close to destination"), Some(Vec::new()));
    assert_eq!(journeys_for_error(-303, "destination: no it connection"), Some(Vec::new()));
    assert_eq!(sl::Sl.read_journeys(&serde_json::json!({ "systemMessages": [] })), None);
}

#[test]
fn a_trip_is_asked_for_in_the_planners_own_time() {
    let place = Goal::Place { lat: 59.3, lon: 18.1 };
    let trip_time = Some(TripTime { wanted_time: NOW_MS, is_arrival: true });
    let trip_request = |api: &dyn BuiltInProvider, goal: &Goal| {
        let request = api.trip_request("a b&c", goal, trip_time, 6);
        assert!(request.address.starts_with("https://") && !request.address.contains(' '));
        request
    };
    let sl_address = trip_request(&sl::Sl, &place).address;
    assert!(
        sl_address.contains("name_origin=a%20b%26c&")
            && sl_address.contains("name_destination=18%2E100000%3A59%2E300000%3AWGS84"),
        "{sl_address}"
    );
    assert!(
        sl_address.ends_with("&itd_date=20261217&itd_time=1300&itd_trip_date_time_dep_arr=arr"),
        "{sl_address}"
    );
    let swiss_address = trip_request(&swiss::Swiss, &Goal::Stop("8599999".into())).address;
    assert!(
        swiss_address.ends_with("&to=8599999&limit=6&date=2026-12-17&time=13%3A00&isArrivalTime=1"),
        "{swiss_address}"
    );
    let transitous_address = trip_request(&transitous::Transitous, &place).address;
    assert!(
        transitous_address.contains("toPlace=59%2E3,18%2E1&")
            && transitous_address.ends_with("&time=2026-12-17T12%3A00%3A00Z&arriveBy=true"),
        "{transitous_address}"
    );
    let entur_request = trip_request(&entur::Entur, &place);
    assert_eq!(entur_request.headers, ["ET-Client-Name: ostrobar-departures"]);
    let body: Json = serde_json::from_str(&entur_request.body.unwrap_or_default()).unwrap_or_default();
    assert_eq!(body["variables"]["to"]["coordinates"]["latitude"], 59.3);
    assert_eq!(body["variables"]["when"], "2026-12-17T12:00:00Z");
}

#[test]
fn only_trips_that_can_be_taken() {
    let minute_ms = 60_000;
    let journey_between = |departs_in: i64, arrives_in: i64| {
        (
            vec![Leg {
                departs_at: NOW_MS + departs_in * minute_ms,
                arrives_at: NOW_MS + arrives_in * minute_ms,
                ..Leg::default()
            }],
            None,
        )
    };
    let found_journeys = || {
        vec![
            journey_between(30, 50),
            journey_between(-5, 20),
            journey_between(10, 40),
            journey_between(5, 35),
        ]
    };
    let shown_journeys = |trip_time, is_strict| {
        let journeys = build_journeys(found_journeys(), trip_time, is_strict, NOW_MS);
        journeys
            .iter()
            .map(|journey| ((journey.departs_at - NOW_MS) / minute_ms, journey.is_best))
            .collect::<Vec<_>>()
    };
    let time_in =
        |minutes: i64, is_arrival| Some(TripTime { wanted_time: NOW_MS + minutes * minute_ms, is_arrival });
    assert_eq!(shown_journeys(None, true), [(5, false), (10, false), (30, false)]);
    assert_eq!(shown_journeys(time_in(40, true), true), [(5, false), (10, true)]);
    assert_eq!(shown_journeys(time_in(10, false), true), [(10, false), (30, false)]);
    assert_eq!(shown_journeys(time_in(40, true), false), [(5, false), (10, false), (30, true)]);
}

#[test]
fn a_departure_always_has_a_direction() {
    let answer = serde_json::json!({ "departures": [
        { "destination": "North", "direction_code": 2 },
        { "destination": "North" },
        { "destination": "North", "direction_code": 0 },
        { "destination": "South" },
    ] });
    let board = sl::Sl.read_board(&answer).expect("a board");
    let directions: Vec<_> = board.departures.iter().map(|departure| departure.direction).collect();
    assert_eq!(directions[0], 2);
    assert!(
        directions[1] > 2 && directions[1] == directions[2] && directions[1] != directions[3],
        "made from the name: {directions:?}"
    );
}
