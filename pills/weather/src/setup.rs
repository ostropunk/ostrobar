//! Lets the user choose another place and the weather service for it. The place is searched for by name, the
//! service that is made for its country is suggested, and a forecast is tried before anything is changed.

use crate::{
    fetch::{self, FetchProblem, ForecastRequest},
    forecast::{Forecast, ForecastLength, ForecastStep},
    provider::WeatherProvider,
};
use jiff::tz::TimeZone;
use ostrobar_pill::{
    Texts, Units, Waker, Work,
    elements::{TextField, button, column, column_aligned, line, row, small_wrapped_text, text},
    texts::join_filled,
    web,
};
use ostrobar_protocol::{
    look::{Align, CardWidth, TextSize},
    message::{Location, Place, SaveOutcome},
    node::{DropDownOption, Kind, Node},
    view::{Style, View},
};
use serde_json::Value as Json;
/// How many letters are needed for a search.
const MIN_SEARCH_CHARS: usize = 2;
/// The most letters that are sent.
const MAX_SEARCH_CHARS: usize = 100;
/// The most places that a search returns.
const MAX_TOWNS: usize = 8;

#[derive(Debug, Clone, PartialEq)]
struct Town {
    location: Location,
    /// Tells places with the same name apart, such as "Västra Götaland, Sweden".
    region: String,
    /// The country's code, such as "SE".
    country_code: String,
}

#[derive(Debug, PartialEq)]
enum SearchState {
    NotStarted,
    Running,
    Found(Vec<Town>),
    Failed,
}

#[derive(Debug, PartialEq)]
enum SavingState {
    NotSaving,
    /// The bar has been asked to save something. The number is that request.
    Waiting(u64),
    /// Everything was saved, but there is a message about it to read.
    DoneWithMessage,
}

type ForecastAnswer = Result<Vec<ForecastStep>, FetchProblem>;

enum WorkResult {
    Towns(u64, Option<Vec<Town>>),
    ForecastTried(ForecastRequest, ForecastAnswer),
    /// The contact that was read from the keyring.
    Contact(String),
}

/// The settings that the entry has now.
pub struct CurrentSettings {
    pub location: Option<Location>,
    pub provider: WeatherProvider,
    pub model: String,
    pub contact: String,
}

pub struct Setup {
    /// Where the setup is shown.
    pub place: Place,
    current: CurrentSettings,
    typed_name: String,
    /// What the fields for the place and the contact start with. The fields are gone while something is
    /// saved, so what was typed is put back afterwards. The bar keeps what is typed in a field that is there.
    field_texts: (String, String),
    search_state: SearchState,
    last_search_number: u64,
    /// The place that was chosen. None if the bar stays where it is.
    chosen_town: Option<Town>,
    provider: WeatherProvider,
    /// The forecast that is tried for the chosen place and service. The answer is None while it is on its
    /// way.
    trial: Option<(ForecastRequest, Option<ForecastAnswer>)>,
    /// The contact for MET Norway, as it is saved.
    contact: String,
    /// The contact as the user has typed it. None if the field hasn't been touched.
    typed_contact: Option<String>,
    /// The bar has moved to the new place, but the rest hasn't been saved yet.
    is_place_saved: bool,
    /// Something was saved as plain text, because there is no keyring.
    is_saved_as_text: bool,
    saving_state: SavingState,
    /// The key of a message about how the saving went.
    message_key: Option<&'static str>,
    work: Work<WorkResult>,
}

/// What the pill has to do after an action in the setup.
#[derive(Debug, PartialEq)]
pub enum NextStep {
    Nothing,
    /// Ask the bar to move to this place.
    Move(Location),
    /// Save the contact for MET Norway.
    SaveContact(String),
    /// Use what was chosen, which [`Setup::choice`] returns.
    SaveProvider,
    /// Go back to the forecast.
    Leave,
}

