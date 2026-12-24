//! What the pill shows: the tab, the small card with a map, and the full card with the map, the search, the
//! place and the route.

use crate::{
    services::{FoundPlace, Mode, Route, Step},
    tiles::{Credit, Layer, THEMED},
};
use ostrobar_pill::{
    Clock, Texts,
    parts::{
        TextField, bold_text, button, chip, column, glyph, icon_chip, line, scroll, send_to_line, small_text,
    },
};
use ostrobar_protocol::{
    look::{Align, CardWidth, Color, TextSize},
    message::Receiver,
    node::{Item, Kind, Node, Run},
    view::{Style, View},
};

/// The most rows that the map gets in its panel. All of these heights are in rows of text.
const ROWS: u16 = 26;
/// The height of the map in the small card.
const SMALL: u16 = 12;
/// What the card needs above and under the map when it fills the screen.
const AROUND: u16 = 4;
/// The least height of the map and of a route's steps.
const FEWEST: u16 = 8;
/// The most rows in the list of places that were found.
const FOUND: u16 = 14;
/// What the other things beside the map take up, so the steps can't have it.
const BESIDE_STEPS: u16 = 14;
/// How many letters a search needs before it starts.
pub const LEAST: usize = 3;
/// In metres. Shorter distances are shown in tens of metres.
const KILOMETRE: f64 = 1000.0;

/// The picture of a map. The path is empty until the map has been drawn.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Frame {
    pub path: String,
    pub size: (u32, u32),
    /// Goes up with each drawing, so that the bar knows when to read the file again.
    pub number: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheme {
    Auto,
    Light,
    Dark,
}

impl Scheme {
    const ALL: [Self; 3] = [Self::Auto, Self::Light, Self::Dark];

    pub fn id(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn named(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|one| one.id() == id)
    }
}

/// A search: the typed text and what was found.
#[derive(Debug, Default)]
pub struct Search {
    pub text: String,
    /// None until the search has been answered.
    pub found: Option<Result<Vec<FoundPlace>, String>>,
    /// Part of the search field's id. A new number gives the card a new, empty field.
    pub round: u64,
}

impl Search {
    pub fn is_on(&self) -> bool {
        self.text.trim().chars().count() >= LEAST
    }
}

/// Everything that the views depend on.
pub struct Shown<'a> {
    pub words: &'a Texts,
    pub clock: &'a Clock,
    pub search: &'a Search,
    pub place: Option<&'a FoundPlace>,
    /// Where routes start, if the user has chosen another place than where they are.
    pub from: Option<&'a FoundPlace>,
    /// Where the user is, as far as that is known.
    pub you: &'a FoundPlace,
    /// The place is the bar's place.
    pub is_yours: bool,
    /// The place is the user's home. Its coordinates are then not shown.
    pub is_home: bool,
    /// The place can be made the bar's place.
    pub can_move: bool,
    /// The pills that can receive the place, and those that can receive the route.
    pub takers: &'a [Receiver],
    pub route_takers: &'a [Receiver],
    pub mode: Mode,
    /// None if no route has been asked for.
    pub route: Option<&'a Result<Route, String>>,
    pub routing: bool,
    /// A message about finding where the user is.
    pub note: &'a str,
    pub layers: &'a [&'static Layer],
    pub layer: &'static Layer,
    /// The layer is drawn here in the theme's colours.
    pub is_themed: bool,
    pub scheme: Scheme,
    pub whole: bool,
    /// How many rows of text there is room for on the screen.
    pub rows: u16,
    pub zoom: f64,
    pub focus: &'a str,
}

