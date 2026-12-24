//! The forecasts that have been fetched, and when to ask for new ones. There is one for each service and
//! place, however many entries and screens the pill has.

use crate::{
    forecast::Step,
    service::{self, Service},
};
use ostrobar_pill::{Provider, Waker, Work, file, keyring, provider, web};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use std::path::PathBuf;

const MINUTE: i64 = 60_000;
/// If a forecast is older than this when the card opens, it is fetched again.
const OLD: i64 = 10 * MINUTE;
/// If a forecast can't be renewed, it is shown for this long at most.
const LAST: i64 = 7 * 24 * 60 * MINUTE;
/// How many minutes to wait between the tries when the service doesn't answer.
const PAUSES: [i64; 5] = [1, 2, 4, 8, 16];

/// Which service a forecast comes from, and for which place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ask {
    pub service: Service,
    /// The model, for Open-Meteo. Empty for its usual one and for other services.
    pub model: String,
    /// In ten-thousandths of a degree, which is how exactly the services are asked.
    lat: i32,
    lon: i32,
}

impl Ask {
    pub fn new(service: Service, model: &str, lat: f64, lon: f64) -> Self {
        let whole = |degrees: f64| (degrees * 1e4).round() as i32;
        let model = if service.has_models() { model.into() } else { String::new() };
        Self { service, model, lat: whole(lat), lon: whole(lon) }
    }

    pub fn place(&self) -> (f64, f64) {
        (f64::from(self.lat) / 1e4, f64::from(self.lon) / 1e4)
    }
}

/// Why there is no new forecast.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trouble {
    /// The service didn't answer.
    Away,
    /// The service refused, or its answer isn't a forecast. Asking again soon won't help.
    Refused,
    /// The place is outside the area that the service covers.
    Outside,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Got {
    pub ask: Ask,
    /// When the forecast arrived. 0 if it hasn't yet.
    pub at: i64,
    pub steps: Vec<Step>,
    #[serde(skip)]
    pub trouble: Option<Trouble>,
    /// The contact that MET Norway is told, if the user has given one.
    #[serde(skip)]
    contact: String,
    /// How often the forecast is fetched while the pill is visible, in milliseconds.
    #[serde(skip)]
    every: i64,
    #[serde(skip)]
    runs: bool,
    /// How many tries in a row have failed.
    #[serde(skip)]
    tries: usize,
    #[serde(skip)]
    /// When the latest try was answered or failed.
    tried: i64,
}

impl Got {
    fn new(ask: Ask) -> Self {
        Self {
            ask,
            at: 0,
            steps: Vec::new(),
            trouble: None,
            contact: String::new(),
            every: 0,
            runs: false,
            tries: 0,
            tried: 0,
        }
    }

    /// Whether a new forecast is on its way.
    pub fn runs(&self) -> bool {
        self.runs
    }

    /// Returns when to ask next. If the last time is in the future, the computer's clock has been set back,
    /// and the answer is now.
    fn due(&self, now: i64) -> Option<i64> {
        if self.runs {
            return None;
        }
        let (from, pause) = match self.trouble {
            None => (self.at, self.every),
            Some(Trouble::Away) => {
                (self.tried, PAUSES.get(self.tries.saturating_sub(1)).map_or(self.every, |m| m * MINUTE))
            }
            Some(_) => (self.tried, self.every),
        };
        Some(if from > now { now } else { from + pause })
    }

    /// Whether the forecast is too old for a user who is looking at it. If the service has refused, this is
    /// false, so that it isn't asked again too soon.
    fn is_old(&self, now: i64) -> bool {
        let since = match self.trouble {
            None => now - self.at >= OLD || self.at > now,
            Some(Trouble::Away) => now - self.tried >= MINUTE,
            Some(_) => false,
        };
        since && !self.runs
    }

    fn came(&mut self, came: Result<Vec<Step>, Trouble>, now: i64) {
        self.runs = false;
        self.tried = now;
        match came {
            Ok(steps) => {
                self.steps = steps;
                self.at = now;
                self.trouble = None;
                self.tries = 0;
            }
            Err(trouble) => {
                self.trouble = Some(trouble);
                self.tries += 1;
            }
        }
    }
}

