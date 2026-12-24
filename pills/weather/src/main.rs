//! A pill that shows the weather where the bar is: now, the next hours and the week. It comes from a service
//! that needs no account, and is only fetched on a schedule while the pill is visible.

mod fetch;
mod forecast;
mod service;
mod setup;
mod symbol;
mod view;

use fetch::{Ask, Fetches, Got, Wanted};
use forecast::{Forecast, Shown};
use jiff::tz::TimeZone;
use ostrobar_pill::{
    Bar, Clock, Hello, Program, SentViews, Settings, Start, Texts, Units, Waker, load_texts, now,
    number_setting, provider::MissingProviders, run, text_setting, web,
};
use ostrobar_protocol::{
    message::{FromPill, Location, Place, Receiver, Surroundings, ToPill, Value},
    view::Part,
};
use serde_json::{Value as Json, json};
use service::Service;
use setup::{Current, Setup, Then};
use std::{collections::BTreeMap, io, process::ExitCode};

/// The hour that is shown as now changes at half past, so the pill wakes every half hour.
const HALF_HOUR: i64 = 30 * 60_000;
/// The id and the question that other pills use to ask for the weather.
const RECEIVER: &str = "weather.now";
const QUESTION: &str = "weather";

struct Pill {
    words: Texts,
    surroundings: Surroundings,
    /// Each entry in config.json.
    instances: BTreeMap<String, Settings>,
    /// The bar's place. None until the bar has told it, and Some(None) if it can't be read.
    location: Option<Option<Location>>,
    seen: bool,
    fetches: Fetches,
    /// The requests of other pills that have asked for the weather. They wait here until the forecast is
    /// fresh enough to answer with.
    asked: Vec<u64>,
    sent: SentViews,
    /// The setup that is open in one entry's card, where the user chooses another place or service.
    setup: Option<Setup>,
    waker: Waker,
    request: u64,
    missing: MissingProviders,
}

fn main() -> ExitCode {
    run::<Pill>()
}

/// Makes the answer for other pills. The weather is a word, temperatures are in degrees Celsius, and times
/// are in milliseconds since 1970. The answer doesn't say where this is, because only the bar may tell a pill
/// that.
fn told(forecast: &Forecast) -> Json {
    let hours = forecast.hours.iter().map(|h| json!({ "at": h.step.at, "condition": h.step.symbol.word() }));
    let days = forecast.days.iter().map(
        |d| json!({ "date": d.date.to_string(), "condition": d.symbol.word(), "min": d.low, "max": d.high }),
    );
    json!({
        "condition": forecast.now.step.symbol.word(),
        "temperature": forecast.now.step.temperature,
        "hours": hours.collect::<Vec<_>>(),
        "days": days.collect::<Vec<_>>(),
    })
}

/// Returns the service, the model and the contact that an entry uses.
fn source(settings: &Settings) -> (Service, &str, &str) {
    let service = Service::named(text_setting(settings, "provider"));
    let model = if service.has_models() { text_setting(settings, "model") } else { "" };
    (service, model, text_setting(settings, "contact"))
}

