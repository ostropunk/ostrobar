//! Works out where the bar is and where the user lives, from `"location"` and `"home"` in the config. Each is
//! either written there, or is `"keyring"` when it is saved in the keyring. `"location": "home"` means that
//! the bar is at the user's home.

use crate::{
    Object,
    keyring::{self, KeyringError},
};
use ostrobar_protocol::{
    geo::GeoUri,
    message::{Location, ToPill},
};
use serde_json::{Value as Json, json};

/// The name of the service in the keyring. It can't change: users have places saved under it.
const KEYRING_SERVICE: &str = "ostrobar-place";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LocationKind {
    Bar,
    Home,
}

impl LocationKind {
    pub const ALL: [Self; 2] = [Self::Bar, Self::Home];

    /// Returns the name of the setting in the config, which is also the name in the keyring.
    pub fn setting_name(self) -> &'static str {
        match self {
            Self::Bar => "location",
            Self::Home => "home",
        }
    }

    /// Reads the place from the keyring. If the keyring is locked, this waits for the user to unlock it, and
    /// returns an error if that doesn't happen.
    pub fn load_from_keyring(self) -> Result<Option<Location>, KeyringError> {
        let saved_text = keyring::try_read_secret(
            KEYRING_SERVICE,
            self.setting_name(),
            keyring::UNLOCK_TIME_LIMIT_SECONDS,
        )?;
        Ok(saved_text.and_then(|text| read_location(&serde_json::from_str(&text).ok()?)))
    }

    /// Saves the place in the keyring, over the one that is there.
    pub fn save_to_keyring(self, location: &Location) -> Result<(), KeyringError> {
        let label = match self {
            Self::Bar => "ostrobar: the bar's location",
            Self::Home => "ostrobar: your home",
        };
        let location_text = location_json(location).to_string();
        keyring::save_secret(
            KEYRING_SERVICE,
            self.setting_name(),
            label,
            &location_text,
            keyring::UNLOCK_TIME_LIMIT_SECONDS,
        )
    }

    /// Removes the place from the keyring, if it is there.
    pub fn remove_from_keyring(self) -> Result<(), KeyringError> {
        keyring::remove_secret(KEYRING_SERVICE, self.setting_name(), keyring::UNLOCK_TIME_LIMIT_SECONDS)
    }
}

/// What the config says about a place.
#[derive(Debug, Clone, PartialEq)]
pub enum LocationSetting {
    InConfig(Location),
    InKeyring,
    NotSet,
}

/// Makes a place that can be saved. The position is rounded as in the config. Returns `None` if there is no
/// such position on Earth.
pub fn rounded_location(name: &str, lat: f64, lon: f64) -> Option<Location> {
    read_location(&json!({ "name": name, "lat": round_degrees(lat), "lon": round_degrees(lon) }))
}

/// Rounds to six decimals, which is a tenth of a metre.
fn round_degrees(degrees: f64) -> f64 {
    (degrees * 1e6).round() / 1e6
}

/// Returns the place in the form that it is saved in.
pub fn location_json(location: &Location) -> Json {
    json!({ "name": location.name, "lat": round_degrees(location.lat), "lon": round_degrees(location.lon) })
}

/// The places as the config has them.
#[derive(Clone, Copy)]
pub struct Locations<'a> {
    config: &'a Object,
}

impl<'a> Locations<'a> {
    pub fn new(config: &'a Object) -> Self {
        Self { config }
    }

    /// Returns which of the two places says where the bar is.
    pub fn bar_location_kind(self) -> LocationKind {
        if self.is_set_to(LocationKind::Bar, "home") { LocationKind::Home } else { LocationKind::Bar }
    }

    pub fn setting(self, kind: LocationKind) -> LocationSetting {
        if self.is_set_to(kind, "keyring") {
            return LocationSetting::InKeyring;
        }
        self.config
            .get(kind.setting_name())
            .and_then(read_location)
            .map_or(LocationSetting::NotSet, LocationSetting::InConfig)
    }

    fn is_set_to(self, kind: LocationKind, word: &str) -> bool {
        self.config.get(kind.setting_name()).and_then(Json::as_str) == Some(word)
    }