impl Setup {
    pub fn new(place: Place, current: CurrentSettings, waker: Waker) -> Self {
        let mut setup = Self {
            place,
            provider: current.provider,
            current,
            typed_name: String::new(),
            field_texts: Default::default(),
            search_state: SearchState::NotStarted,
            last_search_number: 0,
            chosen_town: None,
            trial: None,
            contact: String::new(),
            typed_contact: None,
            is_place_saved: false,
            is_saved_as_text: false,
            saving_state: SavingState::NotSaving,
            message_key: None,
            work: Work::new(waker),
        };
        setup.read_contact();
        setup
    }

    /// Handles an action from the card. `language` is the language that place names are asked for in.
    pub fn handle_action(&mut self, action: &str, value: Option<&str>, language: &str, now: i64) -> NextStep {
        if action == "back" {
            return NextStep::Leave;
        }
        if self.saving_state != SavingState::NotSaving {
            return NextStep::Nothing;
        }
        match (action, value) {
            ("contact", Some(text)) => self.typed_contact = Some(text.trim().into()),
            ("typed", Some(text)) => text.clone_into(&mut self.typed_name),
            ("search", text) => {
                if let Some(text) = text {
                    text.clone_into(&mut self.typed_name);
                }
                self.search_places(language);
            }
            ("service", Some(name)) => {
                self.provider = WeatherProvider::from_id(name);
                self.read_contact();
                self.try_forecast(now);
            }
            ("save", _) if self.can_save() => {
                self.message_key = None;
                return self.next_to_save();
            }
            _ => {
                let index = action.strip_prefix("town:").and_then(|i| i.parse::<usize>().ok());
                if let (Some(i), SearchState::Found(towns)) = (index, &self.search_state)
                    && let Some(town) = towns.get(i).cloned()
                {
                    // The user's own provider isn't made for a country, so it stays.
                    if self.provider.is_missing() || matches!(self.provider, WeatherProvider::BuiltIn(_)) {
                        self.provider = WeatherProvider::for_country(&town.country_code);
                    }
                    self.chosen_town = Some(town);
                    self.search_state = SearchState::NotStarted;
                    self.is_place_saved = false;
                    self.read_contact();
                    self.try_forecast(now);
                }
            }
        }
        NextStep::Nothing
    }

    /// Reads the saved contact, so that its field can show it when MET Norway is chosen.
    fn read_contact(&mut self) {
        if self.provider.wants_contact() && self.contact.is_empty() && !self.current.contact.is_empty() {
            let saved_setting = self.current.contact.clone();
            self.work
                .start(move || WorkResult::Contact(fetch::read_contact(&saved_setting).unwrap_or_default()));
        }
    }

    fn changed_contact(&self) -> Option<&String> {
        let typed = self.typed_contact.as_ref().filter(|_| self.provider.wants_contact());
        typed.filter(|typed| **typed != self.contact)
    }

    /// Whether there is something to save: a forecast has arrived for the choice, or only the contact has
    /// changed.
    fn can_save(&self) -> bool {
        let is_unchanged = self.chosen_town.is_none() && self.provider == self.current.provider;
        self.tried_forecast().is_some() || is_unchanged && self.changed_contact().is_some()
    }

    /// Returns the next thing to save. They are saved one at a time.
    fn next_to_save(&self) -> NextStep {
        match (&self.chosen_town, self.changed_contact()) {
            (Some(town), _) if !self.is_place_saved => NextStep::Move(town.location.clone()),
            (_, Some(contact)) => NextStep::SaveContact(contact.clone()),
            _ => NextStep::SaveProvider,
        }
    }

    fn search_places(&mut self, language: &str) {
        let name: String = self.typed_name.trim().chars().take(MAX_SEARCH_CHARS).collect();
        if name.chars().count() < MIN_SEARCH_CHARS {
            return;
        }
        self.last_search_number += 1;
        (self.search_state, self.message_key) = (SearchState::Running, None);
        let (search_number, address) = (self.last_search_number, search_address(&name, language));
        self.work.start(move || {
            let answer = web::get(&address, &web::user_agent("weather"));
            let answer = answer.map_err(|error| eprintln!("the place search: {error}")).ok();
            WorkResult::Towns(search_number, answer.and_then(|answer| read_towns(&answer)))
        });
    }