impl Program for Pill {
    fn start(bar: &Bar, Start { instances, surroundings, folder, waker }: Start) -> io::Result<Self> {
        let pill = Self {
            words: load_texts(&surroundings),
            surroundings,
            instances,
            location: None,
            seen: false,
            fetches: Fetches::new(folder.join("forecasts.json"), waker.clone(), now()),
            asked: Vec::new(),
            sent: SentViews::default(),
            setup: None,
            waker,
            request: 0,
            missing: MissingProviders::default(),
        };
        pill.greet(bar)?;
        Ok(pill)
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.instances = instances;
                self.sent.retain_entries(&self.instances);
                self.setup.take_if(|setup| !self.instances.contains_key(&setup.place.instance));
                self.want();
            }
            ToPill::Surroundings { surroundings } => {
                if surroundings.language != self.surroundings.language {
                    self.words = load_texts(&surroundings);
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
                self.setup = None;
                self.want();
            }
            ToPill::Opened { .. } => self.renew(),
            ToPill::Closed { place, .. } => {
                let here = |setup: &mut Setup| {
                    setup.place.instance == place.instance
                        && (setup.place.screen.is_none() || setup.place.screen == place.screen)
                        && !setup.saves()
                };
                self.setup.take_if(here);
            }
            ToPill::Action { place, action, .. } if action == "setup" => self.set_up(bar, place)?,
            ToPill::Action { place, action, .. } if action.starts_with("credit:") => {
                let service = self.instances.get(&place.instance).map(|settings| source(settings).0);
                let credits = service.map(Service::credits).unwrap_or_default();
                let which = action.strip_prefix("credit:").and_then(|i| i.parse::<usize>().ok());
                if let Some((_, page)) = which.and_then(|i| credits.get(i)) {
                    web::open_in_browser(page);
                }
            }
            ToPill::Action { action, value, .. } => {
                let value = match &value {
                    Some(Value::Text(text)) => Some(text.as_str()),
                    _ => None,
                };
                let Some(setup) = &mut self.setup else { return Ok(()) };
                let then = setup.act(&action, value, &self.surroundings.language, now());
                self.then(bar, then)?;
            }
            ToPill::Kept { request, outcome } => {
                let Some(setup) = &mut self.setup else { return Ok(()) };
                let then = setup.kept(request, outcome);
                self.then(bar, then)?;
            }
            ToPill::Call { request, command, .. } if command == "setup" => {
                let instance = self.instances.keys().next().cloned().unwrap_or_default();
                self.set_up(bar, Place::of(instance))?;
                bar.reply(request, true, "")?;
            }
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

    /// Runs after everything that happens. It takes in the answers that have arrived, asks for what is due,
    /// and shows the result.
    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        let now = now();
        self.fetches.take(now);
        if self.seen && self.may_ask() {
            self.fetches.start_due(now);
        }
        self.answer(bar, now)?;
        if let Some(setup) = &mut self.setup {
            setup.take();
        }
        let missing = self.instances.iter().map(|(entry, settings)| (entry, source(settings).0));
        let missing = missing.filter(|(_, service)| service.is_missing());
        let said = |id: &str| self.words.t("no_such_provider", &[("provider_name", id.into())]);
        let missing = missing.map(|(entry, service)| (entry.clone(), said(service.id()))).collect();
        self.missing.report(bar, missing)?;
        self.show(bar, now)
    }

    /// Returns when to wake next. While the pill isn't visible, it sleeps until the bar sends something.
    fn next_wake(&self) -> Option<i64> {
        let now = now();
        let turns = (now.div_euclid(HALF_HOUR) + 1) * HALF_HOUR;
        let due = self.fetches.due(now).filter(|_| self.may_ask());
        self.seen.then(|| due.map_or(turns, |due| due.min(turns)))
    }
}