impl Shown<'_> {
    fn t(&self, key: &str) -> String {
        self.words.t(key, &[])
    }

    fn with(&self, key: &str, name: &str, value: &str) -> String {
        self.words.t(key, &[(name, value.into())])
    }

    fn view(&self, root: Node, width: CardWidth, focus: Option<String>) -> View {
        View { root, name: self.t("map"), width, style: Style::Panel, focus }
    }

    pub fn tab(&self) -> View {
        self.view(glyph("map", TextSize::Body, "text"), CardWidth::M, None)
    }

    // ── in words ──

    fn duration(&self, seconds: i64) -> String {
        let minutes = (seconds + 30) / 60;
        let (hours, left) = ((minutes / 60).to_string(), (minutes % 60).to_string());
        match minutes {
            ..60 => self.with("minutes", "minutes", &left),
            _ => self.words.t("hours_minutes", &[("hours", hours.into()), ("minutes", left.into())]),
        }
    }

    fn distance(&self, metres: f64) -> String {
        if metres < KILOMETRE {
            return self.with("m", "metres", &format!("{:.0}", (metres / 10.0).round() * 10.0));
        }
        let far = metres / KILOMETRE;
        // Only distances below 10 km get a decimal.
        let tenths = if far < 10.0 { (far * 10.0).round() / 10.0 } else { far.round() };
        self.words.t("km", &[("km", tenths.into())])
    }

    fn length(&self, route: &Route) -> String {
        let time = self.duration(route.duration);
        if route.distance > 0.0 { format!("{time}  ·  {}", self.distance(route.distance)) } else { time }
    }

    /// Returns where a step begins.
    fn start(&self, name: &str) -> String {
        if name.is_empty() { self.t("the_start") } else { name.to_owned() }
    }

    /// Returns where a step ends.
    fn goal(&self, name: &str) -> String {
        match self.place {
            _ if !name.is_empty() => name.to_owned(),
            Some(place) => place.name.clone(),
            None => self.t("the_place"),
        }
    }

    fn step(&self, step: &Step) -> String {
        let time = |at: &Option<i64>| at.map(|at| format!("  {}", self.clock.time(at))).unwrap_or_default();
        match step {
            Step::Turn(text, far) if *far > 0.0 => format!("{text}  ({})", self.distance(*far)),
            Step::Turn(text, _) => text.clone(),
            Step::Walk(to, at) => self.with("walk_to", "to", &self.goal(to)) + &time(at),
            Step::Ride { line, headsign, from, to, at } => {
                let towards = if headsign.is_empty() { String::new() } else { format!(" → {headsign}") };
                format!("{line}{towards}: {} → {}{}", self.start(from), self.goal(to), time(at))
            }
        }
    }

    /// Returns a step for a screen reader, which would read the arrows aloud.
    fn step_in_words(&self, step: &Step) -> String {
        let Step::Ride { line, headsign, from, to, at } = step else { return self.step(step) };
        let key = if headsign.is_empty() { "ride" } else { "ride_towards" };
        let (from, to) = (self.start(from), self.goal(to));
        let about = [
            ("line", line.as_str().into()),
            ("headsign", headsign.as_str().into()),
            ("from", from.as_str().into()),
            ("to", to.as_str().into()),
        ];
        let time = at.map(|at| format!(", {}", self.clock.time(at))).unwrap_or_default();
        self.words.t(key, &about).trim_start().to_owned() + &time
    }

    // ── the map ──

    pub fn surface(&self, frame: &Frame, small: bool) -> Node {
        let (rows, action) = if small { (SMALL, "look") } else { (self.rows(), "map") };
        let surface = Kind::Surface {
            path: frame.path.clone(),
            width: frame.size.0,
            height: frame.size.1,
            frame: frame.number,
            rows,
            still: small,
            action: action.into(),
        };
        let zoom = self.with("map_zoom", "zoom", &format!("{:.0}", self.zoom));
        let surface = Node::from(surface).id(action).spoken(zoom);
        if small { surface } else { surface.details(self.t("arrows_move_it_page_up_and")) }
    }

    fn rows(&self) -> u16 {
        let room = self.rows.saturating_sub(AROUND).max(FEWEST);
        if self.whole { room } else { room.min(ROWS) }
    }

    /// Returns the line that says who made the map and the route. Their terms require it, so it is always
    /// shown.
    fn credits(&self) -> Node {
        let mut all: Vec<&Credit> = Vec::new();
        let route = self.route.and_then(|route| route.as_ref().ok());
        let its = if self.is_themed { &THEMED } else { self.layer.credits };
        for credit in its.iter().chain(route.into_iter().flat_map(|route| &route.credits)) {
            if !all.contains(&credit) {
                all.push(credit);
            }
        }
        let mut runs = Vec::new();
        for (text, page) in all {
            if !runs.is_empty() {
                runs.push(Run { text: "  ·  ".into(), ..Run::default() });
            }
            let action = Some(format!("credit:{page}"));
            runs.push(Run { text: (*text).into(), action, hint: (*page).into(), ..Run::default() });
        }
        let color = Some(Color::theme("textSoft"));
        Node::from(Kind::Rich { runs, size: TextSize::Tiny, color, lines: None }).id("credits")
    }

    pub fn peek(&self, frame: &Frame) -> View {
        let name = match self.place.unwrap_or(self.you).name.as_str() {
            "" => self.t("map"),
            name => name.into(),
        };
        let route = self.route.and_then(|route| route.as_ref().ok());
        let (says, color) = match route {
            Some(route) => (self.length(route), "accent"),
            None => (self.t("click_for_the_map"), "textFaint"),
        };
        let search = self.field(true);
        let children = vec![
            bold_text(name, TextSize::Small, "textSoft"),
            search,
            self.surface(frame, true),
            small_text(says, color),
            self.credits(),
        ];
        self.view(column(1.5, children), CardWidth::S, Some(self.search_id()))
    }

    /// Returns the search field. It is the same in both cards, so that what is typed in the small card
    /// continues in the full one.
    fn field(&self, ready: bool) -> Node {
        // The field keeps what is typed by itself. If the text were sent back from here, it would arrive too
        // late.
        let field = TextField {
            placeholder: self.t("search_a_place"),
            action: "first".into(),
            edited: Some("search".into()),
            icon: "search".into(),
            ready,
            ..TextField::default()
        };
        Node::from(field).id(self.search_id())
    }

    pub fn card(&self, frame: &Frame) -> View {
        let left = column(1.5, self.side()).id("side");
        let mut right = vec![self.choices(), self.surface(frame, false), self.credits()];
        right.retain(|one| !matches!(&one.kind, Kind::Line { children, .. } if children.is_empty()));
        let children = vec![left, column(1.5, right).grow()];
        let body = Kind::Grid { columns: 3, gap: 3.0, children };
        let width = if self.whole { CardWidth::Full } else { CardWidth::XL };
        let focus = match self.focus {
            "search" => self.search_id(),
            other => other.into(),
        };
        self.view(body.into(), width, Some(focus))
    }

    fn search_id(&self) -> String {
        format!("search:{}", self.search.round)
    }

    /// Returns the row above the map: its layers, its colour scheme, and the buttons to start over and for
    /// full screen.
    fn choices(&self) -> Node {
        let mut all = Vec::new();
        if self.layers.len() > 1 {
            all.extend(self.layers.iter().map(|layer| {
                let (name, on) = (self.t(layer.name), layer.id == self.layer.id);
                let action = format!("layer:{}", layer.id);
                let chip = Kind::Chip {
                    plain: false,
                    label: name.clone(),
                    icon: layer.icon.into(),
                    on,
                    action: action.clone(),
                };
                Node::from(chip).id(action).spoken(self.with("map_layer", "name", &name))
            }));
        }
        let icons = ["brightness.50", "weatherClear", "weatherClearNight"];
        let mut short: Vec<_> = Scheme::ALL
            .into_iter()
            .zip(icons)
            .map(|(scheme, icon)| {
                let (name, on) = (self.t(scheme.id()), scheme == self.scheme);
                let action = format!("scheme:{}", scheme.id());
                icon_chip(icon, self.with("map_colours", "name", &name), on, action)
            })
            .collect();
        let does =
            |icon: &str, action: &str, says: &str| button("", icon, action).id(action).spoken(self.t(says));
        short.push(does("myLocation", "reset", "start_over_where_you_are"));
        let icon = if self.whole { "fullscreenExit" } else { "fullscreen" };
        short.push(does(icon, "whole", "full_screen"));
        // These chips are in a line of their own, so that they move to the next row together.
        all.push(line(1.0, short));
        Kind::Line { gap: 1.0, align: Align::Center, wrap: true, children: all }.into()
    }

    fn side(&self) -> Vec<Node> {
        let field = self.field(false);
        let mut all = vec![field];
        if !self.note.is_empty() {
            all.push(small_text(self.note, "textFaint").id("note").announce());
        }
        if self.search.is_on() {
            match &self.search.found {
                Some(Ok(found)) if !found.is_empty() => all.push(self.found(found)),
                Some(Ok(_)) => {
                    all.push(small_text(self.t("nothing_found"), "textFaint").id("none").announce());
                }
                Some(Err(e)) => all.push(small_text(e, "error").id("none").announce()),
                None => all.push(small_text(self.t("searching"), "textFaint").id("none")),
            }
            if matches!(&self.search.found, Some(Ok(found)) if !found.is_empty()) {
                return all;
            }
        }
        if let Some(place) = self.place {
            all.extend(self.about(place));
        }
        match self.route {
            _ if self.routing => {
                all.push(small_text(self.t("finding_a_route"), "textFaint").id("route").announce());
            }
            Some(Err(e)) => all.push(small_text(e, "error").id("route").announce()),
            Some(Ok(route)) => {
                let length = self.length(route);
                let said = length.replace("  ·  ", ", ");
                all.push(bold_text(length, TextSize::Medium, "accent").id("route").spoken(said).announce());
                let step = |step| small_text(self.step(step), "textSoft").spoken(self.step_in_words(step));
                let steps = route.steps.iter().map(step).collect();
                let rows = self.rows().saturating_sub(BESIDE_STEPS).max(FEWEST);
                all.push(scroll(rows, column(1.0, steps)).id("steps"));
            }
            None => {}
        }
        all
    }

    fn found(&self, found: &[FoundPlace]) -> Node {
        let item = |(i, spot): (usize, &FoundPlace)| Item {
            id: i.to_string(),
            label: spot.name.clone(),
            detail: spot.detail.clone(),
            icon: "mapMarker".into(),
            ..Item::default()
        };
        let items = found.iter().enumerate().map(item).collect();
        let first = found.first().map_or("", |spot| spot.name.as_str());
        let said = [("count", (found.len() as f64).into()), ("first", first.into())];
        Node::from(Kind::Choices {
            items,
            current: "0".into(),
            action: "found".into(),
            at: None,
            tiles: false,
            rows: FOUND.min(self.rows()),
            empty: String::new(),
            alone: true,
        })
        .id("found")
        .spoken(self.words.t("places_found", &said))
        .announce()
    }

    fn about(&self, place: &FoundPlace) -> Vec<Node> {
        let said = [place.name.as_str(), &place.detail].into_iter().filter(|text| !text.is_empty());
        let name = Kind::Text {
            text: place.name.clone(),
            size: TextSize::Medium,
            color: Some(Color::theme("text")),
            bold: true,
            wrap: true,
        };
        let name = Node::from(name).id("place").spoken(said.collect::<Vec<_>>().join(", ")).grow();
        let mut top = vec![name];
        if self.can_move {
            let says = self.t(if self.is_yours { "the_bars_place" } else { "make_this_the_bars_place" });
            top.push(icon_chip("home", says, self.is_yours, "home"));
        }
        let mut all = vec![line(1.0, top)];
        if !place.detail.is_empty() {
            all.push(small_text(&place.detail, "textSoft"));
        }
        if !self.is_home {
            let (lat, lon) = place.point;
            all.push(small_text(format!("{lat:.5}, {lon:.5}"), "textFaint"));
        }

        let start = match self.from.unwrap_or(self.you).name.as_str() {
            "" => self.t("your_place"),
            name => name.into(),
        };
        let mut from = vec![small_text(self.with("route_here_from", "place", &start), "textDim").grow()];
        if self.from.is_some() {
            let says = self.t("start_from_your_place_again");
            from.push(chip("✕", false, "unstart").spoken(says));
        }
        all.push(line(1.0, from));
        let ways = Mode::ALL.into_iter().map(|mode| {
            let (icon, says) = match mode {
                Mode::Car => ("car", "by_car"),
                Mode::Bike => ("bike", "by_bike"),
                Mode::Walk => ("walk", "on_foot"),
                Mode::Transit => ("bus", "public_transport"),
            };
            let on = self.route.is_some() && mode == self.mode;
            icon_chip(icon, self.t(says), on, format!("way:{}", mode.id()))
        });
        all.push(line(1.0, ways.collect()));
        if self.from.is_none_or(|from| from.point != place.point) {
            let (label, action) = (self.t("start_here"), "start".to_owned());
            let chip = Kind::Chip { plain: false, label, icon: "route".into(), on: false, action };
            let chip = Node::from(chip).id("start").spoken(self.t("start_the_route_here"));
            all.push(line(1.0, vec![chip]));
        }
        if !self.takers.is_empty() {
            all.push(send_to_line(self.t("send_to"), "send", self.takers));
        }
        if matches!(self.route, Some(Ok(_))) && !self.route_takers.is_empty() {
            all.push(send_to_line(self.t("send_the_route_to"), "send_route", self.route_takers));
        }
        all
    }
}
