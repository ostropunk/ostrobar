//! A pill that shows the weather where the bar is: now, the next hours and the week. It comes from a service
//! that needs no account, and is only fetched on a schedule while the pill is visible.

mod fetch;
mod forecast;
mod provider;
mod setup;
mod symbol;
mod view;

use fetch::{CachedForecast, ForecastCache, ForecastRequest, WantedForecast};
use forecast::{Forecast, ForecastLength};
use jiff::tz::TimeZone;
use ostrobar_pill::{
    Bar, DateTimeFormat, Hello, Program, SentViews, Settings, Start, Texts, Units, Waker, load_texts, now,
    number_setting, provider::MissingProviders, run, text_setting, web,
};
use ostrobar_protocol::{
    message::{ElementValue, FromPill, Location, Place, Receiver, Surroundings, ToPill},
    view::Part,
};
use provider::WeatherProvider;
use serde_json::{Value as Json, json};
use setup::{CurrentSettings, NextStep, Setup};
use std::{collections::BTreeMap, io, process::ExitCode};

/// The hour that is shown as now changes at half past, so the pill wakes every half hour.
const HALF_HOUR_MS: i64 = 30 * 60_000;
/// The id and the question that other pills use to ask for the weather.
const RECEIVER_ID: &str = "weather.now";
const WEATHER_QUESTION: &str = "weather";

struct Pill {
    texts: Texts,
    surroundings: Surroundings,
    /// Each entry in config.json.
    instances: BTreeMap<String, Settings>,
    /// The bar's place. None until the bar has told it, and Some(None) if it can't be read.
    location: Option<Option<Location>>,
    is_visible: bool,
    is_user_away: bool,
    forecast_cache: ForecastCache,
    /// The requests of other pills that have asked for the weather. They wait here until the forecast is
    /// fresh enough to answer with.
    waiting_requests: Vec<u64>,
    sent_views: SentViews,
    /// The setup that is open in one entry's card, where the user chooses another place or service.
    setup: Option<Setup>,
    waker: Waker,
    last_request: u64,
    missing_providers: MissingProviders,
}

fn main() -> ExitCode {
    run::<Pill>()
}

/// Makes the answer for other pills. The weather is a word, temperatures are in degrees Celsius, and times
/// are in milliseconds since 1970. The answer doesn't say where this is, because only the bar may tell a pill
/// that.
fn forecast_answer(forecast: &Forecast) -> Json {
    let hours = forecast
        .hours
        .iter()
        .map(|hour| json!({ "at": hour.step.at, "condition": hour.step.symbol.condition_for_other_pills() }));
    let days = forecast.days.iter().map(
        |day| json!({ "date": day.date.to_string(), "condition": day.symbol.condition_for_other_pills(), "min": day.low, "max": day.high }),
    );
    json!({
        "condition": forecast.now.step.symbol.condition_for_other_pills(),
        "temperature": forecast.now.step.temperature,
        "hours": hours.collect::<Vec<_>>(),
        "days": days.collect::<Vec<_>>(),
    })
}

/// Returns the service, the model and the contact that an entry uses.
fn provider_settings(settings: &Settings) -> (WeatherProvider, &str, &str) {
    let provider = WeatherProvider::from_id(text_setting(settings, "provider"));
    let model = if provider.has_models() { text_setting(settings, "model") } else { "" };
    (provider, model, text_setting(settings, "contact"))
}

