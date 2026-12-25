//! What the pill shows: the tab, the small card with a map, and the full card with the map, the search, the
//! place and the route.

use crate::{
    services::{FoundPlace, Route, RouteStep, TravelMode},
    tiles::{Credit, Layer, THEMED_CREDITS},
};
use ostrobar_pill::{
    DateTimeFormat, Texts,
    elements::{
        TextField, bold_text, button, chip, column, glyph, icon_chip, line, scrollable, send_to_line,
        small_wrapped_text,
    },
};
use ostrobar_protocol::{
    look::{Align, CardWidth, Color, TextSize},
    message::Receiver,
    node::{ChoiceItem, Kind, Node, TextRun},
    view::{Style, View},
};

/// The most rows that the map gets in its panel. All of these heights are in rows of text.
const MAX_MAP_ROWS: u16 = 26;
/// The height of the map in the small card.
const SMALL_MAP_ROWS: u16 = 12;
/// What the card needs above and under the map when it fills the screen.
const ROWS_AROUND_MAP: u16 = 4;
/// The least height of the map and of a route's steps.
const MIN_ROWS: u16 = 8;
/// The most rows in the list of places that were found.
const MAX_RESULT_ROWS: u16 = 14;
/// What the other things beside the map take up, so the steps can't have it.
const ROWS_BESIDE_STEPS: u16 = 14;
/// How many letters a search needs before it starts.
pub const MIN_SEARCH_CHARS: usize = 3;
/// In metres. Shorter distances are shown in tens of metres.
const METRES_PER_KILOMETRE: f64 = 1000.0;

/// The picture of a map. The path is empty until the map has been drawn.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MapPicture {
    pub path: String,
    pub size: (u32, u32),
    /// Goes up with each drawing, so that the bar knows when to read the file again.
    pub version: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorScheme {
    Auto,
    Light,
    Dark,
}

impl ColorScheme {
    const ALL: [Self; 3] = [Self::Auto, Self::Light, Self::Dark];

    pub fn id(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|scheme| scheme.id() == id)
    }
}

/// A search: the typed text and what was found.
#[derive(Debug, Default)]
pub struct SearchState {
    pub text: String,
    /// None until the search has been answered.
    pub results: Option<Result<Vec<FoundPlace>, String>>,
    /// Part of the search field's id. A new number gives the card a new, empty field.
    pub field_number: u64,
}

impl SearchState {
    /// Takes what the user has typed. The places that were found stay until the next answer, so that the list
    /// doesn't blink. That nothing was found, or that there was no answer, isn't kept: it is about the old text,
    /// and a screen reader would hear nothing if the next answer was the same.
    pub fn set_text(&mut self, text: &str) {
        self.text = text.into();
        let is_kept = self.is_long_enough() && matches!(&self.results, Some(Ok(found)) if !found.is_empty());
        self.results = self.results.take().filter(|_| is_kept);
    }

    pub fn is_long_enough(&self) -> bool {
        self.text.trim().chars().count() >= MIN_SEARCH_CHARS
    }
}

/// Everything that the views depend on.
pub struct ViewData<'a> {
    pub texts: &'a Texts,
    pub date_time_format: &'a DateTimeFormat,
    pub search: &'a SearchState,
    pub chosen_place: Option<&'a FoundPlace>,
    /// Where routes start, if the user has chosen another place than where they are.
    pub route_start: Option<&'a FoundPlace>,
    /// Where the user is, as far as that is known.
    pub user_place: &'a FoundPlace,
    /// The place is the bar's place.
    pub is_bar_location: bool,
    /// The place is the user's home. Its coordinates are then not shown.
    pub is_home: bool,
    /// The place can be made the bar's place.
    pub can_move_bar: bool,
    /// The pills that can receive the place, and those that can receive the route.
    pub place_receivers: &'a [Receiver],
    pub route_receivers: &'a [Receiver],
    pub travel_mode: TravelMode,
    /// None if no route has been asked for.
    pub route: Option<&'a Result<Route, String>>,
    pub is_finding_route: bool,
    /// A message about finding where the user is.
    pub location_note: &'a str,
    pub layers: &'a [&'static Layer],
    pub layer: &'static Layer,
    /// The layer is drawn here in the theme's colours.
    pub is_themed: bool,
    pub scheme: ColorScheme,
    pub is_full_screen: bool,
    /// How many rows of text there is room for on the screen.
    pub screen_rows: u16,
    pub zoom: f64,
    pub focus_id: &'a str,
}

