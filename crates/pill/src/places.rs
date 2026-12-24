//! Searches for places by name, with Photon, which uses OpenStreetMap's data. Photon is told what is searched
//! for, which area to prefer, the language, and which pill is asking.

use crate::texts::{first_filled, join_filled};
use crate::web;
use serde_json::Value as Json;

const PHOTON_ADDRESS: &str = "https://photon.komoot.io/api/";
/// The languages that Photon knows. In other languages, places have their local names.
const PHOTON_LANGUAGES: [&str; 3] = ["de", "en", "fr"];
/// The most characters of a text that are searched for.
const MAX_QUERY_CHARACTERS: usize = 200;
/// About 50 metres, in degrees.
const SAME_PLACE_DEGREES: f64 = 0.0005;

/// A latitude and a longitude.
pub type Point = (f64, f64);

#[derive(Debug, Clone, PartialEq, Default)]
pub struct FoundPlace {
    pub point: Point,
    pub name: String,
    /// The rest of the address.
    pub detail: String,
}

/// Returns the best matches, `limit` at most, with nearby places first. `user_agent` says who is asking, and
/// comes from [`web::user_agent`].
pub fn search(
    query: &str,
    near: Option<Point>,
    language: &str,
    limit: usize,
    user_agent: &str,
) -> Result<Vec<FoundPlace>, String> {
    let query: String = query.trim().chars().take(MAX_QUERY_CHARACTERS).collect();
    let mut address = format!("{PHOTON_ADDRESS}?q={}&limit={limit}", web::percent_encode(&query));
    if let Some((lat, lon)) = near {
        address += &format!("&lat={lat}&lon={lon}");
    }
    if PHOTON_LANGUAGES.contains(&language) {
        address += &format!("&lang={language}");
    }
    let answer = web::get(&address, user_agent).map_err(|e| e.to_string())?;
    let answer = serde_json::from_str(&answer).map_err(|_| "the answer isn't JSON")?;
    Ok(read_places(&answer))
}

fn read_places(answer: &Json) -> Vec<FoundPlace> {
    let features = answer["features"].as_array().into_iter().flatten();
    let read_place = |feature: &Json| {
        let (properties, coordinates) = (&feature["properties"], &feature["geometry"]["coordinates"]);
        let property = |key: &str| properties[key].as_str().unwrap_or_default();
        let street = join_filled([property("street"), property("housenumber")], " ");
        let name = first_filled([property("name"), &street, property("city")]).to_owned();
        let street = if property("name").is_empty() { "" } else { &street };
        let town = first_filled([property("city"), property("county")]);
        let detail = join_filled([street, property("postcode"), town, property("country")], ", ");
        let point = (coordinates[1].as_f64()?, coordinates[0].as_f64()?);
        (!name.is_empty()).then_some(FoundPlace { point, name, detail })
    };
    features.filter_map(read_place).collect()
}

/// Whether two points are so close that they are the same place.
pub fn is_same_place(a: Point, b: Point) -> bool {
    (a.0 - b.0).abs() < SAME_PLACE_DEGREES
        && (a.1 - b.1).abs() < SAME_PLACE_DEGREES / a.0.to_radians().cos().max(0.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn places_have_a_name_and_where_they_are() {
        let answer = json!({ "features": [
            { "geometry": { "coordinates": [18.1, 59.3] }, "properties": { "name": "Café", "street": "Made-up St", "housenumber": "1", "city": "Town", "country": "Land" } },
            { "geometry": { "coordinates": [18.2, 59.4] }, "properties": { "street": "Made-up St", "housenumber": "2", "county": "Shire" } },
            { "geometry": {}, "properties": { "name": "Nowhere" } },
        ] });
        let places = read_places(&answer);
        assert_eq!(places.len(), 2);
        assert_eq!(
            (places[0].name.as_str(), places[0].detail.as_str()),
            ("Café", "Made-up St 1, Town, Land")
        );
        assert_eq!((places[1].name.as_str(), places[1].detail.as_str()), ("Made-up St 2", "Shire"));
    }

    #[test]
    fn the_same_place() {
        assert!(
            is_same_place((59.3, 18.1), (59.3004, 18.1009)) && !is_same_place((59.3, 18.1), (59.301, 18.1))
        );
    }
}
