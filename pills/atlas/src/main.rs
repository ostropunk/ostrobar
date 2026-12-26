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

use chart::{MapColors, Pane, Point, Scene, Viewpoint};
use names::NamePlacement;
use ostrobar_pill::setup::run_setup_if_asked;
use ostrobar_pill::{
    Bar, DateTimeFormat, GeoUri, Hello, Program, SentViews, Settings, Start, TemporaryFolder,
    TemporaryValues, Texts, Work, gpx, is_not_turned_off, list_setting, load_texts, notification, now,
    places, run, text_setting, web,
};
use ostrobar_protocol::{
    message::{ElementValue, FromPill, Location, Parcel, ParcelState, Place, Receiver, Surroundings, ToPill},
    view::Part,
};
use serde_json::{Value as Json, json};
use services::{FoundPlace, Route, RouteStep, TravelMode};
use std::{
    collections::{BTreeMap, HashMap},
    fs, io,
    process::ExitCode,
    thread,
};
use themed::Theme;
use tiles::{LAYERS, Layer, TILE_SIDE, TileSettings, TileStyle, Tiles};
use view::{ColorScheme, MapPicture, SearchState, ViewData};

const COMMANDS: [&str; 4] = ["open", "toggle", "chosenPlace", "scheme"];
/// The ids of what other pills can send to the map or ask it.
const PLACE_RECEIVER: &str = "atlas.show";
const ROUTE_RECEIVER: &str = "atlas.route";
const SCHEME_RECEIVER: &str = "atlas.scheme";
const GEO_TYPE: &str = "geo";
const LEAVE_BY_QUESTION: &str = "leave-by";
/// The place that the map shows if the bar has no place set.
const DEFAULT_POINT: Point = (59.3293, 18.0686);
/// How long after the last typed letter the search starts, in milliseconds.
const SEARCH_DELAY_MS: i64 = 350;
/// The shortest time between two drawings, in milliseconds.
const MIN_DRAW_INTERVAL_MS: i64 = 8;
/// The zoom of the small map, and of the large one if the settings have none.
const DEFAULT_ZOOM: f64 = 14.0;
/// The least zoom when the map goes to a place.
const MIN_PLACE_ZOOM: f64 = 15.0;
/// How much one step of the wheel changes the zoom.
const WHEEL_ZOOM_STEP: f64 = 0.5;

enum WorkResult {
    PlacesFound(u64, Result<Vec<FoundPlace>, String>),
    PlaceNamed(Point, Option<FoundPlace>),
    RouteFound(u64, Result<Route, String>),
    ComputerLocated(u64, Result<Point, String>),
    /// The answer to another pill's question: a route for each way to travel.
    LeaveByRoutes(u64, Vec<(TravelMode, Result<Route, String>)>),
}

/// A map on a card that is open.
struct OpenMap {
    pane: Pane,
    picture: MapPicture,
    /// The map has changed since it was drawn.
    needs_drawing: bool,
}

struct Pill {
    texts: Texts,
    date_time_format: DateTimeFormat,
    surroundings: Surroundings,
    settings: Settings,
    instances: Vec<String>,
    /// The colour schemes that automations have set. A scheme from before is empty if there was none.
    temporary_schemes: TemporaryValues<String>,
    /// The bar's place, as the bar last reported it.
    bar_location: Option<Location>,
    /// Where geoclue found the computer. None until the user has asked for it.
    computer_place: Option<FoundPlace>,
    location_note: String,
    /// The request number of what was last sent to another pill, and the receiver's name.
    last_sent: (u64, String),
    chosen_place: Option<FoundPlace>,
    route_start: Option<FoundPlace>,
    travel_mode: TravelMode,
    route: Option<Result<Route, String>>,
    is_finding_route: bool,
    search: SearchState,
    /// When the typed text will be searched for, in milliseconds.
    search_at: Option<i64>,
    /// Enter was pressed before the search was answered.
    is_first_result_wanted: bool,
    user_viewpoint: Option<Viewpoint>,
    layer: &'static Layer,
    chosen_scheme: Option<ColorScheme>,
    /// The card fills the screen.
    is_full_screen: bool,
    /// The id of what gets the keyboard focus when the card opens.
    focus_id: &'static str,
    screen_rows: u16,
    tiles: Tiles,
    name_placement: NamePlacement,
    open_maps: HashMap<(Place, bool), OpenMap>,
    last_drawn_at: i64,
    runtime_folder: TemporaryFolder,
    open_places: HashMap<Place, Part>,
    /// The pills that can receive a place, and those that can receive a route.
    place_receivers: Vec<Receiver>,
    route_receivers: Vec<Receiver>,
    /// The number of the newest question about who can receive a route.
    route_receivers_request: u64,
    work: Work<WorkResult>,
    last_request: u64,
    /// The number of the newest request of each kind. Answers to older requests are dropped.
    search_request: u64,
    route_request: u64,
    locate_request: u64,
    sent_views: SentViews,
}

fn main() -> ExitCode {
    run_setup_if_asked(&setup::SETUP_STEPS).unwrap_or_else(run::<Pill>)
}

