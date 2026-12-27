//! Many countries, from Transitous, where volunteers run a planner on the transport companies' open data. Its
//! terms say that every request must name the app and a contact, that its sources and OpenStreetMap must be
//! linked to, and that it must not be asked too often. A stop has the same id for departures and trips.

use super::{
    BuiltInProvider, Credit, MinFetchIntervals, first_text, first_time, get_request, read_color, read_items,
    read_text, read_time, unique_modes,
};
use crate::board::{
    Departure, DepartureBoard, FoundJourneys, Goal, Leg, Line, Stop, TransportMode, TripTime,
    direction_number, limit_shape_points, ms_to_minutes,
};
use jiff::Timestamp;
use ostrobar_pill::{polyline, web::Request};
use serde_json::Value as Json;

pub struct Transitous;

const API_ADDRESS: &str = "https://api.transitous.org/api";

impl BuiltInProvider for Transitous {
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

    fn fetch_intervals(&self) -> MinFetchIntervals {
        MinFetchIntervals { short_seconds: 120, long_seconds: 300 }
    }

    fn board_request(&self, stop: &str) -> Request {
        get_request(
            &format!("{API_ADDRESS}/v6/stoptimes"),
            &[("stopId", stop), ("n", "30"), ("withAlerts", "true")],
        )
    }

    fn read_board(&self, answer: &Json) -> Option<DepartureBoard> {
        let read_departure = |stop_time: &Json| {
            let (place, is_live) = (&stop_time["place"], stop_time["realTime"] == true);
            let destination = first_text([&stop_time["headsign"], &stop_time["tripTo"]["name"]]);
            let scheduled = read_time(&place["scheduledDeparture"]);
            let expected = first_time([&place["departure"], &place["scheduledDeparture"]]);
            // The direction is "0" or "1", and some countries' data has none.
            let direction = stop_time["directionId"].as_str().and_then(|id| id.parse::<u32>().ok());
            Departure {
                line: read_line(stop_time),
                direction: direction
                    .map_or_else(|| direction_number(&destination), |id| id.saturating_add(1)),
                direction_name: destination.clone(),
                destination,
                scheduled,
                expected,
                delay: if is_live && scheduled != 0 { ms_to_minutes(expected - scheduled) } else { 0 },
                cancelled: stop_time["cancelled"] == true || stop_time["tripCancelled"] == true,
                platform: first_text([&place["track"], &place["scheduledTrack"]]),
                disruptions: read_alerts(&place["alerts"]),
                is_off_board: false,
            }
        };
        let stop_times = answer["stopTimes"].as_array()?;
        let mut departures: Vec<_> = stop_times.iter().map(read_departure).collect();
        // A message that more than two departures have is about the stop itself.
        let mut disruptions: Vec<String> = Vec::new();
        for disruption in departures.iter().flat_map(|departure| &departure.disruptions) {
            if !disruptions.contains(disruption)
                && departures.iter().filter(|departure| departure.disruptions.contains(disruption)).count()
                    > 2
            {
                disruptions.push(disruption.clone());
            }
        }
        departures.iter_mut().for_each(|departure| {
            departure.disruptions.retain(|disruption| !disruptions.contains(disruption))
        });
        let stop_name = stop_times
            .iter()
            .map(|stop_time| read_text(&stop_time["place"]["name"]))
            .find(|name| !name.is_empty());
        Some(DepartureBoard { stop_name: stop_name.unwrap_or_default(), departures, disruptions })
    }

    fn stops_request(&self, name: &str) -> Request {
        get_request(&format!("{API_ADDRESS}/v1/geocode"), &[("text", name), ("type", "STOP")])
    }

