//! What's shown: the tab, the small map, and the map with its search, place and route.

use crate::{
    services::{Mode, Route, Spot, Step},
    tiles::{Credit, Layer, THEMED},
};
use ostrobar_pill::{
    Clock, Words,
    parts::{bold, button, chip, column, glyph, icon_chip, line, scroll, send_to, small},
};
use ostrobar_protocol::{
    look::{Align, CardWidth, Color, TextSize},
    message::Receiver,
    node::{Item, Kind, Node, Run},
    view::{Style, View},
};

/// In rows of text: the map in its panel and in the small card, what's above and under it on a screen, and the least.
const ROWS: u16 = 26;
const SMALL: u16 = 12;
const AROUND: u16 = 4;
const FEWEST: u16 = 8;
/// What's found, and what's beside a route's steps.
const FOUND: u16 = 14;
const BESIDE_STEPS: u16 = 14;
/// A search begins at so many letters.
pub const LEAST: usize = 3;
/// In metres: shorter is said in tens of them.
const KILOMETRE: f64 = 1000.0;

/// A map's pixels, when there are any.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Frame {
    pub path: String,
    pub size: (u32, u32),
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

/// A search: what's typed, and what came of it.
#[derive(Debug, Default)]
pub struct Search {
    pub text: String,
    /// None: it isn't answered yet.
    pub found: Option<Result<Vec<Spot>, String>>,
    /// Another one's field is another.
    pub round: u64,
}

impl Search {
    pub fn is_on(&self) -> bool {
        self.text.trim().chars().count() >= LEAST
    }
}

