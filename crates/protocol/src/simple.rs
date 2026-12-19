//! The simple form: what a pill.py written for the QML bar prints and reads. Each line it prints is all
//! it shows; here it becomes a tab and a peek. A pill speaks this unless its `<Name>Config.json`
//! has `"api": 1`.
//!
//! It's read as leniently as before: a number where a text belongs is fine, and so is a missing field.

use crate::{
    look::{Align, COLORS, CardWidth, Color, TextSize, is_hex},
    message::{PointerButton, ToPill, Value},
    node::{Kind, Node},
    view::{Part, Style, View},
};
use serde_json::{Map, Value as Json, json};

#[derive(Debug, Clone, PartialEq)]
pub struct Simple {
    /// None: nothing to show, the pill goes off the bar.
    pub tab: Option<View>,
    /// None: no card, so a left click goes to the pill.
    pub peek: Option<View>,
}

/// A line from the pill. `pill` is its folder's name, for when it doesn't say what it's called.
pub fn read(line: &str, pill: &str) -> Result<Simple, String> {
    let said = match serde_json::from_str(line) {
        Ok(Json::Object(said)) => said,
        Ok(Json::Null) => Map::new(),
        Ok(_) => return Err("not a JSON object".into()),
        Err(e) => return Err(format!("not JSON: {e}")),
    };
    let card = said.get("card").and_then(Json::as_object);
    let title = card.map(|c| text(c, "title")).unwrap_or_default();
    let name = [text(&said, "name"), title.clone(), pill.into()].into_iter().find(|n| !n.is_empty());
    let name = name.unwrap_or_default();

    let (icon, words) = (text(&said, "icon"), text(&said, "text"));
    let shown = !truthy(&said, "hidden") && !(icon.is_empty() && words.is_empty());
    let mut children = Vec::new();
    if !icon.is_empty() {
        children
            .push(Kind::Glyph { icon, size: TextSize::Body, color: color(&said), breathes: false }.into());
    }
    if !words.is_empty() {
        children.push(plain(words).into());
    }
    let root = Kind::Line { gap: 1.5, align: Align::Center, wrap: false, children }.into();
    Ok(Simple {
        tab: shown.then(|| part(root, name, CardWidth::default())),
        peek: card.map(|card| {
            let items = objects(card, "items").enumerate().map(|(i, d)| item(d, "text", &format!("item{i}")));
            let root = Kind::Column { gap: 1.5, align: Align::Fill, children: items.collect() };
            part(root.into(), if title.is_empty() { pill.into() } else { title }, width(card.get("width")))
        }),
    })
}

/// The line the pill gets for a message, if it's one the simple form has.
pub fn event(message: &ToPill) -> Option<String> {
    let said = match message {
        ToPill::Opened { part: Part::Peek | Part::Full, .. } => json!({"event": "open"}),
        ToPill::Click { button, .. } => {
            let button = match button {
                PointerButton::Left => "left",
                PointerButton::Middle => "middle",
                PointerButton::Right => "right",
            };
            json!({"event": "click", "button": button})
        }
        ToPill::Action { action, value, .. } => {
            let mut said = json!({"event": "action", "action": action});
            if let Some(value) = value {
                said["value"] = match value {
                    Value::Bool(on) => json!(on),
                    Value::Number(n) => number(*n),
                    Value::Text(text) => json!(text),
                    // the simple form has no secret field
                    Value::Secret { .. } => return None,
                };
            }
            said
        }
        _ => return None,
    };
    Some(said.to_string())
}

/// A whole number without ".0", as it was: in Python 5 and 5.0 aren't the same (`range`, "5 %").
#[allow(clippy::cast_possible_truncation)]
fn number(n: f64) -> Json {
    if n.fract() == 0.0 && n.abs() < 1e15 { json!(n as i64) } else { json!(n) }
}

fn part(root: Node, name: String, width: CardWidth) -> View {
    View { root, name, width, style: Style::Card, focus: None }
}

