//! Searches for places by name, with Photon, which uses OpenStreetMap's data. Photon is told what is searched
//! for, which area to prefer, the language, and which pill is asking.

use crate::web;
use serde_json::Value as Json;

const PHOTON: &str = "https://photon.komoot.io/api/";
/// The languages that Photon knows. In other languages, places have their local names.
const LANGUAGES: [&str; 3] = ["de", "en", "fr"];
/// The most characters of a text that are searched for.
const LONGEST: usize = 200;
/// About 50 metres, in degrees.
const SAME: f64 = 0.0005;

/// A latitude and a longitude.
pub type Point = (f64, f64);

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Spot {
    pub at: Point,
    pub name: String,
    /// The rest of the address.
    pub detail: String,
}

/// Returns the `most` best matches, with nearby places first. `agent` says who is asking, and comes from
/// [`web::agent`].
pub fn search(
    what: &str,
    near: Option<Point>,
    language: &str,
    most: usize,
    agent: &str,
) -> Result<Vec<Spot>, String> {
    let what: String = what.trim().chars().take(LONGEST).collect();
    let mut address = format!("{PHOTON}?q={}&limit={most}", web::escaped(&what));
    if let Some((lat, lon)) = near {
        address += &format!("&lat={lat}&lon={lon}");
    }
    if LANGUAGES.contains(&language) {
        address += &format!("&lang={language}");
    }
    let answer = web::get(&address, agent).map_err(|e| e.to_string())?;
    let answer = serde_json::from_str(&answer).map_err(|_| "the answer isn't JSON")?;
    Ok(found(&answer))
}

fn found(answer: &Json) -> Vec<Spot> {
    let all = answer["features"].as_array().into_iter().flatten();
    let one = |feature: &Json| {
        let (about, at) = (&feature["properties"], &feature["geometry"]["coordinates"]);
        let its = |key: &str| about[key].as_str().unwrap_or_default();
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

/// Joins the texts that aren't empty, with `by` between them.
pub fn joined<'a>(all: impl IntoIterator<Item = &'a str>, by: &str) -> String {
    all.into_iter().filter(|one| !one.is_empty()).collect::<Vec<_>>().join(by)
}

/// Returns the first text that isn't empty.
pub fn first<'a>(all: impl IntoIterator<Item = &'a str>) -> &'a str {
    all.into_iter().find(|one| !one.is_empty()).unwrap_or_default()
}

/// Whether two points are so close that they are the same place.
pub fn is_same(a: Point, b: Point) -> bool {
    (a.0 - b.0).abs() < SAME && (a.1 - b.1).abs() < SAME / a.0.to_radians().cos().max(0.1)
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
        let all = found(&answer);
        assert_eq!(all.len(), 2);
        assert_eq!((all[0].name.as_str(), all[0].detail.as_str()), ("Café", "Made-up St 1, Town, Land"));
        assert_eq!((all[1].name.as_str(), all[1].detail.as_str()), ("Made-up St 2", "Shire"));
    }

    #[test]
    fn the_same_place() {
        assert!(is_same((59.3, 18.1), (59.3004, 18.1009)) && !is_same((59.3, 18.1), (59.301, 18.1)));
    }
}
