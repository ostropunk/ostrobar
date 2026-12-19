//! What's asked of others: places (Photon, Nominatim) and routes (Valhalla, Transitous). Each is told who asks, and
//! nothing about the user but the places themselves.

use crate::{
    chart::Point,
    tiles::{Credit, OSM},
};
use jiff::Timestamp;
use ostrobar_pill::web;
use serde_json::{Value as Json, json};
use std::{
    sync::Mutex,
    thread,
    time::{Duration, Instant},
};

const PHOTON: &str = "https://photon.komoot.io/api/";
const NOMINATIM: &str = "https://nominatim.openstreetmap.org/reverse";
const VALHALLA: &str = "https://valhalla1.openstreetmap.de/route";
const TRANSITOUS: &str = "https://api.transitous.org/api/v6/plan";
/// Photon's languages; for others, the places' own names.
const LANGUAGES: [&str; 3] = ["de", "en", "fr"];
/// How many are found, and more of a text isn't searched.
const FOUND: usize = 8;
const LONGEST: usize = 200;
/// Nominatim: at most one a second.
const APART: Duration = Duration::from_millis(1100);

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Spot {
    pub at: Point,
    pub name: String,
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Car,
    Bike,
    Walk,
    Transit,
}

impl Mode {
    pub const ALL: [Self; 4] = [Self::Car, Self::Bike, Self::Walk, Self::Transit];

    /// As other pills know it, and this one's actions.
    pub fn id(self) -> &'static str {
        match self {
            Self::Car => "car",
            Self::Bike => "bike",
            Self::Walk => "walk",
            Self::Transit => "transit",
        }
    }

    pub fn named(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.id() == id)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// An instruction, and for how many metres.
    Turn(String, f64),
    /// Where to (nothing: the place itself), and when.
    Walk(String, Option<i64>),
    Ride {
        line: String,
        headsign: String,
        from: String,
        to: String,
        at: Option<i64>,
    },
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Route {
    /// In metres; 0: it isn't said.
    pub distance: f64,
    /// In seconds.
    pub duration: i64,
    pub shape: Vec<Point>,
    pub steps: Vec<Step>,
    /// When to go.
    pub start: Option<i64>,
    pub credits: Vec<Credit>,
}

/// In words for the card.
type Answer<T> = Result<T, String>;

fn get(address: &str) -> Answer<Json> {
    let text = web::get(address, &web::agent("atlas")).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|_| "the answer isn't JSON".into())
}

fn text(json: &Json) -> &str {
    json.as_str().unwrap_or_default()
}

fn joined<'a>(all: impl IntoIterator<Item = &'a str>, by: &str) -> String {
    all.into_iter().filter(|one| !one.is_empty()).collect::<Vec<_>>().join(by)
}

/// The first that says something.
fn first<'a>(all: impl IntoIterator<Item = &'a str>) -> &'a str {
    all.into_iter().find(|one| !one.is_empty()).unwrap_or_default()
}

/// Places by what's typed, those near first.
pub fn search(what: &str, near: Point, language: &str) -> Answer<Vec<Spot>> {
    let what: String = what.trim().chars().take(LONGEST).collect();
    let mut address =
        format!("{PHOTON}?q={}&limit={FOUND}&lat={}&lon={}", web::escaped(&what), near.0, near.1);
    if LANGUAGES.contains(&language) {
        address += &format!("&lang={language}");
    }
    Ok(found(&get(&address)?))
}

fn found(answer: &Json) -> Vec<Spot> {
    let all = answer["features"].as_array().into_iter().flatten();
    let one = |feature: &Json| {
        let (about, at) = (&feature["properties"], &feature["geometry"]["coordinates"]);
        let its = |key: &str| text(&about[key]);
        let street = joined([its("street"), its("housenumber")], " ");
        let name = first([its("name"), &street, its("city")]).to_owned();
        let street = if its("name").is_empty() { "" } else { &street };
        let town = first([its("city"), its("county")]);
        let detail = joined([street, its("postcode"), town, its("country")], ", ");
        let at = (at[1].as_f64()?, at[0].as_f64()?);
        (!name.is_empty()).then_some(Spot { at, name, detail })
    };
    all.filter_map(one).collect()
}

/// What's there. None: nothing with a name.
pub fn whats_at(at: Point, language: &str) -> Answer<Option<Spot>> {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    {
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        let left = last.map_or(Duration::ZERO, |last| APART.saturating_sub(last.elapsed()));
        thread::sleep(left);
        *last = Some(Instant::now());
    }
    let (lat, lon) = at;
    let asks =
        format!("lat={lat}&lon={lon}&format=jsonv2&zoom=18&accept-language={}", web::escaped(language));
    Ok(named(&get(&format!("{NOMINATIM}?{asks}"))?, at))
}