    fn rounds_home(self) -> bool {
        self.config.get("roundHome") == Some(&Json::Bool(true))
    }

    /// Returns the width in metres of the square that hides the exact position of the home.
    fn square_width(self) -> f64 {
        self.config.get("roundHomeToMetres").and_then(Json::as_f64).unwrap_or(200.0).clamp(50.0, 10_000.0)
    }

    /// Returns the places that have to be read from the keyring before [`Self::setting`] can be used.
    pub fn kinds_in_keyring(self) -> Vec<LocationKind> {
        // The home is needed even if the bar is somewhere else, to know whether the bar is at home.
        [LocationKind::Bar, LocationKind::Home]
            .into_iter()
            .filter(|kind| self.is_set_to(*kind, "keyring"))
            .collect()
    }

    /// Returns the bar's location in the form that the pills get. `keyring_location` returns a place that has been read
    /// from the keyring. `home_word` is the word to use for the home, instead of its address.
    pub fn location_for_pills(
        self,
        home_word: &str,
        keyring_location: impl Fn(LocationKind) -> Option<Location>,
    ) -> Option<Location> {
        let find_location = |kind: LocationKind| match self.setting(kind) {
            LocationSetting::InConfig(location) => Some(location),
            LocationSetting::InKeyring => keyring_location(kind),
            LocationSetting::NotSet => None,
        };
        Some(self.hide_home(
            home_word,
            find_location(self.bar_location_kind())?,
            find_location(LocationKind::Home),
        ))
    }

    /// Changes a place to what the pills are allowed to know. The home is called `home_word`, so that its address
    /// isn't given away. `home` is `None` if there is none, or if it couldn't be read.
    fn hide_home(self, home_word: &str, mut location: Location, home: Option<Location>) -> Location {
        let is_home_unknown = home.is_none() && self.is_set_to(LocationKind::Home, "keyring");
        let home = home.filter(|home| is_near(home, &location));
        if home.is_some() {
            (location.name, location.home) = (home_word.to_owned(), true);
        }
        if !self.rounds_home() {
            return location;
        }
        // If the home couldn't be read, this place may be the home, so it is rounded too.
        if let Some(location_in_square) = home.or(is_home_unknown.then(|| location.clone())) {
            (location.lat, location.lon) = middle_of_square(&location_in_square, self.square_width());
        }
        location
    }

    /// Does the same with the places that one pill sends to another, both in a parcel and in a question.
    pub fn hide_home_in_message(
        self,
        home_word: &str,
        message: &mut ToPill,
        keyring_location: impl Fn(LocationKind) -> Option<Location>,
    ) {
        let home = match self.setting(LocationKind::Home) {
            LocationSetting::InConfig(home) => Some(home),
            LocationSetting::InKeyring => keyring_location(LocationKind::Home),
            LocationSetting::NotSet => None,
        };
        // Hides the place in a text, and returns whether it is the home.
        let hide_home_in_text = |text: &mut String| {
            let Some(GeoUri { lat, lon, name }) = GeoUri::parse(text) else { return false };
            let original = Location { name, lat, lon, home: false };
            let hidden = self.hide_home(home_word, original.clone(), home.clone());
            if hidden != original {
                *text = GeoUri { lat: hidden.lat, lon: hidden.lon, name: hidden.name }.to_uri();
            }
            hidden.home
        };
        match message {
            ToPill::Parcel { parcel, .. } if parcel.kind == "geo" => {
                if hide_home_in_text(&mut parcel.data) {
                    home_word.clone_into(&mut parcel.label);
                }
            }
            ToPill::Question { data: Json::Object(data), .. } => {
                for value in data.values_mut() {
                    if let Json::String(text) = value {
                        hide_home_in_text(text);
                    }
                }
            }
            _ => {}
        }
    }
}

/// Reads a value as a place. Returns `None` if there is no such position on Earth.
fn read_location(value: &Json) -> Option<Location> {
    let mut location: Location = serde_json::from_value(value.clone()).ok()?;
    let is_within = |number: f64, limit: f64| number.is_finite() && number.abs() <= limit;
    if !is_within(location.lat, 90.0) || !is_within(location.lon, 180.0) {
        return None;
    }
    location.name = location.name.chars().take(200).collect();
    location.home = false;
    Some(location)
}