impl Program for Pill {
    fn start(
        bar: &Bar,
        Start { instances, surroundings, state_folder: folder, waker }: Start,
    ) -> io::Result<Self> {
        let shared_schemes = TemporaryValues::<String>::read(folder.join("atlas-share.json"));
        let mut pill = Self {
            texts: load_texts(&surroundings),
            date_time_format: DateTimeFormat::new(&surroundings, &Settings::default()),
            surroundings,
            settings: Settings::default(),
            instances: Vec::new(),
            // What an automation has set still holds after a restart.
            chosen_scheme: shared_schemes.latest().and_then(|scheme| ColorScheme::from_id(scheme)),
            temporary_schemes: shared_schemes,
            bar_location: None,
            computer_place: None,
            location_note: String::new(),
            last_sent: (0, String::new()),
            chosen_place: None,
            route_start: None,
            travel_mode: TravelMode::Car,
            route: None,
            is_finding_route: false,
            search: SearchState::default(),
            search_at: None,
            is_first_result_wanted: false,
            user_viewpoint: None,
            layer: &LAYERS[0],
            is_full_screen: false,
            focus_id: "map",
            screen_rows: 0,
            tiles: Tiles::new(waker.clone()),
            name_placement: NamePlacement::default(),
            open_maps: HashMap::new(),
            last_drawn_at: 0,
            runtime_folder: runtime_folder(),
            open_places: HashMap::new(),
            place_receivers: Vec::new(),
            route_receivers: Vec::new(),
            route_receivers_request: 0,
            work: Work::new(waker),
            last_request: 0,
            search_request: 0,
            route_request: 0,
            locate_request: 0,
            sent_views: SentViews::default(),
        };
        pill.apply_settings(instances);
        pill.send_hello(bar)?;
        thread::spawn(tiles::remove_oldest_files);
        Ok(pill)
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => self.apply_settings(instances),
            ToPill::Surroundings { surroundings } => {
                if surroundings.language != self.surroundings.language {
                    // The names on the tiles are in the old language.
                    self.tiles.clear();
                }
                self.texts = load_texts(&surroundings);
                self.date_time_format = DateTimeFormat::new(&surroundings, &Settings::default());
                self.surroundings = surroundings;
                self.request_redraw();
                self.send_hello(bar)?;
            }
            ToPill::Location { location } => {
                self.bar_location = location;
                self.chosen_place = self.chosen_place.take().map(|place| self.with_home_name(place));
                self.request_redraw();
            }
            ToPill::Opened { place, part, rows } => {
                self.screen_rows = rows;
                if part == Part::Full {
                    self.ask_for_receivers(bar)?;
                }
                // The size of the new map may have arrived already, so that map stays. When the full card
                // opens, the small card's map is no longer needed.
                self.open_maps.retain(|(open_place, is_small), _| {
                    *open_place != place || *is_small == (part == Part::Peek)
                });
                self.open_places.insert(place, part);
            }
            ToPill::Closed { place, .. } => {
                self.open_places.remove(&place);
                self.open_maps.retain(|(open_place, _), _| *open_place != place);
                if self.open_places.is_empty() {
                    self.tiles.clear();
                    self.name_placement = NamePlacement::default();
                    thread::spawn(tiles::remove_oldest_files);
                    self.runtime_folder.clear();
                    self.focus_id = "map";
                    self.clear_search();
                }
            }
            ToPill::Action { place, action, value } => self.handle_action(bar, &place, &action, value)?,
            ToPill::Key { action, .. } => match action.as_str() {
                "atlas.fullscreen" => self.toggle_full_screen(bar)?,
                _ => {
                    self.focus_id = "search";
                    self.open_card(bar)?;
                }
            },
            ToPill::Call { request, command, args } => {
                let (is_ok, answer) =
                    self.run_command(bar, &command, args.first().map_or("", String::as_str))?;
                bar.reply(request, is_ok, answer)?;
            }
            ToPill::Parcel { request, receiver, id, parcel, .. } => {
                let is_accepted = self.receive(bar, &receiver, &id, &parcel)?;
                let info = is_accepted.then(String::new);
                bar.send(&FromPill::Receipt { request, info, reason: String::new() })?;
            }
            ToPill::Withdraw { id, .. } => {
                if let Some(previous_scheme) = self.temporary_schemes.withdraw(&id) {
                    self.set_scheme(ColorScheme::from_id(&previous_scheme));
                }
            }
            ToPill::ParcelState { request, id, .. } => {
                let state = if self.temporary_schemes.contains(&id) {
                    ParcelState::Active
                } else {
                    ParcelState::Unknown
                };
                bar.send(&FromPill::ParcelState { request, state })?;
            }
            ToPill::Question { request, question, data, .. } => {
                if question != LEAVE_BY_QUESTION || !self.find_leave_by_routes(request, &data) {
                    bar.send(&FromPill::Answer { request, answer: Json::Null })?;
                }
            }
            ToPill::Receivers { request, receivers } if request == self.route_receivers_request => {
                self.route_receivers = receivers;
            }
            ToPill::Receivers { receivers, .. } => {
                self.place_receivers =
                    receivers.into_iter().filter(|receiver| receiver.id != PLACE_RECEIVER).collect();
            }
            ToPill::Sent { request, id: None, .. } if request == self.last_sent.0 => {
                self.notify_not_sent(&self.last_sent.1);
            }
            ToPill::ForgetUser => self.forget_everything(),
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        if self.tiles.take_due_retries() {
            self.request_redraw();
        }
        let has_new_tiles = self.tiles.take_results();
        if has_new_tiles && self.open_places.is_empty() {
            // These tiles were still on their way when the last card closed.
            self.tiles.clear();
        } else if has_new_tiles {
            self.request_redraw();
        }
        if self.search_at.is_some_and(|search_at| now() >= search_at) {
            self.search_at = None;
            self.start_search();
        }
        while let Some(result) = self.work.take_result() {
            self.handle_result(bar, result)?;
        }
        self.draw_maps()?;
        self.send_views(bar)
    }

    fn next_wake(&self) -> Option<i64> {
        let next_drawing = self
            .open_maps
            .values()
            .any(|map| map.needs_drawing)
            .then_some(self.last_drawn_at + MIN_DRAW_INTERVAL_MS);
        let next_retry = self.tiles.next_retry_at().filter(|_| !self.open_maps.is_empty());
        [next_drawing, next_retry, self.search_at].into_iter().flatten().min()
    }
}

/// Returns the folder for the pictures of the maps. Each test has one of its own, because the folder is emptied at the
/// start, and the user's own map may be open.
fn runtime_folder() -> TemporaryFolder {
    if cfg!(test) {
        TemporaryFolder::for_test(&format!("atlas-{}-{:?}", std::process::id(), thread::current().id()))
    } else {
        TemporaryFolder::new("atlas")
    }
}

/// Removes the pictures of the maps from the disk.
impl Drop for Pill {
    fn drop(&mut self) {
        self.runtime_folder.clear();
    }
}

impl Pill {
    /// Tells the user that a receiver didn't accept what was sent to it.
    fn notify_not_sent(&self, receiver: &str) {
        let title = self.texts.t("it_wasn_t_sent", &[("receiver", receiver.into())]);
        notification::show("dialog-warning", false, &title, "");
    }

    fn t(&self, key: &str) -> String {
        self.texts.t(key, &[])
    }

    /// Has a screen reader say something that can't be read on the card.
    fn announce(&self, bar: &Bar, key: &str) -> io::Result<()> {
        let announcement = |place: &Place| FromPill::Announce { place: place.clone(), text: self.t(key) };
        self.open_places.keys().try_for_each(|place| bar.send(&announcement(place)))
    }

    /// Writes why a service didn't answer to the log, and returns what the card says about it.
    fn report_no_answer(&self, asked_for: &str, error: &str) -> String {
        eprintln!("{asked_for}: {error}");
        self.t("no_answer")
    }

