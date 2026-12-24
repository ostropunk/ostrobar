//! A pill with a map from OpenStreetMap. It searches for places, finds routes, sends places to other pills
//! and shows places that they send.

mod chart;
mod locate;
mod mvt;
mod names;
mod services;
mod setup;
mod themed;
mod tiles;
mod view;

use chart::{Inks, Look, Pane, Point, Scene};
use names::Board;
use ostrobar_pill::setup::set_up;
use ostrobar_pill::{
    Bar, Clock, Geo, Hello, Program, RuntimeFolder, SentViews, Settings, SharedValues, Start, Texts, Work,
    gpx, is_on, list_setting, load_texts, notice, now, places, run, text_setting, web,
};
use ostrobar_protocol::{
    message::{FromPill, Location, Parcel, ParcelState, Place, Receiver, Surroundings, ToPill, Value},
    view::Part,
};
use serde_json::{Value as Json, json};
use services::{FoundPlace, Mode, Route, Step};
use std::{
    collections::{BTreeMap, HashMap},
    fs, io,
    process::ExitCode,
    thread,
};
use themed::Theme;
use tiles::{LAYERS, Layer, Paint, TILE, Tiles, Wish};
use view::{Frame, Scheme, Search, Shown};

const COMMANDS: [&str; 4] = ["open", "toggle", "place", "scheme"];
/// The ids of what other pills can send to the map or ask it.
const SHOW: &str = "atlas.show";
const ROUTE: &str = "atlas.route";
const SCHEME: &str = "atlas.scheme";
const GEO: &str = "geo";
const LEAVE_BY: &str = "leave-by";
/// The place that the map shows if the bar has no place set.
const SOMEWHERE: Point = (59.3293, 18.0686);
/// How long after the last typed letter the search starts, in milliseconds.
const TYPED: i64 = 350;
/// The shortest time between two drawings, in milliseconds.
const FRAME: i64 = 8;
/// The zoom of the small map, and of the large one if the settings have none.
const SMALL_ZOOM: f64 = 14.0;
/// The least zoom when the map goes to a place.
const PLACE_ZOOM: f64 = 15.0;
/// How much one step of the wheel changes the zoom.
const STEP: f64 = 0.5;

enum Came {
    Found(u64, Result<Vec<FoundPlace>, String>),
    Named(Point, Option<FoundPlace>),
    Routed(u64, Result<Route, String>),
    Located(u64, Result<Point, String>),
    /// The answer to another pill's question: a route for each way to travel.
    LeaveBy(u64, Vec<(Mode, Result<Route, String>)>),
}

/// A map on a card that is open.
struct Map {
    pane: Pane,
    frame: Frame,
    /// The map has changed since it was drawn.
    old: bool,
}

struct Pill {
    words: Texts,
    clock: Clock,
    surroundings: Surroundings,
    settings: Settings,
    instances: Vec<String>,
    /// The colour schemes that automations have set. A scheme from before is empty if there was none.
    held: SharedValues<String>,
    /// The bar's place, as the bar last reported it.
    bar_place: Option<Location>,
    /// Where geoclue found the computer. None until the user has asked for it.
    here: Option<FoundPlace>,
    note: String,
    /// The request number of what was last sent to another pill, and the receiver's name.
    last_sent: (u64, String),
    place: Option<FoundPlace>,
    from: Option<FoundPlace>,
    mode: Mode,
    route: Option<Result<Route, String>>,
    routing: bool,
    search: Search,
    /// When the typed text will be searched for, in milliseconds.
    due: Option<i64>,
    /// Enter was pressed before the search was answered.
    takes_first: bool,
    look: Option<Look>,
    layer: &'static Layer,
    scheme: Option<Scheme>,
    /// The card fills the screen.
    whole: bool,
    /// The id of what gets the keyboard focus when the card opens.
    focus: &'static str,
    rows: u16,
    tiles: Tiles,
    board: Board,
    maps: HashMap<(Place, bool), Map>,
    drawn: i64,
    shelf: RuntimeFolder,
    open: HashMap<Place, Part>,
    /// The pills that can receive a place, and those that can receive a route.
    takers: Vec<Receiver>,
    route_takers: Vec<Receiver>,
    /// The number of the newest question about who can receive a route.
    asked_routes: u64,
    work: Work<Came>,
    asked: u64,
    /// The number of the newest request of each kind. Answers to older requests are dropped.
    searching: u64,
    planning: u64,
    locating: u64,
    sent: SentViews,
}

fn main() -> ExitCode {
    set_up(&setup::SET_UP).unwrap_or_else(run::<Pill>)
}