fn named(answer: &Json, at: Point) -> Option<Spot> {
    let address = &answer["address"];
    let its = |key: &str| text(&address[key]);
    let street = joined([its("road"), its("house_number")], " ");
    let whole = text(&answer["display_name"]).split(',').next().unwrap_or_default();
    let name = first([text(&answer["name"]), &street, whole]).to_owned();
    let street = if text(&answer["name"]).is_empty() { "" } else { &street };
    let town = first([its("city"), its("town"), its("village")]);
    let detail = joined([street, town, its("country")], ", ");
    (!name.is_empty()).then_some(Spot { at, name, detail })
}

/// `arrive`: there by then, in milliseconds. One without a shape: there's no way.
pub fn route(from: Point, to: Point, mode: Mode, language: &str, arrive: Option<i64>) -> Answer<Route> {
    match mode {
        Mode::Transit => {
            let mut address = format!(
                "{TRANSITOUS}?fromPlace={},{}&toPlace={},{}&language={}",
                from.0,
                from.1,
                to.0,
                to.1,
                web::escaped(language)
            );
            if let Some(by) = arrive.and_then(|at| Timestamp::from_second(at / 1000).ok()) {
                address += &format!("&time={}&arriveBy=true", web::escaped(&by.to_string()));
            }
            Ok(by_transit(&get(&address)?, arrive))
        }
        _ => {
            let costing = match mode {
                Mode::Car => "auto",
                Mode::Bike => "bicycle",
                _ => "pedestrian",
            };
            let end = |at: Point| json!({ "lat": at.0, "lon": at.1 });
            let about = json!({
                "locations": [end(from), end(to)],
                "costing": costing,
                "units": "kilometers",
                "language": spoken(language),
            });
            let answer = get(&format!("{VALHALLA}?json={}", web::escaped(&about.to_string())))?;
            let mut route = by_road(&answer);
            route.start = arrive.map(|at| at - route.duration * 1000);
            Ok(route)
        }
    }
}

/// Valhalla's name for a language it writes its instructions in.
fn spoken(language: &str) -> &'static str {
    const ALL: [&str; 13] = [
        "en-US", "sv-SE", "da-DK", "nb-NO", "fi-FI", "de-DE", "fr-FR", "it-IT", "es-ES", "pt-PT", "pl-PL",
        "ro-RO", "ja-JP",
    ];
    ALL.into_iter().find(|one| one.get(..2) == language.get(..2)).unwrap_or(ALL[0])
}

fn by_road(answer: &Json) -> Route {
    let trip = &answer["trip"];
    let mut route = Route {
        distance: trip["summary"]["length"].as_f64().unwrap_or_default() * 1000.0,
        duration: trip["summary"]["time"].as_f64().unwrap_or_default().round() as i64,
        credits: vec![OSM, ("Routes: Valhalla (FOSSGIS)", "https://valhalla1.openstreetmap.de/")],
        ..Route::default()
    };
    for leg in trip["legs"].as_array().into_iter().flatten() {
        route.shape.extend(polyline(text(&leg["shape"]), 6));
        let turns = leg["maneuvers"].as_array().into_iter().flatten();
        route.steps.extend(turns.map(|turn| {
            let long = turn["length"].as_f64().unwrap_or_default() * 1000.0;
            Step::Turn(text(&turn["instruction"]).into(), long)
        }));
    }
    route
}

fn moment(json: &Json) -> Option<i64> {
    json.as_str()?.parse::<Timestamp>().ok().map(Timestamp::as_millisecond)
}

/// The first; with `arrive` the last one that's there in time.
fn by_transit(answer: &Json, arrive: Option<i64>) -> Route {
    let all = answer["itineraries"].as_array().into_iter().flatten();
    let best = match arrive {
        None => all.into_iter().next(),
        Some(by) => all
            .filter(|one| moment(&one["endTime"]).is_some_and(|end| end <= by))
            .max_by_key(|one| moment(&one["startTime"])),
    };
    let Some(best) = best else { return Route::default() };
    let mut route = Route {
        duration: best["duration"].as_f64().unwrap_or_default().round() as i64,
        start: moment(&best["startTime"]),
        credits: vec![("Data: Transitous", "https://transitous.org/sources/"), OSM],
        ..Route::default()
    };
    // (the two ends have no names there)
    let name = |json: &Json| match text(&json["name"]) {
        "START" | "END" => String::new(),
        name => name.into(),
    };
    for leg in best["legs"].as_array().into_iter().flatten() {
        let shape = &leg["legGeometry"];
        let precision = shape["precision"].as_u64().unwrap_or(6);
        route.shape.extend(polyline(text(&shape["points"]), precision as i32));
        let (to, at) = (name(&leg["to"]), moment(&leg["startTime"]));
        route.steps.push(if text(&leg["mode"]) == "WALK" {
            Step::Walk(to, at)
        } else {
            Step::Ride {
                line: first([text(&leg["routeShortName"]), text(&leg["displayName"])]).into(),
                headsign: text(&leg["headsign"]).into(),
                from: name(&leg["from"]),
                to,
                at,
            }
        });
    }
    route
}

