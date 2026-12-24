//! Lets the user choose another place and the weather service for it. The place is searched for by name, the
//! service that is made for its country is suggested, and a forecast is tried before anything is changed.

use crate::{
    fetch::{self, Ask, Trouble},
    forecast::{Forecast, Shown, Step},
    service::Service,
};
use jiff::tz::TimeZone;
use ostrobar_pill::{
    Texts, Units, Waker, Work,
    parts::{TextField, button, column, column_aligned, line, row, small_text, text},
    texts::join_filled,
    web,
};
use ostrobar_protocol::{
    look::{Align, CardWidth, TextSize},
    message::{Kept, Location, Place},
    node::{Choice, Kind, Node},
    view::{Style, View},
};
use serde_json::Value as Json;
/// How many letters are needed for a search.
const SHORTEST: usize = 2;
/// The most letters that are sent.
const LONGEST: usize = 100;
/// The most places that a search returns.
const MOST: usize = 8;

#[derive(Debug, Clone, PartialEq)]
struct Town {
    location: Location,
    /// Tells places with the same name apart, such as "Västra Götaland, Sweden".
    region: String,
    /// The country's code, such as "SE".
    country: String,
}

#[derive(Debug, PartialEq)]
enum Search {
    Not,
    Runs,
    Found(Vec<Town>),
    Away,
}

#[derive(Debug, PartialEq)]
enum Saving {
    Not,
    /// The bar has been asked to save something. The number is that request.
    Asked(u64),
    /// Everything was saved, but there is a message about it to read.
    Done,
}

type Came = Result<Vec<Step>, Trouble>;

enum News {
    Towns(u64, Option<Vec<Town>>),
    Tried(Ask, Came),
    /// The contact that was read from the keyring.
    Contact(String),
}

/// The settings that the entry has now.
pub struct Current {
    pub location: Option<Location>,
    pub service: Service,
    pub model: String,
    pub contact: String,
}

pub struct Setup {
    /// Where the setup is shown.
    pub place: Place,
    current: Current,
    typed: String,
    search: Search,
    searches: u64,
    /// The place that was chosen. None if the bar stays where it is.
    town: Option<Town>,
    service: Service,
    /// The forecast that is tried for the chosen place and service. The answer is None while it is on its
    /// way.
    trial: Option<(Ask, Option<Came>)>,
    /// The contact for MET Norway, as it is saved.
    contact: String,
    /// The contact as the user has typed it. None if the field hasn't been touched.
    typed_contact: Option<String>,
    /// The bar has moved to the new place, but the rest hasn't been saved yet.
    moved: bool,
    /// Something was saved as plain text, because there is no keyring.
    as_text: bool,
    saving: Saving,
    /// The key of a message about how the saving went.
    said: Option<&'static str>,
    work: Work<News>,
}

/// What the pill has to do after an action in the setup.
#[derive(Debug, PartialEq)]
pub enum Then {
    Nothing,
    /// Ask the bar to move to this place.
    Move(Location),
    /// Save the contact for MET Norway.
    Contact(String),
    /// Use what was chosen, which [`Setup::chosen`] returns.
    Keep,
    /// Go back to the forecast.
    Leave,
}

impl Setup {
    pub fn new(place: Place, current: Current, waker: Waker) -> Self {
        let mut new = Self {
            place,
            service: current.service,
            current,
            typed: String::new(),
            search: Search::Not,
            searches: 0,
            town: None,
            trial: None,
            contact: String::new(),
            typed_contact: None,
            moved: false,
            as_text: false,
            saving: Saving::Not,
            said: None,
            work: Work::new(waker),
        };
        new.read_contact();
        new
    }

