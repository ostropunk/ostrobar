//! Another place, and the service for it: searched for by name, the one made for that country suggested, and a
//! forecast tried before anything's changed.

use crate::{
    fetch::{self, Ask, Trouble},
    forecast::{Forecast, Shown, Step},
    service::Service,
    view::all,
};
use jiff::tz::TimeZone;
use ostrobar_pill::{
    Units, Waker, Words,
    parts::{aligned, button, column, line, small, text},
    web,
};
use ostrobar_protocol::{
    look::{Align, CardWidth, TextSize},
    message::{Kept, Location, Place},
    node::{Choice, Kind, Node},
    view::{Style, View},
};
use serde_json::Value as Json;
use std::{
    sync::mpsc::{Receiver, Sender, channel},
    thread,
};

/// What's typed is looked for from this many letters on, and no more than so many of them are sent.
const SHORTEST: usize = 2;
const LONGEST: usize = 100;
const MOST: usize = 8;

#[derive(Debug, Clone, PartialEq)]
struct Town {
    location: Location,
    /// "Västra Götaland, Sweden": which of those by that name.
    region: String,
    /// "SE".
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
    /// The bar has been asked, with this request.
    Asked(u64),
    /// It went well, but there's something to say about it.
    Done,
}

type Came = Result<Vec<Step>, Trouble>;

enum News {
    Towns(u64, Option<Vec<Town>>),
    Tried(Ask, Came),
    /// The contact, read from the keyring.
    Contact(String),
}

/// How it is in the entry it's for.
pub struct Current {
    pub location: Option<Location>,
    pub service: Service,
    pub model: String,
    pub contact: String,
}

pub struct Setup {
    /// Where it's shown.
    pub place: Place,
    current: Current,
    typed: String,
    search: Search,
    searches: u64,
    /// None: it stays where it is.
    town: Option<Town>,
    service: Service,
    /// A forecast for what's chosen; none while it's on its way.
    trial: Option<(Ask, Option<Came>)>,
    /// MET Norway's contact, as it was and as it's typed (None: not touched).
    contact: String,
    typed_contact: Option<String>,
    /// The bar has moved; the rest is still to be saved.
    moved: bool,
    /// Something was kept as text: there's no keyring.
    as_text: bool,
    saving: Saving,
    /// The key of a text about it.
    said: Option<&'static str>,
    news: (Sender<News>, Receiver<News>),
    waker: Waker,
}