impl Program for Pill {
    fn start(bar: &Bar, Start { instances, surroundings, folder, waker }: Start) -> io::Result<Self> {
        let held = SharedValues::<String>::read(folder.join("atlas-share.json"));
        let mut pill = Self {
            words: load_texts(&surroundings),
            clock: Clock::new(&surroundings, &Settings::default()),
            surroundings,
            settings: Settings::default(),
            instances: Vec::new(),
            // What an automation has set still holds after a restart.
            scheme: held.latest().and_then(|its| Scheme::named(its)),
            held,
            bar_place: None,
            here: None,
            note: String::new(),
            last_sent: (0, String::new()),
            place: None,
            from: None,
            mode: Mode::Car,
            route: None,
            routing: false,
            search: Search::default(),
            due: None,
            takes_first: false,
            look: None,
            layer: &LAYERS[0],
            whole: false,
            focus: "map",
            rows: 0,
            tiles: Tiles::new(waker.clone()),
            board: Board::default(),
            maps: HashMap::new(),
            drawn: 0,
            shelf: RuntimeFolder::new("atlas"),
            open: HashMap::new(),
            takers: Vec::new(),
            route_takers: Vec::new(),
            asked_routes: 0,
            work: Work::new(waker),
            asked: 0,
            searching: 0,
            planning: 0,
            locating: 0,
            sent: SentViews::default(),
        };
        pill.take_settings(instances);
        pill.greet(bar)?;
        thread::spawn(tiles::tidy);
        Ok(pill)
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => self.take_settings(instances),
            ToPill::Surroundings { surroundings } => {
                if surroundings.language != self.surroundings.language {
                    // The names on the tiles are in the old language.
                    self.tiles.clear();
                }
                self.words = load_texts(&surroundings);
                self.clock = Clock::new(&surroundings, &Settings::default());
                self.surroundings = surroundings;
                self.redraw();
                self.greet(bar)?;
            }
            ToPill::Location { location } => {
                self.bar_place = location;
                self.place = self.place.take().map(|place| self.known(place));
                self.redraw();
            }
            ToPill::Opened { place, part, rows } => {
                self.rows = rows;
                if part == Part::Full {
                    self.ask_for_takers(bar)?;
                }
                // The size of the new map may have arrived already, so that map stays. When the full card
                // opens, the small card's map is no longer needed.
                self.maps.retain(|(its, small), _| *its != place || *small == (part == Part::Peek));
                self.open.insert(place, part);
            }
            ToPill::Closed { place, .. } => {
                self.open.remove(&place);
                self.maps.retain(|(its, _), _| *its != place);
                if self.open.is_empty() {
                    self.tiles.clear();
                    self.board = Board::default();
                    thread::spawn(tiles::tidy);
                    self.shelf.clear();
                    self.focus = "map";
                    self.clear_search();
                }
            }
            ToPill::Action { place, action, value } => self.act(bar, &place, &action, value)?,
            ToPill::Key { action, .. } => match action.as_str() {
                "atlas.fullscreen" => self.turn_whole(bar)?,
                _ => {
                    self.focus = "search";
                    self.open_card(bar)?;
                }
            },
            ToPill::Call { request, command, args } => {
                let (ok, says) = self.called(bar, &command, args.first().map_or("", String::as_str))?;
                bar.reply(request, ok, says)?;
            }
            ToPill::Parcel { request, receiver, id, parcel, .. } => {
                let taken = self.receive(bar, &receiver, &id, &parcel)?;
                let info = taken.then(String::new);
                bar.send(&FromPill::Receipt { request, info, why: String::new() })?;
            }
            ToPill::Withdraw { id, .. } => {
                if let Some(before) = self.held.withdraw(&id) {
                    self.set_scheme(Scheme::named(&before));
                }
            }
            ToPill::ParcelState { request, id, .. } => {
                let state = if self.held.contains(&id) { ParcelState::Active } else { ParcelState::Unknown };
                bar.send(&FromPill::ParcelState { request, state })?;
            }
            ToPill::Question { request, question, data, .. } => {
                if question != LEAVE_BY || !self.leave_by(request, &data) {
                    bar.send(&FromPill::Answer { request, answer: Json::Null })?;
                }
            }
            ToPill::Targets { request, targets } if request == self.asked_routes => {
                self.route_takers = targets;
            }
            ToPill::Targets { targets, .. } => {
                self.takers = targets.into_iter().filter(|taker| taker.id != SHOW).collect();
            }
            ToPill::Sent { request, id: None, .. } if request == self.last_sent.0 => {
                self.tell_not_sent(&self.last_sent.1);
            }
            ToPill::Forget => self.forget(),
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        let came = self.tiles.take();
        if came && self.open.is_empty() {
            // These tiles were still on their way when the last card closed.
            self.tiles.clear();
        } else if came {
            self.redraw();
        }
        if self.due.is_some_and(|due| now() >= due) {
            self.due = None;
            self.find();
        }
        while let Some(came) = self.work.take_result() {
            match came {
                Came::Found(asked, found) if asked == self.searching => {
                    self.search.found = Some(found.map_err(|error| self.no_answer("the search", &error)));
                    self.take_first(bar)?;
                }
                // The answer is only used if the place is still the same.
                Came::Named(at, Some(spot)) if self.place.as_ref().is_some_and(|place| place.point == at) => {
                    self.place = Some(self.known(FoundPlace { point: at, ..spot }));
                }
                Came::Routed(asked, route) if asked == self.planning => {
                    self.routing = false;
                    self.take_route(match route {
                        Ok(route) if route.shape.is_empty() => Err(self.t("no_route_found")),
                        route => route.map_err(|error| self.no_answer("the route", &error)),
                    });
                }
                Came::Located(asked, place) if asked == self.locating => {
                    if place.is_ok() {
                        self.say(bar, "your_position_was_found")?;
                    }
                    self.note = match place {
                        Ok(at) => {
                            self.here = Some(FoundPlace {
                                point: at,
                                name: self.t("where_you_are"),
                                ..FoundPlace::default()
                            });
                            String::new()
                        }
                        Err(e) => {
                            eprintln!("where the computer is: {e}");
                            self.t("this_computer_can_t_tell_where_2")
                        }
                    };
                    self.look = Some(Look { at: self.you().point, zoom: self.first_zoom().max(PLACE_ZOOM) });
                    self.redraw();
                }
                Came::LeaveBy(request, ways) => {
                    bar.send(&FromPill::Answer { request, answer: leave(&ways) })?;
                }
                _ => {}
            }
        }
        self.draw()?;
        self.show(bar)
    }