    /// Handles an action from the card. `language` is the language that place names are asked for in.
    pub fn act(&mut self, action: &str, value: Option<&str>, language: &str, now: i64) -> Then {
        if action == "back" {
            return Then::Leave;
        }
        if self.saving != Saving::Not {
            return Then::Nothing;
        }
        match (action, value) {
            ("contact", Some(text)) => self.typed_contact = Some(text.trim().into()),
            ("typed", Some(text)) => text.clone_into(&mut self.typed),
            ("search", text) => {
                if let Some(text) = text {
                    text.clone_into(&mut self.typed);
                }
                self.look_for(language);
            }
            ("service", Some(name)) => {
                self.service = Service::named(name);
                self.read_contact();
                self.try_out(now);
            }
            ("save", _) if self.can_save() => {
                self.said = None;
                return self.next();
            }
            _ => {
                let chosen = action.strip_prefix("town:").and_then(|i| i.parse::<usize>().ok());
                if let (Some(i), Search::Found(towns)) = (chosen, &self.search)
                    && let Some(town) = towns.get(i).cloned()
                {
                    // The user's own provider isn't made for a country, so it stays.
                    if self.service.is_missing() || matches!(self.service, Service::BuiltIn(_)) {
                        self.service = Service::of(&town.country);
                    }
                    self.town = Some(town);
                    self.search = Search::Not;
                    self.moved = false;
                    self.read_contact();
                    self.try_out(now);
                }
            }
        }
        Then::Nothing
    }

    /// Reads the saved contact, so that its field can show it when MET Norway is chosen.
    fn read_contact(&mut self) {
        if self.service.wants_contact() && self.contact.is_empty() && !self.current.contact.is_empty() {
            let said = self.current.contact.clone();
            self.work.start(move || News::Contact(fetch::contact_of(&said).unwrap_or_default()));
        }
    }

    fn new_contact(&self) -> Option<&String> {
        let typed = self.typed_contact.as_ref().filter(|_| self.service.wants_contact());
        typed.filter(|typed| **typed != self.contact)
    }

    /// Whether there is something to save: a forecast has arrived for the choice, or only the contact has
    /// changed.
    fn can_save(&self) -> bool {
        let same = self.town.is_none() && self.service == self.current.service;
        self.works().is_some() || same && self.new_contact().is_some()
    }

    /// Returns the next thing to save. They are saved one at a time.
    fn next(&self) -> Then {
        match (&self.town, self.new_contact()) {
            (Some(town), _) if !self.moved => Then::Move(town.location.clone()),
            (_, Some(contact)) => Then::Contact(contact.clone()),
            _ => Then::Keep,
        }
    }

    fn look_for(&mut self, language: &str) {
        let name: String = self.typed.trim().chars().take(LONGEST).collect();
        if name.chars().count() < SHORTEST {
            return;
        }
        self.searches += 1;
        (self.search, self.said) = (Search::Runs, None);
        let (number, address) = (self.searches, address(&name, language));
        self.work.start(move || {
            let answer = web::get(&address, &web::user_agent("weather"));
            let towns = answer.map_err(|why| eprintln!("the place search: {why}")).ok();
            News::Towns(number, towns.and_then(|answer| read(&answer)))
        });
    }

    /// Fetches a forecast for the chosen place and service, unless they are the same as now.
    fn try_out(&mut self, now: i64) {
        self.said = None;
        self.trial = None;
        if self.town.is_none() && self.service == self.current.service {
            return;
        }
        let Some(ask) = self.asks() else { return };
        self.trial = Some((ask.clone(), None));
        let contact = self.current.contact.clone();
        self.work.start(move || {
            let came = fetch::fetch(&ask, &contact, now);
            News::Tried(ask, came)
        });
    }

    fn asks(&self) -> Option<Ask> {
        let place = self.town.as_ref().map(|town| &town.location).or(self.current.location.as_ref())?;
        // The model belongs to the service, so it isn't used with another one.
        let model = if self.service == self.current.service { self.current.model.as_str() } else { "" };
        Some(Ask::new(self.service, model, place.lat, place.lon))
    }

    /// Takes in the answers that have arrived, if they are still wanted.
    pub fn take(&mut self) {
        while let Some(news) = self.work.take_result() {
            self.came(news);
        }
    }

    fn came(&mut self, news: News) {
        match news {
            News::Towns(number, towns) if number == self.searches && self.search == Search::Runs => {
                self.search = towns.map_or(Search::Away, Search::Found);
            }
            News::Tried(ask, came) => {
                if let Some((wanted, got @ None)) = &mut self.trial
                    && *wanted == ask
                {
                    *got = Some(came);
                }
            }
            News::Contact(contact) => self.contact = contact,
            News::Towns(..) => {}
        }
    }

    /// Returns the forecast for the choice, if one has arrived.
    fn works(&self) -> Option<(&Ask, &Vec<Step>)> {
        match &self.trial {
            Some((ask, Some(Ok(steps)))) => Some((ask, steps)),
            _ => None,
        }
    }

