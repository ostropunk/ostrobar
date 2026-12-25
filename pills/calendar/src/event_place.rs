//! Finds an event's place on the map from the text in its location. It searches with Photon, which uses
//! OpenStreetMap's data, and prefers places near the bar's own. It only searches when the user opens an event
//! with a location. The results are kept as long as the pill runs.

use ostrobar_pill::{GeoUri, places, web};
use std::collections::HashMap;

/// The most characters of a location that are searched for.
const MAX_SEARCH_CHARACTERS: usize = 200;
/// The most places that are kept. The oldest are removed first.
const MAX_CACHED_PLACES: usize = 100;

#[derive(Debug, Clone, PartialEq)]
pub enum PlaceSearchState {
    Searching,
    Found(GeoUri),
    /// The place was searched for, but nothing was found.
    NotFound,
}

/// The places that have been searched for, by the text of the location. The number shows the order they were
/// saved in.
#[derive(Debug, Default)]
pub struct CachedPlaces {
    places: HashMap<String, (PlaceSearchState, u64)>,
    insert_count: u64,
}

impl CachedPlaces {
    pub fn get(&self, text: &str) -> Option<&PlaceSearchState> {
        self.places.get(search_text(text)?).map(|(state, _)| state)
    }

    /// Whether the place has to be searched for. If so, it is also marked as being searched for now.
    pub fn start_search(&mut self, text: &str) -> bool {
        let Some(key) = search_text(text) else { return false };
        if self.places.contains_key(key) {
            return false;
        }
        self.insert(text, PlaceSearchState::Searching);
        true
    }

    /// Saves the result of a search.
    pub fn insert(&mut self, text: &str, state: PlaceSearchState) {
        let Some(key) = search_text(text) else { return };
        self.insert_count += 1;
        self.places.insert(key.into(), (state, self.insert_count));
        if self.places.len() > MAX_CACHED_PLACES {
            let oldest =
                self.places.iter().min_by_key(|(_, (_, number))| *number).map(|(key, _)| key.clone());
            oldest.map(|key| self.places.remove(&key));
        }
    }

    /// Forgets a place that couldn't be searched for, so that the search is made again the next time.
    pub fn forget_failed_search(&mut self, text: &str) {
        search_text(text).map(|key| self.places.remove(key));
    }
}

fn search_text(text: &str) -> Option<&str> {
    let text = text.trim();
    let end = text.char_indices().nth(MAX_SEARCH_CHARACTERS).map_or(text.len(), |(index, _)| index);
    Some(&text[..end]).filter(|text| !text.is_empty())
}

/// Finds the place. If the text is a `geo:` link, it already says where it is. Otherwise, the best match is
/// used. Returns an error if the search couldn't be made.
pub fn find_place(
    text: &str,
    near_point: Option<(f64, f64)>,
    language: &str,
) -> Result<PlaceSearchState, ()> {
    let Some(text) = search_text(text) else { return Ok(PlaceSearchState::NotFound) };
    if let Some(address) = GeoUri::parse(text) {
        return Ok(PlaceSearchState::Found(GeoUri {
            name: if address.name.is_empty() { text.into() } else { address.name },
            ..address
        }));
    }
    let search_result = places::search(text, near_point, language, 1, &web::user_agent("calendar"));
    let found_places = search_result.map_err(|e| eprintln!("the place can't be searched: {e}"))?;
    // The place keeps the name that the event gives it.
    let address_of =
        |place: &places::FoundPlace| GeoUri { lat: place.point.0, lon: place.point.1, name: text.into() };
    Ok(found_places
        .first()
        .map_or(PlaceSearchState::NotFound, |place| PlaceSearchState::Found(address_of(place))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_is_a_place_already() {
        let Ok(PlaceSearchState::Found(address)) = find_place("geo:59.3,18.1?q=The%20park", None, "en")
        else {
            panic!()
        };
        assert_eq!((address.lat, address.name.as_str()), (59.3, "The park"));
    }

    #[test]
    fn a_place_is_kept_while_the_pill_runs() {
        let mut places = CachedPlaces::default();
        assert!(places.start_search(" Café 9 ") && !places.start_search("Café 9"));
        assert_eq!(places.get("Café 9"), Some(&PlaceSearchState::Searching));
        for i in 0..=MAX_CACHED_PLACES {
            places.insert(&i.to_string(), PlaceSearchState::NotFound);
        }
        assert_eq!(places.get("Café 9"), None, "the oldest goes");
    }
}
