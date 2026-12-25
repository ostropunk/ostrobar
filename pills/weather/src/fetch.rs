//! The forecasts that have been fetched, and when to ask for new ones. There is one for each service and
//! place, however many entries and screens the pill has.

use crate::{
    forecast::ForecastStep,
    provider::{self, WeatherProvider},
};
use ostrobar_pill::{Provider, Waker, Work, file, keyring, provider::ProviderError, retry_pause_ms, web};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use std::path::PathBuf;

const MINUTE_MS: i64 = 60_000;
/// A forecast that is newer than this is never called old.
const MIN_OLD_AGE_MS: i64 = 180 * MINUTE_MS;
/// If a forecast is older than this when the card opens, it is fetched again.
const OLD_AFTER_MS: i64 = 10 * MINUTE_MS;
/// If a forecast can't be renewed, it is shown for this long at most.
const MAX_AGE_MS: i64 = 7 * 24 * 60 * MINUTE_MS;

/// Which service a forecast comes from, and for which place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForecastRequest {
    pub provider: WeatherProvider,
    /// The model, for Open-Meteo. Empty for its usual one and for other services.
    pub model: String,
    /// In ten-thousandths of a degree, which is how exactly the services are asked.
    lat: i32,
    lon: i32,
}

impl ForecastRequest {
    pub fn new(provider: WeatherProvider, model: &str, lat: f64, lon: f64) -> Self {
        let to_ten_thousandths = |degrees: f64| (degrees * 1e4).round() as i32;
        let model = if provider.has_models() { model.into() } else { String::new() };
        Self { provider, model, lat: to_ten_thousandths(lat), lon: to_ten_thousandths(lon) }
    }

    pub fn coordinates(&self) -> (f64, f64) {
        (f64::from(self.lat) / 1e4, f64::from(self.lon) / 1e4)
    }
}

/// Why there is no new forecast.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FetchProblem {
    /// The service didn't answer.
    NoAnswer,
    /// The service refused, or its answer isn't a forecast. Asking again soon won't help.
    Refused,
    /// The place is outside the area that the service covers.
    OutsideArea,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CachedForecast {
    pub request: ForecastRequest,
    /// When the forecast arrived. 0 if it hasn't yet.
    pub fetched_at: i64,
    pub steps: Vec<ForecastStep>,
    #[serde(skip)]
    pub problem: Option<FetchProblem>,
    /// The contact that MET Norway is told, if the user has given one.
    #[serde(skip)]
    contact: String,
    /// How often the forecast is fetched while the pill is visible, in milliseconds.
    #[serde(skip)]
    interval_ms: i64,
    #[serde(skip)]
    is_fetching: bool,
    /// How many tries in a row have failed.
    #[serde(skip)]
    failed_tries: usize,
    #[serde(skip)]
    /// When the latest try was answered or failed.
    last_try_at: i64,
}

impl CachedForecast {
    fn new(request: ForecastRequest) -> Self {
        Self {
            request,
            fetched_at: 0,
            steps: Vec::new(),
            problem: None,
            contact: String::new(),
            interval_ms: 0,
            is_fetching: false,
            failed_tries: 0,
            last_try_at: 0,
        }
    }

    /// Whether a new forecast is on its way.
    pub fn is_fetching(&self) -> bool {
        self.is_fetching
    }

    /// Returns when to ask next. If the last time is in the future, the computer's clock has been set back,
    /// and the answer is now.
    fn next_fetch_at(&self, now: i64) -> Option<i64> {
        if self.is_fetching {
            return None;
        }
        let (counted_from, pause) = match self.problem {
            None => (self.fetched_at, self.interval_ms),
            Some(FetchProblem::NoAnswer) => {
                (self.last_try_at, retry_pause_ms(self.failed_tries, self.interval_ms))
            }
            Some(_) => (self.last_try_at, self.interval_ms),
        };
        Some(if counted_from > now { now } else { counted_from + pause })
    }