    fn next_wake(&self) -> Option<i64> {
        let draws = self.maps.values().any(|map| map.old).then_some(self.drawn + FRAME);
        draws.into_iter().chain(self.due).min()
    }
}

/// Removes the pictures of the maps from the disk.
impl Drop for Pill {
    fn drop(&mut self) {
        self.shelf.clear();
    }
}

impl Pill {
    /// Tells the user that a receiver didn't accept what was sent to it.
    fn tell_not_sent(&self, receiver: &str) {
        let title = self.words.t("it_wasn_t_sent", &[("receiver", receiver.into())]);
        notice::show("dialog-warning", false, &title, "");
    }

    fn t(&self, key: &str) -> String {
        self.words.t(key, &[])
    }

    /// Has a screen reader say something that can't be read on the card.
    fn say(&self, bar: &Bar, key: &str) -> io::Result<()> {
        let say = |place: &Place| FromPill::Announce { place: place.clone(), text: self.t(key) };
        self.open.keys().try_for_each(|place| bar.send(&say(place)))
    }

    /// Writes why a service didn't answer to the log, and returns what the card says about it.
    fn no_answer(&self, asked_for: &str, error: &str) -> String {
        eprintln!("{asked_for}: {error}");
        self.t("no_answer")
    }

    fn number(&mut self) -> u64 {
        self.asked += 1;
        self.asked
    }

    fn take_settings(&mut self, instances: BTreeMap<String, Settings>) {
        self.instances = instances.keys().cloned().collect();
        self.settings = instances.into_values().next().unwrap_or_default();
        self.sent.clear();
        if !self.layers().iter().any(|layer| layer.id == self.layer.id) {
            self.layer = &LAYERS[0];
        }
        self.redraw();
    }

    fn greet(&self, bar: &Bar) -> io::Result<()> {
        let receiver = |id: &str, kind: &str, questions: &[&str], shows| Receiver {
            id: id.into(),
            types: vec![kind.into()],
            questions: questions.iter().map(ToString::to_string).collect(),
            label: self.t("map"),
            icon: "map".into(),
            shows,
        };
        let receivers = vec![
            receiver(SHOW, GEO, &[LEAVE_BY], true),
            receiver(ROUTE, gpx::MIME_TYPE, &[], true),
            receiver(SCHEME, "map-scheme", &[], false),
        ];
        bar.hello_with(Hello { commands: &COMMANDS, receivers, location: true, ..Hello::default() })
    }

    // ── settings ──

    fn setting(&self, key: &str) -> &str {
        text_setting(&self.settings, key)
    }

