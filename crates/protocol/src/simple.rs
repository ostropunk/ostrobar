//! The simple form, for small pills in Python. Each line that the pill prints is everything it shows. Here it
//! is turned into a tab and a peek. A pill uses the simple form unless its `<Name>Config.json` has `"api":
//! 1`.
//!
//! The simple form is forgiving: a field can be missing, and a number works where a text is expected.

use crate::{
    look::{Align, COLORS, CardWidth, Color, TextSize, is_hex},
    message::{PointerButton, ToPill, Value},
    node::{Kind, Node},
    view::{Part, Style, View},
};
use serde_json::{Map, Value as Json, json};

#[derive(Debug, Clone, PartialEq)]
pub struct Simple {
    /// The tab. With `None`, there is nothing to show, and the pill is removed from the bar.
    pub tab: Option<View>,
    /// The card. With `None`, there is no card, so a left click is sent to the pill.
    pub peek: Option<View>,
}

/// Reads a line from the pill. `pill` is the name of its folder, and is used if the pill doesn't say what it
/// is called.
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

/// Returns the line that the pill gets for a message, or `None` if the simple form has nothing like it.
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
                    // The simple form has no secret field.
                    Value::Secret { .. } => return None,
                };
            }
            said
        }
        _ => return None,
    };
    Some(said.to_string())
}

/// Writes a whole number without ".0", because 5 and 5.0 aren't the same in Python: `range` only takes the
/// first, and the second gives "5.0 %".
#[allow(clippy::cast_possible_truncation)]
fn number(n: f64) -> Json {
    if n.fract() == 0.0 && n.abs() < 1e15 { json!(n as i64) } else { json!(n) }
}

fn part(root: Node, name: String, width: CardWidth) -> View {
    View { root, name, width, style: Style::Card, focus: None }
}

/// Reads an item of the card. Its position becomes its id. Each line has the whole card, so an item in the
/// same position counts as the same one. The bar can then keep a slider that is being moved, and the place of
/// the keyboard.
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
            // The simple form has no lists inside lists. Whatever such a list contains is shown as a row.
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

/// If the button has no action, its label is used.
fn button(d: &Map<String, Json>) -> Node {
    let (label, icon) = (text(d, "label"), text(d, "icon"));
    let action = given(d, "action").unwrap_or_else(|| label.clone());
    let kind = Kind::Button { label, icon, action, accent: truthy(d, "accent"), listens: String::new() };
    Node { spoken: given(d, "spoken"), ..kind.into() }
}

/// Reads the name of a theme colour, or "#rrggbb", which the full form only allows for data. With anything
/// else, the item gets its usual colour.
fn color(d: &Map<String, Json>) -> Option<Color> {
    let name = text(d, "color");
    if is_hex(&name) {
        Some(Color::Data { data: name })
    } else {
        COLORS.contains(&name.as_str()).then(|| Color::theme(&name))
    }
}

/// Reads the name of a width, or picks the width nearest to a number of pixels.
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

/// Returns `None` if the field is missing or null.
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