impl ViewData<'_> {
    fn t(&self, key: &str) -> String {
        self.texts.t(key, &[])
    }

    fn text_with(&self, key: &str, name: &str, value: &str) -> String {
        self.texts.t(key, &[(name, value.into())])
    }

    fn view(&self, root: Node, width: CardWidth, focus: Option<String>) -> View {
        View { root, title: self.t("map"), width, style: Style::Panel, focus }
    }

    pub fn tab(&self) -> View {
        self.view(glyph("map", TextSize::Body, "text"), CardWidth::M, None)
    }

    // ── in words ──

    fn duration_text(&self, seconds: i64) -> String {
        let minutes = (seconds + 30) / 60;
        let (hours, minutes_left) = ((minutes / 60).to_string(), (minutes % 60).to_string());
        match minutes {
            ..60 => self.text_with("minutes", "minutes", &minutes_left),
            _ => self.texts.t("hours_minutes", &[("hours", hours.into()), ("minutes", minutes_left.into())]),
        }
    }

    fn distance_text(&self, metres: f64) -> String {
        if metres < METRES_PER_KILOMETRE {
            return self.text_with("m", "metres", &format!("{:.0}", (metres / 10.0).round() * 10.0));
        }
        let kilometres = metres / METRES_PER_KILOMETRE;
        // Only distances below 10 km get a decimal.
        let rounded = if kilometres < 10.0 { (kilometres * 10.0).round() / 10.0 } else { kilometres.round() };
        self.texts.t("km", &[("km", rounded.into())])
    }

    fn route_summary(&self, route: &Route) -> String {
        let duration = self.duration_text(route.duration_seconds);
        if route.distance_metres > 0.0 {
            format!("{duration}  ·  {}", self.distance_text(route.distance_metres))
        } else {
            duration
        }
    }

    /// Returns where a step begins.
    fn start_name(&self, name: &str) -> String {
        if name.is_empty() { self.t("the_start") } else { name.to_owned() }
    }

    /// Returns where a step ends.
    fn destination_name(&self, name: &str) -> String {
        match self.chosen_place {
            _ if !name.is_empty() => name.to_owned(),
            Some(place) => place.name.clone(),
            None => self.t("the_place"),
        }
    }

    fn step_text(&self, step: &RouteStep) -> String {
        let time_text = |starts_at: &Option<i64>| {
            starts_at.map(|time| format!("  {}", self.date_time_format.time(time))).unwrap_or_default()
        };
        match step {
            RouteStep::Turn(text, metres) if *metres > 0.0 => {
                format!("{text}  ({})", self.distance_text(*metres))
            }
            RouteStep::Turn(text, _) => text.clone(),
            RouteStep::Walk(to, starts_at) => {
                self.text_with("walk_to", "to", &self.destination_name(to)) + &time_text(starts_at)
            }
            RouteStep::Ride { line, headsign, from, to, starts_at } => {
                let direction = if headsign.is_empty() { String::new() } else { format!(" → {headsign}") };
                format!(
                    "{line}{direction}: {} → {}{}",
                    self.start_name(from),
                    self.destination_name(to),
                    time_text(starts_at)
                )
            }
        }
    }

    /// Returns a step for a screen reader, which would read the arrows aloud.
    fn spoken_step(&self, step: &RouteStep) -> String {
        let RouteStep::Ride { line, headsign, from, to, starts_at } = step else {
            return self.step_text(step);
        };
        let key = if headsign.is_empty() { "ride" } else { "ride_towards" };
        let (from, to) = (self.start_name(from), self.destination_name(to));
        let values = [
            ("line", line.as_str().into()),
            ("headsign", headsign.as_str().into()),
            ("from", from.as_str().into()),
            ("to", to.as_str().into()),
        ];
        let time =
            starts_at.map(|time| format!(", {}", self.date_time_format.time(time))).unwrap_or_default();
        self.texts.t(key, &values).trim_start().to_owned() + &time
    }

    // ── the map ──

    pub fn map_surface(&self, picture: &MapPicture, is_small: bool) -> Node {
        let (rows, action) = if is_small { (SMALL_MAP_ROWS, "look") } else { (self.map_rows(), "map") };
        let surface = Kind::Surface {
            path: picture.path.clone(),
            width: picture.size.0,
            height: picture.size.1,
            frame: picture.version,
            rows,
            view_only: is_small,
            action: action.into(),
        };
        let zoom = self.text_with("map_zoom", "zoom", &format!("{:.0}", self.zoom));
        let surface = Node::from(surface).id(action).spoken(zoom);
        if is_small { surface } else { surface.spoken_details(self.t("arrows_move_it_page_up_and")) }
    }

    fn map_rows(&self) -> u16 {
        let available_rows = self.screen_rows.saturating_sub(ROWS_AROUND_MAP).max(MIN_ROWS);
        if self.is_full_screen { available_rows } else { available_rows.min(MAX_MAP_ROWS) }
    }

    /// Returns the line that says who made the map and the route. Their terms require it, so it is always
    /// shown.
    fn credits_line(&self) -> Node {
        let mut credits: Vec<&Credit> = Vec::new();
        let route = self.route.and_then(|route| route.as_ref().ok());
        let shown_credits = if self.is_themed { &THEMED_CREDITS } else { self.layer.credits };
        for credit in shown_credits.iter().chain(route.into_iter().flat_map(|route| &route.credits)) {
            if !credits.contains(&credit) {
                credits.push(credit);
            }
        }
        let mut runs = Vec::new();
        for (text, page) in credits {
            if !runs.is_empty() {
                runs.push(TextRun { text: "  ·  ".into(), ..TextRun::default() });
            }
            let action = Some(format!("credit:{page}"));
            runs.push(TextRun { text: (*text).into(), action, hint: (*page).into(), ..TextRun::default() });
        }
        let color = Some(Color::theme("textSoft"));
        Node::from(Kind::Rich { runs, size: TextSize::Tiny, color, lines: None }).id("credits")
    }

    pub fn peek(&self, picture: &MapPicture) -> View {
        let name = match self.chosen_place.unwrap_or(self.user_place).name.as_str() {
            "" => self.t("map"),
            name => name.into(),
        };
        let route = self.route.and_then(|route| route.as_ref().ok());
        let (summary, color) = match route {
            Some(route) => (self.route_summary(route), "accent"),
            None => (self.t("click_for_the_map"), "textFaint"),
        };
        let search_field = self.search_field(true);
        let children = vec![
            bold_text(name, TextSize::Small, "textSoft"),
            search_field,
            self.map_surface(picture, true),
            small_wrapped_text(summary, color),
            self.credits_line(),
        ];
        self.view(column(1.5, children), CardWidth::S, Some(self.search_id()))
    }

    /// Returns the search field. It is the same in both cards, so that what is typed in the small card
    /// continues in the full one.
    fn search_field(&self, is_ready: bool) -> Node {
        // The field keeps what is typed by itself. If the text were sent back from here, it would arrive too
        // late.
        let field = TextField {
            placeholder: self.t("search_a_place"),
            action: "first".into(),
            edited: Some("search".into()),
            icon: "search".into(),
            focus_in_peek: is_ready,
            ..TextField::default()
        };
        Node::from(field).id(self.search_id())
    }

    pub fn full_card(&self, picture: &MapPicture) -> View {
        let side_column = column(1.5, self.side_rows()).id("side");
        let mut map_column = vec![self.map_controls(), self.map_surface(picture, false), self.credits_line()];
        map_column.retain(|node| !matches!(&node.kind, Kind::Line { children, .. } if children.is_empty()));
        let children = vec![side_column, column(1.5, map_column).grow()];
        let body = Kind::Grid { columns: 3, gap: 3.0, children };
        let width = if self.is_full_screen { CardWidth::Full } else { CardWidth::XL };
        let focus = match self.focus_id {
            "search" => self.search_id(),
            id => id.into(),
        };
        self.view(body.into(), width, Some(focus))
    }

    fn search_id(&self) -> String {
        format!("search:{}", self.search.field_number)
    }

    /// Returns the row above the map: its layers, its colour scheme, and the buttons to start over and for
    /// full screen.
    fn map_controls(&self) -> Node {
        let mut nodes = Vec::new();
        if self.layers.len() > 1 {
            nodes.extend(self.layers.iter().map(|layer| {
                let (name, is_chosen) = (self.t(layer.name_key), layer.id == self.layer.id);
                let action = format!("layer:{}", layer.id);
                let chip = Kind::Chip {
                    plain: false,
                    label: name.clone(),
                    icon: layer.icon.into(),
                    on: is_chosen,
                    action: action.clone(),
                };
                Node::from(chip).id(action).spoken(self.text_with("map_layer", "name", &name))
            }));
        }
        let icons = ["brightness.50", "weatherClear", "weatherClearNight"];
        let mut small_chips: Vec<_> = ColorScheme::ALL
            .into_iter()
            .zip(icons)
            .map(|(scheme, icon)| {
                let (name, is_chosen) = (self.t(scheme.id()), scheme == self.scheme);
                let action = format!("scheme:{}", scheme.id());
                icon_chip(icon, self.text_with("map_colours", "name", &name), is_chosen, action)
            })
            .collect();
        let icon_button = |icon: &str, action: &str, spoken_key: &str| {
            button("", icon, action).id(action).spoken(self.t(spoken_key))
        };
        small_chips.push(icon_button("myLocation", "reset", "start_over_where_you_are"));
        let icon = if self.is_full_screen { "fullscreenExit" } else { "fullscreen" };
        small_chips.push(icon_button(icon, "whole", "full_screen"));
        // These chips are in a line of their own, so that they move to the next row together.
        nodes.push(line(1.0, small_chips));
        Kind::Line { gap: 1.0, align: Align::Center, wrap: true, children: nodes }.into()
    }

    fn side_rows(&self) -> Vec<Node> {
        let search_field = self.search_field(false);
        let mut rows = vec![search_field];
        if !self.location_note.is_empty() {
            rows.push(small_wrapped_text(self.location_note, "textFaint").id("note").announce());
        }
        if self.search.is_long_enough() {
            match &self.search.results {
                Some(Ok(found)) if !found.is_empty() => rows.push(self.result_list(found)),
                Some(Ok(_)) => {
                    rows.push(small_wrapped_text(self.t("nothing_found"), "textFaint").id("none").announce());
                }
                Some(Err(e)) => rows.push(small_wrapped_text(e, "error").id("none").announce()),
                None => rows.push(small_wrapped_text(self.t("searching"), "textFaint").id("none")),
            }
            if matches!(&self.search.results, Some(Ok(found)) if !found.is_empty()) {
                return rows;
            }
        }
        if let Some(place) = self.chosen_place {
            rows.extend(self.place_rows(place));
        }
        match self.route {
            _ if self.is_finding_route => {
                rows.push(small_wrapped_text(self.t("finding_a_route"), "textFaint").id("route").announce());
            }
            Some(Err(e)) => rows.push(small_wrapped_text(e, "error").id("route").announce()),
            Some(Ok(route)) => {
                let length = self.route_summary(route);
                let spoken_text = length.replace("  ·  ", ", ");
                rows.push(
                    bold_text(length, TextSize::Medium, "accent").id("route").spoken(spoken_text).announce(),
                );
                let step_row = |step| {
                    small_wrapped_text(self.step_text(step), "textSoft").spoken(self.spoken_step(step))
                };
                let steps = route.steps.iter().map(step_row).collect();
                let visible_rows = self.map_rows().saturating_sub(ROWS_BESIDE_STEPS).max(MIN_ROWS);
                rows.push(scrollable(visible_rows, column(1.0, steps)).id("steps"));
            }
            None => {}
        }
        rows
    }

    fn result_list(&self, places: &[FoundPlace]) -> Node {
        let item = |(index, place): (usize, &FoundPlace)| ChoiceItem {
            id: index.to_string(),
            label: place.name.clone(),
            detail: place.detail.clone(),
            icon: "mapMarker".into(),
            ..ChoiceItem::default()
        };
        let items = places.iter().enumerate().map(item).collect();
        let first_name = places.first().map_or("", |place| place.name.as_str());
        let values = [("count", (places.len() as f64).into()), ("first", first_name.into())];
        Node::from(Kind::Choices {
            items,
            marked: "0".into(),
            action: "found".into(),
            mark_moved: None,
            tiles: false,
            rows: MAX_RESULT_ROWS.min(self.map_rows()),
            empty: String::new(),
            takes_focus: true,
        })
        .id("found")
        .spoken(self.texts.t("places_found", &values))
        .announce()
    }

    fn place_rows(&self, place: &FoundPlace) -> Vec<Node> {
        let spoken_parts = [place.name.as_str(), &place.detail].into_iter().filter(|text| !text.is_empty());
        let name = Kind::Text {
            text: place.name.clone(),
            size: TextSize::Medium,
            color: Some(Color::theme("text")),
            bold: true,
            wrap: true,
        };
        let name = Node::from(name).id("place").spoken(spoken_parts.collect::<Vec<_>>().join(", ")).grow();
        let mut top_parts = vec![name];
        if self.can_move_bar {
            let spoken_text =
                self.t(if self.is_bar_location { "the_bars_place" } else { "make_this_the_bars_place" });
            top_parts.push(icon_chip("home", spoken_text, self.is_bar_location, "home"));
        }
        let mut rows = vec![line(1.0, top_parts)];
        if !place.detail.is_empty() {
            rows.push(small_wrapped_text(&place.detail, "textSoft"));
        }
        if !self.is_home {
            let (lat, lon) = place.point;
            rows.push(small_wrapped_text(format!("{lat:.5}, {lon:.5}"), "textFaint"));
        }

        let start_name = match self.route_start.unwrap_or(self.user_place).name.as_str() {
            "" => self.t("your_place"),
            name => name.into(),
        };
        let mut start_parts = vec![
            small_wrapped_text(self.text_with("route_here_from", "place", &start_name), "textDim").grow(),
        ];
        if self.route_start.is_some() {
            let spoken_text = self.t("start_from_your_place_again");
            start_parts.push(chip("✕", false, "unstart").spoken(spoken_text));
        }
        rows.push(line(1.0, start_parts));
        let mode_chips = TravelMode::ALL.into_iter().map(|mode| {
            let (icon, name_key) = match mode {
                TravelMode::Car => ("car", "by_car"),
                TravelMode::Bike => ("bike", "by_bike"),
                TravelMode::Walk => ("walk", "on_foot"),
                TravelMode::Transit => ("bus", "public_transport"),
            };
            let is_chosen = self.route.is_some() && mode == self.travel_mode;
            icon_chip(icon, self.t(name_key), is_chosen, format!("way:{}", mode.id()))
        });
        rows.push(line(1.0, mode_chips.collect()));
        if self.route_start.is_none_or(|start| start.point != place.point) {
            let (label, action) = (self.t("start_here"), "start".to_owned());
            let chip = Kind::Chip { plain: false, label, icon: "route".into(), on: false, action };
            let chip = Node::from(chip).id("start").spoken(self.t("start_the_route_here"));
            rows.push(line(1.0, vec![chip]));
        }
        if !self.place_receivers.is_empty() {
            rows.push(send_to_line(self.t("send_to"), "send", self.place_receivers));
        }
        if matches!(self.route, Some(Ok(_))) && !self.route_receivers.is_empty() {
            rows.push(send_to_line(self.t("send_the_route_to"), "send_route", self.route_receivers));
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_on_keeps_the_places_but_not_that_there_were_none() {
        let results_after_typing = |results, text: &str| {
            let mut search = SearchState { results: Some(results), ..SearchState::default() };
            search.set_text(text);
            search.results
        };
        let places = vec![FoundPlace::default()];
        assert!(results_after_typing(Ok(places.clone()), "castle").is_some());
        assert!(results_after_typing(Ok(places), "").is_none());
        assert!(results_after_typing(Ok(Vec::new()), "castle").is_none());
        assert!(results_after_typing(Err("no answer".into()), "castle").is_none());
    }
}
