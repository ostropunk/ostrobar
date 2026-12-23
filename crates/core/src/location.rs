//! Works out where the bar is and where the user lives, from `"location"` and `"home"` in the config. Each is
//! either written there, or is `"keyring"` when it is saved in the keyring. `"location": "home"` means that
//! the bar is at the user's home.

use crate::{
    Object,
    keyring::{self, Unkept},
};
use ostrobar_protocol::{
    geo::Geo,
    message::{Location, ToPill},
};
use serde_json::{Value as Json, json};

/// The name of the service in the keyring. It can't change: users have places saved under it.
const SERVICE: &str = "ostrobar-place";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Which {
    Bar,
    Home,
}

impl Which {
    pub const ALL: [Self; 2] = [Self::Bar, Self::Home];

    /// Returns the name of the setting in the config, which is also the name in the keyring.
    pub fn key(self) -> &'static str {
        match self {
            Self::Bar => "location",
            Self::Home => "home",
        }
    }

    /// Reads the place from the keyring. If the keyring is locked, this waits for the user to unlock it, and
    /// returns an error if that doesn't happen.
    pub fn kept(self) -> Result<Option<Location>, Unkept> {
        let kept = keyring::look(SERVICE, self.key(), keyring::UNLOCKED_WITHIN)?;
        Ok(kept.and_then(|kept| valid(&serde_json::from_str(&kept).ok()?)))
    }

    /// Saves the place in the keyring, over the one that is there.
    pub fn keep(self, place: &Location) -> Result<(), Unkept> {
        let label = match self {
            Self::Bar => "ostrobar: the bar's place",
            Self::Home => "ostrobar: your home",
        };
        let place = written(place).to_string();
        keyring::store(SERVICE, self.key(), label, &place, keyring::UNLOCKED_WITHIN)
    }

    /// Removes the place from the keyring, if it is there.
    pub fn forget(self) -> Result<(), Unkept> {
        keyring::clear(SERVICE, self.key(), keyring::UNLOCKED_WITHIN)
    }
}

/// What the config says about a place.
#[derive(Debug, Clone, PartialEq)]
pub enum Says {
    Place(Location),
    InKeyring,
    Nothing,
}

/// Makes a place that can be saved. The position is rounded as in the config. Returns `None` if there is no
/// such position on Earth.
pub fn place(name: &str, lat: f64, lon: f64) -> Option<Location> {
    valid(&json!({ "name": name, "lat": short(lat), "lon": short(lon) }))
}

/// Rounds to six decimals, which is a tenth of a metre.
fn short(degrees: f64) -> f64 {
    (degrees * 1e6).round() / 1e6
}

/// Returns the place in the form that it is saved in.
pub fn written(place: &Location) -> Json {
    json!({ "name": place.name, "lat": short(place.lat), "lon": short(place.lon) })
}

/// The places as the config has them.
#[derive(Clone, Copy)]
pub struct Places<'a> {
    config: &'a Object,
}

impl<'a> Places<'a> {
    pub fn new(config: &'a Object) -> Self {
        Self { config }
    }

    /// Returns which of the two places says where the bar is.
    pub fn bar(self) -> Which {
        if self.says(Which::Bar, "home") { Which::Home } else { Which::Bar }
    }

    pub fn find(self, which: Which) -> Says {
        if self.says(which, "keyring") {
            return Says::InKeyring;
        }
        self.config.get(which.key()).and_then(valid).map_or(Says::Nothing, Says::Place)
    }

    fn says(self, which: Which, word: &str) -> bool {
        self.config.get(which.key()).and_then(Json::as_str) == Some(word)
    }

    fn rounds(self) -> bool {
        self.config.get("roundHome") == Some(&Json::Bool(true))
    }

    /// Returns the width in metres of the square that hides the exact position of the home.
    fn square(self) -> f64 {
        self.config.get("roundHomeTo").and_then(Json::as_f64).unwrap_or(200.0).clamp(50.0, 10_000.0)
    }

    /// Returns the places that have to be read from the keyring before [`Self::told`] can be used.
    pub fn in_keyring(self) -> Vec<Which> {
        // The home is needed even if the bar is somewhere else, to know whether the bar is at home.
        [Which::Bar, Which::Home].into_iter().filter(|which| self.says(*which, "keyring")).collect()
    }

    /// Returns the bar's location in the form that the pills get. `kept` returns a place that has been read
    /// from the keyring. `word` is the word to use for the home, instead of its address.
    pub fn told(self, word: &str, kept: impl Fn(Which) -> Option<Location>) -> Option<Location> {
        let find = |which: Which| match self.find(which) {
            Says::Place(place) => Some(place),
            Says::InKeyring => kept(which),
            Says::Nothing => None,
        };
        Some(self.hide_home(word, find(self.bar())?, find(Which::Home)))
    }