/// What an entry of the pill needs.
pub struct Wanted {
    pub ask: Ask,
    pub contact: String,
    pub every: i64,
}

type Came = (Ask, Result<Vec<Step>, Trouble>);

pub struct Fetches {
    all: Vec<Got>,
    /// The forecasts are saved here, so that there is something to show after a restart.
    file: PathBuf,
    work: Work<Came>,
}

impl Fetches {
    pub fn new(file: PathBuf, waker: Waker, now: i64) -> Self {
        let mut all: Vec<Got> = file::read(&file);
        all.retain(|got| (now - LAST..=now).contains(&got.at));
        Self { all, file, work: Work::new(waker) }
    }

    pub fn get(&self, ask: &Ask) -> Option<&Got> {
        self.all.iter().find(|got| got.ask == *ask)
    }

    /// Sets which forecasts are needed. All others are removed, so that places the user has left aren't kept.
    pub fn want(&mut self, wanted: &[Wanted]) {
        let before = self.all.len();
        self.all.retain(|got| wanted.iter().any(|wanted| wanted.ask == got.ask));
        if self.all.len() != before {
            self.keep();
        }
        for Wanted { ask, contact, every } in wanted {
            let got = match self.all.iter_mut().position(|got| got.ask == *ask) {
                Some(there) => &mut self.all[there],
                None => {
                    self.all.push(Got::new(ask.clone()));
                    let last = self.all.len() - 1;
                    &mut self.all[last]
                }
            };
            got.contact.clone_from(contact);
            got.every = *every;
        }
    }

    pub fn due(&self, now: i64) -> Option<i64> {
        self.all.iter().filter_map(|got| got.due(now)).min()
    }

    /// Fetches the forecasts that are due.
    pub fn start_due(&mut self, now: i64) {
        self.start(now, |got| got.due(now).is_some_and(|due| due <= now));
    }

    /// Fetches the forecasts that are too old for a user who is looking at them.
    pub fn renew(&mut self, now: i64) {
        self.start(now, |got| got.is_old(now));
    }

    fn start(&mut self, now: i64, which: impl Fn(&Got) -> bool) {
        for got in self.all.iter_mut().filter(|got| which(got)) {
            got.runs = true;
            let (ask, contact) = (got.ask.clone(), got.contact.clone());
            self.work.start(move || {
                let came = fetch(&ask, &contact, now);
                (ask, came)
            });
        }
    }

    /// Takes in the answers that have arrived. An answer that is no longer wanted is ignored.
    pub fn take(&mut self, now: i64) {
        let mut new = false;
        while let Some((ask, came)) = self.work.take_result() {
            if let Some(got) = self.all.iter_mut().find(|got| got.ask == ask) {
                new |= came.is_ok();
                got.came(came, now);
            }
        }
        for got in self.all.iter_mut().filter(|got| got.at < now - LAST) {
            got.steps.clear();
        }
        if new {
            self.keep();
        }
    }

    /// Adds a forecast that was fetched elsewhere, so that it isn't asked for again.
    pub fn have(&mut self, ask: Ask, steps: Vec<Step>, now: i64) {
        self.all.retain(|got| got.ask != ask);
        let mut got = Got::new(ask);
        got.came(Ok(steps), now);
        self.all.push(got);
        self.keep();
    }

    /// Removes all forecasts. If one is still on its way, its answer will be ignored.
    pub fn forget(&mut self) {
        self.all.clear();
        self.keep();
    }

    fn keep(&self) {
        let there: Vec<_> = self.all.iter().filter(|got| !got.steps.is_empty()).collect();
        file::save(&self.file, &there);
    }
}

/// Returns the contact. The config may only say that it is in the keyring, and then it is read from there.
/// Returns None if it can't be read. The user isn't asked to unlock the keyring, because this happens each
/// time the weather is fetched.
pub fn contact_of(said: &str) -> Option<String> {
    if said != "keyring" {
        return Some(said.into());
    }
    keyring::is_open().then(|| keyring::read("ostrobar-weather", "contact", 3)).flatten()
}

