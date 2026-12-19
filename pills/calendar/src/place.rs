//! An event's place: its location text as a point on the map, searched near the bar's place (Photon, OpenStreetMap's
//! data). Asked only when an event with a location is opened; what's found is kept while the pill runs.

use ostrobar_pill::{Geo, places, web};
use std::collections::HashMap;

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
    let found = places::search(text, near, language, 1, &web::agent("calendar"));
    let found = found.map_err(|e| eprintln!("the place can't be searched: {e}"))?;
    // (named as the event has it)
    let geo = |spot: &places::Spot| Geo { lat: spot.at.0, lon: spot.at.1, name: text.into() };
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
