//! The weather where the bar is: now, the next hours and the week, from a service that needs no account. Asked for
//! only while the pill is seen.

mod fetch;
mod forecast;
mod service;
mod symbol;
mod view;

use fetch::{Ask, Fetches, Got};
use forecast::Forecast;
use jiff::tz::TimeZone;
use ostrobar_pill::{Bar, Clock, Hello, Next, Settings, Units, Waker, Words, now, words};
use ostrobar_protocol::{
    message::{FromPill, Location, Place, Receiver, Surroundings, ToPill},
    view::{Part, View},
};
use serde_json::{Value as Json, json};
use service::Service;
use std::{
    collections::{BTreeMap, HashMap},
    io,
    path::Path,
    process::ExitCode,
};

/// What's shown is another hour's from its half on.
const HALF_HOUR: i64 = 30 * 60_000;
/// What others ask: "weather.now", with the question "weather".
const RECEIVER: &str = "weather.now";
const QUESTION: &str = "weather";

struct Pill {
    words: Words,
    surroundings: Surroundings,
    /// Each entry in config.json.
    instances: BTreeMap<String, Settings>,
    /// None: the bar hasn't said yet. Some(None): it can't be read.
    location: Option<Option<Location>>,
    seen: bool,
    fetches: Fetches,
    /// Questions from others, until there's a forecast fresh enough for an answer.
    asked: Vec<u64>,
    sent: HashMap<(String, Part), View>,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> io::Result<()> {
    let mut bar = Bar::connect();
    let mut pill: Option<Pill> = None;
    loop {
        let wake = pill.as_ref().and_then(|pill| pill.wakes(now()));
        let message = match bar.next_by(wake)? {
            Next::Message(message) => Some(*message),
            Next::Time => None,
            Next::End => return Ok(()),
        };
        match (&mut pill, message) {
            (_, Some(ToPill::Hello { instances, surroundings, state_dir, .. })) => {
                let new = Pill::new(instances, surroundings, Path::new(&state_dir), bar.waker()?);
                new.greet(&bar)?;
                pill = Some(new);
            }
            (Some(pill), Some(message)) => pill.hear(&bar, message)?,
            _ => {}
        }
        if let Some(pill) = &mut pill {
            pill.follow(&bar)?;
        }
    }
}

/// What others are told: a word for what it's like, degrees Celsius, milliseconds since 1970. (Not where that is: only
/// the bar tells a pill that.)
fn told(forecast: &Forecast) -> Json {
    let hours = forecast.hours.iter().map(|h| json!({ "at": h.step.at, "condition": h.step.symbol.word() }));
    let days = forecast.days.iter().map(
        |d| json!({ "date": d.date.to_string(), "condition": d.symbol.word(), "min": d.low, "max": d.high }),
    );
    json!({
        "condition": forecast.now.step.symbol.word(),
        "temp": forecast.now.step.temperature,
        "hours": hours.collect::<Vec<_>>(),
        "days": days.collect::<Vec<_>>(),
    })
}

/// What an entry asks for.
fn source(settings: &Settings) -> (Service, &str, &str) {
    let said = |key: &str| settings.get(key).and_then(Json::as_str).unwrap_or_default();
    let service = Service::named(said("provider")).unwrap_or(Service::Smhi);
    (service, if service == Service::OpenMeteo { said("model") } else { "" }, said("contact"))
}

impl Pill {
    fn new(
        instances: BTreeMap<String, Settings>,
        surroundings: Surroundings,
        folder: &Path,
        waker: Waker,
    ) -> Self {
        Self {
            words: words(&surroundings),
            surroundings,
            instances,
            location: None,
            seen: false,
            fetches: Fetches::new(folder.join("forecasts.json"), waker, now()),
            asked: Vec::new(),
            sent: HashMap::new(),
        }
    }

    /// Its hello, with what others can ask it by the name it has in this language.
    fn greet(&self, bar: &Bar) -> io::Result<()> {
        let weather = Receiver {
            id: RECEIVER.into(),
            types: Vec::new(),
            questions: vec![QUESTION.into()],
            label: self.words.t("weather", &[]),
            icon: "weatherPartlyCloudy".into(),
            shows: false,
        };
        bar.hello_with(Hello {
            commands: &["refresh"],
            receivers: vec![weather],
            location: true,
            ..Hello::default()
        })
    }

    fn knows_where(&self) -> bool {
        matches!(self.location, Some(Some(_)))
    }