    /// Fetches a forecast for the chosen place and service, unless they are the same as now.
    fn try_forecast(&mut self, now: i64) {
        self.message_key = None;
        self.trial = None;
        if self.chosen_town.is_none() && self.provider == self.current.provider {
            return;
        }
        let Some(request) = self.forecast_request() else { return };
        self.trial = Some((request.clone(), None));
        let contact = self.current.contact.clone();
        self.work.start(move || {
            let answer = fetch::fetch_forecast(&request, &contact, now);
            WorkResult::ForecastTried(request, answer)
        });
    }

    fn forecast_request(&self) -> Option<ForecastRequest> {
        let location =
            self.chosen_town.as_ref().map(|town| &town.location).or(self.current.location.as_ref())?;
        // The model belongs to the service, so it isn't used with another one.
        let model = if self.provider == self.current.provider { self.current.model.as_str() } else { "" };
        Some(ForecastRequest::new(self.provider, model, location.lat, location.lon))
    }

    /// Takes in the answers that have arrived, if they are still wanted.
    pub fn take_results(&mut self) {
        while let Some(result) = self.work.take_result() {
            self.handle_result(result);
        }
    }

    fn handle_result(&mut self, result: WorkResult) {
        match result {
            WorkResult::Towns(search_number, towns)
                if search_number == self.last_search_number && self.search_state == SearchState::Running =>
            {
                self.search_state = towns.map_or(SearchState::Failed, SearchState::Found);
            }
            WorkResult::ForecastTried(request, answer) => {
                if let Some((tried_request, trial_answer @ None)) = &mut self.trial
                    && *tried_request == request
                {
                    *trial_answer = Some(answer);
                }
            }
            WorkResult::Contact(contact) => {
                self.field_texts.1.clone_from(&contact);
                self.contact = contact;
            }
            WorkResult::Towns(..) => {}
        }
    }

    /// Returns the forecast for the choice, if one has arrived.
    fn tried_forecast(&self) -> Option<(&ForecastRequest, &Vec<ForecastStep>)> {
        match &self.trial {
            Some((request, Some(Ok(steps)))) => Some((request, steps)),
            _ => None,
        }
    }

    /// Returns the chosen service, and the forecast that was fetched from it.
    pub fn choice(&self) -> (WeatherProvider, Option<(ForecastRequest, Vec<ForecastStep>)>) {
        (self.provider, self.tried_forecast().map(|(request, steps)| (request.clone(), steps.clone())))
    }

    /// Notes that the bar has been asked to save something.
    pub fn wait_for_save(&mut self, request: u64) {
        self.field_texts =
            (self.typed_name.clone(), self.typed_contact.clone().unwrap_or_else(|| self.contact.clone()));
        self.saving_state = SavingState::Waiting(request);
    }

    /// Whether the setup is waiting for the bar to save something. Nothing else is done meanwhile. The setup
    /// also stays if the card closes, because the keyring's own window can close it.
    pub fn is_saving(&self) -> bool {
        matches!(self.saving_state, SavingState::Waiting(_))
    }

    /// Handles the result of what the bar was asked to save. If it went well, this returns the next thing to
    /// do.
    pub fn handle_save_outcome(&mut self, request: u64, outcome: SaveOutcome) -> NextStep {
        if self.saving_state != SavingState::Waiting(request) {
            return NextStep::Nothing;
        }
        self.saving_state = SavingState::NotSaving;
        match outcome {
            SaveOutcome::Keyring | SaveOutcome::Config => {
                self.is_saved_as_text |= outcome == SaveOutcome::Config;
                if self.chosen_town.is_some() && !self.is_place_saved {
                    self.is_place_saved = true;
                } else if let Some(contact) = self.typed_contact.take() {
                    self.contact = contact;
                }
                let next_step = self.next_to_save();
                if next_step == NextStep::SaveProvider && self.is_saved_as_text {
                    (self.saving_state, self.message_key) =
                        (SavingState::DoneWithMessage, Some("kept_as_text"));
                }
                return next_step;
            }
            // The place is saved first. If that went well, it isn't true that nothing was changed.
            SaveOutcome::Locked | SaveOutcome::KeyringNotRunning if self.is_place_saved => {
                self.message_key = Some("only_the_place_is_saved")
            }
            SaveOutcome::Locked => self.message_key = Some("keyring_not_unlocked"),
            SaveOutcome::KeyringNotRunning => self.message_key = Some("keyring_not_running"),
            SaveOutcome::Refused | SaveOutcome::Failed => self.message_key = Some("not_saved"),
        }
        NextStep::Nothing
    }

