//! Finds an event's place on the map from the text in its location. It searches with Photon, which uses
//! OpenStreetMap's data, and prefers places near the bar's own. It only searches when the user opens an event
//! with a location. The results are kept as long as the pill runs.

use ostrobar_pill::{GeoUri, places, retry_pause_ms, web};
use std::collections::HashMap;

/// The most characters of a location that are searched for.
const MAX_SEARCH_CHARACTERS: usize = 200;
/// The most places that are kept. The oldest are removed first.
const MAX_CACHED_PLACES: usize = 100;
/// The longest wait before a search that couldn't be made is tried again, in milliseconds.
const LONGEST_RETRY_PAUSE_MS: i64 = 30 * 60_000;

#[derive(Debug, Clone, PartialEq)]
pub enum PlaceSearchState {
    Searching,
    Found(GeoUri),
    /// The place was searched for, but nothing was found.
    NotFound,
    /// The search couldn't be made, for example because there is no network.
    Failed {
        retry_at: i64,
    },
}

#[derive(Debug)]
struct CachedPlace {
    state: PlaceSearchState,
    /// Shows the order in which the places were saved.
    number: u64,
    /// How many searches in a row couldn't be made.
    failed_tries: usize,
}

/// The places that have been searched for, by the text of the location.
#[derive(Debug, Default)]
pub struct CachedPlaces {
    places: HashMap<String, CachedPlace>,
    insert_count: u64,
}

impl CachedPlaces {
    pub fn get(&self, text: &str) -> Option<&PlaceSearchState> {
        self.places.get(search_text(text)?).map(|place| &place.state)
    }

    /// Whether the place has to be searched for. If so, it is also marked as being searched for now. A search that
    /// couldn't be made is tried again after a while.
    pub fn start_search(&mut self, text: &str, now: i64) -> bool {
        let needs_search = match self.get(text) {
            None => search_text(text).is_some(),
            Some(PlaceSearchState::Failed { retry_at }) => *retry_at <= now,
            Some(_) => false,
        };
        if needs_search {
            self.insert(text, PlaceSearchState::Searching);
        }
        needs_search
    }

    /// Lets a search that couldn't be made be tried again at once, because the user has opened the event again.
    pub fn end_retry_pause(&mut self, text: &str) {
        let place = search_text(text).and_then(|key| self.places.get_mut(key));
        if let Some(PlaceSearchState::Failed { retry_at }) = place.map(|place| &mut place.state) {
            *retry_at = 0;
        }
    }

    /// Returns when the search for a place is tried again, if the last one couldn't be made.
    pub fn next_retry_at(&self, text: &str) -> Option<i64> {
        match self.get(text) {
            Some(PlaceSearchState::Failed { retry_at }) => Some(*retry_at),
            _ => None,
        }
    }

    /// Saves the result of a search. None means that it couldn't be made.
    pub fn handle_result(&mut self, text: &str, state: Option<PlaceSearchState>, now: i64) {
        // If the place isn't there, the user has had it forgotten since.
        let Some(place) = search_text(text).and_then(|key| self.places.get_mut(key)) else { return };
        place.failed_tries = if state.is_some() { 0 } else { place.failed_tries + 1 };
        let retry_at = now + retry_pause_ms(place.failed_tries, LONGEST_RETRY_PAUSE_MS);
        place.state = state.unwrap_or(PlaceSearchState::Failed { retry_at });
    }

    fn insert(&mut self, text: &str, state: PlaceSearchState) {
        let Some(key) = search_text(text) else { return };
        self.insert_count += 1;
        let failed_tries = self.places.get(key).map_or(0, |place| place.failed_tries);
        self.places.insert(key.into(), CachedPlace { state, number: self.insert_count, failed_tries });
        if self.places.len() > MAX_CACHED_PLACES {
            let oldest = self.places.iter().min_by_key(|(_, place)| place.number).map(|(key, _)| key.clone());
            oldest.map(|key| self.places.remove(&key));
        }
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
        assert!(places.start_search(" Café 9 ", 0) && !places.start_search("Café 9", 0));
        assert_eq!(places.get("Café 9"), Some(&PlaceSearchState::Searching));
        for i in 0..=MAX_CACHED_PLACES {
            places.insert(&i.to_string(), PlaceSearchState::NotFound);
        }
        assert_eq!(places.get("Café 9"), None, "the oldest goes");
    }

    #[test]
    fn a_search_that_fails_waits_longer_each_time() {
        const MINUTE_MS: i64 = 60_000;
        let mut places = CachedPlaces::default();
        assert!(places.start_search("Café 9", 0));
        places.handle_result("Café 9", None, 0);
        assert!(!places.start_search("Café 9", MINUTE_MS - 1), "not at once");
        assert_eq!(places.next_retry_at("Café 9"), Some(MINUTE_MS));
        assert!(places.start_search("Café 9", MINUTE_MS));
        assert_eq!(places.next_retry_at("Café 9"), None, "it is on its way");
        places.handle_result("Café 9", None, MINUTE_MS);
        assert_eq!(places.next_retry_at("Café 9"), Some(3 * MINUTE_MS));
        places.handle_result("Café 9", Some(PlaceSearchState::NotFound), MINUTE_MS);
        assert!(!places.start_search("Café 9", i64::MAX), "there is an answer now");
        assert!(places.start_search("Park", 0));
        places.handle_result("Park", None, 0);
        places.end_retry_pause("Park");
        assert!(places.start_search("Park", 0), "the user has opened the event again");
        places.end_retry_pause("Park");
        assert!(!places.start_search("Park", 0), "it is on its way");
        places.handle_result("Forgotten", None, 0);
        assert_eq!(places.get("Forgotten"), None);
    }
}