    fn next_request(&mut self) -> u64 {
        self.last_request += 1;
        self.last_request
    }

    fn apply_settings(&mut self, instances: BTreeMap<String, Settings>) {
        self.instances = instances.keys().cloned().collect();
        let old_server = self.setting("tileServer").to_owned();
        self.settings = instances.into_values().next().unwrap_or_default();
        if self.setting("tileServer") != old_server {
            self.tiles.clear();
        }
        self.sent_views.forget_all();
        if !self.layers().iter().any(|layer| layer.id == self.layer.id) {
            self.layer = &LAYERS[0];
        }
        self.request_redraw();
    }

    fn send_hello(&self, bar: &Bar) -> io::Result<()> {
        let receiver = |id: &str, kind: &str, questions: &[&str], shows| Receiver {
            id: id.into(),
            types: vec![kind.into()],
            questions: questions.iter().map(ToString::to_string).collect(),
            label: self.t("map"),
            icon: "map".into(),
            shows,
        };
        let receivers = vec![
            receiver(PLACE_RECEIVER, GEO_TYPE, &[LEAVE_BY_QUESTION], true),
            receiver(ROUTE_RECEIVER, gpx::MIME_TYPE, &[], true),
            receiver(SCHEME_RECEIVER, "map-scheme", &[], false),
        ];
        bar.send_hello_with(Hello {
            commands: &COMMANDS,
            receivers,
            needs_location: true,
            ..Hello::default()
        })
    }

    // ── settings ──

    fn setting(&self, key: &str) -> &str {
        text_setting(&self.settings, key)
    }