    /// Whether there is still a message to read after everything has been saved.
    pub fn has_message(&self) -> bool {
        self.saving_state == SavingState::DoneWithMessage
    }

    pub fn view(&self, texts: &Texts, units: Units, now: i64) -> View {
        let t = |key: &str| texts.t(key, &[]);
        let back_button = button(t("back"), "", "back").id("back");
        let mut rows = Vec::new();
        if self.saving_state == SavingState::NotSaving {
            rows.push(self.search_field(texts));
            rows.extend(self.search_results(texts));
            if let Some(town) = &self.chosen_town {
                let name = text(town.location.name.clone(), TextSize::Title, "text");
                let name_and_region = vec![name, small_wrapped_text(town.region.clone(), "textDim")];
                let spoken = join_filled([town.location.name.clone(), town.region.clone()], ", ");
                rows.push(column_aligned(0.5, Align::Start, name_and_region).id("town").spoken(spoken));
            }
            if self.chosen_town.is_some() || self.current.location.is_some() {
                rows.push(self.provider_choice(texts));
            }
            if self.provider.wants_contact() {
                rows.push(self.contact_field(texts));
            }
            rows.extend(self.trial_line(texts, units, now));
        } else if self.is_saving() {
            rows.push(small_wrapped_text(t("saving"), "text").id("saving"));
        }
        if let Some(message_key) = self.message_key {
            rows.push(small_wrapped_text(t(message_key), "text").id("said").announce());
        }
        let save_button = button(t("save"), "check", "save").id("save");
        // The button stays while something is saved, so that the keyboard is still on it if that fails.
        let shows_save = match self.saving_state {
            SavingState::NotSaving => self.can_save(),
            SavingState::Waiting(_) => true,
            SavingState::DoneWithMessage => false,
        };
        rows.push(line(1.0, if shows_save { vec![save_button, back_button] } else { vec![back_button] }));
        let has_failed = self.message_key.is_some() && shows_save;
        let focus = match self.saving_state {
            SavingState::NotSaving if has_failed => "save",
            SavingState::NotSaving => "search",
            SavingState::Waiting(_) => "save",
            SavingState::DoneWithMessage => "back",
        };
        View {
            root: column(2.0, rows),
            title: t("change_place"),
            width: CardWidth::M,
            style: Style::Card,
            focus: Some(focus.into()),
        }
    }

    fn search_field(&self, texts: &Texts) -> Node {
        let t = |key: &str| texts.t(key, &[]);
        let field = TextField {
            label: t("place"),
            placeholder: t("a_town_or_place"),
            text: self.field_texts.0.clone(),
            action: "search".into(),
            edited: Some("typed".into()),
            ..TextField::default()
        };
        let search_button = button(String::new(), "search", "search").id("look").spoken(t("search_places"));
        line(1.0, vec![Node::from(field).id("search").grow(), search_button]).id("searching")
    }

    fn contact_field(&self, texts: &Texts) -> Node {
        let field = TextField {
            label: texts.t("setting.contact", &[]),
            placeholder: texts.t("optional", &[]),
            text: self.field_texts.1.clone(),
            action: "contact".into(),
            edited: Some("contact".into()),
            ..TextField::default()
        };
        let note = small_wrapped_text(texts.t("setting.contact.note", &[]), "textFaint");
        column(0.5, vec![Node::from(field).id("contact"), note])
    }

