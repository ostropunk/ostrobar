//! Finds an event's place on the map from the text in its location. It searches with Photon, which uses
//! OpenStreetMap's data, and prefers places near the bar's own. It only searches when the user opens an event
//! with a location. The results are kept as long as the pill runs.

use ostrobar_pill::{Geo, places, web};
use std::collections::HashMap;

/// The most characters of a location that are searched for.
const LONGEST: usize = 200;
/// The most places that are kept. The oldest are removed first.
const KEPT: usize = 100;

#[derive(Debug, Clone, PartialEq)]
pub enum Spot {
    Finding,
    Found(Geo),
    /// The place was searched for, but nothing was found.
    Nowhere,
}

/// The places that have been searched for, by the text of the location. The number shows the order they were
/// saved in.
#[derive(Debug, Default)]
pub struct Places {
    spots: HashMap<String, (Spot, u64)>,
    asked: u64,
}

impl Places {
    pub fn get(&self, text: &str) -> Option<&Spot> {
        self.spots.get(key(text)?).map(|(spot, _)| spot)
    }

    /// Whether the place has to be searched for. If so, it is also marked as being searched for now.
    pub fn wants(&mut self, text: &str) -> bool {
        let Some(key) = key(text) else { return false };
        if self.spots.contains_key(key) {
            return false;
        }
        self.put(text, Spot::Finding);
        true
    }

    /// Saves the result of a search.
    pub fn put(&mut self, text: &str, spot: Spot) {
        let Some(key) = key(text) else { return };
        self.asked += 1;
        self.spots.insert(key.into(), (spot, self.asked));
        if self.spots.len() > KEPT {
            let oldest = self.spots.iter().min_by_key(|(_, (_, at))| *at).map(|(key, _)| key.clone());
            oldest.map(|key| self.spots.remove(&key));
        }
    }

    /// Forgets a place that couldn't be searched for, so that the search is made again the next time.
    pub fn forget(&mut self, text: &str) {
        key(text).map(|key| self.spots.remove(key));
    }
}

fn key(text: &str) -> Option<&str> {
    let text = text.trim();
    let end = text.char_indices().nth(LONGEST).map_or(text.len(), |(at, _)| at);
    Some(&text[..end]).filter(|text| !text.is_empty())
}

/// Finds the place. If the text is a `geo:` link, it already says where it is. Otherwise, the best match is
/// used. Returns an error if the search couldn't be made.
pub fn find(text: &str, near: Option<(f64, f64)>, language: &str) -> Result<Spot, ()> {
    let Some(text) = key(text) else { return Ok(Spot::Nowhere) };
    if let Some(geo) = Geo::read(text) {
        return Ok(Spot::Found(Geo {
            name: if geo.name.is_empty() { text.into() } else { geo.name },
            ..geo
        }));
    }
    let found = places::search(text, near, language, 1, &web::user_agent("calendar"));
    let found = found.map_err(|e| eprintln!("the place can't be searched: {e}"))?;
    // The place keeps the name that the event gives it.
    let geo = |spot: &places::FoundPlace| Geo { lat: spot.point.0, lon: spot.point.1, name: text.into() };
    Ok(found.first().map_or(Spot::Nowhere, |spot| Spot::Found(geo(spot))))
}

#[cfg(test)]
mod tests {
    use super::*;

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
    }
}