/// Returns how many degrees of longitude are as long as one degree of latitude.
fn longitude_factor(lat: f64) -> f64 {
    1.0 / lat.to_radians().cos().max(0.1)
}

/// Whether two places are within about 50 metres of each other.
fn is_near(a: &Location, b: &Location) -> bool {
    const NEAR_DEGREES: f64 = 0.0005;
    (a.lat - b.lat).abs() < NEAR_DEGREES && (a.lon - b.lon).abs() < NEAR_DEGREES * longitude_factor(b.lat)
}

/// Returns the middle of the square that the place is in. `square_metres` is the width of the square. The squares
/// are always the same, so a pill learns nothing more by asking again.
fn middle_of_square(location: &Location, square_metres: f64) -> (f64, f64) {
    // A degree of latitude is about 111 km.
    let square_degrees = square_metres * 0.000_009;
    let middle_of_step = |degrees: f64, step_degrees: f64| {
        (((degrees / step_degrees).floor() + 0.5) * step_degrees * 1e5).round() / 1e5
    };
    (
        middle_of_step(location.lat, square_degrees),
        middle_of_step(location.lon, square_degrees * longitude_factor(location.lat)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use ostrobar_protocol::message::Parcel;
    use serde_json::json;

    fn location(name: &str, lat: f64, lon: f64) -> Location {
        Location { name: name.into(), lat, lon, home: false }
    }

    /// Returns which places have to be read from the keyring, and what the pills are told. `bar_location` and `home`
    /// are what is in the keyring.
    fn locations_told(
        config: &Json,
        bar_location: Option<Location>,
        home_location: Option<Location>,
    ) -> (Vec<LocationKind>, Option<Location>) {
        let config = config.as_object().cloned().unwrap_or_default();
        let locations = Locations::new(&config);
        let location = locations.location_for_pills("Home", |kind| {
            if kind == LocationKind::Bar { bar_location.clone() } else { home_location.clone() }
        });
        (locations.kinds_in_keyring(), location)
    }

    #[test]
    fn a_place_is_the_configs_or_the_keyrings() {
        let (town, house) = (location("Town", 10.0, 20.0), location("House", 10.1, 20.1));
        let here = json!({ "name": "Here", "lat": 1, "lon": 2.5 });
        assert_eq!(
            locations_told(&json!({ "location": here }), None, None),
            (vec![], Some(location("Here", 1.0, 2.5)))
        );
        let saved_locations = (Some(town.clone()), Some(house.clone()));
        assert_eq!(
            locations_told(
                &json!({ "location": "keyring", "home": "keyring" }),
                saved_locations.0.clone(),
                saved_locations.1.clone()
            ),
            (vec![LocationKind::Bar, LocationKind::Home], Some(town))
        );
        assert_eq!(
            locations_told(
                &json!({ "location": "home", "home": "keyring" }),
                saved_locations.0,
                saved_locations.1
            ),
            (vec![LocationKind::Home], Some(Location { name: "Home".into(), home: true, ..house }))
        );
        assert_eq!(
            locations_told(&json!({ "location": "home", "home": here }), None, None).1.unwrap().name,
            "Home"
        );
    }

    #[test]
    fn homes_address_is_never_told() {
        let street = "Made-up street 1";
        let house = location(street, 59.334_56, -28.063_21);
        for rounds_home in [false, true] {
            // The bar's place is either set to the home, or written separately very close to it.
            let near_home = json!({ "name": street, "lat": house.lat + 0.0002, "lon": house.lon });
            for location in [json!("home"), near_home] {
                let config = json!({ "location": location, "home": "keyring", "roundHome": rounds_home });
                let location = locations_told(&config, None, Some(house.clone())).1.unwrap();
                assert_eq!((location.name.as_str(), location.home), ("Home", true));
            }
            let config = json!({ "home": "keyring", "roundHome": rounds_home });
            let geo_text = |location: &Location| {
                GeoUri { lat: location.lat, lon: location.lon, name: location.name.clone() }.to_uri()
            };
            let message_json = |location: &Location| {
                let parcel = Parcel {
                    kind: "geo".into(),
                    data: geo_text(location),
                    label: location.name.clone(),
                    key: None,
                };
                let mut message = ToPill::Parcel {
                    request: 1,
                    receiver: "a.b".into(),
                    id: String::new(),
                    from: "c".into(),
                    parcel,
                };
                let saved_text = |_| Some(house.clone());
                Locations::new(config.as_object().unwrap()).hide_home_in_message(
                    "Home",
                    &mut message,
                    saved_text,
                );
                serde_json::to_string(&message).unwrap()
            };
            assert!(!message_json(&house).contains("street") && message_json(&house).contains("Home"));
            assert!(message_json(&location("Elsewhere 2", 11.7, 21.97)).contains("Elsewhere"));
        }
    }

    #[test]
    fn what_isnt_a_place_is_none() {
        for invalid_location in [
            json!({ "name": "x" }),
            json!({ "lat": 91, "lon": 0 }),
            json!({ "lat": 0, "lon": -181 }),
            json!({ "lat": "1", "lon": 2 }),
            json!("home"),
            json!(null),
        ] {
            assert_eq!(
                locations_told(&json!({ "location": invalid_location }), None, None).1,
                None,
                "{invalid_location}"
            );
        }
        assert_eq!(
            locations_told(&json!({ "location": "keyring" }), None, None),
            (vec![LocationKind::Bar], None)
        );
    }

    #[test]
    fn home_is_told_to_200_metres_when_thats_wanted_and_nothing_else_is() {
        let house = location("House", 59.334_56, -28.063_21);
        let config = |location: Json| json!({ "location": location, "home": "keyring", "roundHome": true });
        let (kinds_read, at_home) = locations_told(&config(json!("home")), None, Some(house.clone()));
        let at_home = at_home.unwrap();
        assert_eq!(kinds_read, [LocationKind::Home]);
        let offset = ((at_home.lat - house.lat).abs(), (at_home.lon - house.lon).abs());
        assert!(offset.0 <= 0.0009 && offset.1 <= 0.0018 && offset != (0.0, 0.0), "{offset:?}");
        let mut wide_config = config(json!("home"));
        wide_config["roundHomeToMetres"] = json!(2000);
        let wide_location = locations_told(&wide_config, None, Some(house.clone())).1.unwrap();
        assert!((wide_location.lat - house.lat).abs() <= 0.009 && wide_location.lat != at_home.lat);
        // The place is a little beside the home. It gets the same square as the home, even if another square
        // is closer.
        let near_home = json!({ "lat": house.lat + 0.0004, "lon": house.lon - 0.0004 });
        let (kinds_read, near_home_location) = locations_told(&config(near_home), None, Some(house.clone()));
        assert_eq!(kinds_read, [LocationKind::Home]);
        assert_eq!(
            near_home_location.map(|location| (location.lat, location.lon)),
            Some((at_home.lat, at_home.lon))
        );
        // The place is somewhere else, so it isn't changed.
        let away = json!({ "name": "Away", "lat": 11.7, "lon": 21.97 });
        assert_eq!(
            locations_told(&config(away.clone()), None, Some(house)).1,
            Some(location("Away", 11.7, 21.97))
        );
        // The places that pills send to each other are hidden in the same way.
        let home_config = json!({ "home": { "lat": 59.334_56, "lon": -28.063_21 }, "roundHome": true });
        let place_in_question = |address: &str| {
            let data = json!({ "to": address, "arrive": 1 });
            let mut question =
                ToPill::Question { request: 1, receiver: "a.b".into(), question: "leave-by".into(), data };
            Locations::new(home_config.as_object().unwrap()).hide_home_in_message(
                "Home",
                &mut question,
                |_| None,
            );
            let ToPill::Question { data, .. } = question else { return String::new() };
            data["to"].as_str().unwrap_or_default().to_owned()
        };
        assert_eq!(
            place_in_question("geo:59.33456,-28.06321?q=Us"),
            format!("geo:{},{}?q=Home", at_home.lat, at_home.lon)
        );
        assert_eq!(place_in_question("geo:11.7,21.97"), "geo:11.7,21.97");
        // The home can't be read, so this place may be the home.
        assert_ne!(locations_told(&config(away), None, None).1, Some(location("Away", 11.7, 21.97)));
    }
}