pub fn fetch(ask: &Ask, contact: &str, now: i64) -> Result<Vec<Step>, Trouble> {
    let source = match ask.service {
        Service::BuiltIn(source) => source,
        Service::Own(provider) => return fetch_own(provider, ask.place(), now),
    };
    let mut agent = web::user_agent("weather");
    if source.wants_contact() {
        let contact = contact_of(contact).unwrap_or_default();
        agent = format!("{agent} {}", contact.trim()).trim_end().into();
    }
    let answer =
        web::get(&service::address(source, ask.place(), &ask.model, now), &agent).map_err(|why| {
            eprintln!("{}: {why}", source.title());
            match why {
                web::RequestError::ErrorStatus { text, .. }
                    if text.to_uppercase().contains("OUT OF BOUNDS") =>
                {
                    Trouble::Outside
                }
                // The service was asked too often, or the request was wrong. A service that is down is asked
                // again sooner than this.
                web::RequestError::ErrorStatus { status: 400..=499, .. } => Trouble::Refused,
                _ => Trouble::Away,
            }
        })?;
    service::read(source, &answer).ok_or_else(|| {
        eprintln!("{}: the answer isn't a forecast", source.title());
        Trouble::Refused
    })
}

/// Asks one of the user's own providers.
fn fetch_own(provider: &Provider, (lat, lon): (f64, f64), now: i64) -> Result<Vec<Step>, Trouble> {
    let read = |answer: &Json| service::own::read(answer, now);
    provider.ask("forecast", json!({ "lat": lat, "lon": lon }), read).map_err(|why| match why {
        provider::ProviderError::Refused(_, true) => Trouble::Outside,
        _ => Trouble::Away,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_795_617_600_000;

    const EVERY: i64 = 30 * MINUTE;

    fn got() -> Got {
        Got { every: EVERY, ..Got::new(Ask::new(Service::SMHI, "", 59.33, 18.07)) }
    }

    #[test]
    fn it_asks_every_half_hour_and_slower_and_slower_without_an_answer() {
        let mut got = got();
        assert!(got.due(NOW).is_some_and(|due| due <= NOW), "at once the first time");
        got.came(Ok(vec![Step::default()]), NOW);
        assert_eq!(got.due(NOW), Some(NOW + EVERY));
        let pauses: Vec<_> = (0..7)
            .map(|_| {
                got.came(Err(Trouble::Away), NOW);
                got.due(NOW).map(|due| (due - NOW) / MINUTE)
            })
            .collect();
        assert_eq!(pauses, [1, 2, 4, 8, 16, 30, 30].map(Some));
        assert_eq!((got.steps.len(), got.at), (1, NOW), "what there was stays");
        got.came(Err(Trouble::Refused), NOW);
        assert_eq!(got.due(NOW), Some(NOW + EVERY), "a service that says no isn't pressed");
        got.runs = true;
        assert_eq!(got.due(NOW), None, "one at a time");
    }

    #[test]
    fn a_look_renews_an_old_one_only() {
        let mut got = got();
        assert!(got.is_old(NOW));
        got.came(Ok(Vec::new()), NOW);
        assert!(!got.is_old(NOW + OLD - 1) && got.is_old(NOW + OLD));
        assert!(got.is_old(NOW - 1) && got.due(NOW - 1) == Some(NOW - 1), "the clock was set back");
        got.came(Err(Trouble::Away), NOW);
        assert!(!got.is_old(NOW + 1) && got.is_old(NOW + MINUTE));
        got.came(Err(Trouble::Outside), NOW);
        assert!(!got.is_old(NOW + OLD));
    }

    #[test]
    fn a_place_is_the_same_however_its_numbers_were_written() {
        let ask = |lat, model| Ask::new(Service::SMHI, model, lat, 18.07);
        assert_eq!(ask(59.33, ""), ask(59.330_000_001, "icon"), "the model is Open-Meteo's only");
        assert_ne!(ask(59.33, ""), ask(59.34, ""));
        assert_eq!(ask(59.33, "").place(), (59.33, 18.07));
    }
}