/// An item of the card. Its id is its place: each line is the whole card, and an item in the same place
/// is the same one to the bar (a slider being moved, the keyboard's place).
fn item(d: &Map<String, Json>, fallback: &str, id: &str) -> Node {
    let kind = d.get("type").and_then(Json::as_str).unwrap_or(fallback);
    let kind = match kind {
        "heading" => Kind::Heading { text: text(d, "text") },
        "row" => row(d),
        "bar" => Kind::Meter {
            label: text(d, "label"),
            value: float(d, "value", 0.0).clamp(0.0, 1.0),
            text: given(d, "text"),
            color: color(d),
        },
        "buttons" => {
            let children = objects(d, "buttons").map(button).collect();
            Kind::Line { gap: 1.5, align: Align::Start, wrap: true, children }
        }
        "separator" => Kind::Separator,
        "toggle" => Kind::Toggle {
            label: text(d, "label"),
            icon: text(d, "icon"),
            on: truthy(d, "on"),
            action: text(d, "action"),
        },
        "slider" => Kind::Slider {
            label: text(d, "label"),
            value: float(d, "value", 0.0),
            min: float(d, "min", 0.0),
            max: float(d, "max", 100.0),
            step: Some(float(d, "step", 1.0)).filter(|step| *step != 0.0).unwrap_or(1.0),
            text: given(d, "text"),
            color: color(d),
            live: false,
            action: text(d, "action"),
        },
        "list" => {
            let rows = objects(d, "items").enumerate();
            // a list in a list isn't in the simple form: its rows are rows, whatever they hold
            let children = rows.map(|(i, d)| match d.get("type").and_then(Json::as_str) {
                Some("list") => Node::from(row(d)).id(format!("{id}.{i}")),
                _ => item(d, "row", &format!("{id}.{i}")),
            });
            let column = Kind::Column { gap: 0.0, align: Align::Fill, children: children.collect() };
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let rows = float(d, "show", 8.0).clamp(1.0, 1000.0) as u16;
            Kind::Scroll { rows, end: false, child: Box::new(column.into()) }
        }
        _ => paragraph(d),
    };
    Node { id: Some(id.into()), spoken: given(d, "spoken"), ..kind.into() }
}

fn plain(text: String) -> Kind {
    Kind::Text { text, size: TextSize::Body, color: None, bold: false, wrap: false }
}

fn paragraph(d: &Map<String, Json>) -> Kind {
    let style = text(d, "style");
    let by_style = match style.as_str() {
        "dim" => Some(Color::theme("textDim")),
        "soft" => Some(Color::theme("textSoft")),
        _ => None,
    };
    Kind::Text {
        text: text(d, "text"),
        size: TextSize::Body,
        color: color(d).or(by_style),
        bold: style == "bold",
        wrap: true,
    }
}

fn row(d: &Map<String, Json>) -> Kind {
    Kind::Row {
        label: text(d, "label"),
        value: text(d, "value"),
        icon: text(d, "icon"),
        app: String::new(),
        color: color(d),
        action: given(d, "action").filter(|action| !action.is_empty()),
    }
}

/// Its action is its label when it has none.
fn button(d: &Map<String, Json>) -> Node {
    let (label, icon) = (text(d, "label"), text(d, "icon"));
    let action = given(d, "action").unwrap_or_else(|| label.clone());
    let kind = Kind::Button { label, icon, action, accent: truthy(d, "accent"), listens: String::new() };
    Node { spoken: given(d, "spoken"), ..kind.into() }
}

/// A theme colour by name, or "#rrggbb", which the full API only takes as data. One that's neither
/// gives the item its usual colour.
fn color(d: &Map<String, Json>) -> Option<Color> {
    let name = text(d, "color");
    if is_hex(&name) {
        Some(Color::Data { data: name })
    } else {
        COLORS.contains(&name.as_str()).then(|| Color::theme(&name))
    }
}

/// A standard width by name, or the one nearest to a number of pixels.
fn width(width: Option<&Json>) -> CardWidth {
    const WIDTHS: [(&str, f64, CardWidth); 5] = [
        ("XS", 300.0, CardWidth::XS),
        ("S", 400.0, CardWidth::S),
        ("M", 600.0, CardWidth::M),
        ("L", 800.0, CardWidth::L),
        ("XL", 1000.0, CardWidth::XL),
    ];
    let found = match width {
        Some(Json::String(name)) => WIDTHS.iter().find(|w| w.0 == name),
        Some(Json::Number(px)) => {
            let off = |w: &(&str, f64, CardWidth)| (w.1 - px.as_f64().unwrap_or(0.0)).abs();
            WIDTHS.iter().min_by(|a, b| off(a).total_cmp(&off(b)))
        }
        _ => None,
    };
    found.map_or(CardWidth::XS, |w| w.2)
}

fn objects<'a>(d: &'a Map<String, Json>, key: &str) -> impl Iterator<Item = &'a Map<String, Json>> {
    d.get(key).and_then(Json::as_array).into_iter().flatten().filter_map(Json::as_object)
}

/// None when it's missing or null.
fn given(d: &Map<String, Json>, key: &str) -> Option<String> {
    match d.get(key)? {
        Json::Null => None,
        Json::String(s) => Some(s.clone()),
        other => Some(other.to_string()),
    }
}

fn text(d: &Map<String, Json>, key: &str) -> String {
    given(d, key).unwrap_or_default()
}

fn float(d: &Map<String, Json>, key: &str, fallback: f64) -> f64 {
    match d.get(key) {
        Some(Json::Number(n)) => n.as_f64(),
        Some(Json::String(s)) => s.trim().parse().ok().filter(|n: &f64| n.is_finite()),
        _ => None,
    }
    .unwrap_or(fallback)
}

fn truthy(d: &Map<String, Json>, key: &str) -> bool {
    match d.get(key) {
        None | Some(Json::Null) => false,
        Some(Json::Bool(b)) => *b,
        Some(Json::Number(n)) => n.as_f64() != Some(0.0),
        Some(Json::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}