    /// Nobody sees it: until the bar has something to say.
    fn wakes(&self, now: i64) -> Option<i64> {
        let turns = (now.div_euclid(HALF_HOUR) + 1) * HALF_HOUR;
        let due = self.fetches.due(now).filter(|_| self.knows_where());
        self.seen.then(|| due.map_or(turns, |due| due.min(turns)))
    }

    /// Somebody wants it as it is now.
    fn renew(&mut self) {
        if self.knows_where() {
            self.fetches.renew(now());
        }
    }

    fn hear(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.instances = instances;
                self.sent.retain(|(instance, _), _| self.instances.contains_key(instance));
                self.want();
            }
            ToPill::Surroundings { surroundings } => {
                if surroundings.language != self.surroundings.language {
                    self.words = words(&surroundings);
                    self.greet(bar)?;
                }
                self.surroundings = surroundings;
            }
            ToPill::Location { location } => {
                self.location = Some(location);
                self.want();
                if !self.asked.is_empty() {
                    self.renew();
                }
            }
            ToPill::Seen { seen } => self.seen = seen,
            ToPill::Forget => {
                self.fetches.forget();
                self.want();
            }
            ToPill::Opened { .. } => self.renew(),
            ToPill::Call { request, command, .. } if command == "refresh" => {
                self.renew();
                bar.reply(request, true, "")?;
            }
            ToPill::Question { request, question, .. } if question == QUESTION => {
                self.asked.push(request);
                self.renew();
            }
            ToPill::Question { request, .. } => {
                bar.send(&FromPill::Answer { request, answer: Json::Null })?;
            }
            _ => {}
        }
        Ok(())
    }

    /// The forecasts the entries need, where the bar is now.
    fn want(&mut self) {
        // (while that isn't known, nothing is asked for, and nothing thrown away)
        let Some(Some(place)) = &self.location else { return };
        let one = |settings: &Settings| {
            let (service, model, contact) = source(settings);
            (Ask::new(service, model, place.lat, place.lon), contact.to_owned())
        };
        let wanted: Vec<_> = self.instances.values().map(one).collect();
        self.fetches.want(&wanted);
    }

    /// Those who asked, once the first entry's forecast isn't on its way.
    fn answer(&mut self, bar: &Bar, now: i64) -> io::Result<()> {
        let Some(place) = self.location.as_ref().filter(|_| !self.asked.is_empty()) else { return Ok(()) };
        let mut answer = Json::Null;
        if let (Some(place), Some(settings)) = (place, self.instances.values().next()) {
            let (service, model, _) = source(settings);
            let got = self.fetches.get(&Ask::new(service, model, place.lat, place.lon));
            if got.is_some_and(Got::runs) {
                return Ok(());
            }
            let forecast =
                got.and_then(|got| Forecast::new(&got.steps, got.ask.place(), now, &TimeZone::system()));
            answer = forecast.map_or(Json::Null, |forecast| told(&forecast));
        }
        for request in self.asked.drain(..) {
            bar.send(&FromPill::Answer { request, answer: answer.clone() })?;
        }
        Ok(())
    }

    /// Whatever has happened: takes what has come, asks for what's due, and shows it.
    fn follow(&mut self, bar: &Bar) -> io::Result<()> {
        let now = now();
        self.fetches.take(now);
        if self.seen && self.knows_where() {
            self.fetches.start_due(now);
        }
        self.answer(bar, now)?;
        let zone = TimeZone::system();
        for (instance, settings) in &self.instances {
            let (service, model, _) = source(settings);
            let place = match &self.location {
                None => view::Place::Coming,
                Some(None) => view::Place::Unknown,
                Some(Some(place)) => view::Place::Named(&place.name),
            };
            let ask = match &self.location {
                Some(Some(place)) => Some(Ask::new(service, model, place.lat, place.lon)),
                _ => None,
            };
            let got = ask.and_then(|ask| self.fetches.get(&ask));
            let shown = view::Now {
                words: &self.words,
                clock: Clock::new(&self.surroundings, settings),
                units: Units::new(&self.surroundings, settings),
                place,
                service,
                model,
                forecast: got.and_then(|got| Forecast::new(&got.steps, got.ask.place(), now, &zone)),
                trouble: got.and_then(|got| got.trouble),
            };
            for (part, view) in [(Part::Tab, shown.tab()), (Part::Peek, shown.card())] {
                if self.sent.get(&(instance.clone(), part)) != Some(&view) {
                    let place = Place { instance: instance.clone(), screen: None };
                    bar.send(&FromPill::Show { place, part, view: view.clone() })?;
                    self.sent.insert((instance.clone(), part), view);
                }
            }
        }
        Ok(())
    }
}