    fn search_results(&self, texts: &Texts) -> Vec<Node> {
        let message_line = |key: &str| small_wrapped_text(texts.t(key, &[]), "textSoft").id("found");
        match &self.search_state {
            SearchState::NotStarted if self.chosen_town.is_some() => Vec::new(),
            SearchState::NotStarted => vec![message_line("what_you_type_is_sent")],
            SearchState::Running => vec![message_line("searching")],
            SearchState::Failed => vec![message_line("search_can_t_be_reached").announce()],
            SearchState::Found(towns) if towns.is_empty() => {
                vec![message_line("nothing_by_that_name_another_spelling").announce()]
            }
            SearchState::Found(towns) => {
                let town_row = |(i, town): (usize, &Town)| {
                    let node =
                        row(&town.location.name, town.region.clone(), "mapMarker", &format!("town:{i}"));
                    // A screen reader says the first one when they arrive.
                    if i == 0 { node.announce() } else { node }
                };
                let rows = towns.iter().enumerate().map(town_row).collect();
                // Both sources require that they are named.
                vec![column(0.5, rows), small_wrapped_text("Open-Meteo  ·  GeoNames", "textFaint")]
            }
        }
    }

    fn provider_choice(&self, texts: &Texts) -> Node {
        let t = |key: &str| texts.t(key, &[]);
        let suggested_provider =
            self.chosen_town.as_ref().map(|town| WeatherProvider::for_country(&town.country_code));
        let option = |provider: &WeatherProvider| {
            let id = provider.id();
            let mut label = match provider {
                WeatherProvider::BuiltIn(_) => t(&format!("setting.provider.option.{id}")),
                WeatherProvider::Own(_) => provider.name().into(),
            };
            if Some(*provider) == suggested_provider {
                let is_worldwide = *provider == WeatherProvider::OPEN_METEO;
                let reason_key =
                    if is_worldwide { "suggested_it_covers_everywhere" } else { "made_for_that_country" };
                label = format!("{label} {}", t(reason_key));
            }
            DropDownOption { value: id.into(), label }
        };
        let id = self.provider.id();
        let drop_down = Kind::DropDown {
            label: t("setting.provider"),
            options: WeatherProvider::all_choices().map(|provider| option(&provider)).collect(),
            value: id.into(),
            action: "service".into(),
        };
        let drop_down = Node::from(drop_down).id("service");
        if self.provider.has_models() {
            // This service's note is about a setting that is only in ⚙.
            return drop_down;
        }
        let note = match self.provider {
            WeatherProvider::BuiltIn(_) => t(&format!("setting.provider.option.{id}.note")),
            WeatherProvider::Own(_) => t("setting.provider.own.note"),
        };
        let note = small_wrapped_text(note, "textFaint");
        column(0.5, vec![drop_down, note])
    }

    /// Returns a line about the forecast that was tried.
    fn trial_line(&self, texts: &Texts, units: Units, now: i64) -> Option<Node> {
        let (request, answer) = self.trial.as_ref()?;
        let location =
            self.chosen_town.as_ref().map(|town| &town.location).or(self.current.location.as_ref());
        let place_name = location.map(|location| location.name.as_str()).unwrap_or_default();
        let provider_name = self.provider.name();
        let values = [("provider_name", provider_name.into()), ("place", place_name.into())];
        let (message, color) = match answer {
            None => {
                let values = [("provider", provider_name.into()), ("place", place_name.into())];
                (texts.t("a_forecast_for_from", &values), "textSoft")
            }
            Some(Err(FetchProblem::OutsideArea)) => {
                (texts.t("has_no_forecast_for_choose_another", &values), "text")
            }
            Some(Err(_)) => (texts.t("can_t_be_reached", &values), "text"),
            Some(Ok(steps)) => {
                let forecast = Forecast::new(
                    steps,
                    request.coordinates(),
                    now,
                    &TimeZone::system(),
                    ForecastLength { hours: 1, days: 1 },
                );
                let step = forecast.map(|forecast| forecast.now.step);
                let symbol_number = step.map(|step| step.symbol.number()).filter(|n| *n > 0);
                let parts = [
                    step.map(|step| units.format_temperature(step.temperature)).unwrap_or_default(),
                    symbol_number.map(|n| texts.t(&format!("symbol.{n}"), &[])).unwrap_or_default(),
                ];
                (texts.t("it_works_now", &[("now", join_filled(parts, ", ").into())]), "text")
            }
        };
        let message_node = small_wrapped_text(message, color).id("tried");
        Some(if answer.is_some() { message_node.announce() } else { message_node })
    }
}