    /// Whether the forecast is too old for a user who is looking at it. If the service has refused, this is
    /// false, so that it isn't asked again too soon.
    fn is_old(&self, now: i64) -> bool {
        let is_old_enough = match self.problem {
            None => now - self.fetched_at >= OLD_AFTER_MS || self.fetched_at > now,
            Some(FetchProblem::NoAnswer) => now - self.last_try_at >= MINUTE_MS,
            Some(_) => false,
        };
        is_old_enough && !self.is_fetching
    }

    /// Returns when the forecast was fetched, if that is so long ago that the user should know. That happens when nothing
    /// is fetched because the user is away. A forecast that should have been fetched several times by then is old, but not
    /// before three hours.
    pub fn old_since(&self, now: i64) -> Option<i64> {
        let old_after = (3 * self.interval_ms).max(MIN_OLD_AGE_MS);
        (now - self.fetched_at > old_after).then_some(self.fetched_at)
    }

    fn handle_answer(&mut self, answer: Result<Vec<ForecastStep>, FetchProblem>, now: i64) {
        self.is_fetching = false;
        self.last_try_at = now;
        match answer {
            Ok(steps) => {
                self.steps = steps;
                self.fetched_at = now;
                self.problem = None;
                self.failed_tries = 0;
            }
            Err(problem) => {
                self.problem = Some(problem);
                self.failed_tries += 1;
            }
        }
    }
}

/// What an entry of the pill needs.
pub struct WantedForecast {
    pub request: ForecastRequest,
    pub contact: String,
    pub interval_ms: i64,
}

type FetchResult = (ForecastRequest, Result<Vec<ForecastStep>, FetchProblem>);

pub struct ForecastCache {
    forecasts: Vec<CachedForecast>,
    /// The forecasts are saved here, so that there is something to show after a restart.
    cache_file: PathBuf,
    work: Work<FetchResult>,
}

impl ForecastCache {
    pub fn new(cache_file: PathBuf, waker: Waker, now: i64) -> Self {
        let mut forecasts: Vec<CachedForecast> = file::read(&cache_file);
        forecasts.retain(|forecast| (now - MAX_AGE_MS..=now).contains(&forecast.fetched_at));
        Self { forecasts, cache_file, work: Work::new(waker) }
    }

    pub fn get(&self, request: &ForecastRequest) -> Option<&CachedForecast> {
        self.forecasts.iter().find(|forecast| forecast.request == *request)
    }

    /// Sets which forecasts are needed. All others are removed, so that places the user has left aren't kept.
    pub fn set_wanted(&mut self, wanted_forecasts: &[WantedForecast]) {
        let count_before = self.forecasts.len();
        self.forecasts.retain(|forecast| {
            wanted_forecasts.iter().any(|wanted_forecast| wanted_forecast.request == forecast.request)
        });
        if self.forecasts.len() != count_before {
            self.save();
        }
        for WantedForecast { request, contact, interval_ms } in wanted_forecasts {
            let forecast = match self.forecasts.iter_mut().position(|forecast| forecast.request == *request) {
                Some(index) => &mut self.forecasts[index],
                None => {
                    self.forecasts.push(CachedForecast::new(request.clone()));
                    let last_index = self.forecasts.len() - 1;
                    &mut self.forecasts[last_index]
                }
            };
            forecast.contact.clone_from(contact);
            forecast.interval_ms = *interval_ms;
        }
    }

    pub fn next_fetch_at(&self, now: i64) -> Option<i64> {
        self.forecasts.iter().filter_map(|forecast| forecast.next_fetch_at(now)).min()
    }

    /// Fetches the forecasts that are due.
    pub fn fetch_due(&mut self, now: i64) {
        self.start_fetches(now, |forecast| forecast.next_fetch_at(now).is_some_and(|due_at| due_at <= now));
    }

