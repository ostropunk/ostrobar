//! Which bars a screen has, and the boxes on them, from the config's "bar" and "monitors".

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

    /// Whether its bar runs downwards.
    pub fn is_side(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }
}

/// One bar: the boxes from its start (left, or top on a side) to its end.
#[derive(Debug, Clone, PartialEq)]
pub struct Bar {
    pub edge: Edge,
    /// A side bar four characters wide instead of two.
    pub wide: bool,
    pub start: Vec<PillBox>,
    pub center: Vec<PillBox>,
    pub end: Vec<PillBox>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PillBox {
    pub name: String,
    /// Which way its cards grow, when the config says: "left", "right" or "center".
    pub grow: Option<String>,
    /// This box is the one in the middle of the screen, or the pill in it that says so.
    pub anchor: bool,
    pub pills: Vec<Pill>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pill {
    pub name: String,
    /// Steps aside while another box in the row is pinned open.
    pub yields: bool,
    pub anchor: bool,
    /// What the user set; its defaults are the pill's own.
    pub settings: Object,
}

/// The bars of one screen. `data` is the whole config; none when the screen is to be without. `over`: what a mode has in
/// the rows' place, on every screen (`false`: no bar).
pub fn bars(data: &Object, screen: &str, over: Option<&Json>) -> Vec<Bar> {
    let own = data.get("monitors").and_then(|m| m.get(screen));
    if [own, over].contains(&Some(&Json::Bool(false))) {
        return Vec::new();
    }
    let own = own.and_then(Json::as_object);
    // a screen's entry with only "barEdge" keeps the bar's rows, on its own edge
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
    // rows given straight go to "barEdge", unless that edge has rows of its own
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

/// The pills kept only for what they give without being on the bar (`"services"`).
pub fn services(data: &Object) -> Vec<Pill> {
    data.get("services").and_then(Json::as_array).into_iter().flatten().filter_map(pill).collect()
}

/// That list with a pill's entry, if it isn't in it, or without the pill. None: nobody's in it.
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

/// A row: `"name"` is a pill in a box of its own, `{"name": […]}` a named box with pills in it, and
/// `{"name": {…}}` a pill with settings, in a box of its own.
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

/// A pill's entry; none (and logged) when it isn't one.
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

/// A pill's own settings in its entry: not those that are the box's.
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