/// Google's encoded form of a line. What can't be read ends it.
fn polyline(text: &str, precision: i32) -> Vec<Point> {
    let scale = 10_f64.powi(precision);
    let mut bytes = text.bytes();
    let mut next = || -> Option<i64> {
        let (mut value, mut shift) = (0_i64, 0);
        loop {
            let part = i64::from(bytes.next()?.checked_sub(63)?);
            value |= (part & 0x1f).checked_shl(shift)?;
            shift += 5;
            if part < 0x20 {
                return Some(if value & 1 == 1 { !(value >> 1) } else { value >> 1 });
            }
            if shift > 60 {
                return None;
            }
        }
    };
    let (mut lat, mut lon, mut all) = (0_i64, 0_i64, Vec::new());
    while let (Some(dlat), Some(dlon)) = (next(), next()) {
        (lat, lon) = (lat.wrapping_add(dlat), lon.wrapping_add(dlon));
        let at = (lat as f64 / scale, lon as f64 / scale);
        if at.0.abs() > 90.0 || at.1.abs() > 180.0 {
            break;
        }
        all.push(at);
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_read() {
        let line = polyline("_p~iF~ps|U_ulLnnqC_mqNvxq`@", 5);
        assert_eq!(line, [(38.5, -120.2), (40.7, -120.95), (43.252, -126.453)]);
        assert!(polyline("\u{1}x", 5).is_empty() && polyline("~~~~~~~~~~~~~~~~~~", 6).is_empty());
    }

    #[test]
    fn places_have_a_name_and_where_they_are() {
        let answer = json!({ "features": [
            { "geometry": { "coordinates": [18.1, 59.3] }, "properties": { "name": "Café", "street": "Made-up St", "housenumber": "1", "city": "Town", "country": "Land" } },
            { "geometry": { "coordinates": [18.2, 59.4] }, "properties": { "street": "Made-up St", "housenumber": "2", "county": "Shire" } },
            { "geometry": {}, "properties": { "name": "Nowhere" } },
        ] });
        let all = found(&answer);
        assert_eq!(all.len(), 2);
        assert_eq!((all[0].name.as_str(), all[0].detail.as_str()), ("Café", "Made-up St 1, Town, Land"));
        assert_eq!((all[1].name.as_str(), all[1].detail.as_str()), ("Made-up St 2", "Shire"));
        assert_eq!(named(&json!({ "error": "Unable to geocode" }), (0.0, 0.0)), None);
    }

    #[test]
    fn the_last_trip_that_is_there_in_time() {
        let one = |start: &str, end: &str| {
            json!({ "startTime": start, "endTime": end, "duration": 600, "legs": [
            { "mode": "WALK", "from": { "name": "START" }, "to": { "name": "Stop" }, "startTime": start },
            { "mode": "BUS", "routeShortName": "4", "headsign": "Centre", "from": { "name": "Stop" }, "to": { "name": "END" } },
        ] })
        };
        let answer = json!({ "itineraries": [
            one("2026-12-04T07:00:00Z", "2026-12-04T07:10:00Z"),
            one("2026-12-04T07:20:00Z", "2026-12-04T07:30:00Z"),
            one("2026-12-04T07:40:00Z", "2026-12-04T07:50:00Z"),
        ] });
        let by = "2026-12-04T07:35:00Z".parse::<Timestamp>().expect("a time").as_millisecond();
        let route = by_transit(&answer, Some(by));
        assert_eq!(route.start, moment(&json!("2026-12-04T07:20:00Z")));
        assert!(matches!(&route.steps[0], Step::Walk(to, Some(_)) if to == "Stop"));
        assert!(matches!(&route.steps[1], Step::Ride { line, to, .. } if line == "4" && to.is_empty()));
        assert_eq!(by_transit(&answer, Some(0)), Route::default());
    }

    #[test]
    fn a_route_by_road() {
        let answer = json!({ "trip": { "summary": { "length": 1.2, "time": 300.4 }, "legs": [
            { "shape": "_p~iF~ps|U", "maneuvers": [{ "instruction": "Turn left", "length": 0.3 }] } ] } });
        let route = by_road(&answer);
        assert_eq!((route.distance, route.duration, route.shape.len()), (1200.0, 300, 1));
        assert_eq!(route.steps, [Step::Turn("Turn left".into(), 300.0)]);
        assert_eq!((spoken("sv"), spoken("is")), ("sv-SE", "en-US"));
    }
}