    /// Returns the chosen service, and the forecast that was fetched from it.
    pub fn chosen(&self) -> (Service, Option<(Ask, Vec<Step>)>) {
        (self.service, self.works().map(|(ask, steps)| (ask.clone(), steps.clone())))
    }

    /// Notes that the bar has been asked to save something.
    pub fn asked(&mut self, request: u64) {
        self.saving = Saving::Asked(request);
    }

    /// Whether the setup is waiting for the bar to save something. Nothing else is done meanwhile. The setup
    /// also stays if the card closes, because the keyring's own window can close it.
    pub fn saves(&self) -> bool {
        matches!(self.saving, Saving::Asked(_))
    }

    /// Handles the result of what the bar was asked to save. If it went well, this returns the next thing to
    /// do.
    pub fn kept(&mut self, request: u64, outcome: Kept) -> Then {
        if self.saving != Saving::Asked(request) {
            return Then::Nothing;
        }
        self.saving = Saving::Not;
        match outcome {
            Kept::Keyring | Kept::Config => {
                self.as_text |= outcome == Kept::Config;
                if self.town.is_some() && !self.moved {
                    self.moved = true;
                } else if let Some(contact) = self.typed_contact.take() {
                    self.contact = contact;
                }
                let next = self.next();
                if next == Then::Keep && self.as_text {
                    (self.saving, self.said) = (Saving::Done, Some("kept_as_text"));
                }
                return next;
            }
            Kept::Locked => self.said = Some("keyring_not_unlocked"),
            Kept::Away => self.said = Some("keyring_not_running"),
            Kept::Refused | Kept::Failed => self.said = Some("not_saved"),
        }
        Then::Nothing
    }

    /// Whether there is still a message to read after everything has been saved.
    pub fn has_more_to_say(&self) -> bool {
        self.saving == Saving::Done
    }

    pub fn view(&self, words: &Texts, units: Units, now: i64) -> View {
        let t = |key: &str| words.t(key, &[]);
        let back = button(t("back"), "", "back").id("back");
        let mut rows = Vec::new();
        if self.saving == Saving::Not {
            rows.push(self.field(words));
            rows.extend(self.found(words));
            if let Some(town) = &self.town {
                let name = text(town.location.name.clone(), TextSize::Title, "text");
                let place = vec![name, small_text(town.region.clone(), "textDim")];
                let spoken = join_filled([town.location.name.clone(), town.region.clone()], ", ");
                rows.push(column_aligned(0.5, Align::Start, place).id("town").spoken(spoken));
            }
            if self.town.is_some() || self.current.location.is_some() {
                rows.push(self.services(words));
            }
            if self.service.wants_contact() {
                rows.push(self.contact_field(words));
            }
            rows.extend(self.tried(words, units, now));
        } else if self.saves() {
            rows.push(small_text(t("saving"), "text").id("saving"));
        }
        if let Some(said) = self.said {
            rows.push(small_text(t(said), "text").id("said").announce());
        }
        let save = button(t("save"), "check", "save").id("save");
        let can = self.saving == Saving::Not && self.can_save();
        rows.push(line(1.0, if can { vec![save, back] } else { vec![back] }));
        let focus = if self.saving == Saving::Not { "search" } else { "back" };
        View {
            root: column(2.0, rows),
            name: t("change_place"),
            width: CardWidth::M,
            style: Style::Card,
            focus: Some(focus.into()),
        }
    }

    fn field(&self, words: &Texts) -> Node {
        let t = |key: &str| words.t(key, &[]);
        let field = TextField {
            label: t("place"),
            placeholder: t("a_town_or_place"),
            action: "search".into(),
            edited: Some("typed".into()),
            ..TextField::default()
        };
        let look = button(String::new(), "search", "search").id("look").spoken(t("search_places"));
        line(1.0, vec![Node::from(field).id("search").grow(), look]).id("searching")
    }

    fn contact_field(&self, words: &Texts) -> Node {
        let field = TextField {
            label: words.t("setting.contact", &[]),
            placeholder: words.t("optional", &[]),
            text: self.contact.clone(),
            action: "contact".into(),
            edited: Some("contact".into()),
            ..TextField::default()
        };
        let note = small_text(words.t("setting.contact.note", &[]), "textFaint");
        column(0.5, vec![Node::from(field).id("contact"), note])
    }