impl Pill {
    /// Tells the bar about the pill, including the question that other pills can ask it, with a label in the
    /// user's language.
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
            commands: &["refresh", "setup"],
            receivers: vec![weather],
            location: true,
            ..Hello::default()
        })
    }

    /// Whether forecasts can be fetched. The bar's place must be known and not be about to change.
    fn may_ask(&self) -> bool {
        matches!(self.location, Some(Some(_))) && !self.setup.as_ref().is_some_and(Setup::saves)
    }

    /// Fetches the forecasts that aren't fresh, because someone wants the current weather.
    fn renew(&mut self) {
        if self.may_ask() {
            self.fetches.renew(now());
        }
    }

    /// Opens the setup for another place or service in the card, with the keyboard focus in it.
    fn set_up(&mut self, bar: &Bar, place: Place) -> io::Result<()> {
        // If the setup is already open and is saving something, it is left as it is.
        if !self.setup.as_ref().is_some_and(Setup::saves) {
            let Some(settings) = self.instances.get(&place.instance) else { return Ok(()) };
            let (service, model, contact) = source(settings);
            let current = Current {
                location: self.location.clone().flatten(),
                service,
                model: model.into(),
                contact: contact.into(),
            };
            self.setup = Some(Setup::new(place.clone(), current, self.waker.clone()));
        }
        self.show(bar, now())?;
        bar.open(place, Part::Full)
    }

    fn then(&mut self, bar: &Bar, then: Then) -> io::Result<()> {
        let Some(setup) = &mut self.setup else { return Ok(()) };
        match then {
            Then::Nothing => {}
            Then::Leave if setup.saves() => {
                let place = setup.place.clone();
                bar.close(&place)?;
            }
            Then::Leave => self.setup = None,
            Then::Move(location) => {
                self.request += 1;
                setup.asked(self.request);
                bar.send(&FromPill::Move { request: self.request, location })?;
            }
            Then::Contact(secret) => {
                self.request += 1;
                setup.asked(self.request);
                bar.send(&FromPill::Keep {
                    request: self.request,
                    instance: setup.place.instance.clone(),
                    setting: "contact".into(),
                    value: Value::Secret { secret },
                })?;
            }
            Then::Keep => {
                let (service, tried) = setup.chosen();
                let instance = setup.place.instance.clone();
                if !setup.has_more_to_say() {
                    self.setup = None;
                }
                if let Some((ask, steps)) = tried {
                    self.fetches.have(ask, steps, now());
                }
                let provider = json!(service.id());
                // The setting is changed here right away, as it will be when the bar sends the new settings.
                if let Some(settings) = self.instances.get_mut(&instance)
                    && settings.get("provider") != Some(&provider)
                {
                    settings.insert("provider".into(), provider.clone());
                    bar.send(&FromPill::Set { instance, setting: "provider".into(), value: provider })?;
                }
                self.want();
            }
        }
        Ok(())
    }

    /// Tells the fetcher which forecasts the entries need for the bar's place.
    fn want(&mut self) {
        // While the place isn't known, nothing is asked for and nothing is removed.
        let Some(Some(place)) = &self.location else { return };
        let one = |settings: &Settings| {
            let (service, model, contact) = source(settings);
            Wanted {
                ask: Ask::new(service, model, place.lat, place.lon),
                contact: contact.into(),
                every: number_setting(settings, "refresh", 10..=360) * 60_000,
            }
        };
        let wanted: Vec<_> = self.instances.values().map(one).collect();
        self.fetches.want(&wanted);
    }

    /// Answers the pills that have asked for the weather, unless the first entry's forecast is still on its
    /// way.
    fn answer(&mut self, bar: &Bar, now: i64) -> io::Result<()> {
        let Some(place) = self.location.as_ref().filter(|_| !self.asked.is_empty()) else { return Ok(()) };
        let mut answer = Json::Null;
        if let (Some(place), Some(settings)) = (place, self.instances.values().next()) {
            let (service, model, _) = source(settings);
            let got = self.fetches.get(&Ask::new(service, model, place.lat, place.lon));
            if got.is_some_and(Got::runs) {
                return Ok(());
            }
            let forecast = got.and_then(|got| {
                Forecast::new(&got.steps, got.ask.place(), now, &TimeZone::system(), Shown::new(settings))
            });
            answer = forecast.map_or(Json::Null, |forecast| told(&forecast));
        }
        for request in self.asked.drain(..) {
            bar.send(&FromPill::Answer { request, answer: answer.clone() })?;
        }
        Ok(())
    }

    fn show(&mut self, bar: &Bar, now: i64) -> io::Result<()> {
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
                forecast: got.and_then(|got| {
                    Forecast::new(&got.steps, got.ask.place(), now, &zone, Shown::new(settings))
                }),
                trouble: got.and_then(|got| got.trouble),
            };
            let setup = self.setup.as_ref().filter(|setup| setup.place.instance == *instance);
            let card = setup.map_or_else(|| shown.card(), |setup| setup.view(&self.words, shown.units, now));
            let views = [(Part::Tab, shown.tab()), (Part::Peek, card)];
            self.sent.show(bar, &Place::of(instance.clone()), views)?;
        }
        Ok(())
    }
}