/// All that what's shown depends on.
pub struct Shown<'a> {
    pub words: &'a Words,
    pub clock: &'a Clock,
    pub search: &'a Search,
    pub place: Option<&'a Spot>,
    /// Where routes start, if it's another than where the user is; and that.
    pub from: Option<&'a Spot>,
    pub you: &'a Spot,
    /// The bar's place is the place.
    pub is_yours: bool,
    /// And it's where they live: not said where.
    pub is_home: bool,
    /// It can be made the bar's.
    pub can_move: bool,
    pub takers: &'a [Receiver],
    pub mode: Mode,
    /// None: none was asked for.
    pub route: Option<&'a Result<Route, String>>,
    pub routing: bool,
    /// About where the user is.
    pub note: &'a str,
    pub layers: &'a [&'static Layer],
    pub layer: &'static Layer,
    /// It's drawn here, in the theme's colours.
    pub is_themed: bool,
    pub scheme: Scheme,
    pub whole: bool,
    /// There's room for so many on the screen.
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
        // (as far as it's said more closely)
        let tenths = if far < 10.0 { (far * 10.0).round() / 10.0 } else { far.round() };
        self.words.t("km", &[("km", tenths.into())])
    }

    fn length(&self, route: &Route) -> String {
        let time = self.duration(route.duration);
        if route.distance > 0.0 { format!("{time}  ·  {}", self.distance(route.distance)) } else { time }
    }

    fn step(&self, step: &Step) -> String {
        let end = |name: &str, key: &str| if name.is_empty() { self.t(key) } else { name.to_owned() };
        let goal = |name: &str| match self.place {
            Some(place) if name.is_empty() => place.name.clone(),
            _ => end(name, "the_place"),
        };
        let time = |at: &Option<i64>| at.map(|at| format!("  {}", self.clock.time(at))).unwrap_or_default();
        match step {
            Step::Turn(text, far) if *far > 0.0 => format!("{text}  ({})", self.distance(*far)),
            Step::Turn(text, _) => text.clone(),
            Step::Walk(to, at) => self.with("walk_to", "to", &goal(to)) + &time(at),
            Step::Ride { line, headsign, from, to, at } => {
                let towards = if headsign.is_empty() { String::new() } else { format!(" → {headsign}") };
                format!("{line}{towards}: {} → {}{}", end(from, "the_start"), goal(to), time(at))
            }
        }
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
        let said = if small { zoom } else { format!("{zoom}. {}", self.t("arrows_move_it_page_up_and")) };
        Node::from(surface).id(action).spoken(said)
    }

    fn rows(&self) -> u16 {
        let room = self.rows.saturating_sub(AROUND).max(FEWEST);
        if self.whole { room } else { room.min(ROWS) }
    }

    /// Who made it, as their terms ask: always there.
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
            bold(name, TextSize::Small, "textSoft"),
            search,
            self.surface(frame, true),
            small(says, color),
            self.credits(),
        ];
        self.view(column(1.5, children), CardWidth::S, Some(self.search_id()))
    }

    /// The same in both cards: what's typed in the small one goes on in the whole one.
    fn field(&self, ready: bool) -> Node {
        let says = self.t("search_a_place");
        let field = Kind::TextField {
            label: String::new(),
            // (what's typed stays there: said back, it would be late)
            text: String::new(),
            placeholder: says.clone(),
            action: "first".into(),
            edited: Some("search".into()),
            icon: "search".into(),
            picks: None,
            ready,
        };
        Node::from(field).id(self.search_id()).spoken(says)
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

    /// Its layers, how light it is, and what's done with all of it.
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
        // (they go to the next row together)
        all.push(line(1.0, short));
        Kind::Line { gap: 1.0, align: Align::Center, wrap: true, children: all }.into()
    }

    fn side(&self) -> Vec<Node> {
        let field = self.field(false);
        let mut all = vec![field];
        if !self.note.is_empty() {
            all.push(small(self.note, "textFaint").id("note"));
        }
        if self.search.is_on() {
            match &self.search.found {
                Some(Ok(found)) if !found.is_empty() => all.push(self.found(found)),
                Some(Ok(_)) => all.push(small(self.t("nothing_found"), "textFaint").id("none")),
                Some(Err(e)) => all.push(small(e, "error").id("none")),
                None => {}
            }
            if matches!(&self.search.found, Some(Ok(found)) if !found.is_empty()) {
                return all;
            }
        }
        if let Some(place) = self.place {
            all.extend(self.about(place));
        }
        match self.route {
            _ if self.routing => all.push(small(self.t("finding_a_route"), "textFaint").id("route")),
            Some(Err(e)) => all.push(small(e, "error").id("route")),
            Some(Ok(route)) => {
                all.push(bold(self.length(route), TextSize::Medium, "accent").id("route"));
                let steps = route.steps.iter().map(|step| small(self.step(step), "textSoft")).collect();
                let rows = self.rows().saturating_sub(BESIDE_STEPS).max(FEWEST);
                all.push(scroll(rows, column(1.0, steps)).id("steps"));
            }
            None => {}
        }
        all
    }

    fn found(&self, found: &[Spot]) -> Node {
        let item = |(i, spot): (usize, &Spot)| Item {
            id: i.to_string(),
            label: spot.name.clone(),
            detail: spot.detail.clone(),
            icon: "mapMarker".into(),
            ..Item::default()
        };
        let items = found.iter().enumerate().map(item).collect();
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
        .spoken(self.t("search_a_place"))
    }

    fn about(&self, place: &Spot) -> Vec<Node> {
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
            all.push(small(&place.detail, "textSoft"));
        }
        if !self.is_home {
            let (lat, lon) = place.at;
            all.push(small(format!("{lat:.5}, {lon:.5}"), "textFaint"));
        }

        let start = match self.from.unwrap_or(self.you).name.as_str() {
            "" => self.t("your_place"),
            name => name.into(),
        };
        let mut from = vec![small(self.with("route_here_from", "place", &start), "textDim").grow()];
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
        if self.from.is_none_or(|from| from.at != place.at) {
            let (label, action) = (self.t("start_here"), "start".to_owned());
            let chip = Kind::Chip { plain: false, label, icon: "route".into(), on: false, action };
            let chip = Node::from(chip).id("start").spoken(self.t("start_the_route_here"));
            all.push(line(1.0, vec![chip]));
        }
        if !self.takers.is_empty() {
            all.push(send_to(self.t("send_to"), "send", self.takers));
        }
        all
    }
}