    /// Fetches the forecasts that are too old for a user who is looking at them.
    pub fn fetch_old(&mut self, now: i64) {
        self.start_fetches(now, |forecast| forecast.is_old(now));
    }

    fn start_fetches(&mut self, now: i64, should_fetch: impl Fn(&CachedForecast) -> bool) {
        for forecast in self.forecasts.iter_mut().filter(|forecast| should_fetch(forecast)) {
            forecast.is_fetching = true;
            let (request, contact) = (forecast.request.clone(), forecast.contact.clone());
            self.work.start(move || {
                let answer = fetch_forecast(&request, &contact, now);
                (request, answer)
            });
        }
    }

    /// Takes in the answers that have arrived. An answer that is no longer wanted is ignored.
    pub fn take_answers(&mut self, now: i64) {
        let mut has_new = false;
        while let Some((request, answer)) = self.work.take_result() {
            if let Some(forecast) = self.forecasts.iter_mut().find(|forecast| forecast.request == request) {
                has_new |= answer.is_ok();
                forecast.handle_answer(answer, now);
            }
        }
        for forecast in self.forecasts.iter_mut().filter(|forecast| forecast.fetched_at < now - MAX_AGE_MS) {
            forecast.steps.clear();
        }
        if has_new {
            self.save();
        }
    }

    /// Adds a forecast that was fetched elsewhere, so that it isn't asked for again.
    pub fn add(&mut self, request: ForecastRequest, steps: Vec<ForecastStep>, now: i64) {
        self.forecasts.retain(|forecast| forecast.request != request);
        let mut forecast = CachedForecast::new(request);
        forecast.handle_answer(Ok(steps), now);
        self.forecasts.push(forecast);
        self.save();
    }

    /// Removes all forecasts. If one is still on its way, its answer will be ignored.
    pub fn forget_all(&mut self) {
        self.forecasts.clear();
        self.save();
    }

    fn save(&self) {
        let saved_forecasts: Vec<_> =
            self.forecasts.iter().filter(|forecast| !forecast.steps.is_empty()).collect();
        file::save(&self.cache_file, &saved_forecasts);
    }
}

/// Returns the contact. The config may only say that it is in the keyring, and then it is read from there.
/// Returns None if it can't be read. The user isn't asked to unlock the keyring, because this happens each
/// time the weather is fetched.
pub fn read_contact(setting: &str) -> Option<String> {
    if setting != "keyring" {
        return Some(setting.into());
    }
    keyring::is_unlocked().then(|| keyring::read_secret("ostrobar-weather", "contact", 3)).flatten()
}

pub fn fetch_forecast(
    request: &ForecastRequest,
    contact: &str,
    now: i64,
) -> Result<Vec<ForecastStep>, FetchProblem> {
    let provider = match request.provider {
        WeatherProvider::BuiltIn(provider) => provider,
        WeatherProvider::Own(provider) => {
            return fetch_from_own_provider(provider, request.coordinates(), now);
        }
    };
    let mut agent = web::user_agent("weather");
    if provider.wants_contact() {
        let contact = read_contact(contact).unwrap_or_default();
        agent = format!("{agent} {}", contact.trim()).trim_end().into();
    }
    let answer =
        web::get(&provider::forecast_address(provider, request.coordinates(), &request.model, now), &agent)
            .map_err(|error| {
            eprintln!("{}: {error}", provider.name());
            match error {
                web::RequestError::ErrorStatus { text, .. }
                    if text.to_uppercase().contains("OUT OF BOUNDS") =>
                {
                    FetchProblem::OutsideArea
                }
                // The service was asked too often, or the request was wrong. A service that is down is asked
                // again sooner than this.
                web::RequestError::ErrorStatus { status: 400..=499, .. } => FetchProblem::Refused,
                _ => FetchProblem::NoAnswer,
            }
        })?;
    provider::read_forecast(provider, &answer).ok_or_else(|| {
        eprintln!("{}: the answer isn't a forecast", provider.name());
        FetchProblem::Refused
    })
}

