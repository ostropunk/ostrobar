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

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|e| e.name() == name)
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
    pub wide: bool,
    pub start: Vec<PillBox>,
    pub center: Vec<PillBox>,
    pub end: Vec<PillBox>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PillBox {
    pub name: String,
    /// Which way the box's cards grow, if the config says so: "left", "right" or "center".
    pub grow: Option<String>,
    /// Whether this box, or a pill in it, is placed in the middle of the screen.
    pub anchor: bool,
    pub pills: Vec<Pill>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pill {
    pub name: String,
    /// Whether the pill is hidden while another box in the row has a pinned card.
    pub yields: bool,
    /// Whether the pill asks for its box to be placed in the middle of the screen.
    pub anchor: bool,
    /// The settings that the user has written. The defaults for the others are in the pill's own config file.
    pub settings: Object,
}

/// Returns the bars of one screen, or none if the screen shouldn't have a bar. `data` is the whole config.
/// `over` is what a mode uses instead of the rows, on every screen, and `false` means no bar.
pub fn bars(data: &Object, screen: &str, over: Option<&Json>) -> Vec<Bar> {
    let own = data.get("monitors").and_then(|m| m.get(screen));
    if [own, over].contains(&Some(&Json::Bool(false))) {
        return Vec::new();
    }
    let own = own.and_then(Json::as_object);
    // An entry for a screen that has only "barEdge" keeps the usual rows, but puts them at its own edge.
    let nothing = Object::new();
    let over = over.and_then(Json::as_object);
    let layout =
        over.or(own.filter(|own| has_rows(own))).or_else(|| data.get("bar")?.as_object()).unwrap_or(&nothing);
    let edge = |from: Option<&Json>| from.and_then(Json::as_str).and_then(Edge::named);
    let straight =
        edge(own.and_then(|o| o.get("barEdge"))).or_else(|| edge(data.get("barEdge"))).unwrap_or(Edge::Top);

    let rows = |edge: Edge| {
        if edge.is_side() { layout.get("side")?.get(edge.name()) } else { layout.get(edge.name()) }?
            .as_object()
    };
    let mut edges: Vec<Edge> = Edge::ALL.into_iter().filter(|e| rows(*e).is_some()).collect();
    // Rows that aren't under an edge go to "barEdge", unless that edge has rows of its own.
    let given = ROWS.iter().any(|r| layout.get(*r).is_some_and(Json::is_array));
    if (given && !edges.contains(&straight)) || edges.is_empty() {
        edges.push(straight);
    }
    edges.sort_by_key(|e| Edge::ALL.iter().position(|a| a == e));
    edges
        .into_iter()
        .map(|edge| {
            let own = rows(edge);
            let names = if own.is_some() && edge.is_side() { SIDE_ROWS } else { ROWS };
            let [start, center, end] = names.map(|r| boxes(own.unwrap_or(layout).get(r)));
            let width = own.and_then(|o| o.get("width")).or_else(|| data.get("barWidth"));
            let wide = edge.is_side() && width.and_then(Json::as_str) == Some("wide");
            Bar { edge, wide, start, center, end }
        })
        .collect()
}

/// Returns the pills in `"services"`, which run without being on the bar.
pub fn services(data: &Object) -> Vec<Pill> {
    data.get("services").and_then(Json::as_array).into_iter().flatten().filter_map(pill).collect()
}

/// Returns `"services"` with the pill's entry added, if the pill isn't there already. If `entry` is `None`,
/// the pill is removed instead. Returns `None` if the list becomes empty.
pub fn with_service(data: &Object, name: &str, entry: Option<Json>) -> Option<Json> {
    let mut all = data.get("services").and_then(Json::as_array).cloned().unwrap_or_default();
    let is_its = |entry: &Json| pill(entry).is_some_and(|pill| pill.name == name);
    match entry {
        None => all.retain(|entry| !is_its(entry)),
        Some(entry) if !all.iter().any(is_its) => all.push(entry),
        Some(_) => {}
    }
    (!all.is_empty()).then_some(Json::Array(all))
}

/// Reads the boxes in a row. `"name"` is a pill in a box of its own, and `{"name": {…}}` is the same with
/// settings. `{"name": […]}` is a named box with several pills in it.
fn boxes(row: Option<&Json>) -> Vec<PillBox> {
    let entries = row.and_then(Json::as_array).map(Vec::as_slice).unwrap_or_default();
    let boxed = |entry: &Json| {
        if let Some((name, list)) =
            entry.as_object().and_then(|o| o.iter().find_map(|(k, v)| Some((k, v.as_array()?))))
        {
            let pills: Vec<Pill> = list.iter().filter_map(pill).collect();
            return Some(PillBox {
                name: name.clone(),
                grow: text(entry.get("grow")),
                anchor: is_true(entry.get("anchor")) || pills.iter().any(|p| p.anchor),
                pills,
            });
        }
        let one = pill(entry)?;
        let grow = text(entry.get(&one.name).and_then(|s| s.get("grow")));
        Some(PillBox { name: one.name.clone(), grow, anchor: one.anchor, pills: vec![one] })
    };
    entries.iter().filter_map(boxed).collect()
}

/// Reads a pill's entry. Returns `None` and logs a warning if the entry isn't valid.
pub(crate) fn pill(entry: &Json) -> Option<Pill> {
    let (name, mut settings) = match entry {
        Json::String(name) => (name.clone(), Object::new()),
        Json::Object(o) if o.len() == 1 => {
            let (name, settings) = o.iter().next()?;
            (name.clone(), settings.as_object().cloned().unwrap_or_default())
        }
        _ => (String::new(), Object::new()),
    };
    if name.is_empty() {
        log::warn!("config: {entry} isn't a pill: \"name\" or {{\"name\": {{settings}}}}");
        return None;
    }
    let (yields, anchor) = (is_true(settings.get("yields")), is_true(settings.get("anchor")));
    settings = own_settings(&settings);
    Some(Pill { name, yields, anchor, settings })
}

/// Returns the settings in an entry that belong to the pill, without those that belong to the box.
pub fn own_settings(entry: &Object) -> Object {
    let boxes = ["yields", "anchor", "grow"];
    entry
        .iter()
        .filter(|(key, _)| !boxes.contains(&key.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

fn is_true(v: Option<&Json>) -> bool {
    v.and_then(Json::as_bool) == Some(true)
}

fn text(v: Option<&Json>) -> Option<String> {
    v.and_then(Json::as_str).map(Into::into)
}