    /// Returns the layers that the user has chosen to have, in the order of `LAYERS`.
    fn layers(&self) -> Vec<&'static Layer> {
        let is_wanted =
            |layer: &&Layer| list_setting(&self.settings, "layerChoices").any(|id| id == layer.id);
        LAYERS.iter().filter(is_wanted).collect()
    }

    fn scheme(&self) -> ColorScheme {
        self.chosen_scheme
            .or_else(|| ColorScheme::from_id(self.setting("scheme")))
            .unwrap_or(ColorScheme::Auto)
    }

    fn is_dark(&self) -> bool {
        match self.scheme() {
            ColorScheme::Light => false,
            ColorScheme::Dark => true,
            ColorScheme::Auto => !self.surroundings.light && is_not_turned_off(&self.settings, "darken"),
        }
    }

    /// Whether the layer is the standard one and is drawn here in the theme's colours.
    fn is_themed(&self) -> bool {
        self.layer.id == "osm" && is_not_turned_off(&self.settings, "themed")
    }

    fn tile_style(&self, scale: f64) -> TileStyle {
        if !self.is_themed() {
            return if self.is_dark() { TileStyle::Dark } else { TileStyle::Original };
        }
        let theme = Theme::from_colors(|name| self.color(name));
        let theme = match (self.scheme(), self.surroundings.light) {
            (ColorScheme::Light, false) => theme.with_brightness(true),
            (ColorScheme::Dark, true) => theme.with_brightness(false),
            _ => theme,
        };
        // The size that a tile has on the screen at a whole zoom, so that it is shown pixel for pixel.
        TileStyle::Themed(theme, (f64::from(TILE_SIDE) * scale.clamp(1.0, 3.0)).round() as i32)
    }

    fn starting_zoom(&self) -> f64 {
        let zoom = self.settings.get("zoom").and_then(Json::as_f64).unwrap_or(DEFAULT_ZOOM);
        zoom.clamp(chart::MIN_ZOOM, chart::max_zoom(self.layer))
    }

    /// Returns where the user is, as far as that is known: where geoclue found the computer, or else the
    /// bar's place.
    fn user_place(&self) -> FoundPlace {
        let bar_place =
            || self.bar_location.as_ref().map(|location| (location.lat, location.lon, location.name.clone()));
        self.computer_place.clone().unwrap_or_else(|| {
            let (lat, lon, name) = bar_place().unwrap_or((DEFAULT_POINT.0, DEFAULT_POINT.1, String::new()));
            FoundPlace { point: (lat, lon), name, ..FoundPlace::default() }
        })
    }

    // ── what happens ──

    fn handle_result(&mut self, bar: &Bar, result: WorkResult) -> io::Result<()> {
        match result {
            WorkResult::PlacesFound(request, found) if request == self.search_request => {
                self.search.results =
                    Some(found.map_err(|error| self.report_no_answer("the search", &error)));
                self.go_to_first_result_if_wanted(bar)?;
            }
            // The answer is only used if the place is still the same.
            WorkResult::PlaceNamed(point, Some(found_place))
                if self.chosen_place.as_ref().is_some_and(|place| place.point == point) =>
            {
                self.chosen_place = Some(self.with_home_name(FoundPlace { point, ..found_place }));
            }
            WorkResult::RouteFound(request, route) if request == self.route_request => {
                self.is_finding_route = false;
                self.set_route(match route {
                    Ok(route) if route.shape.is_empty() => Err(self.t("no_route_found")),
                    route => route.map_err(|error| self.report_no_answer("the route", &error)),
                });
            }
            WorkResult::ComputerLocated(request, point) if request == self.locate_request => {
                if point.is_ok() {
                    self.announce(bar, "your_position_was_found")?;
                }
                self.location_note = match point {
                    Ok(point) => {
                        self.computer_place = Some(FoundPlace {
                            point,
                            name: self.t("where_you_are"),
                            ..FoundPlace::default()
                        });
                        String::new()
                    }
                    Err(e) => {
                        eprintln!("where the computer is: {e}");
                        self.t("position_not_found")
                    }
                };
                // The user may have chosen a place or moved the map meanwhile, and then it stays there.
                if self.chosen_place.is_none() && self.user_viewpoint.is_none() {
                    self.user_viewpoint = Some(Viewpoint {
                        center: self.user_place().point,
                        zoom: self.starting_zoom().max(MIN_PLACE_ZOOM),
                    });
                }
                self.request_redraw();
            }
            WorkResult::LeaveByRoutes(request, routes) => {
                bar.send(&FromPill::Answer { request, answer: leave_by_answer(&routes) })?;
            }
            _ => {}
        }
        Ok(())
    }

    fn handle_action(
        &mut self,
        bar: &Bar,
        card: &Place,
        action: &str,
        value: Option<ElementValue>,
    ) -> io::Result<()> {
        let typed = if let Some(ElementValue::Text(text)) = value { text } else { String::new() };
        let (name, argument) = action.split_once(':').unwrap_or((action, ""));
        match name {
            "map" | "look" => self.handle_map_event(card, name == "look", &typed),
            "search" => {
                self.set_search_text(&typed);
                // If this was typed in the small card, the bar opens the full card and the typing continues
                // there.
                self.focus_id = "search";
            }
            "first" => {
                self.is_first_result_wanted = true;
                self.go_to_first_result_if_wanted(bar)?;
            }
            "found" => {
                let place = match (&self.search.results, typed.parse::<usize>()) {
                    (Some(Ok(places)), Ok(i)) => places.get(i).cloned(),
                    _ => None,
                };
                if let Some(place) = place {
                    self.go_to_place(bar, place)?;
                }
            }
            "reset" => {
                (self.chosen_place, self.route_start, self.user_viewpoint) = (None, None, None);
                self.clear_route();
                self.clear_search();
                self.locate_computer();
                self.request_redraw();
            }
            "whole" => self.toggle_full_screen(bar)?,
            "layer" => {
                if let Some(layer) = LAYERS.iter().find(|layer| layer.id == argument) {
                    self.layer = layer;
                    self.request_redraw();
                }
            }
            "scheme" => self.set_scheme(ColorScheme::from_id(argument)),
            "way" => {
                if let Some(mode) = TravelMode::from_id(argument) {
                    self.find_route(mode);
                }
            }
            "start" => {
                self.route_start = self.chosen_place.clone();
                self.clear_route();
            }
            "unstart" => {
                self.route_start = None;
                self.clear_route();
            }
            "home" => {
                if let Some(place) =
                    self.chosen_place.clone().filter(|place| !self.is_bar_location(place.point))
                {
                    let (lat, lon) = place.point;
                    let request = self.next_request();
                    bar.send(&FromPill::SetBarLocation {
                        request,
                        location: Location { name: place.name, lat, lon, home: false },
                    })?;
                }
            }
            "send" => {
                if let Some(place) = &self.chosen_place {
                    let geo = GeoUri { lat: place.point.0, lon: place.point.1, name: place.name.clone() };
                    self.send_to_receiver(bar, argument, GEO_TYPE, geo.to_uri(), place.name.clone())?;
                }
            }
            "send_route" => {
                if let (Some(place), Some(Ok(route))) = (&self.chosen_place, &self.route) {
                    let start_name = self.route_start.as_ref().map_or("", |start| &start.name);
                    let data = route_to_gpx(route, self.travel_mode, start_name, place);
                    self.send_to_receiver(bar, argument, gpx::MIME_TYPE, data, place.name.clone())?;
                }
            }
            "credit" if argument.starts_with("https://") => web::open_in_browser(argument),
            _ => {}
        }
        Ok(())
    }

    fn send_to_receiver(
        &mut self,
        bar: &Bar,
        receiver_id: &str,
        kind: &str,
        data: String,
        label: String,
    ) -> io::Result<()> {
        let request = self.next_request();
        let mut receivers = self.place_receivers.iter().chain(&self.route_receivers);
        let receiver = receivers.find(|receiver| receiver.id == receiver_id);
        self.last_sent = (request, receiver.map(|receiver| receiver.label.clone()).unwrap_or_default());
        let parcel = Parcel { kind: kind.into(), data, label, key: None };
        bar.send(&FromPill::Send { request, to: receiver_id.into(), parcel })
    }

    fn run_command(&mut self, bar: &Bar, command: &str, argument: &str) -> io::Result<(bool, String)> {
        match command {
            "open" => {
                let is_shown = self.show_place(bar, argument, "")?;
                return Ok((
                    is_shown,
                    if is_shown { String::new() } else { format!("\"{argument}\" is no geo: address") },
                ));
            }
            "chosenPlace" => {
                let place_text =
                    |place: &FoundPlace| format!("{}\t{} {}", place.name, place.point.0, place.point.1);
                return Ok((true, self.chosen_place.as_ref().map(place_text).unwrap_or_default()));
            }
            "scheme" if argument.is_empty() || ColorScheme::from_id(argument).is_some() => {
                self.set_scheme(ColorScheme::from_id(argument));
                return Ok((true, self.scheme().id().into()));
            }
            "scheme" => return Ok((false, format!("\"{argument}\": auto, light or dark"))),
            _ => match self.open_places.iter().find(|(_, part)| **part == Part::Full) {
                Some((place, _)) => bar.close_card(place)?,
                None => self.open_card(bar)?,
            },
        }
        Ok((true, String::new()))
    }

    fn receive(&mut self, bar: &Bar, receiver: &str, id: &str, parcel: &Parcel) -> io::Result<bool> {
        match receiver {
            PLACE_RECEIVER => self.show_place(bar, &parcel.data, &parcel.label),
            ROUTE_RECEIVER => self.show_trip(bar, &parcel.data, &parcel.label),
            _ => {
                let Some(scheme) = ColorScheme::from_id(&parcel.data) else { return Ok(false) };
                let current_scheme = self.chosen_scheme.map_or("", ColorScheme::id).to_owned();
                self.temporary_schemes.set(id.into(), current_scheme, scheme.id().into());
                self.set_scheme(Some(scheme));
                Ok(true)
            }
        }
    }

    /// Sets the colour scheme. None means the one in the settings.
    fn set_scheme(&mut self, scheme: Option<ColorScheme>) {
        self.chosen_scheme = scheme;
        self.request_redraw();
    }

    // ── the search ──

    fn set_search_text(&mut self, text: &str) {
        self.is_first_result_wanted = false;
        self.search_request = self.next_request();
        self.search.set_text(text);
        self.search_at = self.search.is_long_enough().then(|| now() + SEARCH_DELAY_MS);
    }

    /// Empties the search field.
    fn clear_search(&mut self) {
        self.set_search_text("");
        self.search.field_number += 1;
    }

    fn start_search(&mut self) {
        let request = self.next_request();
        self.search_request = request;
        let near = self.user_viewpoint.map_or_else(|| self.user_place().point, |viewpoint| viewpoint.center);
        let (text, language) = (self.search.text.clone(), self.surroundings.language.clone());
        self.work
            .start(move || WorkResult::PlacesFound(request, services::search_places(&text, near, &language)));
    }

    /// Goes to the first place that was found, if Enter was pressed. It is called again when the answer
    /// arrives.
    fn go_to_first_result_if_wanted(&mut self, bar: &Bar) -> io::Result<()> {
        let is_waiting = self.search_at.is_some() || !self.is_first_result_wanted;
        let Some(Ok(places)) = self.search.results.as_ref().filter(|_| !is_waiting) else { return Ok(()) };
        self.is_first_result_wanted = false;
        match places.first().cloned() {
            Some(first) => self.go_to_place(bar, first),
            None => Ok(()),
        }
    }

    // ── places ──

    fn choose_place(&mut self, place: FoundPlace) {
        self.clear_route();
        self.user_viewpoint = None;
        self.chosen_place = Some(self.with_home_name(place));
        self.request_redraw();
    }

    /// Gives the place its name from the bar if it is the user's home, whatever name it was found under.
    fn with_home_name(&self, place: FoundPlace) -> FoundPlace {
        match &self.bar_location {
            Some(location) if self.is_home(place.point) => {
                FoundPlace { point: place.point, name: location.name.clone(), ..FoundPlace::default() }
            }
            _ => place,
        }
    }

    /// Shows a place that was found, and puts the keyboard focus on its name.
    fn go_to_place(&mut self, bar: &Bar, place: FoundPlace) -> io::Result<()> {
        let zoom =
            self.user_viewpoint.map_or(self.starting_zoom(), |viewpoint| viewpoint.zoom).max(MIN_PLACE_ZOOM);
        let point = place.point;
        self.choose_place(place);
        self.user_viewpoint = Some(Viewpoint { center: point, zoom });
        self.clear_search();
        self.focus_id = "place";
        self.open_card(bar)
    }

    /// Looks up the name of what is at a point.
    fn look_up_name(&self, point: Point) {
        let language = self.surroundings.language.clone();
        self.work.start(move || {
            let found_place = services::find_place_at(point, &language);
            WorkResult::PlaceNamed(
                point,
                found_place.map_err(|e| eprintln!("what's there: {e}")).ok().flatten(),
            )
        });
    }

    /// Shows a place that came from another pill or from a command. Returns false if the text isn't a place.
    fn show_place(&mut self, bar: &Bar, text: &str, label: &str) -> io::Result<bool> {
        let Some(geo) = GeoUri::parse(text) else { return Ok(false) };
        let point = (geo.lat, geo.lon);
        let name = [geo.name.as_str(), label].into_iter().find(|name| !name.is_empty()).map(str::to_owned);
        if name.is_none() {
            self.look_up_name(point);
        }
        let name = name.unwrap_or_else(|| self.t("shared_place"));
        self.choose_place(FoundPlace { point, name, ..FoundPlace::default() });
        self.open_card_at_place(bar)?;
        Ok(true)
    }

    fn show_trip(&mut self, bar: &Bar, text: &str, label: &str) -> io::Result<bool> {
        let Some((name, legs)) = gpx::read_trip(text) else { return Ok(false) };
        let Some((point, destination)) =
            legs.last().and_then(|last| Some((*last.points.last()?, last.to.clone())))
        else {
            return Ok(false);
        };
        let name = [destination, name, label.to_owned()].into_iter().find(|name| !name.is_empty());
        let name = name.unwrap_or_else(|| self.t("shared_place"));
        self.choose_place(FoundPlace { point, name, ..FoundPlace::default() });
        let start = legs.iter().find_map(|leg| leg.start);
        let end = legs.iter().rev().find_map(|leg| leg.end);
        let shape = legs.iter().flat_map(|leg| leg.points.iter().copied()).collect();
        // Another way to travel than public transport only counts if it is used all the way.
        let mode =
            TravelMode::from_id(&legs[0].kind).filter(|_| legs.iter().all(|leg| leg.kind == legs[0].kind));
        let steps = legs.into_iter().map(|leg| match leg.kind.as_str() {
            "walk" => RouteStep::Walk(leg.to, leg.start),
            _ => RouteStep::Ride {
                line: leg.line,
                headsign: String::new(),
                from: leg.from,
                to: leg.to,
                starts_at: leg.start,
            },
        });
        let duration = start.zip(end).map_or(0, |(start, end)| (end - start).max(0) / 1000);
        let route = Route {
            duration_seconds: duration,
            shape,
            steps: steps.collect(),
            starts_at: start,
            ..Route::default()
        };
        (self.route_start, self.travel_mode) = (None, mode.unwrap_or(TravelMode::Transit));
        self.set_route(Ok(route));
        self.open_card_at_place(bar)?;
        Ok(true)
    }

    /// Opens the card for something that another pill or a command wants to show.
    fn open_card_at_place(&mut self, bar: &Bar) -> io::Result<()> {
        self.clear_search();
        (self.is_full_screen, self.focus_id) = (false, "place");
        self.open_card(bar)
    }

    fn is_home(&self, point: Point) -> bool {
        self.bar_location.as_ref().is_some_and(|location| location.home) && self.is_bar_location(point)
    }

    fn is_bar_location(&self, point: Point) -> bool {
        self.bar_location
            .as_ref()
            .is_some_and(|location| places::is_same_place((location.lat, location.lon), point))
    }

    fn locate_computer(&mut self) {
        self.computer_place = None;
        self.locate_request = self.next_request();
        if self.setting("locate") == "bar" {
            self.location_note.clear();
            return;
        }
        self.location_note = self.t("finding_where_you_are");
        let request = self.locate_request;
        self.work.start(move || WorkResult::ComputerLocated(request, locate::find_computer()));
    }

    fn forget_everything(&mut self) {
        (self.chosen_place, self.route_start, self.computer_place, self.user_viewpoint) =
            (None, None, None, None);
        // If the computer is being looked for, the answer is no longer wanted.
        self.locate_request = self.next_request();
        self.location_note.clear();
        self.clear_route();
        self.clear_search();
        self.tiles.clear();
        thread::spawn(tiles::remove_all_files);
        self.request_redraw();
    }

    // ── routes ──

    fn find_route(&mut self, mode: TravelMode) {
        self.clear_route();
        let Some(destination) = self.chosen_place.as_ref().map(|place| place.point) else { return };
        let start = self.route_start.as_ref().map_or_else(|| self.user_place().point, |start| start.point);
        let language = self.surroundings.language.clone();
        (self.travel_mode, self.is_finding_route) = (mode, true);
        let request = self.route_request;
        self.work.start(move || {
            WorkResult::RouteFound(request, services::find_route(start, destination, mode, &language, None))
        });
    }

    fn set_route(&mut self, route: Result<Route, String>) {
        if route.is_ok() {
            self.user_viewpoint = None;
        }
        self.route = Some(route);
        self.request_redraw();
    }

    /// Removes the route. If one is being looked for, its answer will be dropped.
    fn clear_route(&mut self) {
        self.route_request = self.next_request();
        (self.route, self.is_finding_route) = (None, false);
        self.request_redraw();
    }

    /// Finds out when to leave to arrive somewhere in time, for each way to travel. Returns false if the
    /// question can't be answered with a map.
    fn find_leave_by_routes(&self, request: u64, data: &Json) -> bool {
        let place = |key: &str| data[key].as_str().and_then(GeoUri::parse).map(|geo| (geo.lat, geo.lon));
        let modes: Vec<_> = data["modes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|id| TravelMode::from_id(id.as_str()?))
            .collect();
        let arrive_by = data["arrive"].as_i64().filter(|time| *time > now());
        let (Some(destination), Some(arrive_by)) = (place("to"), arrive_by) else { return false };
        if modes.is_empty() {
            return false;
        }
        let start = place("from").unwrap_or_else(|| self.user_place().point);
        let language = self.surroundings.language.clone();
        self.work.start(move || {
            let route_for =
                |mode| (mode, services::find_route(start, destination, mode, &language, Some(arrive_by)));
            WorkResult::LeaveByRoutes(request, modes.into_iter().map(route_for).collect())
        });
        true
    }

    // ── the map ──

    fn request_redraw(&mut self) {
        self.open_maps.values_mut().for_each(|map| map.needs_drawing = true);
    }

    /// Returns what a map shows. That is where the user left it, or else the route, the place, or where the
    /// user is. The small map ignores where the user left the large one.
    fn viewpoint(&self, pane: &Pane, is_small: bool) -> Viewpoint {
        if let Some(viewpoint) = self.user_viewpoint.filter(|_| !is_small) {
            return viewpoint;
        }
        let route = self.route.as_ref().and_then(|route| route.as_ref().ok());
        let route_viewpoint =
            route.and_then(|route| Viewpoint::showing_route(&route.shape, pane, chart::max_zoom(self.layer)));
        route_viewpoint.unwrap_or_else(|| {
            let center =
                self.chosen_place.as_ref().map_or_else(|| self.user_place().point, |place| place.point);
            Viewpoint { center, zoom: if is_small { DEFAULT_ZOOM } else { self.starting_zoom() } }
        })
    }

    /// Handles what the bar reports about a map: its size, or what the user does with it.
    fn handle_map_event(&mut self, card: &Place, is_small: bool, event: &str) {
        let mut parts = event.split(' ');
        let kind = parts.next().unwrap_or_default();
        let map_key = (card.clone(), is_small);
        let is_key = kind == "key";
        let key_name = if is_key { parts.next().unwrap_or_default() } else { "" };
        let mut numbers = parts.map(|part| part.parse::<f64>().ok().filter(|n| n.is_finite()));
        let mut next_number = || numbers.next().flatten().unwrap_or_default();
        if kind == "size" {
            let (width, height, scale) = (next_number(), next_number(), next_number());
            if width >= 1.0 && height >= 1.0 && scale > 0.0 {
                let picture = self.open_maps.remove(&map_key).map(|map| map.picture).unwrap_or_default();
                self.open_maps.insert(
                    map_key,
                    OpenMap { pane: Pane { width, height, scale }, picture, needs_drawing: true },
                );
            }
            return;
        }
        let Some(pane) = self.open_maps.get(&map_key).map(|map| map.pane).filter(|_| !is_small) else {
            return;
        };
        let (viewpoint, max_zoom) = (self.viewpoint(&pane, false), chart::max_zoom(self.layer));
        let middle = (pane.width / 2.0, pane.height / 2.0);
        let zoomed_by =
            |change: f64| viewpoint.zoomed(&pane, (viewpoint.zoom + change).round(), max_zoom, middle);
        let quarter = (pane.width / 4.0, pane.height / 4.0);
        let new_viewpoint = match (kind, key_name) {
            ("drag", _) => viewpoint.moved_by(&pane, -next_number(), -next_number()),
            ("zoom", _) => viewpoint.zoomed(
                &pane,
                viewpoint.zoom + next_number() * WHEEL_ZOOM_STEP,
                max_zoom,
                (next_number(), next_number()),
            ),
            ("press", _) => {
                let point = viewpoint.point_at(&pane, (next_number(), next_number()));
                self.choose_place(FoundPlace { point, name: self.t("here"), ..FoundPlace::default() });
                self.look_up_name(point);
                viewpoint
            }
            (_, "left") => viewpoint.moved_by(&pane, -quarter.0, 0.0),
            (_, "right") => viewpoint.moved_by(&pane, quarter.0, 0.0),
            (_, "up") => viewpoint.moved_by(&pane, 0.0, -quarter.1),
            (_, "down") => viewpoint.moved_by(&pane, 0.0, quarter.1),
            (_, "pageup" | "plus" | "equal") => zoomed_by(1.0),
            (_, "pagedown" | "minus") => zoomed_by(-1.0),
            (_, "home") => {
                let center =
                    self.chosen_place.as_ref().map_or_else(|| self.user_place().point, |place| place.point);
                Viewpoint { center, ..viewpoint }
            }
            _ => return,
        };
        self.user_viewpoint = Some(new_viewpoint);
        self.request_redraw();
    }

    /// Returns one of the theme's colours.
    fn color(&self, name: &str) -> Option<[u8; 3]> {
        self.surroundings.colors.get(name).and_then(|hex| chart::read_rgb(hex))
    }

    fn map_colors(&self) -> MapColors {
        let theme_color = |name: &str| self.color(name).map(themed::to_map_color);
        let grey = (0.5, 0.5, 0.5);
        MapColors {
            ground: theme_color("bgRaised").unwrap_or(grey),
            edge: theme_color("bg").unwrap_or(grey),
            route: theme_color("accent").unwrap_or(grey),
            computer: theme_color("blue").or_else(|| theme_color("highlight")).unwrap_or(grey),
            place: theme_color("error").unwrap_or(grey),
        }
    }

    /// Draws the maps that have changed since they were last drawn.
    fn draw_maps(&mut self) -> io::Result<()> {
        if now() < self.last_drawn_at + MIN_DRAW_INTERVAL_MS
            || !self.open_maps.values().any(|map| map.needs_drawing)
        {
            return Ok(());
        }
        let route = self.route.as_ref().and_then(|route| route.as_ref().ok());
        let mut scene = Scene {
            layer: self.layer,
            style: TileStyle::Original,
            place_point: self.chosen_place.as_ref().map(|place| place.point),
            computer_point: self.computer_place.as_ref().map(|place| place.point),
            route: route.map_or(&[], |route| &route.shape),
            colors: self.map_colors(),
        };
        let maps_to_draw = self
            .open_maps
            .iter()
            .filter(|(_, map)| map.needs_drawing)
            .map(|(key, map)| (key.clone(), map.pane));
        for (map_key, pane) in maps_to_draw.collect::<Vec<_>>() {
            let viewpoint = self.viewpoint(&pane, map_key.1);
            scene.style = self.tile_style(pane.scale);
            let result = chart::draw(&viewpoint, &pane, &scene, &mut self.tiles, &mut self.name_placement);
            let (pixels, missing) = match result {
                Ok(drawn) => drawn,
                Err(e) => {
                    // The old picture stays until the map changes again.
                    eprintln!("the map can't be drawn: {e}");
                    self.open_maps.entry(map_key).and_modify(|map| map.needs_drawing = false);
                    continue;
                }
            };
            let tile_settings = TileSettings {
                osm_server: text_setting(&self.settings, "tileServer"),
                language: &self.surroundings.language,
            };
            self.tiles.request(&missing, tile_settings);
            self.last_drawn_at = now();
            let file_name = if map_key.1 { "small" } else { "map" };
            let path = self.runtime_folder.save(file_name, |path| {
                // The picture is written to another file first, so that the bar never reads half a picture.
                let new_file = path.with_extension("new");
                fs::write(&new_file, &pixels)?;
                fs::rename(&new_file, path)
            })?;
            if let Some(map) = self.open_maps.get_mut(&map_key) {
                let size = (pane.width as u32, pane.height as u32);
                let version = map.picture.version + 1;
                map.picture = MapPicture { path: path.to_string_lossy().into(), size, version };
                map.needs_drawing = false;
            }
        }
        Ok(())
    }

    // ── the cards ──

    fn toggle_full_screen(&mut self, bar: &Bar) -> io::Result<()> {
        self.is_full_screen = !self.is_full_screen;
        self.focus_id = "map";
        self.open_card(bar)
    }

    fn ask_for_receivers(&mut self, bar: &Bar) -> io::Result<()> {
        let request = self.next_request();
        bar.send(&FromPill::Receivers { request, kind: GEO_TYPE.into() })?;
        self.route_receivers_request = self.next_request();
        bar.send(&FromPill::Receivers { request: self.route_receivers_request, kind: gpx::MIME_TYPE.into() })
    }

    /// Opens the full card. The view says where the keyboard focus goes.
    fn open_card(&mut self, bar: &Bar) -> io::Result<()> {
        self.send_views(bar)?;
        let first_instance = || self.instances.first().cloned().map(Place::for_instance);
        let place = self
            .open_places
            .keys()
            .next()
            .cloned()
            .or_else(first_instance)
            .filter(|_| !self.surroundings.runs_in_background);
        match place {
            Some(place) => bar.open_card(place, Part::Full),
            None => Ok(()),
        }
    }

    fn send_views(&mut self, bar: &Bar) -> io::Result<()> {
        if self.surroundings.runs_in_background {
            return Ok(());
        }
        let (layers, user_place) = (self.layers(), self.user_place());
        let picture_and_pane = |is_small: bool| {
            let open_map = self.open_maps.iter().find(|((_, is_small_map), _)| *is_small_map == is_small);
            open_map
                .map(|(_, map)| (map.picture.clone(), map.pane))
                .unwrap_or_else(|| (MapPicture::default(), Pane { width: 1.0, height: 1.0, scale: 1.0 }))
        };
        let ((small_picture, small_pane), (large_picture, large_pane)) =
            (picture_and_pane(true), picture_and_pane(false));
        let mut view_data = ViewData {
            texts: &self.texts,
            date_time_format: &self.date_time_format,
            search: &self.search,
            chosen_place: self.chosen_place.as_ref(),
            route_start: self.route_start.as_ref(),
            user_place: &user_place,
            is_bar_location: self
                .chosen_place
                .as_ref()
                .is_some_and(|place| self.is_bar_location(place.point)),
            is_home: self.chosen_place.as_ref().is_some_and(|place| self.is_home(place.point)),
            can_move_bar: self.bar_location.is_some(),
            place_receivers: &self.place_receivers,
            route_receivers: &self.route_receivers,
            travel_mode: self.travel_mode,
            route: self.route.as_ref(),
            is_finding_route: self.is_finding_route,
            location_note: &self.location_note,
            layers: &layers,
            layer: self.layer,
            is_themed: self.is_themed(),
            scheme: self.scheme(),
            is_full_screen: self.is_full_screen,
            screen_rows: self.screen_rows,
            zoom: self.viewpoint(&large_pane, false).zoom,
            focus_id: self.focus_id,
        };
        let card = view_data.full_card(&large_picture);
        let tab = view_data.tab();
        view_data.zoom = self.viewpoint(&small_pane, true).zoom;
        let views = [(Part::Tab, tab), (Part::Peek, view_data.peek(&small_picture)), (Part::Full, card)];
        // While the map is moved only its picture changes, so the rest of the card isn't sent again.
        for (part, view) in &views {
            if let Some(map) = ["map", "look"].into_iter().find_map(|id| view.root.find(id)) {
                self.sent_views.update_node(bar, *part, map)?;
            }
        }
        for instance in &self.instances {
            self.sent_views.show(bar, &Place::for_instance(instance.clone()), views.clone())?;
        }
        Ok(())
    }
}