    fn read_stops(&self, answer: &Json) -> Option<Vec<Stop>> {
        let read_stop = |location: &Json| {
            let id = read_text(&location["id"]);
            // The locality is the area that the answer marks as the default. If there is none, it is the area
            // whose level is nearest to 7, which is a municipality.
            let areas = || read_items(&location["areas"]).filter(|area| !read_text(&area["name"]).is_empty());
            let level_distance =
                |area: &&Json| (area["adminLevel"].as_f64().unwrap_or_default() as i64 - 7).abs();
            let area =
                areas().find(|area| area["default"] == true).or_else(|| areas().min_by_key(level_distance));
            let stop = Stop {
                name: read_text(&location["name"]),
                locality: area.map(|area| read_text(&area["name"])).unwrap_or_default(),
                planner_id: id.clone(),
                id,
                modes: unique_modes(read_items(&location["modes"]).map(read_mode)),
            };
            Some(stop).filter(|stop| location["type"] == "STOP" && !stop.id.is_empty())
        };
        Some(answer.as_array()?.iter().filter_map(read_stop).collect())
    }

    fn trip_request(
        &self,
        start_id: &str,
        goal: &Goal,
        trip_time: Option<TripTime>,
        count: usize,
    ) -> Request {
        let destination = match goal {
            Goal::Stop(id) => id.clone(),
            Goal::Place { lat, lon } => format!("{lat},{lon}"),
        };
        let count = count.to_string();
        let mut query = vec![
            ("fromPlace", start_id),
            ("toPlace", &destination),
            ("numItineraries", &count),
            ("detailedTransfers", "false"),
        ];
        let time;
        if let Some(TripTime { wanted_time: requested_at, is_arrival }) = trip_time {
            time = Timestamp::from_millisecond(requested_at).unwrap_or_default().to_string();
            query.extend([("time", time.as_str()), ("arriveBy", if is_arrival { "true" } else { "false" })]);
        }
        get_request(&format!("{API_ADDRESS}/v6/plan"), &query)
    }

    fn read_journeys(&self, answer: &Json) -> Option<FoundJourneys> {
        let read_leg = |leg: &Json| {
            let is_without_transit = matches!(leg["mode"].as_str(), Some("WALK" | "BIKE" | "CAR" | "RENTAL"));
            let (scheduled, departs_at) =
                (read_time(&leg["scheduledStartTime"]), read_time(&leg["startTime"]));
            let geometry = &leg["legGeometry"];
            let precision = geometry["precision"].as_i64().unwrap_or(6).clamp(1, 9) as i32;
            Leg {
                is_without_transit,
                line: if is_without_transit {
                    Line::default()
                } else {
                    Line { text_color: None, ..read_line(leg) }
                },
                from: read_text(&leg["from"]["name"]),
                to: read_text(&leg["to"]["name"]),
                departs_at,
                arrives_at: read_time(&leg["endTime"]),
                delay_minutes: if leg["realTime"] == true && scheduled != 0 {
                    ms_to_minutes(departs_at - scheduled)
                } else {
                    0
                },
                shape: limit_shape_points(polyline::decode(
                    geometry["points"].as_str().unwrap_or_default(),
                    precision,
                )),
            }
        };
        let read_journey = |itinerary: &Json| (read_items(&itinerary["legs"]).map(read_leg).collect(), None);
        Some(answer["itineraries"].as_array()?.iter().map(read_journey).collect())
    }
}

fn read_line(value: &Json) -> Line {
    Line {
        name: first_text([&value["routeShortName"], &value["displayName"], &value["tripShortName"]]),
        mode: read_mode(&value["mode"]),
        theme_color: None,
        color: read_color(&value["routeColor"]),
        text_color: read_color(&value["routeTextColor"]),
    }
}

fn read_mode(value: &Json) -> TransportMode {
    match value.as_str() {
        Some("SUBWAY" | "METRO") => TransportMode::Metro,
        Some(
            "RAIL" | "SUBURBAN" | "REGIONAL_RAIL" | "REGIONAL_FAST_RAIL" | "LONG_DISTANCE" | "HIGHSPEED_RAIL"
            | "NIGHT_RAIL",
        ) => TransportMode::Train,
        Some("TRAM" | "FUNICULAR") => TransportMode::Tram,
        Some("BUS" | "COACH") => TransportMode::Bus,
        Some("FERRY") => TransportMode::Boat,
        _ => TransportMode::Other,
    }
}

fn read_alerts(value: &Json) -> Vec<String> {
    read_items(value)
        .map(|alert| first_text([&alert["headerText"], &alert["descriptionText"]]))
        .filter(|text| !text.is_empty())
        .collect()
}