/// Returns the address of a search with Open-Meteo's place search. It needs no account, and is only sent the
/// typed name and the language.
fn search_address(name: &str, language: &str) -> String {
    let language = language.split(['-', '_']).next().unwrap_or_default();
    format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={}&count={MAX_TOWNS}&language={}&format=json",
        web::percent_encode(name),
        web::percent_encode(language)
    )
}

/// Reads the answer to a search, with the most likely places first. Returns None if it is something else.
fn read_towns(answer: &str) -> Option<Vec<Town>> {
    let answer: Json = serde_json::from_str(answer).ok()?;
    let Some(results) = answer.get("results") else {
        // If nothing was found, the answer only says how long the search took.
        return answer.get("generationtime_ms").map(|_| Vec::new());
    };
    let results = results.as_array()?;
    let to_town = |result: &Json| {
        let location = Location {
            name: text_value(result, "name"),
            lat: result["latitude"].as_f64()?,
            lon: result["longitude"].as_f64()?,
            home: false,
        };
        let name_and_region =
            |result: &Json| (text_value(result, "name"), region_text(result, &["admin1", "country"]));
        // If two places have the same name and region, the district is added to tell them apart.
        let has_same_name =
            results.iter().filter(|other| name_and_region(other) == name_and_region(result)).count() > 1;
        let region = region_text(
            result,
            if has_same_name { &["admin2", "admin1", "country"] } else { &["admin1", "country"] },
        );
        (!location.name.is_empty()).then(|| Town {
            location,
            region,
            country_code: text_value(result, "country_code"),
        })
    };
    Some(results.iter().filter_map(to_town).take(MAX_TOWNS).collect())
}

fn text_value(json: &Json, key: &str) -> String {
    json[key].as_str().unwrap_or_default().into()
}

