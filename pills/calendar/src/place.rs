//! An event's place: its location text as a point on the map, searched near the bar's place (Photon, OpenStreetMap's
//! data). Asked only when an event with a location is opened; what's found is kept while the pill runs.

use ostrobar_pill::{Geo, web};
use serde_json::Value as Json;
use std::collections::HashMap;

const SEARCH: &str = "https://photon.komoot.io/api/";
/// Photon's languages; for others, the places' own names.
const LANGUAGES: [&str; 3] = ["de", "en", "fr"];
/// More of a location isn't searched.
const LONGEST: usize = 200;
/// The newest so many are kept.
const KEPT: usize = 100;

#[derive(Debug, Clone, PartialEq)]
pub enum Spot {
    Finding,
    Found(Geo),
    /// Searched, and nothing's there.
    Nowhere,
}

/// What's found, by location text.
#[derive(Debug, Default)]
pub struct Places {
    spots: HashMap<String, (Spot, u64)>,
    asked: u64,
}

impl Places {
    pub fn get(&self, text: &str) -> Option<&Spot> {
        self.spots.get(key(text)?).map(|(spot, _)| spot)
    }

    /// True: it has to be searched (it's marked as being found now).
    pub fn wants(&mut self, text: &str) -> bool {
        let Some(key) = key(text) else { return false };
        if self.spots.contains_key(key) {
            return false;
        }
        self.put(text, Spot::Finding);
        true
    }

    /// None: it couldn't be asked, and is asked again next time.
    pub fn put(&mut self, text: &str, spot: Spot) {
        let Some(key) = key(text) else { return };
        self.asked += 1;
        self.spots.insert(key.into(), (spot, self.asked));
        if self.spots.len() > KEPT {
            let oldest = self.spots.iter().min_by_key(|(_, (_, at))| *at).map(|(key, _)| key.clone());
            oldest.map(|key| self.spots.remove(&key));
        }
    }

    pub fn forget(&mut self, text: &str) {
        key(text).map(|key| self.spots.remove(key));
    }
}

fn key(text: &str) -> Option<&str> {
    let text = text.trim();
    let end = text.char_indices().nth(LONGEST).map_or(text.len(), |(at, _)| at);
    Some(&text[..end]).filter(|text| !text.is_empty())
}

/// A `geo:` link is a place already; else the best that's found. Err: it couldn't be asked.
pub fn find(text: &str, near: Option<(f64, f64)>, language: &str) -> Result<Spot, ()> {
    let Some(text) = key(text) else { return Ok(Spot::Nowhere) };
    if let Some(geo) = Geo::read(text) {
        return Ok(Spot::Found(Geo {
            name: if geo.name.is_empty() { text.into() } else { geo.name },
            ..geo
        }));
    }
    let mut asks = vec![format!("q={}", web::escaped(text)), "limit=1".into()];
    if LANGUAGES.contains(&language) {
        asks.push(format!("lang={language}"));
    }
    if let Some((lat, lon)) = near {
        asks.extend([format!("lat={lat}"), format!("lon={lon}")]);
    }
    let answer = web::get(&format!("{SEARCH}?{}", asks.join("&")), &web::agent("calendar")).map_err(|e| {
        eprintln!("the place can't be searched: {e}");
    })?;
    let answer: Json =
        serde_json::from_str(&answer).map_err(|_| eprintln!("the place search answered no JSON"))?;
    Ok(first(&answer, text).map_or(Spot::Nowhere, Spot::Found))
}

/// The first feature, named as the event has it.
fn first(answer: &Json, text: &str) -> Option<Geo> {
    let at = &answer["features"].as_array()?.first()?["geometry"]["coordinates"];
    Some(Geo { lat: at[1].as_f64()?, lon: at[0].as_f64()?, name: text.into() })
}

/// About 50 m of each other: the same place (your home).
pub fn same(a: (f64, f64), b: (f64, f64)) -> bool {
    const NEAR: f64 = 0.0005;
    (a.0 - b.0).abs() < NEAR && (a.1 - b.1).abs() < NEAR / a.0.to_radians().cos().max(0.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_first_one_found() {
        let answer = json!({ "features": [{ "geometry": { "coordinates": [18.07, 59.33] }, "properties": { "name": "X" } }] });
        assert_eq!(first(&answer, "Café 9"), Some(Geo { lat: 59.33, lon: 18.07, name: "Café 9".into() }));
        assert_eq!(first(&json!({ "features": [] }), "x"), None);
    }

    #[test]
    fn a_link_is_a_place_already() {
        let Ok(Spot::Found(geo)) = find("geo:59.3,18.1?q=The%20park", None, "en") else { panic!() };
        assert_eq!((geo.lat, geo.name.as_str()), (59.3, "The park"));
    }

    #[test]
    fn kept_while_it_runs() {
        let mut places = Places::default();
        assert!(places.wants(" Café 9 ") && !places.wants("Café 9"));
        assert_eq!(places.get("Café 9"), Some(&Spot::Finding));
        for i in 0..=KEPT {
            places.put(&i.to_string(), Spot::Nowhere);
        }
        assert_eq!(places.get("Café 9"), None, "the oldest goes");
        assert!(same((59.3, 18.1), (59.3004, 18.1009)) && !same((59.3, 18.1), (59.301, 18.1)));
    }
}