    fn found(&self, words: &Texts) -> Vec<Node> {
        let said = |key: &str| small_text(words.t(key, &[]), "textSoft").id("found");
        match &self.search {
            Search::Not if self.town.is_some() => Vec::new(),
            Search::Not => vec![said("what_you_type_is_sent")],
            Search::Runs => vec![said("searching")],
            Search::Away => vec![said("search_can_t_be_reached").announce()],
            Search::Found(towns) if towns.is_empty() => {
                vec![said("nothing_by_that_name_another_spelling").announce()]
            }
            Search::Found(towns) => {
                let one = |(i, town): (usize, &Town)| {
                    let town =
                        row(&town.location.name, town.region.clone(), "mapMarker", &format!("town:{i}"));
                    // A screen reader says the first one when they arrive.
                    if i == 0 { town.announce() } else { town }
                };
                let towns = towns.iter().enumerate().map(one).collect();
                // Both sources require that they are named.
                vec![column(0.5, towns), small_text("Open-Meteo  ·  GeoNames", "textFaint")]
            }
        }
    }

    fn services(&self, words: &Texts) -> Node {
        let t = |key: &str| words.t(key, &[]);
        let suggested = self.town.as_ref().map(|town| Service::of(&town.country));
        let option = |service: &Service| {
            let name = service.id();
            let mut label = match service {
                Service::BuiltIn(_) => t(&format!("setting.provider.option.{name}")),
                Service::Own(_) => service.title().into(),
            };
            if Some(*service) == suggested {
                let whole = *service == Service::OPEN_METEO;
                let why = if whole { "suggested_it_covers_everywhere" } else { "made_for_that_country" };
                label = format!("{label} {}", t(why));
            }
            Choice { value: name.into(), label }
        };
        let name = self.service.id();
        let list = Kind::DropDown {
            label: t("setting.provider"),
            options: Service::choices().map(|service| option(&service)).collect(),
            value: name.into(),
            action: "service".into(),
        };
        let list = Node::from(list).id("service");
        if self.service.has_models() {
            // This service's note is about a setting that is only in ⚙.
            return list;
        }
        let note = match self.service {
            Service::BuiltIn(_) => t(&format!("setting.provider.option.{name}.note")),
            Service::Own(_) => t("setting.provider.own.note"),
        };
        let note = small_text(note, "textFaint");
        column(0.5, vec![list, note])
    }

    /// Returns a line about the forecast that was tried.
    fn tried(&self, words: &Texts, units: Units, now: i64) -> Option<Node> {
        let (ask, came) = self.trial.as_ref()?;
        let place = self.town.as_ref().map(|town| &town.location).or(self.current.location.as_ref());
        let place = place.map(|place| place.name.as_str()).unwrap_or_default();
        let provider = self.service.title();
        let values = [("provider_name", provider.into()), ("place", place.into())];
        let (said, color) = match came {
            None => {
                let values = [("provider", provider.into()), ("get", place.into())];
                (words.t("a_forecast_for_from", &values), "textSoft")
            }
            Some(Err(Trouble::Outside)) => (words.t("has_no_forecast_for_choose_another", &values), "text"),
            Some(Err(_)) => (words.t("can_t_be_reached", &values), "text"),
            Some(Ok(steps)) => {
                let there =
                    Forecast::new(steps, ask.place(), now, &TimeZone::system(), Shown { hours: 1, days: 1 });
                let there = there.map(|forecast| forecast.now.step);
                let weather = there.map(|s| s.symbol.number()).filter(|n| *n > 0);
                let parts = [
                    there.map(|s| units.temperature(s.temperature)).unwrap_or_default(),
                    weather.map(|n| words.t(&format!("symbol.{n}"), &[])).unwrap_or_default(),
                ];
                (words.t("it_works_now", &[("now", join_filled(parts, ", ").into())]), "text")
            }
        };
        let said = small_text(said, color).id("tried");
        Some(if came.is_some() { said.announce() } else { said })
    }
}

/// Returns the address of a search with Open-Meteo's place search. It needs no account, and is only sent the
/// typed name and the language.
fn address(name: &str, language: &str) -> String {
    let language = language.split(['-', '_']).next().unwrap_or_default();
    format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={}&count={MOST}&language={}&format=json",
        web::percent_encode(name),
        web::percent_encode(language)
    )
}