/// Makes the answer to the question "leave-by": the ways to get there, with the one that leaves last first.
/// The answer is null if no service could say, and empty if there is no way to be there in time.
fn leave_by_answer(routes: &[(TravelMode, Result<Route, String>)]) -> Json {
    if routes.iter().all(|(_, route)| route.is_err()) {
        return Json::Null;
    }
    let mut options: Vec<_> = routes
        .iter()
        .filter_map(|(mode, route)| {
            let route = route.as_ref().ok().filter(|route| !route.shape.is_empty())?;
            Some((route.starts_at?, mode.id(), route.duration_seconds))
        })
        .collect();
    options.sort_by_key(|(start, ..)| std::cmp::Reverse(*start));
    let to_json = |(leave_at, mode, duration)| json!({ "mode": mode, "leave": leave_at, "arrive": leave_at + duration * 1000, "label": "" });
    options.into_iter().map(to_json).collect()
}

/// Writes a route for other pills, as one leg that ends at the place itself. A long route has so many points
/// that some are left out, because the bar doesn't take a message of any length.
fn route_to_gpx(route: &Route, mode: TravelMode, start_name: &str, destination: &FoundPlace) -> String {
    const MAX_POINTS: usize = 1000;
    let mut shape = gpx::limit_points(route.shape.iter().copied(), MAX_POINTS);
    shape.push(destination.point);
    let end = route.starts_at.map(|start| start + route.duration_seconds * 1000);
    let leg = gpx::Leg {
        line: "",
        kind: mode.id(),
        from: start_name,
        to: &destination.name,
        start: route.starts_at,
        end,
        points: &shape,
    };
    gpx::to_xml(&destination.name, &[leg])
}

