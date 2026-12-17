//! The forecasts there are, and when to ask for new ones. One for each service and place that's wanted, however many
//! entries and screens the pill has.

use crate::{forecast::Step, service::Service};
use ostrobar_pill::{Waker, file, keyring, web};
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::mpsc::{Receiver, Sender, channel},
    thread,
};

const MINUTE: i64 = 60_000;
/// When the card opens, one older than this is.
const OLD: i64 = 10 * MINUTE;
/// One that can't be renewed isn't shown for longer than this.
const LAST: i64 = 7 * 24 * 60 * MINUTE;
/// Minutes between tries, when there's no answer.
const PAUSES: [i64; 5] = [1, 2, 4, 8, 16];

/// What a forecast is of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ask {
    pub service: Service,
    /// Open-Meteo's, or none.
    pub model: String,
    /// In ten-thousandths of a degree, as the services are asked.
    lat: i32,
    lon: i32,
}

impl Ask {
    pub fn new(service: Service, model: &str, lat: f64, lon: f64) -> Self {
        let whole = |degrees: f64| (degrees * 1e4).round() as i32;
        let model = if service == Service::OpenMeteo { model.into() } else { String::new() };
        Self { service, model, lat: whole(lat), lon: whole(lon) }
    }

    pub fn place(&self) -> (f64, f64) {
        (f64::from(self.lat) / 1e4, f64::from(self.lon) / 1e4)
    }
}

/// Why there's no new forecast.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trouble {
    /// No answer.
    Away,
    /// An answer that's no forecast: asking again soon won't help.
    Refused,
    /// The place is outside the service's area.
    Outside,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Got {
    pub ask: Ask,
    /// When it came; 0: not yet.
    pub at: i64,
    pub steps: Vec<Step>,
    #[serde(skip)]
    pub trouble: Option<Trouble>,
    /// MET Norway is told it, when the user wants that.
    #[serde(skip)]
    contact: String,
    /// Fetched again this often, while the pill is seen.
    #[serde(skip)]
    every: i64,
    #[serde(skip)]
    runs: bool,
    /// Those in a row that came to nothing, and when the last one was.
    #[serde(skip)]
    tries: usize,
    #[serde(skip)]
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

    /// A new one is on its way.
    pub fn runs(&self) -> bool {
        self.runs
    }

    /// When to ask next. (A time to come that's behind a clock that was set back is now.)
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

    /// Somebody looks at it: is it too old for that? (A service that said no is left in peace all the same.)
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
    /// What's kept, so there's something to show at the next start.
    file: PathBuf,
    come: (Sender<Came>, Receiver<Came>),
    waker: Waker,
}

impl Fetches {
    pub fn new(file: PathBuf, waker: Waker, now: i64) -> Self {
        let mut all: Vec<Got> = file::read(&file);
        all.retain(|got| (now - LAST..=now).contains(&got.at));
        Self { all, file, come: channel(), waker }
    }

    pub fn get(&self, ask: &Ask) -> Option<&Got> {
        self.all.iter().find(|got| got.ask == *ask)
    }

    /// These, and no others: a place the user has left isn't kept.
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

    /// Asks for those that are due.
    pub fn start_due(&mut self, now: i64) {
        self.start(now, |got| got.due(now).is_some_and(|due| due <= now));
    }

    /// Asks for those that are too old to look at.
    pub fn renew(&mut self, now: i64) {
        self.start(now, |got| got.is_old(now));
    }

    fn start(&mut self, now: i64, which: impl Fn(&Got) -> bool) {
        for got in self.all.iter_mut().filter(|got| which(got)) {
            got.runs = true;
            let (ask, contact) = (got.ask.clone(), got.contact.clone());
            let (come, waker) = (self.come.0.clone(), self.waker.clone());
            thread::spawn(move || {
                let came = fetch(&ask, &contact, now);
                // (nobody's there to take it: the pill has ended)
                let _ = come.send((ask, came));
                waker.wake();
            });
        }
    }

    /// Takes what has come. (For what isn't wanted any more, nothing.)
    pub fn take(&mut self, now: i64) {
        let mut new = false;
        while let Ok((ask, came)) = self.come.1.try_recv() {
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

    /// One that came another way: it needn't be asked for again.
    pub fn have(&mut self, ask: Ask, steps: Vec<Step>, now: i64) {
        self.all.retain(|got| got.ask != ask);
        let mut got = Got::new(ask);
        got.came(Ok(steps), now);
        self.all.push(got);
        self.keep();
    }

    /// All of them. (One that's on its way is for nobody then.)
    pub fn forget(&mut self) {
        self.all.clear();
        self.keep();
    }

    fn keep(&self) {
        let there: Vec<_> = self.all.iter().filter(|got| !got.steps.is_empty()).collect();
        file::keep(&self.file, &there);
    }
}

/// The contact itself: the config may say it's in the keyring. None: it can't be read there.
pub fn contact_of(said: &str) -> Option<String> {
    if said == "keyring" { keyring::read("ostrobar-weather", "contact", 3) } else { Some(said.into()) }
}

pub fn fetch(ask: &Ask, contact: &str, now: i64) -> Result<Vec<Step>, Trouble> {
    let mut agent = web::agent("weather");
    if ask.service == Service::MetNorway {
        let contact = contact_of(contact).unwrap_or_default();
        agent = format!("{agent} {}", contact.trim()).trim_end().into();
    }
    let answer = web::get(&ask.service.address(ask.place(), &ask.model, now), &agent).map_err(|why| {
        eprintln!("{}: {why}", ask.service.title());
        match why {
            web::Trouble::Refused { text, .. } if text.to_uppercase().contains("OUT OF BOUNDS") => {
                Trouble::Outside
            }
            // (too many requests, or a wrong one; a service that's down is asked again sooner)
            web::Trouble::Refused { status: 400..=499, .. } => Trouble::Refused,
            _ => Trouble::Away,
        }
    })?;
    ask.service.read(&answer).ok_or_else(|| {
        eprintln!("{}: the answer isn't a forecast", ask.service.title());
        Trouble::Refused
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_795_617_600_000;

    const EVERY: i64 = 30 * MINUTE;

    fn got() -> Got {
        Got { every: EVERY, ..Got::new(Ask::new(Service::Smhi, "", 59.33, 18.07)) }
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
        let ask = |lat, model| Ask::new(Service::Smhi, model, lat, 18.07);
        assert_eq!(ask(59.33, ""), ask(59.330_000_001, "icon"), "the model is Open-Meteo's only");
        assert_ne!(ask(59.33, ""), ask(59.34, ""));
        assert_eq!(ask(59.33, "").place(), (59.33, 18.07));
    }
}