    /// Returns the layers that the user has chosen to have, in the order of `LAYERS`.
    fn layers(&self) -> Vec<&'static Layer> {
        let is_wanted = |layer: &&Layer| list_setting(&self.settings, "layers").any(|id| id == layer.id);
        LAYERS.iter().filter(is_wanted).collect()
    }

    fn scheme(&self) -> Scheme {
        self.scheme.or_else(|| Scheme::named(self.setting("scheme"))).unwrap_or(Scheme::Auto)
    }

    fn is_dark(&self) -> bool {
        match self.scheme() {
            Scheme::Light => false,
            Scheme::Dark => true,
            Scheme::Auto => !self.surroundings.light && is_on(&self.settings, "darken"),
        }
    }

    /// Whether the layer is the standard one and is drawn here in the theme's colours.
    fn is_themed(&self) -> bool {
        self.layer.id == "osm" && is_on(&self.settings, "themed")
    }

    fn paint(&self, scale: f64) -> Paint {
        if !self.is_themed() {
            return if self.is_dark() { Paint::Dark } else { Paint::AsItIs };
        }
        let theme = Theme::named(|name| self.color(name));
        let theme = match (self.scheme(), self.surroundings.light) {
            (Scheme::Light, false) => theme.turned(true),
            (Scheme::Dark, true) => theme.turned(false),
            _ => theme,
        };
        // The size that a tile has on the screen at a whole zoom, so that it is shown pixel for pixel.
        Paint::Themed(theme, (f64::from(TILE) * scale.clamp(1.0, 3.0)).round() as i32)
    }

    fn first_zoom(&self) -> f64 {
        let zoom = self.settings.get("zoom").and_then(Json::as_f64).unwrap_or(SMALL_ZOOM);
        zoom.clamp(chart::FARTHEST, chart::nearest(self.layer))
    }

    /// Returns where the user is, as far as that is known: where geoclue found the computer, or else the
    /// bar's place.
    fn you(&self) -> FoundPlace {
        let bar = || self.bar_place.as_ref().map(|its| (its.lat, its.lon, its.name.clone()));
        self.here.clone().unwrap_or_else(|| {
            let (lat, lon, name) = bar().unwrap_or((SOMEWHERE.0, SOMEWHERE.1, String::new()));
            FoundPlace { point: (lat, lon), name, ..FoundPlace::default() }
        })
    }

    // ── what happens ──

    fn act(&mut self, bar: &Bar, at: &Place, action: &str, value: Option<Value>) -> io::Result<()> {
        let typed = if let Some(Value::Text(text)) = value { text } else { String::new() };
        let (what, which) = action.split_once(':').unwrap_or((action, ""));
        match what {
            "map" | "look" => self.moved(at, what == "look", &typed),
            "search" => {
                self.type_in(&typed);
                // If this was typed in the small card, the bar opens the full card and the typing continues
                // there.
                self.focus = "search";
            }
            "first" => {
                self.takes_first = true;
                self.take_first(bar)?;
            }
            "found" => {
                let spot = match (&self.search.found, typed.parse::<usize>()) {
                    (Some(Ok(all)), Ok(i)) => all.get(i).cloned(),
                    _ => None,
                };
                if let Some(spot) = spot {
                    self.go_to(bar, spot)?;
                }
            }
            "reset" => {
                (self.place, self.from, self.look) = (None, None, None);
                self.drop_route();
                self.clear_search();
                self.locate();
                self.redraw();
            }
            "whole" => self.turn_whole(bar)?,
            "layer" => {
                if let Some(layer) = LAYERS.iter().find(|layer| layer.id == which) {
                    self.layer = layer;
                    self.redraw();
                }
            }
            "scheme" => self.set_scheme(Scheme::named(which)),
            "way" => {
                if let Some(mode) = Mode::named(which) {
                    self.plan(mode);
                }
            }
            "start" => {
                self.from = self.place.clone();
                self.drop_route();
            }
            "unstart" => {
                self.from = None;
                self.drop_route();
            }
            "home" => {
                if let Some(place) = self.place.clone().filter(|place| !self.is_bars(place.point)) {
                    let (lat, lon) = place.point;
                    let request = self.number();
                    bar.send(&FromPill::Move {
                        request,
                        location: Location { name: place.name, lat, lon, home: false },
                    })?;
                }
            }
            "send" => {
                if let Some(place) = &self.place {
                    let geo = Geo { lat: place.point.0, lon: place.point.1, name: place.name.clone() };
                    self.send_on(bar, which, GEO, geo.write(), place.name.clone())?;
                }
            }
            "send_route" => {
                if let (Some(place), Some(Ok(route))) = (&self.place, &self.route) {
                    let from = self.from.as_ref().map_or("", |from| &from.name);
                    let data = trip(route, self.mode, from, place);
                    self.send_on(bar, which, gpx::MIME_TYPE, data, place.name.clone())?;
                }
            }
            "credit" if which.starts_with("https://") => web::open_in_browser(which),
            _ => {}
        }
        Ok(())
    }

    fn send_on(&mut self, bar: &Bar, to: &str, kind: &str, data: String, label: String) -> io::Result<()> {
        let request = self.number();
        let mut receivers = self.takers.iter().chain(&self.route_takers);
        let receiver = receivers.find(|receiver| receiver.id == to);
        self.last_sent = (request, receiver.map(|receiver| receiver.label.clone()).unwrap_or_default());
        let parcel = Parcel { kind: kind.into(), data, label, key: None };
        bar.send(&FromPill::Send { request, to: to.into(), parcel })
    }

    fn called(&mut self, bar: &Bar, command: &str, with: &str) -> io::Result<(bool, String)> {
        match command {
            "open" => {
                let shown = self.show_place(bar, with, "")?;
                return Ok((
                    shown,
                    if shown { String::new() } else { format!("\"{with}\" is no geo: address") },
                ));
            }
            "place" => {
                let says =
                    |place: &FoundPlace| format!("{}\t{} {}", place.name, place.point.0, place.point.1);
                return Ok((true, self.place.as_ref().map(says).unwrap_or_default()));
            }
            "scheme" if with.is_empty() || Scheme::named(with).is_some() => {
                self.set_scheme(Scheme::named(with));
                return Ok((true, self.scheme().id().into()));
            }
            "scheme" => return Ok((false, format!("\"{with}\": auto, light or dark"))),
            _ => match self.open.iter().find(|(_, part)| **part == Part::Full) {
                Some((place, _)) => bar.close(place)?,
                None => self.open_card(bar)?,
            },
        }
        Ok((true, String::new()))
    }

    fn receive(&mut self, bar: &Bar, receiver: &str, id: &str, parcel: &Parcel) -> io::Result<bool> {
        match receiver {
            SHOW => self.show_place(bar, &parcel.data, &parcel.label),
            ROUTE => self.show_trip(bar, &parcel.data, &parcel.label),
            _ => {
                let Some(scheme) = Scheme::named(&parcel.data) else { return Ok(false) };
                let now = self.scheme.map_or("", Scheme::id).to_owned();
                self.held.set(id.into(), now, scheme.id().into());
                self.set_scheme(Some(scheme));
                Ok(true)
            }
        }
    }

    /// Sets the colour scheme. None means the one in the settings.
    fn set_scheme(&mut self, scheme: Option<Scheme>) {
        self.scheme = scheme;
        self.redraw();
    }

    // ── the search ──

    fn type_in(&mut self, text: &str) {
        self.takes_first = false;
        self.searching = self.number();
        self.search.text = text.into();
        self.search.found = self.search.found.take().filter(|_| self.search.is_on());
        self.due = self.search.is_on().then(|| now() + TYPED);
    }

    /// Empties the search field.
    fn clear_search(&mut self) {
        self.type_in("");
        self.search.round += 1;
    }

    fn find(&mut self) {
        let asked = self.number();
        self.searching = asked;
        let near = self.look.map_or_else(|| self.you().point, |look| look.at);
        let (what, language) = (self.search.text.clone(), self.surroundings.language.clone());
        self.work.start(move || Came::Found(asked, services::search(&what, near, &language)));
    }

    /// Goes to the first place that was found, if Enter was pressed. It is called again when the answer
    /// arrives.
    fn take_first(&mut self, bar: &Bar) -> io::Result<()> {
        let waits = self.due.is_some() || !self.takes_first;
        let Some(Ok(all)) = self.search.found.as_ref().filter(|_| !waits) else { return Ok(()) };
        self.takes_first = false;
        match all.first().cloned() {
            Some(first) => self.go_to(bar, first),
            None => Ok(()),
        }
    }

    // ── places ──

    fn choose(&mut self, spot: FoundPlace) {
        self.drop_route();
        self.look = None;
        self.place = Some(self.known(spot));
        self.redraw();
    }

    /// Gives the place its name from the bar if it is the user's home, whatever name it was found under.
    fn known(&self, spot: FoundPlace) -> FoundPlace {
        match &self.bar_place {
            Some(its) if self.is_home(spot.point) => {
                FoundPlace { point: spot.point, name: its.name.clone(), ..FoundPlace::default() }
            }
            _ => spot,
        }
    }

    /// Shows a place that was found, and puts the keyboard focus on its name.
    fn go_to(&mut self, bar: &Bar, spot: FoundPlace) -> io::Result<()> {
        let zoom = self.look.map_or(self.first_zoom(), |look| look.zoom).max(PLACE_ZOOM);
        let at = spot.point;
        self.choose(spot);
        self.look = Some(Look { at, zoom });
        self.clear_search();
        self.focus = "place";
        self.open_card(bar)
    }

    /// Looks up the name of what is at a point.
    fn name_it(&self, at: Point) {
        let language = self.surroundings.language.clone();
        self.work.start(move || {
            let spot = services::whats_at(at, &language);
            Came::Named(at, spot.map_err(|e| eprintln!("what's there: {e}")).ok().flatten())
        });
    }

    /// Shows a place that came from another pill or from a command. Returns false if the text isn't a place.
    fn show_place(&mut self, bar: &Bar, text: &str, label: &str) -> io::Result<bool> {
        let Some(geo) = Geo::read(text) else { return Ok(false) };
        let at = (geo.lat, geo.lon);
        let name = [geo.name.as_str(), label].into_iter().find(|name| !name.is_empty()).map(str::to_owned);
        if name.is_none() {
            self.name_it(at);
        }
        let name = name.unwrap_or_else(|| self.t("shared_place"));
        self.choose(FoundPlace { point: at, name, ..FoundPlace::default() });
        self.shown(bar)?;
        Ok(true)
    }

    fn show_trip(&mut self, bar: &Bar, text: &str, label: &str) -> io::Result<bool> {
        let Some((name, legs)) = gpx::read(text) else { return Ok(false) };
        let Some((at, to)) = legs.last().and_then(|last| Some((*last.shape.last()?, last.to.clone()))) else {
            return Ok(false);
        };
        let name = [to, name, label.to_owned()].into_iter().find(|name| !name.is_empty());
        let name = name.unwrap_or_else(|| self.t("shared_place"));
        self.choose(FoundPlace { point: at, name, ..FoundPlace::default() });
        let start = legs.iter().find_map(|leg| leg.start);
        let end = legs.iter().rev().find_map(|leg| leg.end);
        let shape = legs.iter().flat_map(|leg| leg.shape.iter().copied()).collect();
        // Another way to travel than public transport only counts if it is used all the way.
        let mode = Mode::named(&legs[0].kind).filter(|_| legs.iter().all(|leg| leg.kind == legs[0].kind));
        let steps = legs.into_iter().map(|leg| match leg.kind.as_str() {
            "walk" => Step::Walk(leg.to, leg.start),
            _ => Step::Ride {
                line: leg.line,
                headsign: String::new(),
                from: leg.from,
                to: leg.to,
                at: leg.start,
            },
        });
        let duration = start.zip(end).map_or(0, |(start, end)| (end - start).max(0) / 1000);
        let route = Route { duration, shape, steps: steps.collect(), start, ..Route::default() };
        (self.from, self.mode) = (None, mode.unwrap_or(Mode::Transit));
        self.take_route(Ok(route));
        self.shown(bar)?;
        Ok(true)
    }

    /// Opens the card for something that another pill or a command wants to show.
    fn shown(&mut self, bar: &Bar) -> io::Result<()> {
        self.clear_search();
        (self.whole, self.focus) = (false, "place");
        self.open_card(bar)
    }

    fn is_home(&self, at: Point) -> bool {
        self.bar_place.as_ref().is_some_and(|its| its.home) && self.is_bars(at)
    }

    fn is_bars(&self, at: Point) -> bool {
        self.bar_place.as_ref().is_some_and(|its| places::is_same((its.lat, its.lon), at))
    }

    fn locate(&mut self) {
        self.here = None;
        self.locating = self.number();
        if self.setting("locate") == "home" {
            self.note.clear();
            return;
        }
        self.note = self.t("finding_where_you_are");
        let asked = self.locating;
        self.work.start(move || Came::Located(asked, locate::find()));
    }

    fn forget(&mut self) {
        (self.place, self.from, self.here, self.look) = (None, None, None, None);
        self.note.clear();
        self.drop_route();
        self.clear_search();
        self.tiles.clear();
        thread::spawn(tiles::forget);
        self.redraw();
    }

    // ── routes ──

    fn plan(&mut self, mode: Mode) {
        self.drop_route();
        let Some(to) = self.place.as_ref().map(|place| place.point) else { return };
        let from = self.from.as_ref().map_or_else(|| self.you().point, |from| from.point);
        let language = self.surroundings.language.clone();
        (self.mode, self.routing) = (mode, true);
        let asked = self.planning;
        self.work.start(move || Came::Routed(asked, services::route(from, to, mode, &language, None)));
    }

    fn take_route(&mut self, route: Result<Route, String>) {
        if route.is_ok() {
            self.look = None;
        }
        self.route = Some(route);
        self.redraw();
    }

    /// Removes the route. If one is being looked for, its answer will be dropped.
    fn drop_route(&mut self) {
        self.planning = self.number();
        (self.route, self.routing) = (None, false);
        self.redraw();
    }

    /// Finds out when to leave to arrive somewhere in time, for each way to travel. Returns false if the
    /// question can't be answered with a map.
    fn leave_by(&self, request: u64, data: &Json) -> bool {
        let place = |key: &str| data[key].as_str().and_then(Geo::read).map(|geo| (geo.lat, geo.lon));
        let modes: Vec<_> = data["modes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|id| Mode::named(id.as_str()?))
            .collect();
        let by = data["arrive"].as_i64().filter(|at| *at > now());
        let (Some(to), Some(by)) = (place("to"), by) else { return false };
        if modes.is_empty() {
            return false;
        }
        let from = place("from").unwrap_or_else(|| self.you().point);
        let language = self.surroundings.language.clone();
        self.work.start(move || {
            let one = |mode| (mode, services::route(from, to, mode, &language, Some(by)));
            Came::LeaveBy(request, modes.into_iter().map(one).collect())
        });
        true
    }

    // ── the map ──

    fn redraw(&mut self) {
        self.maps.values_mut().for_each(|map| map.old = true);
    }

    /// Returns what a map shows. That is where the user left it, or else the route, the place, or where the
    /// user is. The small map ignores where the user left the large one.
    fn look(&self, pane: &Pane, small: bool) -> Look {
        if let Some(look) = self.look.filter(|_| !small) {
            return look;
        }
        let route = self.route.as_ref().and_then(|route| route.as_ref().ok());
        let around = route.and_then(|route| Look::around(&route.shape, pane, chart::nearest(self.layer)));
        around.unwrap_or_else(|| {
            let at = self.place.as_ref().map_or_else(|| self.you().point, |place| place.point);
            Look { at, zoom: if small { SMALL_ZOOM } else { self.first_zoom() } }
        })
    }

    /// Handles what the bar reports about a map: its size, or what the user does with it.
    fn moved(&mut self, at: &Place, small: bool, what: &str) {
        let mut parts = what.split(' ');
        let what = parts.next().unwrap_or_default();
        let key = (at.clone(), small);
        let name = what == "key";
        let key_name = if name { parts.next().unwrap_or_default() } else { "" };
        let mut numbers = parts.map(|part| part.parse::<f64>().ok().filter(|n| n.is_finite()));
        let mut number = || numbers.next().flatten().unwrap_or_default();
        if what == "size" {
            let (width, height, scale) = (number(), number(), number());
            if width >= 1.0 && height >= 1.0 && scale > 0.0 {
                let frame = self.maps.remove(&key).map(|map| map.frame).unwrap_or_default();
                self.maps.insert(key, Map { pane: Pane { width, height, scale }, frame, old: true });
            }
            return;
        }
        let Some(pane) = self.maps.get(&key).map(|map| map.pane).filter(|_| !small) else { return };
        let (look, nearest) = (self.look(&pane, false), chart::nearest(self.layer));
        let middle = (pane.width / 2.0, pane.height / 2.0);
        let closer = |by: f64| look.zoomed(&pane, (look.zoom + by).round(), nearest, middle);
        let quarter = (pane.width / 4.0, pane.height / 4.0);
        let look = match (what, key_name) {
            ("drag", _) => look.moved(&pane, -number(), -number()),
            ("zoom", _) => look.zoomed(&pane, look.zoom + number() * STEP, nearest, (number(), number())),
            ("press", _) => {
                let there = look.at(&pane, (number(), number()));
                self.choose(FoundPlace { point: there, name: self.t("here"), ..FoundPlace::default() });
                self.name_it(there);
                look
            }
            (_, "left") => look.moved(&pane, -quarter.0, 0.0),
            (_, "right") => look.moved(&pane, quarter.0, 0.0),
            (_, "up") => look.moved(&pane, 0.0, -quarter.1),
            (_, "down") => look.moved(&pane, 0.0, quarter.1),
            (_, "pageup" | "plus" | "equal") => closer(1.0),
            (_, "pagedown" | "minus") => closer(-1.0),
            (_, "home") => {
                let at = self.place.as_ref().map_or_else(|| self.you().point, |place| place.point);
                Look { at, ..look }
            }
            _ => return,
        };
        self.look = Some(look);
        self.redraw();
    }

    /// Returns one of the theme's colours.
    fn color(&self, name: &str) -> Option<[u8; 3]> {
        self.surroundings.colors.get(name).and_then(|hex| chart::rgb(hex))
    }

    fn inks(&self) -> Inks {
        let one = |name: &str| self.color(name).map(themed::ink);
        let grey = (0.5, 0.5, 0.5);
        Inks {
            ground: one("bgRaised").unwrap_or(grey),
            edge: one("bg").unwrap_or(grey),
            route: one("accent").unwrap_or(grey),
            here: one("blue").or_else(|| one("highlight")).unwrap_or(grey),
            place: one("error").unwrap_or(grey),
        }
    }

    /// Draws the maps that have changed since they were last drawn.
    fn draw(&mut self) -> io::Result<()> {
        if now() < self.drawn + FRAME || !self.maps.values().any(|map| map.old) {
            return Ok(());
        }
        let route = self.route.as_ref().and_then(|route| route.as_ref().ok());
        let mut scene = Scene {
            layer: self.layer,
            paint: Paint::AsItIs,
            place: self.place.as_ref().map(|place| place.point),
            here: self.here.as_ref().map(|here| here.point),
            route: route.map_or(&[], |route| &route.shape),
            inks: self.inks(),
        };
        let old = self.maps.iter().filter(|(_, map)| map.old).map(|(key, map)| (key.clone(), map.pane));
        for (key, pane) in old.collect::<Vec<_>>() {
            let look = self.look(&pane, key.1);
            scene.paint = self.paint(pane.scale);
            let drawn = chart::draw(&look, &pane, &scene, &mut self.tiles, &mut self.board);
            let (pixels, missing) = match drawn {
                Ok(drawn) => drawn,
                Err(e) => {
                    // The old picture stays until the map changes again.
                    eprintln!("the map can't be drawn: {e}");
                    self.maps.entry(key).and_modify(|map| map.old = false);
                    continue;
                }
            };
            let wish =
                Wish { osm: text_setting(&self.settings, "tiles"), language: &self.surroundings.language };
            self.tiles.want(&missing, wish);
            self.drawn = now();
            let name = if key.1 { "small" } else { "map" };
            let path = self.shelf.save(name, |path| {
                // The picture is written to another file first, so that the bar never reads half a picture.
                let new = path.with_extension("new");
                fs::write(&new, &pixels)?;
                fs::rename(&new, path)
            })?;
            if let Some(map) = self.maps.get_mut(&key) {
                let size = (pane.width as u32, pane.height as u32);
                let number = map.frame.number + 1;
                map.frame = Frame { path: path.to_string_lossy().into(), size, number };
                map.old = false;
            }
        }
        Ok(())
    }

    // ── the cards ──

    fn turn_whole(&mut self, bar: &Bar) -> io::Result<()> {
        self.whole = !self.whole;
        self.focus = "map";
        self.open_card(bar)
    }

    fn ask_for_takers(&mut self, bar: &Bar) -> io::Result<()> {
        let request = self.number();
        bar.send(&FromPill::Targets { request, kind: GEO.into() })?;
        self.asked_routes = self.number();
        bar.send(&FromPill::Targets { request: self.asked_routes, kind: gpx::MIME_TYPE.into() })
    }

    /// Opens the full card. The view says where the keyboard focus goes.
    fn open_card(&mut self, bar: &Bar) -> io::Result<()> {
        self.show(bar)?;
        let first = || self.instances.first().cloned().map(Place::of);
        let place = self.open.keys().next().cloned().or_else(first).filter(|_| !self.surroundings.service);
        match place {
            Some(place) => bar.open(place, Part::Full),
            None => Ok(()),
        }
    }

    fn show(&mut self, bar: &Bar) -> io::Result<()> {
        if self.surroundings.service {
            return Ok(());
        }
        let (layers, you) = (self.layers(), self.you());
        let frame = |small: bool| {
            let its = self.maps.iter().find(|((_, its), _)| *its == small);
            its.map(|(_, map)| (map.frame.clone(), map.pane))
                .unwrap_or_else(|| (Frame::default(), Pane { width: 1.0, height: 1.0, scale: 1.0 }))
        };
        let ((small, small_pane), (large, pane)) = (frame(true), frame(false));
        let mut shown = Shown {
            words: &self.words,
            clock: &self.clock,
            search: &self.search,
            place: self.place.as_ref(),
            from: self.from.as_ref(),
            you: &you,
            is_yours: self.place.as_ref().is_some_and(|place| self.is_bars(place.point)),
            is_home: self.place.as_ref().is_some_and(|place| self.is_home(place.point)),
            can_move: self.bar_place.is_some(),
            takers: &self.takers,
            route_takers: &self.route_takers,
            mode: self.mode,
            route: self.route.as_ref(),
            routing: self.routing,
            note: &self.note,
            layers: &layers,
            layer: self.layer,
            is_themed: self.is_themed(),
            scheme: self.scheme(),
            whole: self.whole,
            rows: self.rows,
            zoom: self.look(&pane, false).zoom,
            focus: self.focus,
        };
        let card = shown.card(&large);
        let tab = shown.tab();
        shown.zoom = self.look(&small_pane, true).zoom;
        let views = [(Part::Tab, tab), (Part::Peek, shown.peek(&small)), (Part::Full, card)];
        // While the map is moved only its picture changes, so the rest of the card isn't sent again.
        for (part, view) in &views {
            if let Some(map) = ["map", "look"].into_iter().find_map(|id| view.root.find(id)) {
                self.sent.update(bar, *part, map)?;
            }
        }
        for instance in &self.instances {
            self.sent.show(bar, &Place::of(instance.clone()), views.clone())?;
        }
        Ok(())
    }
}