impl Program for Pill {
    fn start(
        bar: &Bar,
        Start { instances, surroundings, state_folder: folder, waker }: Start,
    ) -> io::Result<Self> {
        let pill = Self {
            texts: load_texts(&surroundings),
            surroundings,
            instances,
            location: None,
            is_visible: false,
            is_user_away: false,
            forecast_cache: ForecastCache::new(folder.join("forecasts.json"), waker.clone(), now()),
            waiting_requests: Vec::new(),
            sent_views: SentViews::default(),
            setup: None,
            waker,
            last_request: 0,
            missing_providers: MissingProviders::default(),
        };
        pill.send_hello(bar)?;
        Ok(pill)
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.instances = instances;
                self.sent_views.retain_instances(&self.instances);
                self.setup.take_if(|setup| !self.instances.contains_key(&setup.place.instance));
                self.update_wanted_forecasts();
            }
            ToPill::Surroundings { surroundings } => {
                if surroundings.language != self.surroundings.language {
                    self.texts = load_texts(&surroundings);
                    self.send_hello(bar)?;
                }
                self.surroundings = surroundings;
            }
            ToPill::Location { location } => {
                self.location = Some(location);
                self.update_wanted_forecasts();
                if !self.waiting_requests.is_empty() {
                    self.fetch_old_forecasts();
                }
            }
            ToPill::Visible { visible, user_away } => {
                (self.is_visible, self.is_user_away) = (visible, user_away);
            }
            ToPill::ForgetUser => {
                self.forecast_cache.forget_all();
                self.setup = None;
                self.update_wanted_forecasts();
            }
            ToPill::Opened { .. } => self.fetch_old_forecasts(),
            ToPill::Closed { place, .. } => {
                let is_on_this_card = |setup: &mut Setup| {
                    setup.place.instance == place.instance
                        && (setup.place.screen.is_none() || setup.place.screen == place.screen)
                        && !setup.is_saving()
                };
                self.setup.take_if(is_on_this_card);
            }
            ToPill::Action { place, action, .. } if action == "setup" => self.open_setup(bar, place)?,
            ToPill::Action { place, action, .. } if action.starts_with("credit:") => {
                let provider =
                    self.instances.get(&place.instance).map(|settings| provider_settings(settings).0);
                let credits = provider.map(|provider| provider.credits(&self.texts)).unwrap_or_default();
                let index = action.strip_prefix("credit:").and_then(|i| i.parse::<usize>().ok());
                if let Some((_, page)) = index.and_then(|i| credits.get(i)) {
                    web::open_in_browser(page);
                }
            }
            ToPill::Action { action, value, .. } => {
                let value = match &value {
                    Some(ElementValue::Text(text)) => Some(text.as_str()),
                    _ => None,
                };
                let Some(setup) = &mut self.setup else { return Ok(()) };
                let next_step = setup.handle_action(&action, value, &self.surroundings.language, now());
                self.run_next_step(bar, next_step)?;
            }
            ToPill::Saved { request, outcome } => {
                let Some(setup) = &mut self.setup else { return Ok(()) };
                let next_step = setup.handle_save_outcome(request, outcome);
                self.run_next_step(bar, next_step)?;
            }
            ToPill::Call { request, command, .. } if command == "setup" => {
                let instance = self.instances.keys().next().cloned().unwrap_or_default();
                self.open_setup(bar, Place::for_instance(instance))?;
                bar.reply(request, true, "")?;
            }
            ToPill::Call { request, command, .. } if command == "refresh" => {
                self.fetch_old_forecasts();
                bar.reply(request, true, "")?;
            }
            ToPill::Question { request, question, .. } if question == WEATHER_QUESTION => {
                self.waiting_requests.push(request);
                self.fetch_old_forecasts();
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
        self.forecast_cache.take_answers(now);
        if self.should_keep_fresh() {
            self.forecast_cache.fetch_due(now);
        }
        self.answer_requests(bar, now)?;
        if let Some(setup) = &mut self.setup {
            setup.take_results();
        }
        let entry_providers =
            self.instances.iter().map(|(instance, settings)| (instance, provider_settings(settings).0));
        let missing_providers = entry_providers.filter(|(_, provider)| provider.is_missing());
        let problem_text = |id: &str| self.texts.t("no_such_provider", &[("provider_name", id.into())]);
        let problems = missing_providers
            .map(|(instance, provider)| (instance.clone(), problem_text(provider.id())))
            .collect();
        self.missing_providers.report(bar, problems)?;
        self.send_views(bar, now)
    }

    /// Returns when to wake next. While the pill isn't shown, it sleeps until the bar sends something. While the user
    /// is away, it still moves on to the next hour of the forecast that it has.
    fn next_wake(&self) -> Option<i64> {
        let now = now();
        let next_half_hour = (now.div_euclid(HALF_HOUR_MS) + 1) * HALF_HOUR_MS;
        let next_fetch = self.forecast_cache.next_fetch_at(now).filter(|_| self.should_keep_fresh());
        self.is_visible
            .then(|| next_fetch.map_or(next_half_hour, |next_fetch| next_fetch.min(next_half_hour)))
    }
}

