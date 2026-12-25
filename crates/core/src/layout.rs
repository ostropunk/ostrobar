//! Works out which bars a screen has and which boxes are on them, from "bar" and "monitors" in the config.

use crate::{
    Object,
    rows::{ROWS, SIDE_ROWS, has_rows},
};
use serde_json::Value as Json;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Edge {
    Top,
    Bottom,
    Left,
    Right,
}

impl Edge {
    pub const ALL: [Self; 4] = [Self::Top, Self::Bottom, Self::Left, Self::Right];

    pub fn name(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::Left => "left",
            Self::Right => "right",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|edge| edge.name() == name)
    }

    /// Whether a bar at this edge is vertical.
    pub fn is_side(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }
}

/// One bar. Its boxes go from the start, which is on the left or at the top of a side bar, to the end.
#[derive(Debug, Clone, PartialEq)]
pub struct Bar {
    pub edge: Edge,
    /// Whether a side bar is four characters wide instead of two.
    pub is_wide: bool,
    pub start: Vec<PillBox>,
    pub center: Vec<PillBox>,
    pub end: Vec<PillBox>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PillBox {
    pub name: String,
    /// Which way the box's cards grow, if the config says so: "left", "right" or "center".
    pub cards_open_towards: Option<String>,
    /// Whether this box, or a pill in it, is placed in the middle of the screen.
    pub is_anchor: bool,
    pub pills: Vec<Pill>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pill {
    pub name: String,
    /// Whether the pill is hidden while another box in the row has a pinned card.
    pub is_hidden_by_pinned_card: bool,
    /// Whether the pill asks for its box to be placed in the middle of the screen.
    pub is_anchor: bool,
    /// The settings that the user has written. The defaults for the others are in the pill's own config file.
    pub settings: Object,
}

/// Returns the bars of one screen, or none if the screen shouldn't have a bar. `config` is the whole config.
/// `mode_rows` is what a mode uses instead of the rows, on every screen, and `false` means no bar.
pub fn bars_on_screen(config: &Object, screen: &str, mode_rows: Option<&Json>) -> Vec<Bar> {
    let screen_entry = config.get("monitors").and_then(|monitors| monitors.get(screen));
    if [screen_entry, mode_rows].contains(&Some(&Json::Bool(false))) {
        return Vec::new();
    }
    let screen_entry = screen_entry.and_then(Json::as_object);
    // An entry for a screen that has only "barEdge" keeps the usual rows, but puts them at its own edge.
    let empty_object = Object::new();
    let mode_rows = mode_rows.and_then(Json::as_object);
    let rows_config = mode_rows
        .or(screen_entry.filter(|screen_entry| has_rows(screen_entry)))
        .or_else(|| config.get("bar")?.as_object())
        .unwrap_or(&empty_object);
    let read_edge = |value: Option<&Json>| value.and_then(Json::as_str).and_then(Edge::from_name);
    let default_edge = read_edge(screen_entry.and_then(|screen_entry| screen_entry.get("barEdge")))
        .or_else(|| read_edge(config.get("barEdge")))
        .unwrap_or(Edge::Top);

    let rows_at = |edge: Edge| {
        if edge.is_side() { rows_config.get("side")?.get(edge.name()) } else { rows_config.get(edge.name()) }?
            .as_object()
    };
    let mut edges: Vec<Edge> = Edge::ALL.into_iter().filter(|edge| rows_at(*edge).is_some()).collect();
    // Rows that aren't under an edge go to "barEdge", unless that edge has rows of its own.
    let has_rows_without_edge = ROWS.iter().any(|row| rows_config.get(*row).is_some_and(Json::is_array));
    if (has_rows_without_edge && !edges.contains(&default_edge)) || edges.is_empty() {
        edges.push(default_edge);
    }
    edges.sort_by_key(|edge| Edge::ALL.iter().position(|other| other == edge));
    edges
        .into_iter()
        .map(|edge| {
            let edge_rows = rows_at(edge);
            let row_names = if edge_rows.is_some() && edge.is_side() { SIDE_ROWS } else { ROWS };
            let [start, center, end] =
                row_names.map(|row| read_boxes(edge_rows.unwrap_or(rows_config).get(row)));
            let width = edge_rows.and_then(|rows| rows.get("width")).or_else(|| config.get("barWidth"));
            let is_wide = edge.is_side() && width.and_then(Json::as_str) == Some("wide");
            Bar { edge, is_wide, start, center, end }
        })
        .collect()
}

/// Returns the pills in `"services"`, which run without being on the bar.
pub fn service_pills(config: &Object) -> Vec<Pill> {
    config.get("services").and_then(Json::as_array).into_iter().flatten().filter_map(read_pill).collect()
}

/// Returns `"services"` with the pill's entry added, if the pill isn't there already. If `entry` is `None`,
/// the pill is removed instead. Returns `None` if the list becomes empty.
pub fn with_service(config: &Object, name: &str, entry: Option<Json>) -> Option<Json> {
    let mut services = config.get("services").and_then(Json::as_array).cloned().unwrap_or_default();
    let is_this_pill = |entry: &Json| read_pill(entry).is_some_and(|pill| pill.name == name);
    match entry {
        None => services.retain(|entry| !is_this_pill(entry)),
        Some(entry) if !services.iter().any(is_this_pill) => services.push(entry),
        Some(_) => {}
    }
    (!services.is_empty()).then_some(Json::Array(services))
}

/// Reads the boxes in a row. `"name"` is a pill in a box of its own, and `{"name": {…}}` is the same with
/// settings. `{"name": […]}` is a named box with several pills in it.
fn read_boxes(row: Option<&Json>) -> Vec<PillBox> {
    let entries = row.and_then(Json::as_array).map(Vec::as_slice).unwrap_or_default();
    let read_box = |entry: &Json| {
        if let Some((name, list)) =
            entry.as_object().and_then(|object| object.iter().find_map(|(k, v)| Some((k, v.as_array()?))))
        {
            let pills: Vec<Pill> = list.iter().filter_map(read_pill).collect();
            return Some(PillBox {
                name: name.clone(),
                cards_open_towards: text_value(entry.get("cardsOpenTowards")),
                is_anchor: is_true(entry.get("anchor")) || pills.iter().any(|pill| pill.is_anchor),
                pills,
            });
        }
        let pill = read_pill(entry)?;
        let cards_open_towards =
            text_value(entry.get(&pill.name).and_then(|settings| settings.get("cardsOpenTowards")));
        Some(PillBox {
            name: pill.name.clone(),
            cards_open_towards,
            is_anchor: pill.is_anchor,
            pills: vec![pill],
        })
    };
    entries.iter().filter_map(read_box).collect()
}

/// Reads a pill's entry. Returns `None` and logs a warning if the entry isn't valid.
pub(crate) fn read_pill(entry: &Json) -> Option<Pill> {
    let (name, mut settings) = match entry {
        Json::String(name) => (name.clone(), Object::new()),
        Json::Object(object) if object.len() == 1 => {
            let (name, settings) = object.iter().next()?;
            (name.clone(), settings.as_object().cloned().unwrap_or_default())
        }
        _ => (String::new(), Object::new()),
    };
    if name.is_empty() {
        log::warn!("config: {entry} isn't a pill: \"name\" or {{\"name\": {{settings}}}}");
        return None;
    }
    let (yields_to_pinned_card, is_anchor) =
        (is_true(settings.get("hiddenByCards")), is_true(settings.get("anchor")));
    settings = settings_of_pill(&settings);
    Some(Pill { name, is_hidden_by_pinned_card: yields_to_pinned_card, is_anchor, settings })
}

/// Returns the settings in an entry that belong to the pill, without those that belong to the box.
pub fn settings_of_pill(entry: &Object) -> Object {
    let box_settings = ["hiddenByCards", "anchor", "cardsOpenTowards"];
    entry
        .iter()
        .filter(|(key, _)| !box_settings.contains(&key.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

fn is_true(value: Option<&Json>) -> bool {
    value.and_then(Json::as_bool) == Some(true)
}

fn text_value(value: Option<&Json>) -> Option<String> {
    value.and_then(Json::as_str).map(Into::into)
}