/// What there is to do in the bar after something was done here.
#[derive(Debug, PartialEq)]
pub enum Then {
    Nothing,
    /// The bar is to be somewhere else.
    Move(Location),
    /// MET Norway's contact is to be kept.
    Contact(String),
    /// It's chosen: as [`Setup::chosen`] says.
    Keep,
    /// Back to the forecast.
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
            news: channel(),
            waker,
        };
        new.read_contact();
        new
    }

    /// Something was used. `language`: the places' names are asked for in it.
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
                self.service = Service::named(name).unwrap_or(self.service);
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
                    self.service = Service::of(&town.country);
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

    /// Shown in its field, once MET Norway is chosen.
    fn read_contact(&mut self) {
        if self.service == Service::MetNorway && self.contact.is_empty() && !self.current.contact.is_empty() {
            let said = self.current.contact.clone();
            self.ask(move || News::Contact(fetch::contact_of(&said).unwrap_or_default()));
        }
    }

    fn new_contact(&self) -> Option<&String> {
        let typed = self.typed_contact.as_ref().filter(|_| self.service == Service::MetNorway);
        typed.filter(|typed| **typed != self.contact)
    }

    /// A forecast has come for what's chosen, or only the contact is another.
    fn can_save(&self) -> bool {
        let same = self.town.is_none() && self.service == self.current.service;
        self.works().is_some() || same && self.new_contact().is_some()
    }

    /// What's still to be saved, one at a time.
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
        self.ask(move || {
            let answer = web::get(&address, &web::agent("weather"));
            let towns = answer.map_err(|why| eprintln!("the place search: {why}")).ok();
            News::Towns(number, towns.and_then(|answer| read(&answer)))
        });
    }

    /// Asks for a forecast for what's chosen, unless that's what there is already.
    fn try_out(&mut self, now: i64) {
        self.said = None;
        self.trial = None;
        if self.town.is_none() && self.service == self.current.service {
            return;
        }
        let Some(ask) = self.asks() else { return };
        self.trial = Some((ask.clone(), None));
        let contact = self.current.contact.clone();
        self.ask(move || {
            let came = fetch::fetch(&ask, &contact, now);
            News::Tried(ask, came)
        });
    }

    fn asks(&self) -> Option<Ask> {
        let place = self.town.as_ref().map(|town| &town.location).or(self.current.location.as_ref())?;
        // (a model is kept with its service)
        let model = if self.service == self.current.service { self.current.model.as_str() } else { "" };
        Some(Ask::new(self.service, model, place.lat, place.lon))
    }

    fn ask(&self, what: impl FnOnce() -> News + Send + 'static) {
        let (news, waker) = (self.news.0.clone(), self.waker.clone());
        thread::spawn(move || {
            // (nobody's there to take it: the card was closed)
            let _ = news.send(what());
            waker.wake();
        });
    }

    /// Takes what has come, if it's still what's wanted.
    pub fn take(&mut self) {
        while let Ok(news) = self.news.1.try_recv() {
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
    }

    /// The forecast that came for what's chosen.
    fn works(&self) -> Option<(&Ask, &Vec<Step>)> {
        match &self.trial {
            Some((ask, Some(Ok(steps)))) => Some((ask, steps)),
            _ => None,
        }
    }

    /// The service, and the forecast there is from it.
    pub fn chosen(&self) -> (Service, Option<(Ask, Vec<Step>)>) {
        (self.service, self.works().map(|(ask, steps)| (ask.clone(), steps.clone())))
    }

    /// The bar was asked to move.
    pub fn asked(&mut self, request: u64) {
        self.saving = Saving::Asked(request);
    }

    /// It's waited for: nothing else is asked for meanwhile, and it goes on if the card closes (the keyring's own
    /// window may close it).
    pub fn saves(&self) -> bool {
        matches!(self.saving, Saving::Asked(_))
    }

    /// The result of what was asked: the next thing, when it went well.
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

    /// There's still something to read in it, now that what was chosen is kept.
    pub fn has_more_to_say(&self) -> bool {
        self.saving == Saving::Done
    }

    pub fn view(&self, words: &Words, units: Units, now: i64) -> View {
        let t = |key: &str| words.t(key, &[]);
        let back = button(t("back"), "", "back").id("back");
        let mut rows = Vec::new();
        if self.saving == Saving::Not {
            rows.push(self.field(words));
            rows.extend(self.found(words));
            if let Some(town) = &self.town {
                let name = text(town.location.name.clone(), TextSize::Title, "text");
                let place = vec![name, small(town.region.clone(), "textDim")];
                let spoken = all(&[town.location.name.clone(), town.region.clone()]);
                rows.push(aligned(0.5, Align::Start, place).id("town").spoken(spoken));
            }
            if self.town.is_some() || self.current.location.is_some() {
                rows.push(self.services(words));
            }
            if self.service == Service::MetNorway {
                rows.push(self.contact_field(words));
            }
            rows.extend(self.tried(words, units, now));
        } else if self.saves() {
            rows.push(small(t("saving"), "text").id("saving"));
        }
        if let Some(said) = self.said {
            rows.push(small(t(said), "text").id("said"));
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

    fn field(&self, words: &Words) -> Node {
        let t = |key: &str| words.t(key, &[]);
        let field = Kind::TextField {
            label: t("place"),
            placeholder: t("a_town_or_place"),
            text: String::new(),
            action: "search".into(),
            edited: Some("typed".into()),
        };
        let look = button(String::new(), "search", "search").id("look").spoken(t("search_places"));
        line(1.0, vec![Node::from(field).id("search").grow(), look]).id("searching")
    }

    fn contact_field(&self, words: &Words) -> Node {
        let field = Kind::TextField {
            label: words.t("setting.contact", &[]),
            placeholder: words.t("optional", &[]),
            text: self.contact.clone(),
            action: "contact".into(),
            edited: Some("contact".into()),
        };
        let note = small(words.t("setting.contact.note", &[]), "textFaint");
        column(0.5, vec![Node::from(field).id("contact"), note])
    }

    fn found(&self, words: &Words) -> Vec<Node> {
        let said = |key: &str| vec![small(words.t(key, &[]), "textSoft").id("found")];
        match &self.search {
            Search::Not if self.town.is_some() => Vec::new(),
            Search::Not => said("what_you_type_is_sent"),
            Search::Runs => said("searching"),
            Search::Away => said("search_can_t_be_reached"),
            Search::Found(towns) if towns.is_empty() => said("nothing_by_that_name_another_spelling"),
            Search::Found(towns) => {
                let one = |(i, town): (usize, &Town)| {
                    let action = format!("town:{i}");
                    Node::from(Kind::Row {
                        label: town.location.name.clone(),
                        value: town.region.clone(),
                        icon: "mapMarker".into(),
                        color: None,
                        action: Some(action.clone()),
                    })
                    .id(action)
                };
                let towns = towns.iter().enumerate().map(one).collect();
                // (where they're from, as both want it said)
                vec![column(0.5, towns), small("Open-Meteo  ·  GeoNames", "textFaint")]
            }
        }
    }

    fn services(&self, words: &Words) -> Node {
        let t = |key: &str| words.t(key, &[]);
        let suggested = self.town.as_ref().map(|town| Service::of(&town.country));
        let option = |(service, name): &(Service, &str)| {
            let mut label = t(&format!("setting.provider.option.{name}"));
            if Some(*service) == suggested {
                let whole = *service == Service::OpenMeteo;
                let why = if whole { "suggested_it_covers_everywhere" } else { "made_for_that_country" };
                label = format!("{label} {}", t(why));
            }
            Choice { value: (*name).into(), label }
        };
        let name = self.service.name();
        let list = Kind::DropDown {
            label: t("setting.provider"),
            options: Service::ALL.iter().map(option).collect(),
            value: name.into(),
            action: "service".into(),
        };
        let list = Node::from(list).id("service");
        if self.service == Service::OpenMeteo {
            // (its note is about a setting that's in ⚙)
            return list;
        }
        let note = small(t(&format!("setting.provider.option.{name}.note")), "textFaint");
        column(0.5, vec![list, note])
    }

    /// How the forecast for it went.
    fn tried(&self, words: &Words, units: Units, now: i64) -> Option<Node> {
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
                (words.t("it_works_now", &[("now", all(&parts).into())]), "text")
            }
        };
        Some(small(said, color).id("tried"))
    }
}