impl Pill {
    /// Tells the bar about the pill, including the question that other pills can ask it, with a label in the
    /// user's language.
    fn send_hello(&self, bar: &Bar) -> io::Result<()> {
        let receiver = Receiver {
            id: RECEIVER_ID.into(),
            types: Vec::new(),
            questions: vec![WEATHER_QUESTION.into()],
            label: self.texts.t("weather", &[]),
            icon: "weatherPartlyCloudy".into(),
            shows: false,
        };
        bar.send_hello_with(Hello {
            commands: &["refresh", "setup"],
            receivers: vec![receiver],
            needs_location: true,
            ..Hello::default()
        })
    }

    /// Whether to fetch new forecasts on a schedule.
    fn should_keep_fresh(&self) -> bool {
        self.is_visible && !self.is_user_away && self.can_fetch()
    }

    /// Whether forecasts can be fetched. The bar's place must be known and not be about to change.
    fn can_fetch(&self) -> bool {
        matches!(self.location, Some(Some(_))) && !self.setup.as_ref().is_some_and(Setup::is_saving)
    }

    /// Fetches the forecasts that aren't fresh, because someone wants the current weather.
    fn fetch_old_forecasts(&mut self) {
        if self.can_fetch() {
            self.forecast_cache.fetch_old(now());
        }
    }

    /// Opens the setup for another place or service in the card, with the keyboard focus in it.
    fn open_setup(&mut self, bar: &Bar, place: Place) -> io::Result<()> {
        // If the setup is already open and is saving something, it is left as it is.
        if !self.setup.as_ref().is_some_and(Setup::is_saving) {
            let Some(settings) = self.instances.get(&place.instance) else { return Ok(()) };
            let (provider, model, contact) = provider_settings(settings);
            let current = CurrentSettings {
                location: self.location.clone().flatten(),
                provider,
                model: model.into(),
                contact: contact.into(),
            };
            self.setup = Some(Setup::new(place.clone(), current, self.waker.clone()));
        }
        self.send_views(bar, now())?;
        bar.open_card(place, Part::Full)
    }

    fn run_next_step(&mut self, bar: &Bar, next_step: NextStep) -> io::Result<()> {
        let Some(setup) = &mut self.setup else { return Ok(()) };
        match next_step {
            NextStep::Nothing => {}
            NextStep::Leave if setup.is_saving() => {
                let place = setup.place.clone();
                bar.close_card(&place)?;
            }
            NextStep::Leave => self.setup = None,
            NextStep::Move(location) => {
                self.last_request += 1;
                setup.wait_for_save(self.last_request);
                bar.send(&FromPill::SetBarLocation { request: self.last_request, location })?;
            }
            NextStep::SaveContact(secret) => {
                self.last_request += 1;
                setup.wait_for_save(self.last_request);
                bar.send(&FromPill::Keep {
                    request: self.last_request,
                    instance: setup.place.instance.clone(),
                    setting: "contact".into(),
                    value: ElementValue::Secret { secret },
                })?;
            }
            NextStep::SaveProvider => {
                let (provider, tried_forecast) = setup.choice();
                let instance = setup.place.instance.clone();
                if !setup.has_message() {
                    self.setup = None;
                }
                if let Some((request, steps)) = tried_forecast {
                    self.forecast_cache.add(request, steps, now());
                }
                let provider_id = json!(provider.id());
                // The setting is changed here right away, as it will be when the bar sends the new settings.
                if let Some(settings) = self.instances.get_mut(&instance)
                    && settings.get("provider") != Some(&provider_id)
                {
                    settings.insert("provider".into(), provider_id.clone());
                    bar.send(&FromPill::Set { instance, setting: "provider".into(), value: provider_id })?;
                }
                self.update_wanted_forecasts();
            }
        }
        Ok(())
    }