#[cfg(test)]
mod tests {
    use super::*;
    use ostrobar_fuzz::explore;

    #[test]
    fn a_long_route_is_sent_with_fewer_points() {
        let shape = (0..25_000).map(|i| (59.0 + f64::from(i) / 1e5, 18.0)).collect();
        let destination = FoundPlace { point: (60.0, 18.5), name: "Castle".into(), ..FoundPlace::default() };
        let route = Route { shape, starts_at: Some(60_000), duration_seconds: 60, ..Route::default() };
        let (name, legs) =
            gpx::read_trip(&route_to_gpx(&route, TravelMode::Bike, "Home", &destination)).expect("a trip");
        let leg = &legs[0];
        assert_eq!((name.as_str(), leg.kind.as_str(), leg.from.as_str()), ("Castle", "bike", "Home"));
        assert_eq!((leg.points[0], leg.points.last()), ((59.0, 18.0), Some(&(60.0, 18.5))));
        assert_eq!((leg.points.len(), leg.end), (1001, Some(120_000)));
    }

    #[test]
    fn the_last_to_leave_comes_first() {
        let route_at = |start| {
            Ok(Route {
                starts_at: Some(start),
                duration_seconds: 60,
                shape: vec![DEFAULT_POINT],
                ..Route::default()
            })
        };
        let routes = [
            (TravelMode::Walk, route_at(1)),
            (TravelMode::Car, route_at(5)),
            (TravelMode::Bike, Err("away".into())),
        ];
        let answer = leave_by_answer(&routes);
        assert_eq!((&answer[0]["mode"], &answer[1]["mode"]), (&json!("car"), &json!("walk")));
        assert_eq!(leave_by_answer(&[(TravelMode::Car, Err("away".into()))]), Json::Null);
        assert_eq!(leave_by_answer(&[(TravelMode::Car, Ok(Route::default()))]), json!([]));
    }

