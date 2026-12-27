//! The weather services, with a file for each in `provider/`. None of them needs an account or a key. To add
//! one, write a file there and add it in `ALL` below. The user can also have providers of their own,
//! which are programs.

mod bright_sky;
mod fmi;
mod met_norway;
mod open_meteo;
mod smhi;
pub mod user_provider;

use crate::forecast::ForecastStep;
use jiff::{SignedDuration, Timestamp};
use ostrobar_pill::{Provider, Texts};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value as Json;
use std::fmt;

const HOUR_SECONDS: i64 = 60 * 60;
/// The name that the user's own providers write for this pill.
const PILL_NAME: &str = "weather";

pub trait BuiltInProvider: Sync {
    /// The service's name in the user's config.
    fn id(&self) -> &'static str;
    /// The name that the service uses for itself.
    fn name(&self) -> &'static str;
    /// The address of the service's own page. The card links to it, as some of the services' terms require.
    fn page(&self) -> &'static str;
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
    fn read(&self, answer: &str) -> Option<Vec<ForecastStep>>;
}

#[derive(Clone, Copy)]
pub enum WeatherProvider {
    BuiltIn(&'static dyn BuiltInProvider),
    Own(&'static Provider),
}

impl WeatherProvider {
    pub const SMHI: Self = Self::BuiltIn(&smhi::Smhi);
    pub const OPEN_METEO: Self = Self::BuiltIn(&open_meteo::OpenMeteo);
    pub const MET_NORWAY: Self = Self::BuiltIn(&met_norway::MetNorway);
    pub const BRIGHT_SKY: Self = Self::BuiltIn(&bright_sky::BrightSky);
    pub const FMI: Self = Self::BuiltIn(&fmi::Fmi);
    pub const ALL: [Self; 5] = [Self::SMHI, Self::OPEN_METEO, Self::MET_NORWAY, Self::BRIGHT_SKY, Self::FMI];

    /// Returns the service that the config names. A name that isn't one of ours belongs to one of the user's
    /// own providers. If that isn't there, no other service is asked instead of it.
    pub fn from_id(id: &str) -> Self {
        let own_provider = || Self::Own(Provider::with_id(PILL_NAME, id));
        Self::ALL.into_iter().find(|provider| provider.id() == id).unwrap_or_else(own_provider)
    }

    /// Returns all services that can be chosen, with the user's own last.
    pub fn all_choices() -> impl Iterator<Item = Self> {
        // A name that one of ours has can't be chosen.
        let own_providers = Provider::list_for_pill(PILL_NAME)
            .into_iter()
            .filter(|provider| matches!(Self::from_id(provider.id()), Self::Own(_)));
        Self::ALL.into_iter().chain(own_providers.map(Self::Own))
    }

    /// Whether it is one of the user's own that isn't there.
    pub fn is_missing(self) -> bool {
        matches!(self, Self::Own(provider) if provider.is_missing())
    }

    /// Returns the service that is made for a country, given as a code such as "SE". For other countries it
    /// returns one that covers the whole world.
    pub fn for_country(country_code: &str) -> Self {
        match country_code {
            "SE" => Self::SMHI,
            "NO" => Self::MET_NORWAY,
            "FI" | "EE" | "LV" | "LT" => Self::FMI,
            "DE" => Self::BRIGHT_SKY,
            _ => Self::OPEN_METEO,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::BuiltIn(provider) => provider.id(),
            Self::Own(provider) => provider.id(),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::BuiltIn(provider) => provider.name(),
            Self::Own(provider) => provider.name(),
        }
    }

    pub fn has_models(self) -> bool {
        matches!(self, Self::BuiltIn(provider) if provider.has_models())
    }

    pub fn wants_contact(self) -> bool {
        matches!(self, Self::BuiltIn(provider) if provider.wants_contact())
    }

    /// Returns where the data comes from, each with the address of a page or an empty text.
    pub fn credits(self, texts: &Texts) -> Vec<(String, &'static str)> {
        match self {
            Self::BuiltIn(provider) => {
                let credit = texts.t("weather_data_from", &[("provider_name", provider.name().into())]);
                vec![(credit, provider.page())]
            }
            Self::Own(provider) => provider.credits().map(|(text, page)| (text.to_owned(), page)).collect(),
        }
    }
}

/// Returns the address of the forecast for a place from `now` on, which is in milliseconds.
pub fn forecast_address(provider: &dyn BuiltInProvider, place: (f64, f64), model: &str, now: i64) -> String {
    let hour = Timestamp::from_second(now.div_euclid(HOUR_SECONDS * 1000) * HOUR_SECONDS).unwrap_or_default();
    provider.address(place, model, hour)
}

/// Reads a service's answer. The steps are in order of time. Returns None if the answer isn't a forecast.
pub fn read_forecast(provider: &dyn BuiltInProvider, answer: &str) -> Option<Vec<ForecastStep>> {
    let mut steps = provider.read(answer)?;
    steps.sort_by_key(|step| step.at);
    Some(steps).filter(|steps| !steps.is_empty())
}

impl PartialEq for WeatherProvider {
    fn eq(&self, other: &Self) -> bool {
        self.id() == other.id()
    }
}

impl Eq for WeatherProvider {}

impl fmt::Debug for WeatherProvider {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.id())
    }
}

impl Serialize for WeatherProvider {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.id())
    }
}

impl<'de> Deserialize<'de> for WeatherProvider {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Self::from_id(&String::deserialize(deserializer)?))
    }
}

// ── for the services ──

fn time_ms(json: &Json) -> Option<i64> {
    json.as_str()?.parse::<Timestamp>().ok().map(|time| time.as_millisecond())
}

fn days_after(hour: Timestamp, days: i64) -> Timestamp {
    hour.saturating_add(SignedDuration::from_hours(days * 24)).unwrap_or(hour)
}

/// Returns a number. If the service doesn't have it, the card treats it as 0.
fn number_or_zero(json: &Json, key: &str) -> f64 {
    json[key].as_f64().unwrap_or(0.0)
}

/// Returns a made-up forecast for other tests.
#[cfg(test)]
pub fn sample_steps() -> Option<Vec<ForecastStep>> {
    read_forecast(&smhi::Smhi, include_str!("../samples/smhi.json"))
}

#[cfg(test)]
mod tests;
