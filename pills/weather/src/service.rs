//! The weather services, with a file for each in `service/`. None of them needs an account or a key. To add
//! one, write a file there and add it in [`Service::ALL`]. The user can also have providers of their own,
//! which are programs.

mod bright_sky;
mod fmi;
mod met_norway;
mod open_meteo;
pub mod own;
mod smhi;

use crate::forecast::Step;
use jiff::{SignedDuration, Timestamp};
use ostrobar_pill::Provider;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value as Json;
use std::fmt;

const HOUR: i64 = 60 * 60;
/// The name that the user's own providers write for this pill.
const PILL: &str = "weather";

pub trait Source: Sync {
    /// The service's name in the user's config.
    fn id(&self) -> &'static str;
    /// The name that the service uses for itself.
    fn title(&self) -> &'static str;
    /// Whether the user can choose between several models.
    fn has_models(&self) -> bool {
        false
    }
    /// Whether the service wants to know how to reach the user.
    fn wants_contact(&self) -> bool {
        false
    }

    /// Returns the address of the forecast for a place from `hour` on. `model` is empty for the usual one.
    fn address(&self, place: (f64, f64), model: &str, hour: Timestamp) -> String;
    /// Reads the service's answer. The steps can be in any order. Returns None if the answer isn't a
    /// forecast.
    fn read(&self, answer: &str) -> Option<Vec<Step>>;
}

#[derive(Clone, Copy)]
pub enum Service {
    BuiltIn(&'static dyn Source),
    Own(&'static Provider),
}

impl Service {
    pub const SMHI: Self = Self::BuiltIn(&smhi::Smhi);
    pub const OPEN_METEO: Self = Self::BuiltIn(&open_meteo::OpenMeteo);
    pub const MET_NORWAY: Self = Self::BuiltIn(&met_norway::MetNorway);
    pub const BRIGHT_SKY: Self = Self::BuiltIn(&bright_sky::BrightSky);
    pub const FMI: Self = Self::BuiltIn(&fmi::Fmi);
    pub const ALL: [Self; 5] = [Self::SMHI, Self::OPEN_METEO, Self::MET_NORWAY, Self::BRIGHT_SKY, Self::FMI];

    /// Returns the service that the config names. A name that isn't one of ours belongs to one of the user's
    /// own providers. If that isn't there, no other service is asked instead of it.
    pub fn named(id: &str) -> Self {
        let own = || Self::Own(Provider::chosen(PILL, id));
        Self::ALL.into_iter().find(|service| service.id() == id).unwrap_or_else(own)
    }

    /// Returns all services that can be chosen, with the user's own last.
    pub fn choices() -> impl Iterator<Item = Self> {
        // A name that one of ours has can't be chosen.
        let own = Provider::all(PILL).into_iter().filter(|one| matches!(Self::named(one.id()), Self::Own(_)));
        Self::ALL.into_iter().chain(own.map(Self::Own))
    }

    /// Whether it is one of the user's own that isn't there.
    pub fn is_missing(self) -> bool {
        matches!(self, Self::Own(provider) if provider.is_missing())
    }

    /// Returns the service that is made for a country, given as a code such as "SE". For other countries it
    /// returns one that covers the whole world.
    pub fn of(country: &str) -> Self {
        match country {
            "SE" => Self::SMHI,
            "NO" => Self::MET_NORWAY,
            "FI" | "EE" | "LV" | "LT" => Self::FMI,
            "DE" => Self::BRIGHT_SKY,
            _ => Self::OPEN_METEO,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::BuiltIn(source) => source.id(),
            Self::Own(provider) => provider.id(),
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::BuiltIn(source) => source.title(),
            Self::Own(provider) => provider.name(),
        }
    }

    pub fn has_models(self) -> bool {
        matches!(self, Self::BuiltIn(source) if source.has_models())
    }

    pub fn wants_contact(self) -> bool {
        matches!(self, Self::BuiltIn(source) if source.wants_contact())
    }

    /// Returns where the data of the user's own provider comes from, each with the address of a page or an
    /// empty text. The other services are credited by their names.
    pub fn credits(self) -> Vec<(&'static str, &'static str)> {
        match self {
            Self::BuiltIn(_) => Vec::new(),
            Self::Own(provider) => provider.credits().collect(),
        }
    }
}

/// Returns the address of the forecast for a place from `now` on, which is in milliseconds.
pub fn address(source: &dyn Source, place: (f64, f64), model: &str, now: i64) -> String {
    let hour = Timestamp::from_second(now.div_euclid(HOUR * 1000) * HOUR).unwrap_or_default();
    source.address(place, model, hour)
}

/// Reads a service's answer. The steps are in order of time. Returns None if the answer isn't a forecast.
pub fn read(source: &dyn Source, answer: &str) -> Option<Vec<Step>> {
    let mut steps = source.read(answer)?;
    steps.sort_by_key(|step| step.at);
    Some(steps).filter(|steps| !steps.is_empty())
}

impl PartialEq for Service {
    fn eq(&self, other: &Self) -> bool {
        self.id() == other.id()
    }
}

impl Eq for Service {}

impl fmt::Debug for Service {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.id())
    }
}

impl Serialize for Service {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(self.id())
    }
}

impl<'de> Deserialize<'de> for Service {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        Ok(Self::named(&String::deserialize(from)?))
    }
}

// ── for the services ──

fn time(at: &Json) -> Option<i64> {
    at.as_str()?.parse::<Timestamp>().ok().map(|t| t.as_millisecond())
}

fn days_after(hour: Timestamp, days: i64) -> Timestamp {
    hour.saturating_add(SignedDuration::from_hours(days * 24)).unwrap_or(hour)
}

/// Returns a number. If the service doesn't have it, the card treats it as 0.
fn number(of: &Json, key: &str) -> f64 {
    of[key].as_f64().unwrap_or(0.0)
}

/// Returns a made-up forecast for other tests.
#[cfg(test)]
pub fn sample() -> Option<Vec<Step>> {
    read(&smhi::Smhi, include_str!("../samples/smhi.json"))
}

#[cfg(test)]
mod tests;