    /// Changes a place to what the pills are allowed to know. The home is called `word`, so that its address
    /// isn't given away. `home` is `None` if there is none, or if it couldn't be read.
    fn hide_home(self, word: &str, mut place: Location, home: Option<Location>) -> Location {
        let unknown = home.is_none() && self.says(Which::Home, "keyring");
        let home = home.filter(|home| is_near(home, &place));
        if home.is_some() {
            (place.name, place.home) = (word.to_owned(), true);
        }
        if !self.rounds() {
            return place;
        }
        // If the home couldn't be read, this place may be the home, so it is rounded too.
        if let Some(square) = home.or(unknown.then(|| place.clone())) {
            (place.lat, place.lon) = rounded(&square, self.square());
        }
        place
    }

    /// Does the same with the places that one pill sends to another, both in a parcel and in a question.
    pub fn hide_in(self, word: &str, message: &mut ToPill, kept: impl Fn(Which) -> Option<Location>) {
        let home = match self.find(Which::Home) {
            Says::Place(home) => Some(home),
            Says::InKeyring => kept(Which::Home),
            Says::Nothing => None,
        };
        // Hides the place in a text, and returns whether it is the home.
        let hide = |text: &mut String| {
            let Some(Geo { lat, lon, name }) = Geo::read(text) else { return false };
            let was = Location { name, lat, lon, home: false };
            let place = self.hide_home(word, was.clone(), home.clone());
            if place != was {
                *text = Geo { lat: place.lat, lon: place.lon, name: place.name }.write();
            }
            place.home
        };
        match message {
            ToPill::Parcel { parcel, .. } if parcel.kind == "geo" => {
                if hide(&mut parcel.data) {
                    word.clone_into(&mut parcel.label);
                }
            }
            ToPill::Question { data: Json::Object(data), .. } => {
                for value in data.values_mut() {
                    if let Json::String(text) = value {
                        hide(text);
                    }
                }
            }
            _ => {}
        }
    }
}

/// Reads a value as a place. Returns `None` if there is no such position on Earth.
fn valid(value: &Json) -> Option<Location> {
    let mut place: Location = serde_json::from_value(value.clone()).ok()?;
    let is = |number: f64, most: f64| number.is_finite() && number.abs() <= most;
    if !is(place.lat, 90.0) || !is(place.lon, 180.0) {
        return None;
    }
    place.name = place.name.chars().take(200).collect();
    place.home = false;
    Some(place)
}

/// Returns how many degrees of longitude are as long as one degree of latitude.
fn wider(lat: f64) -> f64 {
    1.0 / lat.to_radians().cos().max(0.1)
}

/// Whether two places are within about 50 metres of each other.
fn is_near(a: &Location, b: &Location) -> bool {
    const NEAR: f64 = 0.0005;
    (a.lat - b.lat).abs() < NEAR && (a.lon - b.lon).abs() < NEAR * wider(b.lat)
}