    /// Tells the fetcher which forecasts the entries need for the bar's place.
    fn update_wanted_forecasts(&mut self) {
        // While the place isn't known, nothing is asked for and nothing is removed.
        let Some(Some(location)) = &self.location else { return };
        let to_wanted_forecast = |settings: &Settings| {
            let (provider, model, contact) = provider_settings(settings);
            WantedForecast {
                request: ForecastRequest::new(provider, model, location.lat, location.lon),
                contact: contact.into(),
                interval_ms: number_setting(settings, "updateEveryMinutes", 10..=360) * 60_000,
            }
        };
        let wanted_forecasts: Vec<_> = self.instances.values().map(to_wanted_forecast).collect();
        self.forecast_cache.set_wanted(&wanted_forecasts);
    }

    /// Answers the pills that have asked for the weather, unless the first entry's forecast is still on its
    /// way.
    fn answer_requests(&mut self, bar: &Bar, now: i64) -> io::Result<()> {
        let Some(location) = self.location.as_ref().filter(|_| !self.waiting_requests.is_empty()) else {
            return Ok(());
        };
        let mut answer = Json::Null;
        if let (Some(location), Some(settings)) = (location, self.instances.values().next()) {
            let (provider, model, _) = provider_settings(settings);
            let cached_forecast =
                self.forecast_cache.get(&ForecastRequest::new(provider, model, location.lat, location.lon));
            if cached_forecast.is_some_and(CachedForecast::is_fetching) {
                return Ok(());
            }
            let forecast = cached_forecast.and_then(|cached_forecast| {
                Forecast::new(
                    &cached_forecast.steps,
                    cached_forecast.request.coordinates(),
                    now,
                    &TimeZone::system(),
                    ForecastLength::new(settings),
                )
            });
            answer = forecast.map_or(Json::Null, |forecast| forecast_answer(&forecast));
        }
        for request in self.waiting_requests.drain(..) {
            bar.send(&FromPill::Answer { request, answer: answer.clone() })?;
        }
        Ok(())
    }

    fn send_views(&mut self, bar: &Bar, now: i64) -> io::Result<()> {
        let zone = TimeZone::system();
        for (instance, settings) in &self.instances {
            let (provider, model, _) = provider_settings(settings);
            let place = match &self.location {
                None => view::BarLocation::Loading,
                Some(None) => view::BarLocation::Unknown,
                Some(Some(location)) => view::BarLocation::Named(&location.name),
            };
            let request = match &self.location {
                Some(Some(location)) => {
                    Some(ForecastRequest::new(provider, model, location.lat, location.lon))
                }
                _ => None,
            };
            let cached_forecast = request.and_then(|request| self.forecast_cache.get(&request));
            let view_data = view::ViewData {
                texts: &self.texts,
                date_time_format: DateTimeFormat::new(&self.surroundings, settings),
                units: Units::new(&self.surroundings, settings),
                place,
                provider,
                model,
                forecast: cached_forecast.and_then(|cached_forecast| {
                    Forecast::new(
                        &cached_forecast.steps,
                        cached_forecast.request.coordinates(),
                        now,
                        &zone,
                        ForecastLength::new(settings),
                    )
                }),
                problem: cached_forecast.and_then(|cached_forecast| cached_forecast.problem),
                old_since: cached_forecast.and_then(|cached_forecast| cached_forecast.old_since(now)),
            };
            let setup = self.setup.as_ref().filter(|setup| setup.place.instance == *instance);
            let card =
                setup.map_or_else(|| view_data.card(), |setup| setup.view(&self.texts, view_data.units, now));
            let views = [(Part::Tab, view_data.tab()), (Part::Peek, card)];
            self.sent_views.show(bar, &Place::for_instance(instance.clone()), views)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hour_goes_on_while_the_user_is_away_but_nothing_is_fetched() {
        let mut bar = Bar::stand_in();
        let start = Start::for_test(&mut bar, "weather", json!({ "provider": "smhi" })).expect("a start");
        let mut pill = Pill::start(&bar, start).expect("a pill");
        pill.location = Some(Some(Location { name: String::new(), lat: 59.3, lon: 18.1, home: false }));
        let mut state = |visible, user_away| {
            pill.handle_message(&bar, ToPill::Visible { visible, user_away }).expect("handled");
            (pill.next_wake().is_some(), pill.should_keep_fresh())
        };
        assert_eq!(state(true, false), (true, true));
        assert_eq!(
            state(true, true),
            (true, false),
            "the tab shows the weather now, so it needs the next hour"
        );
        assert_eq!(state(false, false), (false, false));
    }
}