fn region_text(json: &Json, keys: &[&str]) -> String {
    let mut parts: Vec<_> = keys.iter().map(|key| text_value(json, key)).collect();
    parts.dedup();
    join_filled(parts, ", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use ostrobar_pill::{Bar, load_texts};
    use ostrobar_protocol::{check, message::Surroundings};

    /// 2026-11-25 14:40 UTC.
    const NOW: i64 = 1_795_617_600_000;

    fn town(name: &str, country: &str) -> Town {
        let location = Location { name: name.into(), lat: 60.17, lon: 24.94, home: false };
        Town { location, region: "Nyland, Finland".into(), country_code: country.into() }
    }

    fn setup() -> Setup {
        let location = Some(Location { name: "Stockholm".into(), lat: 59.33, lon: 18.07, home: false });
        let current = CurrentSettings {
            location,
            provider: WeatherProvider::SMHI,
            model: String::new(),
            contact: String::new(),
        };
        let place = Place::for_instance("weather");
        Setup::new(place, current, Bar::connect().waker().expect("a waker"))
    }

    /// Returns a setup where a town has been chosen, as with a click, and this answer has arrived for it.
    fn setup_with_answer(answer: Option<ForecastAnswer>) -> Setup {
        let mut setup = setup();
        setup.chosen_town = Some(town("Testby", "FI"));
        setup.provider = WeatherProvider::for_country("FI");
        setup.trial = setup.forecast_request().map(|request| (request, answer));
        setup
    }

    fn sample_steps() -> Vec<ForecastStep> {
        crate::provider::sample_steps().unwrap_or_default()
    }

    /// Returns the ids in the view, after checking in two languages that the view is valid.
    fn shown_ids(setup: &Setup) -> Vec<String> {
        fn collect_ids(node: &Node, ids: &mut Vec<String>) {
            ids.extend(node.id.clone());
            node.children().iter().for_each(|child| collect_ids(child, ids));
        }
        let mut ids = Vec::new();
        for language in ["en", "ja"] {
            let texts = load_texts(&Surroundings { language: language.into(), ..Surroundings::default() });
            let view = setup.view(&texts, Units::default(), NOW);
            assert_eq!(check::check_view(&view), check::Report::default());
            ids.clear();
            collect_ids(&view.root, &mut ids);
        }
        ids
    }

    fn has_node(setup: &Setup, id: &str) -> bool {
        shown_ids(setup).iter().any(|shown_id| shown_id == id)
    }

    #[test]
    fn towns_are_told_apart() {
        let answer = r#"{"results": [
            {"name": "Berg", "latitude": 1.5, "longitude": 2, "country_code": "SE", "country": "Sverige", "admin1": "Västerland"},
            {"name": "Berg", "latitude": 3, "longitude": 4, "country_code": "SE", "country": "Sverige", "admin1": "Österland", "admin2": "Testköping"},
            {"name": "Berg", "latitude": 5, "longitude": 6, "country_code": "SE", "country": "Sverige", "admin1": "Österland", "admin2": "Provköping"},
            {"name": "Monaco", "latitude": 7, "longitude": 8, "country_code": "MC", "country": "Monaco", "admin1": "Monaco"},
            {"name": "Nowhere"}], "generationtime_ms": 0.7}"#;
        let towns = read_towns(answer).unwrap_or_default();
        let regions: Vec<_> = towns.iter().map(|town| town.region.as_str()).collect();
        let expected = [
            "Västerland, Sverige",
            "Testköping, Österland, Sverige",
            "Provköping, Österland, Sverige",
            "Monaco",
        ];
        assert_eq!(regions, expected);
        assert_eq!((towns[0].location.lat, towns[0].country_code.as_str()), (1.5, "SE"));
        assert_eq!(read_towns(r#"{"generationtime_ms": 0.3}"#), Some(Vec::new()), "nothing by that name");
        assert_eq!((read_towns("<html>"), read_towns(r#"{"error": true}"#)), (None, None));
    }

    #[test]
    fn only_the_name_is_asked_for() {
        let address = search_address("Testö & By", "pt_BR");
        assert!(address.contains("name=Test%C3%B6%20%26%20By&count=8&language=pt&"), "{address}");
    }

    #[test]
    fn each_country_has_its_service() {
        let providers = ["SE", "NO", "FI", "EE", "DE", "FR", ""]
            .map(|country| WeatherProvider::for_country(country).id());
        assert_eq!(providers, ["smhi", "metno", "fmi", "fmi", "brightsky", "openmeteo", "openmeteo"]);
    }

    #[test]
    fn nothing_is_saved_before_a_forecast_has_come() {
        let save_with = |answer| setup_with_answer(answer).handle_action("save", None, "en", NOW);
        assert_eq!(save_with(None), NextStep::Nothing);
        assert_eq!(save_with(Some(Err(FetchProblem::OutsideArea))), NextStep::Nothing);
        assert_eq!(save_with(Some(Ok(sample_steps()))), NextStep::Move(town("Testby", "FI").location));
        assert!(!has_node(&setup(), "save") && has_node(&setup(), "service"));
        assert!(!has_node(&setup_with_answer(None), "save") && has_node(&setup_with_answer(None), "tried"));
        assert!(!has_node(&setup_with_answer(Some(Err(FetchProblem::NoAnswer))), "save"));
        assert!(has_node(&setup_with_answer(Some(Ok(sample_steps()))), "save"));
        // Another service for the same place.
        let mut setup = setup_with_answer(Some(Ok(sample_steps())));
        setup.chosen_town = None;
        assert_eq!(setup.handle_action("save", None, "en", NOW), NextStep::SaveProvider);
    }

    #[test]
    fn the_outcome_of_saving_is_shown() {
        let save_with_outcome = |outcome| {
            let mut setup = setup_with_answer(Some(Ok(sample_steps())));
            setup.wait_for_save(7);
            assert!(setup.is_saving() && has_node(&setup, "saving") && !has_node(&setup, "search"));
            assert_eq!(
                setup.handle_action("save", None, "en", NOW),
                NextStep::Nothing,
                "it isn't saved twice"
            );
            assert_eq!(setup.handle_save_outcome(6, outcome), NextStep::Nothing, "another's");
            let next_step = setup.handle_save_outcome(7, outcome);
            assert!(!setup.is_saving());
            (next_step, setup)
        };
        assert_eq!(save_with_outcome(SaveOutcome::Keyring).0, NextStep::SaveProvider);
        let (next_step, setup) = save_with_outcome(SaveOutcome::Config);
        assert!(
            next_step == NextStep::SaveProvider
                && setup.has_message()
                && has_node(&setup, "said")
                && !has_node(&setup, "save")
        );
        for outcome in
            [SaveOutcome::Locked, SaveOutcome::KeyringNotRunning, SaveOutcome::Refused, SaveOutcome::Failed]
        {
            let (next_step, setup) = save_with_outcome(outcome);
            assert_eq!(next_step, NextStep::Nothing);
            assert!(has_node(&setup, "said") && has_node(&setup, "save"), "it can be tried again");
        }
    }

    #[test]
    fn a_failed_save_leaves_the_keyboard_and_the_texts_where_they_were() {
        let mut setup = setup();
        setup.handle_action("typed", Some("Testby"), "en", NOW);
        setup.chosen_town = Some(town("Testby", "NO"));
        setup.provider = WeatherProvider::MET_NORWAY;
        setup.trial = setup.forecast_request().map(|request| (request, Some(Ok(sample_steps()))));
        setup.handle_action("contact", Some("me@example.org"), "en", NOW);
        let texts = load_texts(&Surroundings::default());
        let focused_node = |setup: &Setup| {
            let view = setup.view(&texts, Units::default(), NOW);
            let focus = view.focus.unwrap_or_default();
            assert!(view.root.find(&focus).is_some(), "{focus}");
            focus
        };
        let field_text = |setup: &Setup, id: &str| {
            let view = setup.view(&texts, Units::default(), NOW);
            match view.root.find(id).map(|node| node.kind.clone()) {
                Some(Kind::TextField { text, .. }) => text,
                _ => panic!("there is no field {id}"),
            }
        };
        assert_eq!(focused_node(&setup), "search");
        assert_eq!(field_text(&setup, "search"), "", "the bar keeps what is typed, so it isn't sent back");
        setup.wait_for_save(1);
        assert_eq!(focused_node(&setup), "save");
        setup.handle_save_outcome(1, SaveOutcome::Locked);
        assert_eq!(focused_node(&setup), "save");
        assert_eq!(field_text(&setup, "search"), "Testby");
        assert_eq!(field_text(&setup, "contact"), "me@example.org");
    }

    #[test]
    fn the_contact_is_saved_after_the_place() {
        let mut setup = setup_with_answer(Some(Ok(sample_steps())));
        assert!(!has_node(&setup, "contact"), "MET Norway's only");
        setup.provider = WeatherProvider::MET_NORWAY;
        setup.trial = setup.forecast_request().map(|request| (request, Some(Ok(sample_steps()))));
        assert!(has_node(&setup, "contact"));
        assert_eq!(setup.handle_action("contact", Some(" me@example.org "), "en", NOW), NextStep::Nothing);
        assert!(matches!(setup.handle_action("save", None, "en", NOW), NextStep::Move(_)));
        setup.wait_for_save(1);
        assert_eq!(
            setup.handle_save_outcome(1, SaveOutcome::Keyring),
            NextStep::SaveContact("me@example.org".into())
        );
        setup.wait_for_save(2);
        assert_eq!(setup.handle_save_outcome(2, SaveOutcome::Locked), NextStep::Nothing);
        assert_eq!(setup.message_key, Some("only_the_place_is_saved"));
        assert_eq!(
            setup.handle_action("save", None, "en", NOW),
            NextStep::SaveContact("me@example.org".into()),
            "not moved twice"
        );
        setup.wait_for_save(3);
        assert_eq!(setup.handle_save_outcome(3, SaveOutcome::Keyring), NextStep::SaveProvider);
    }

    #[test]
    fn an_answer_to_an_earlier_search_is_ignored() {
        let mut setup = setup();
        (setup.last_search_number, setup.search_state) = (2, SearchState::Running);
        setup.handle_result(WorkResult::Towns(1, Some(vec![town("Old", "SE")])));
        setup.take_results();
        assert_eq!(setup.search_state, SearchState::Running);
        setup.handle_result(WorkResult::Towns(2, Some(vec![town("New", "SE")])));
        setup.take_results();
        assert!(has_node(&setup, "town:0"));
    }
}