/// Reads the answer to a search, with the most likely places first. Returns None if it is something else.
fn read(answer: &str) -> Option<Vec<Town>> {
    let answer: Json = serde_json::from_str(answer).ok()?;
    let Some(results) = answer.get("results") else {
        // If nothing was found, the answer only says how long the search took.
        return answer.get("generationtime_ms").map(|_| Vec::new());
    };
    let results = results.as_array()?;
    let one = |of: &Json| {
        let location = Location {
            name: said(of, "name"),
            lat: of["latitude"].as_f64()?,
            lon: of["longitude"].as_f64()?,
            home: false,
        };
        let called = |of: &Json| (said(of, "name"), region(of, &["admin1", "country"]));
        // If two places have the same name and region, the district is added to tell them apart.
        let twins = results.iter().filter(|other| called(other) == called(of)).count() > 1;
        let region =
            region(of, if twins { &["admin2", "admin1", "country"] } else { &["admin1", "country"] });
        (!location.name.is_empty()).then(|| Town { location, region, country: said(of, "country_code") })
    };
    Some(results.iter().filter_map(one).take(MOST).collect())
}

fn said(of: &Json, key: &str) -> String {
    of[key].as_str().unwrap_or_default().into()
}

fn region(of: &Json, keys: &[&str]) -> String {
    let mut parts: Vec<_> = keys.iter().map(|key| said(of, key)).collect();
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
        Town { location, region: "Nyland, Finland".into(), country: country.into() }
    }

    fn setup() -> Setup {
        let location = Some(Location { name: "Stockholm".into(), lat: 59.33, lon: 18.07, home: false });
        let current =
            Current { location, service: Service::SMHI, model: String::new(), contact: String::new() };
        let place = Place::of("weather");
        Setup::new(place, current, Bar::connect().waker().expect("a waker"))
    }

    /// Returns a setup where a town has been chosen, as with a click, and this answer has arrived for it.
    fn tried(came: Option<Came>) -> Setup {
        let mut setup = setup();
        setup.town = Some(town("Helsingfors", "FI"));
        setup.service = Service::of("FI");
        setup.trial = setup.asks().map(|ask| (ask, came));
        setup
    }

    fn steps() -> Vec<Step> {
        crate::service::sample().unwrap_or_default()
    }

    /// Returns the ids in the view, after checking in two languages that the view is valid.
    fn shown(setup: &Setup) -> Vec<String> {
        fn ids(node: &Node, into: &mut Vec<String>) {
            into.extend(node.id.clone());
            node.children().iter().for_each(|child| ids(child, into));
        }
        let mut all = Vec::new();
        for language in ["en", "ja"] {
            let words = load_texts(&Surroundings { language: language.into(), ..Surroundings::default() });
            let view = setup.view(&words, Units::default(), NOW);
            assert_eq!(check::view(&view), check::Report::default());
            all.clear();
            ids(&view.root, &mut all);
        }
        all
    }

    fn has(setup: &Setup, id: &str) -> bool {
        shown(setup).iter().any(|shown| shown == id)
    }

    #[test]
    fn towns_are_told_apart() {
        let answer = r#"{"results": [
            {"name": "Berg", "latitude": 1.5, "longitude": 2, "country_code": "SE", "country": "Sverige", "admin1": "Jämtland"},
            {"name": "Berg", "latitude": 3, "longitude": 4, "country_code": "SE", "country": "Sverige", "admin1": "Halland", "admin2": "Laholm"},
            {"name": "Berg", "latitude": 5, "longitude": 6, "country_code": "SE", "country": "Sverige", "admin1": "Halland", "admin2": "Falkenberg"},
            {"name": "Monaco", "latitude": 7, "longitude": 8, "country_code": "MC", "country": "Monaco", "admin1": "Monaco"},
            {"name": "Nowhere"}], "generationtime_ms": 0.7}"#;
        let towns = read(answer).unwrap_or_default();
        let regions: Vec<_> = towns.iter().map(|t| t.region.as_str()).collect();
        let wanted =
            ["Jämtland, Sverige", "Laholm, Halland, Sverige", "Falkenberg, Halland, Sverige", "Monaco"];
        assert_eq!(regions, wanted);
        assert_eq!((towns[0].location.lat, towns[0].country.as_str()), (1.5, "SE"));
        assert_eq!(read(r#"{"generationtime_ms": 0.3}"#), Some(Vec::new()), "nothing by that name");
        assert_eq!((read("<html>"), read(r#"{"error": true}"#)), (None, None));
    }

    #[test]
    fn only_the_name_is_asked_for() {
        let asked = address("Malmö & Lund", "pt_BR");
        assert!(asked.contains("name=Malm%C3%B6%20%26%20Lund&count=8&language=pt&"), "{asked}");
    }

    #[test]
    fn each_country_has_its_service() {
        let services = ["SE", "NO", "FI", "EE", "DE", "FR", ""].map(|country| Service::of(country).id());
        assert_eq!(services, ["smhi", "metno", "fmi", "fmi", "brightsky", "openmeteo", "openmeteo"]);
    }

    #[test]
    fn nothing_is_saved_before_a_forecast_has_come() {
        let save = |came| tried(came).act("save", None, "en", NOW);
        assert_eq!(save(None), Then::Nothing);
        assert_eq!(save(Some(Err(Trouble::Outside))), Then::Nothing);
        assert_eq!(save(Some(Ok(steps()))), Then::Move(town("Helsingfors", "FI").location));
        assert!(!has(&setup(), "save") && has(&setup(), "service"));
        assert!(!has(&tried(None), "save") && has(&tried(None), "tried"));
        assert!(!has(&tried(Some(Err(Trouble::Away))), "save"));
        assert!(has(&tried(Some(Ok(steps()))), "save"));
        // Another service for the same place.
        let mut setup = tried(Some(Ok(steps())));
        setup.town = None;
        assert_eq!(setup.act("save", None, "en", NOW), Then::Keep);
    }

    #[test]
    fn what_the_bar_did_is_said() {
        let kept = |outcome| {
            let mut setup = tried(Some(Ok(steps())));
            setup.asked(7);
            assert!(setup.saves() && has(&setup, "saving") && !has(&setup, "save"));
            assert_eq!(setup.kept(6, outcome), Then::Nothing, "another's");
            let then = setup.kept(7, outcome);
            assert!(!setup.saves());
            (then, setup)
        };
        assert_eq!(kept(Kept::Keyring).0, Then::Keep);
        let (then, setup) = kept(Kept::Config);
        assert!(then == Then::Keep && setup.has_more_to_say() && has(&setup, "said") && !has(&setup, "save"));
        for outcome in [Kept::Locked, Kept::Away, Kept::Refused, Kept::Failed] {
            let (then, setup) = kept(outcome);
            assert_eq!(then, Then::Nothing);
            assert!(has(&setup, "said") && has(&setup, "save"), "it can be tried again");
        }
    }

    #[test]
    fn the_contact_is_kept_after_the_place() {
        let mut setup = tried(Some(Ok(steps())));
        assert!(!has(&setup, "contact"), "MET Norway's only");
        setup.service = Service::MET_NORWAY;
        setup.trial = setup.asks().map(|ask| (ask, Some(Ok(steps()))));
        assert!(has(&setup, "contact"));
        assert_eq!(setup.act("contact", Some(" me@example.org "), "en", NOW), Then::Nothing);
        assert!(matches!(setup.act("save", None, "en", NOW), Then::Move(_)));
        setup.asked(1);
        assert_eq!(setup.kept(1, Kept::Keyring), Then::Contact("me@example.org".into()));
        setup.asked(2);
        assert_eq!(setup.kept(2, Kept::Locked), Then::Nothing);
        assert_eq!(
            setup.act("save", None, "en", NOW),
            Then::Contact("me@example.org".into()),
            "not moved twice"
        );
        setup.asked(3);
        assert_eq!(setup.kept(3, Kept::Keyring), Then::Keep);
    }

    #[test]
    fn an_answer_to_an_earlier_search_is_passed_by() {
        let mut setup = setup();
        (setup.searches, setup.search) = (2, Search::Runs);
        setup.came(News::Towns(1, Some(vec![town("Old", "SE")])));
        setup.take();
        assert_eq!(setup.search, Search::Runs);
        setup.came(News::Towns(2, Some(vec![town("New", "SE")])));
        setup.take();
        assert!(has(&setup, "town:0"));
    }
}