/// Asks one of the user's own providers.
fn fetch_from_own_provider(
    provider: &Provider,
    (lat, lon): (f64, f64),
    now: i64,
) -> Result<Vec<ForecastStep>, FetchProblem> {
    let read_answer = |answer: &Json| provider::user_provider::read_forecast(answer, now);
    provider.ask("forecast", json!({ "lat": lat, "lon": lon }), read_answer).map_err(|error| match error {
        ProviderError::Refused { is_outside_area: true, .. } => FetchProblem::OutsideArea,
        _ => FetchProblem::NoAnswer,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_795_617_600_000;

    const INTERVAL_MS: i64 = 30 * MINUTE_MS;

    fn new_forecast() -> CachedForecast {
        CachedForecast {
            interval_ms: INTERVAL_MS,
            ..CachedForecast::new(ForecastRequest::new(WeatherProvider::SMHI, "", 59.33, 18.07))
        }
    }

    #[test]
    fn it_asks_every_half_hour_and_slower_and_slower_without_an_answer() {
        let mut forecast = new_forecast();
        assert!(forecast.next_fetch_at(NOW).is_some_and(|due| due <= NOW), "at once the first time");
        forecast.handle_answer(Ok(vec![ForecastStep::default()]), NOW);
        assert_eq!(forecast.next_fetch_at(NOW), Some(NOW + INTERVAL_MS));
        let pauses: Vec<_> = (0..7)
            .map(|_| {
                forecast.handle_answer(Err(FetchProblem::NoAnswer), NOW);
                forecast.next_fetch_at(NOW).map(|due| (due - NOW) / MINUTE_MS)
            })
            .collect();
        assert_eq!(pauses, [1, 2, 4, 8, 16, 30, 30].map(Some));
        assert_eq!((forecast.steps.len(), forecast.fetched_at), (1, NOW), "what there was stays");
        assert_eq!(forecast.old_since(NOW + MIN_OLD_AGE_MS), None);
        assert_eq!(forecast.old_since(NOW + MIN_OLD_AGE_MS + 1), Some(NOW));
        forecast.handle_answer(Err(FetchProblem::Refused), NOW);
        assert_eq!(
            forecast.next_fetch_at(NOW),
            Some(NOW + INTERVAL_MS),
            "a service that says no isn't pressed"
        );
        forecast.is_fetching = true;
        assert_eq!(forecast.next_fetch_at(NOW), None, "one at a time");
    }

    #[test]
    fn only_an_old_forecast_is_fetched_when_the_card_opens() {
        let mut forecast = new_forecast();
        assert!(forecast.is_old(NOW));
        forecast.handle_answer(Ok(Vec::new()), NOW);
        assert!(!forecast.is_old(NOW + OLD_AFTER_MS - 1) && forecast.is_old(NOW + OLD_AFTER_MS));
        assert!(
            forecast.is_old(NOW - 1) && forecast.next_fetch_at(NOW - 1) == Some(NOW - 1),
            "the clock was set back"
        );
        forecast.handle_answer(Err(FetchProblem::NoAnswer), NOW);
        assert!(!forecast.is_old(NOW + 1) && forecast.is_old(NOW + MINUTE_MS));
        forecast.handle_answer(Err(FetchProblem::OutsideArea), NOW);
        assert!(!forecast.is_old(NOW + OLD_AFTER_MS));
    }

    #[test]
    fn a_place_is_the_same_however_its_numbers_were_written() {
        let request = |lat, model| ForecastRequest::new(WeatherProvider::SMHI, model, lat, 18.07);
        assert_eq!(request(59.33, ""), request(59.330_000_001, "icon"), "the model is Open-Meteo's only");
        assert_ne!(request(59.33, ""), request(59.34, ""));
        assert_eq!(request(59.33, "").coordinates(), (59.33, 18.07));
    }
}