/// Returns the middle of the square that the place is in. `metres` is the width of the square. The squares
/// are always the same, so a pill learns nothing more by asking again.
fn rounded(place: &Location, metres: f64) -> (f64, f64) {
    // A degree of latitude is about 111 km.
    let step = metres * 0.000_009;
    let middle = |x: f64, step: f64| (((x / step).floor() + 0.5) * step * 1e5).round() / 1e5;
    (middle(place.lat, step), middle(place.lon, step * wider(place.lat)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ostrobar_protocol::message::Parcel;
    use serde_json::json;

    fn place(name: &str, lat: f64, lon: f64) -> Location {
        Location { name: name.into(), lat, lon, home: false }
    }

    /// Returns which places have to be read from the keyring, and what the pills are told. `bar` and `home`
    /// are what is in the keyring.
    fn told(config: &Json, bar: Option<Location>, home: Option<Location>) -> (Vec<Which>, Option<Location>) {
        let config = config.as_object().cloned().unwrap_or_default();
        let places = Places::new(&config);
        let told = places.told("Home", |which| if which == Which::Bar { bar.clone() } else { home.clone() });
        (places.in_keyring(), told)
    }

    #[test]
    fn a_place_is_the_configs_or_the_keyrings() {
        let (town, house) = (place("Town", 10.0, 20.0), place("House", 10.1, 20.1));
        let written = json!({ "name": "Here", "lat": 1, "lon": 2.5 });
        assert_eq!(
            told(&json!({ "location": written }), None, None),
            (vec![], Some(place("Here", 1.0, 2.5)))
        );
        let both = (Some(town.clone()), Some(house.clone()));
        assert_eq!(
            told(&json!({ "location": "keyring", "home": "keyring" }), both.0.clone(), both.1.clone()),
            (vec![Which::Bar, Which::Home], Some(town))
        );
        assert_eq!(
            told(&json!({ "location": "home", "home": "keyring" }), both.0, both.1),
            (vec![Which::Home], Some(Location { name: "Home".into(), home: true, ..house }))
        );
        assert_eq!(told(&json!({ "location": "home", "home": written }), None, None).1.unwrap().name, "Home");
    }

    #[test]
    fn homes_address_is_never_told() {
        let street = "Made-up street 1";
        let house = place(street, 59.334_56, 18.063_21);
        for rounds in [false, true] {
            // The bar's place is either set to the home, or written separately very close to it.
            let beside = json!({ "name": street, "lat": house.lat + 0.0002, "lon": house.lon });
            for location in [json!("home"), beside] {
                let config = json!({ "location": location, "home": "keyring", "roundHome": rounds });
                let told = told(&config, None, Some(house.clone())).1.unwrap();
                assert_eq!((told.name.as_str(), told.home), ("Home", true));
            }
            let config = json!({ "home": "keyring", "roundHome": rounds });
            let geo = |at: &Location| Geo { lat: at.lat, lon: at.lon, name: at.name.clone() }.write();
            let given = |at: &Location| {
                let parcel = Parcel { kind: "geo".into(), data: geo(at), label: at.name.clone(), key: None };
                let mut message = ToPill::Parcel {
                    request: 1,
                    receiver: "a.b".into(),
                    id: String::new(),
                    from: "c".into(),
                    parcel,
                };
                let kept = |_| Some(house.clone());
                Places::new(config.as_object().unwrap()).hide_in("Home", &mut message, kept);
                serde_json::to_string(&message).unwrap()
            };
            assert!(!given(&house).contains("street") && given(&house).contains("Home"));
            assert!(given(&place("Elsewhere 2", 57.7, 11.97)).contains("Elsewhere"));
        }
    }

    #[test]
    fn what_isnt_a_place_is_none() {
        for wrong in [
            json!({ "name": "x" }),
            json!({ "lat": 91, "lon": 0 }),
            json!({ "lat": 0, "lon": -181 }),
            json!({ "lat": "1", "lon": 2 }),
            json!("home"),
            json!(null),
        ] {
            assert_eq!(told(&json!({ "location": wrong }), None, None).1, None, "{wrong}");
        }
        assert_eq!(told(&json!({ "location": "keyring" }), None, None), (vec![Which::Bar], None));
    }

    #[test]
    fn home_is_told_to_200_metres_when_thats_wanted_and_nothing_else_is() {
        let house = place("House", 59.334_56, 18.063_21);
        let config = |location: Json| json!({ "location": location, "home": "keyring", "roundHome": true });
        let (read, at_home) = told(&config(json!("home")), None, Some(house.clone()));
        let at_home = at_home.unwrap();
        assert_eq!(read, [Which::Home]);
        let off = ((at_home.lat - house.lat).abs(), (at_home.lon - house.lon).abs());
        assert!(off.0 <= 0.0009 && off.1 <= 0.0018 && off != (0.0, 0.0), "{off:?}");
        let mut wide = config(json!("home"));
        wide["roundHomeTo"] = json!(2000);
        let wide = told(&wide, None, Some(house.clone())).1.unwrap();
        assert!((wide.lat - house.lat).abs() <= 0.009 && wide.lat != at_home.lat);
        // The place is a little beside the home. It gets the same square as the home, even if another square
        // is closer.
        let beside = json!({ "lat": house.lat + 0.0004, "lon": house.lon - 0.0004 });
        let (read, beside) = told(&config(beside), None, Some(house.clone()));
        assert_eq!(read, [Which::Home]);
        assert_eq!(beside.map(|p| (p.lat, p.lon)), Some((at_home.lat, at_home.lon)));
        // The place is somewhere else, so it isn't changed.
        let away = json!({ "name": "Away", "lat": 57.7, "lon": 11.97 });
        assert_eq!(told(&config(away.clone()), None, Some(house)).1, Some(place("Away", 57.7, 11.97)));
        // The places that pills send to each other are hidden in the same way.
        let there = json!({ "home": { "lat": 59.334_56, "lon": 18.063_21 }, "roundHome": true });
        let asked = |to: &str| {
            let data = json!({ "to": to, "arrive": 1 });
            let mut question =
                ToPill::Question { request: 1, receiver: "a.b".into(), question: "leave-by".into(), data };
            Places::new(there.as_object().unwrap()).hide_in("Home", &mut question, |_| None);
            let ToPill::Question { data, .. } = question else { return String::new() };
            data["to"].as_str().unwrap_or_default().to_owned()
        };
        assert_eq!(
            asked("geo:59.33456,18.06321?q=Us"),
            format!("geo:{},{}?q=Home", at_home.lat, at_home.lon)
        );
        assert_eq!(asked("geo:57.7,11.97"), "geo:57.7,11.97");
        // The home can't be read, so this place may be the home.
        assert_ne!(told(&config(away), None, None).1, Some(place("Away", 57.7, 11.97)));
    }
}