/// Makes the answer to the question "leave-by": the ways to get there, with the one that leaves last first.
/// The answer is null if no service could say, and empty if there is no way to be there in time.
fn leave(ways: &[(Mode, Result<Route, String>)]) -> Json {
    if ways.iter().all(|(_, way)| way.is_err()) {
        return Json::Null;
    }
    let mut all: Vec<_> = ways
        .iter()
        .filter_map(|(mode, way)| {
            let way = way.as_ref().ok().filter(|way| !way.shape.is_empty())?;
            Some((way.start?, mode.id(), way.duration))
        })
        .collect();
    all.sort_by_key(|(start, ..)| std::cmp::Reverse(*start));
    let one = |(leave, mode, duration)| json!({ "mode": mode, "leave": leave, "arrive": leave + duration * 1000, "label": "" });
    all.into_iter().map(one).collect()
}

/// Writes a route for other pills, as one leg that ends at the place itself. A long route has so many points
/// that some are left out, because the bar doesn't take a message of any length.
fn trip(route: &Route, mode: Mode, from: &str, to: &FoundPlace) -> String {
    const MOST: usize = 1000;
    let mut shape = gpx::limit_points(route.shape.iter().copied(), MOST);
    shape.push(to.point);
    let end = route.start.map(|start| start + route.duration * 1000);
    let leg =
        gpx::Leg { line: "", kind: mode.id(), from, to: &to.name, start: route.start, end, shape: &shape };
    gpx::write(&to.name, &[leg])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_route_is_sent_with_fewer_points() {
        let shape = (0..25_000).map(|i| (59.0 + f64::from(i) / 1e5, 18.0)).collect();
        let to = FoundPlace { point: (60.0, 18.5), name: "Castle".into(), ..FoundPlace::default() };
        let route = Route { shape, start: Some(60_000), duration: 60, ..Route::default() };
        let (name, legs) = gpx::read(&trip(&route, Mode::Bike, "Home", &to)).expect("a trip");
        let leg = &legs[0];
        assert_eq!((name.as_str(), leg.kind.as_str(), leg.from.as_str()), ("Castle", "bike", "Home"));
        assert_eq!((leg.shape[0], leg.shape.last()), ((59.0, 18.0), Some(&(60.0, 18.5))));
        assert_eq!((leg.shape.len(), leg.end), (1001, Some(120_000)));
    }

    #[test]
    fn the_last_to_leave_comes_first() {
        let way = |start| {
            Ok(Route { start: Some(start), duration: 60, shape: vec![SOMEWHERE], ..Route::default() })
        };
        let all = [(Mode::Walk, way(1)), (Mode::Car, way(5)), (Mode::Bike, Err("away".into()))];
        let answer = leave(&all);
        assert_eq!((&answer[0]["mode"], &answer[1]["mode"]), (&json!("car"), &json!("walk")));
        assert_eq!(leave(&[(Mode::Car, Err("away".into()))]), Json::Null);
        assert_eq!(leave(&[(Mode::Car, Ok(Route::default()))]), json!([]));
    }
}