/// Open-Meteo's place search: no account, and only the name that's typed is sent.
fn address(name: &str, language: &str) -> String {
    let language = language.split(['-', '_']).next().unwrap_or_default();
    format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={}&count={MOST}&language={}&format=json",
        web::escaped(name),
        web::escaped(language)
    )
}

/// Its answer, the likeliest first. None: it's something else.
fn read(answer: &str) -> Option<Vec<Town>> {
    let answer: Json = serde_json::from_str(answer).ok()?;
    let Some(results) = answer.get("results") else {
        // (none: it has only how long that took)
        return answer.get("generationtime_ms").map(|_| Vec::new());
    };
    let results = results.as_array()?;
    let one = |of: &Json| {
        let location = Location {
            name: said(of, "name"),
            lat: of["latitude"].as_f64()?,
            lon: of["longitude"].as_f64()?,
        };
        let called = |of: &Json| (said(of, "name"), region(of, &["admin1", "country"]));
        // (two by that name there: the district too)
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
    all(&parts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ostrobar_pill::{Bar, words};
    use ostrobar_protocol::{check, message::Surroundings};

    /// 2026-11-25 14:40 UTC.
    const NOW: i64 = 1_795_617_600_000;

    fn town(name: &str, country: &str) -> Town {
        let location = Location { name: name.into(), lat: 60.17, lon: 24.94 };
        Town { location, region: "Nyland, Finland".into(), country: country.into() }
    }

    fn setup() -> Setup {
        let location = Some(Location { name: "Stockholm".into(), lat: 59.33, lon: 18.07 });
        let current =
            Current { location, service: Service::Smhi, model: String::new(), contact: String::new() };
        let place = Place { instance: "weather".into(), screen: None };
        Setup::new(place, current, Bar::connect().waker().expect("a waker"))
    }

    /// With a town chosen (as a click on it does) and what came for it.
    fn tried(came: Option<Came>) -> Setup {
        let mut setup = setup();
        setup.town = Some(town("Helsingfors", "FI"));
        setup.service = Service::of("FI");
        setup.trial = setup.asks().map(|ask| (ask, came));
        setup
    }

    fn steps() -> Vec<Step> {
        Service::Smhi.read(include_str!("../samples/smhi.json")).unwrap_or_default()
    }

    /// Its ids, after a look that nothing's wrong with it, in two languages.
    fn shown(setup: &Setup) -> Vec<String> {
        fn ids(node: &Node, into: &mut Vec<String>) {
            into.extend(node.id.clone());
            node.children().iter().for_each(|child| ids(child, into));
        }
        let mut all = Vec::new();
        for language in ["en", "ja"] {
            let words = words(&Surroundings { language: language.into(), ..Surroundings::default() });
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
        let services = ["SE", "NO", "FI", "EE", "DE", "FR", ""].map(Service::of);
        use Service::{BrightSky, Fmi, MetNorway, OpenMeteo, Smhi};
        assert_eq!(services, [Smhi, MetNorway, Fmi, Fmi, BrightSky, OpenMeteo, OpenMeteo]);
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
        // another service, in the same place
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
        setup.service = Service::MetNorway;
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
        let _ = setup.news.0.send(News::Towns(1, Some(vec![town("Old", "SE")])));
        setup.take();
        assert_eq!(setup.search, Search::Runs);
        let _ = setup.news.0.send(News::Towns(2, Some(vec![town("New", "SE")])));
        setup.take();
        assert!(has(&setup, "town:0"));
    }
}