    /// Returns a pill with a map on an open card. It never asks where the computer is, and has no web server.
    fn pill_with_open_map() -> (Bar, Pill) {
        let mut bar = Bar::stand_in();
        // Tiles are only fetched from an https address, so nothing leaves the computer.
        let settings = json!({ "locate": "bar", "themed": false, "tileServer": "http://127.0.0.1/" });
        let start = Start::for_test(&mut bar, "atlas", settings).expect("a start");
        let mut pill = Pill::start(&bar, start).expect("a pill");
        let place = Place::for_instance("atlas");
        let opened = ToPill::Opened { place: place.clone(), part: Part::Full, rows: 0 };
        pill.handle_message(&bar, opened).expect("handled");
        pill.handle_map_event(&place, false, "size 300 200 1");
        (bar, pill)
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    enum Event {
        Reset,
        PlaceChosen,
        MapDragged,
        Forget,
        ComputerFound,
        ComputerNotFound,
    }

    #[test]
    fn the_map_stays_where_the_user_put_it_while_the_computer_is_looked_for() {
        const COMPUTER: Point = (10.0, 20.0);
        const CASTLE: Point = (60.0, 18.5);
        let states = explore(
            &[
                Event::Reset,
                Event::PlaceChosen,
                Event::MapDragged,
                Event::Forget,
                Event::ComputerFound,
                Event::ComputerNotFound,
            ],
            |events| {
                let (bar, mut pill) = pill_with_open_map();
                pill.tiles = Tiles::default();
                let card = Place::for_instance("atlas");
                let mut unanswered_request = None;
                for event in events {
                    match event {
                        Event::Reset => {
                            pill.handle_action(&bar, &card, "reset", None).expect("reset");
                            unanswered_request = Some(pill.locate_request);
                        }
                        Event::PlaceChosen => {
                            let castle = FoundPlace { point: CASTLE, ..FoundPlace::default() };
                            pill.go_to_place(&bar, castle).expect("shown");
                        }
                        Event::MapDragged => {
                            pill.handle_map_event(&card, false, "drag 70 0");
                        }
                        Event::Forget => pill.handle_message(&bar, ToPill::ForgetUser).expect("forgotten"),
                        Event::ComputerFound | Event::ComputerNotFound => {
                            let is_found = *event == Event::ComputerFound;
                            let answer = if is_found { Ok(COMPUTER) } else { Err("no answer".into()) };
                            if let Some(request) = unanswered_request.take() {
                                let result = WorkResult::ComputerLocated(request, answer);
                                pill.handle_result(&bar, result).expect("handled");
                            }
                        }
                    }
                }
                let last_choice = events.iter().rev().find(|event| **event < Event::ComputerFound).copied();
                let shown_point = pill.user_viewpoint.map(|viewpoint| viewpoint.center);
                (
                    last_choice,
                    shown_point.is_some(),
                    shown_point == Some(COMPUTER),
                    shown_point == Some(CASTLE),
                    pill.computer_place.is_some(),
                    unanswered_request.is_some(),
                )
            },
        );
        for (last_choice, has_viewpoint, is_at_computer, is_at_castle, knows_computer, _) in
            states.into_keys()
        {
            match last_choice {
                Some(Event::PlaceChosen) => assert!(is_at_castle),
                Some(Event::MapDragged) => assert!(has_viewpoint && !is_at_computer && !is_at_castle),
                Some(Event::Forget) => assert!(!has_viewpoint && !knows_computer),
                _ => assert!(!is_at_castle),
            }
        }
    }

    #[test]
    fn the_holes_in_an_open_map_are_filled_when_the_network_is_back() {
        let (bar, mut pill) = pill_with_open_map();
        while pill.tiles.is_busy() || pill.open_maps.values().any(|map| map.needs_drawing) {
            thread::yield_now();
            pill.update(&bar).expect("updated");
        }
        tiles::remove_all_files();
        assert!(pill.next_wake().is_some_and(|wake_at| wake_at > now()));
    }
}
