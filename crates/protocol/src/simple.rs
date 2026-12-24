//! The simple form, for small pills in Python. Each line that the pill prints is everything it shows. Here it
//! is turned into a tab and a peek. A pill uses the simple form unless its `<Name>Config.json` has `"api":
//! 1`.
//!
//! The simple form is forgiving: a field can be missing, and a number works where a text is expected.

use crate::{
    look::{Align, COLORS, CardWidth, Color, TextSize, is_hex_color},
    message::{ElementValue, PointerButton, ToPill},
    node::{Kind, Node},
    view::{Part, Style, View},
};
use serde_json::{Map, Value as Json, json};

#[derive(Debug, Clone, PartialEq)]
pub struct SimpleViews {
    /// The tab. With `None`, there is nothing to show, and the pill is removed from the bar.
    pub tab: Option<View>,
    /// The card. With `None`, there is no card, so a left click is sent to the pill.
    pub peek: Option<View>,
}

/// Reads a line from the pill. `pill` is the name of its folder, and is used if the pill doesn't say what it
/// is called.
pub fn read_views(line: &str, pill: &str) -> Result<SimpleViews, String> {
    let parse_result = match serde_json::from_str(line) {
        Ok(Json::Object(fields)) => fields,
        Ok(Json::Null) => Map::new(),
        Ok(_) => return Err("not a JSON object".into()),
        Err(e) => return Err(format!("not JSON: {e}")),
    };
    let card = parse_result.get("card").and_then(Json::as_object);
    let title = card.map(|fields| text_or_empty(fields, "title")).unwrap_or_default();
    let name = [text_or_empty(&parse_result, "name"), title.clone(), pill.into()]
        .into_iter()
        .find(|candidate| !candidate.is_empty());
    let name = name.unwrap_or_default();

    let (icon, tab_text) = (text_or_empty(&parse_result, "icon"), text_or_empty(&parse_result, "text"));
    let is_shown = !is_truthy(&parse_result, "hidden") && !(icon.is_empty() && tab_text.is_empty());
    let mut children = Vec::new();
    if !icon.is_empty() {
        children.push(
            Kind::Glyph { icon, size: TextSize::Body, color: read_color(&parse_result), breathes: false }
                .into(),
        );
    }
    if !tab_text.is_empty() {
        children.push(plain_text(tab_text).into());
    }
    let root = Kind::Line { gap: 1.5, align: Align::Center, wrap: false, children }.into();
    Ok(SimpleViews {
        tab: is_shown.then(|| make_view(root, name, CardWidth::default())),
        peek: card.map(|card| {
            let items = objects_in(card, "items")
                .enumerate()
                .map(|(i, fields)| read_item(fields, "text", &format!("item{i}")));
            let root = Kind::Column { gap: 1.5, align: Align::Fill, children: items.collect() };
            make_view(
                root.into(),
                if title.is_empty() { pill.into() } else { title },
                read_width(card.get("width")),
            )
        }),
    })
}

/// Returns the line that the pill gets for a message, or `None` if the simple form has nothing like it.
pub fn event_line(message: &ToPill) -> Option<String> {
    let event = match message {
        ToPill::Opened { part: Part::Peek | Part::Full, .. } => json!({"event": "open"}),
        ToPill::Click { button, .. } => {
            let button_name = match button {
                PointerButton::Left => "left",
                PointerButton::Middle => "middle",
                PointerButton::Right => "right",
            };
            json!({"event": "click", "button": button_name})
        }
        ToPill::Action { action, value, .. } => {
            let mut event = json!({"event": "action", "action": action});
            if let Some(value) = value {
                event["value"] = match value {
                    ElementValue::Bool(is_on) => json!(is_on),
                    ElementValue::Number(number) => number_json(*number),
                    ElementValue::Text(text) => json!(text),
                    // The simple form has no secret field.
                    ElementValue::Secret { .. } => return None,
                };
            }
            event
        }
        _ => return None,
    };
    Some(event.to_string())
}

/// Writes a whole number without ".0", because 5 and 5.0 aren't the same in Python: `range` only takes the
/// first, and the second gives "5.0 %".
#[allow(clippy::cast_possible_truncation)]
fn number_json(number: f64) -> Json {
    if number.fract() == 0.0 && number.abs() < 1e15 { json!(number as i64) } else { json!(number) }
}

fn make_view(root: Node, name: String, width: CardWidth) -> View {
    View { root, name, width, style: Style::Card, focus: None }
}

/// Reads an item of the card. Its position becomes its id. Each line has the whole card, so an item in the
/// same position counts as the same one. The bar can then keep a slider that is being moved, and the place of
/// the keyboard.
fn read_item(fields: &Map<String, Json>, default_type: &str, id: &str) -> Node {
    let type_name = fields.get("type").and_then(Json::as_str).unwrap_or(default_type);
    let kind = match type_name {
        "heading" => Kind::Heading { text: text_or_empty(fields, "text") },
        "row" => read_row(fields),
        "bar" => Kind::Meter {
            label: text_or_empty(fields, "label"),
            value: number_or(fields, "value", 0.0).clamp(0.0, 1.0),
            text: optional_text(fields, "text"),
            color: read_color(fields),
        },
        "buttons" => {
            let children = objects_in(fields, "buttons").map(read_button).collect();
            Kind::Line { gap: 1.5, align: Align::Start, wrap: true, children }
        }
        "separator" => Kind::Separator,
        "toggle" => Kind::Toggle {
            label: text_or_empty(fields, "label"),
            icon: text_or_empty(fields, "icon"),
            on: is_truthy(fields, "on"),
            action: text_or_empty(fields, "action"),
        },
        "slider" => Kind::Slider {
            label: text_or_empty(fields, "label"),
            value: number_or(fields, "value", 0.0),
            min: number_or(fields, "min", 0.0),
            max: number_or(fields, "max", 100.0),
            step: Some(number_or(fields, "step", 1.0)).filter(|step| *step != 0.0).unwrap_or(1.0),
            text: optional_text(fields, "text"),
            color: read_color(fields),
            live: false,
            action: text_or_empty(fields, "action"),
        },
        "list" => {
            let items = objects_in(fields, "items").enumerate();
            // The simple form has no lists inside lists. Whatever such a list contains is shown as a row.
            let children = items.map(|(i, fields)| match fields.get("type").and_then(Json::as_str) {
                Some("list") => Node::from(read_row(fields)).id(format!("{id}.{i}")),
                _ => read_item(fields, "row", &format!("{id}.{i}")),
            });
            let column = Kind::Column { gap: 0.0, align: Align::Fill, children: children.collect() };
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let visible_rows = number_or(fields, "show", 8.0).clamp(1.0, 1000.0) as u16;
            Kind::Scroll { rows: visible_rows, end: false, child: Box::new(column.into()) }
        }
        _ => read_paragraph(fields),
    };
    Node { id: Some(id.into()), spoken: optional_text(fields, "spoken"), ..kind.into() }
}

fn plain_text(text: String) -> Kind {
    Kind::Text { text, size: TextSize::Body, color: None, bold: false, wrap: false }
}

fn read_paragraph(fields: &Map<String, Json>) -> Kind {
    let style = text_or_empty(fields, "style");
    let style_color = match style.as_str() {
        "dim" => Some(Color::theme("textDim")),
        "soft" => Some(Color::theme("textSoft")),
        _ => None,
    };
    Kind::Text {
        text: text_or_empty(fields, "text"),
        size: TextSize::Body,
        color: read_color(fields).or(style_color),
        bold: style == "bold",
        wrap: true,
    }
}

fn read_row(fields: &Map<String, Json>) -> Kind {
    Kind::Row {
        label: text_or_empty(fields, "label"),
        value: text_or_empty(fields, "value"),
        icon: text_or_empty(fields, "icon"),
        app: String::new(),
        color: read_color(fields),
        action: optional_text(fields, "action").filter(|action| !action.is_empty()),
    }
}

/// If the button has no action, its label is used.
fn read_button(fields: &Map<String, Json>) -> Node {
    let (label, icon) = (text_or_empty(fields, "label"), text_or_empty(fields, "icon"));
    let action = optional_text(fields, "action").unwrap_or_else(|| label.clone());
    let kind =
        Kind::Button { label, icon, action, accent: is_truthy(fields, "accent"), listens: String::new() };
    Node { spoken: optional_text(fields, "spoken"), ..kind.into() }
}

/// Reads the name of a theme colour, or "#rrggbb", which the full form only allows for data. With anything
/// else, the item gets its usual colour.
fn read_color(fields: &Map<String, Json>) -> Option<Color> {
    let name = text_or_empty(fields, "color");
    if is_hex_color(&name) {
        Some(Color::Data { data: name })
    } else {
        COLORS.contains(&name.as_str()).then(|| Color::theme(&name))
    }
}

/// Reads the name of a width, or picks the width nearest to a number of pixels.
fn read_width(width: Option<&Json>) -> CardWidth {
    const WIDTHS: [(&str, f64, CardWidth); 5] = [
        ("XS", 300.0, CardWidth::XS),
        ("S", 400.0, CardWidth::S),
        ("M", 600.0, CardWidth::M),
        ("L", 800.0, CardWidth::L),
        ("XL", 1000.0, CardWidth::XL),
    ];
    let width_entry = match width {
        Some(Json::String(name)) => WIDTHS.iter().find(|entry| entry.0 == name),
        Some(Json::Number(pixels)) => {
            let distance = |entry: &(&str, f64, CardWidth)| (entry.1 - pixels.as_f64().unwrap_or(0.0)).abs();
            WIDTHS.iter().min_by(|a, b| distance(a).total_cmp(&distance(b)))
        }
        _ => None,
    };
    width_entry.map_or(CardWidth::XS, |entry| entry.2)
}

fn objects_in<'a>(fields: &'a Map<String, Json>, key: &str) -> impl Iterator<Item = &'a Map<String, Json>> {
    fields.get(key).and_then(Json::as_array).into_iter().flatten().filter_map(Json::as_object)
}

/// Returns `None` if the field is missing or null.
fn optional_text(fields: &Map<String, Json>, key: &str) -> Option<String> {
    match fields.get(key)? {
        Json::Null => None,
        Json::String(text) => Some(text.clone()),
        other => Some(other.to_string()),
    }
}

fn text_or_empty(fields: &Map<String, Json>, key: &str) -> String {
    optional_text(fields, key).unwrap_or_default()
}

fn number_or(fields: &Map<String, Json>, key: &str, fallback: f64) -> f64 {
    match fields.get(key) {
        Some(Json::Number(number)) => number.as_f64(),
        Some(Json::String(text)) => text.trim().parse().ok().filter(|number: &f64| number.is_finite()),
        _ => None,
    }
    .unwrap_or(fallback)
}

fn is_truthy(fields: &Map<String, Json>, key: &str) -> bool {
    match fields.get(key) {
        None | Some(Json::Null) => false,
        Some(Json::Bool(value)) => *value,
        Some(Json::Number(number)) => number.as_f64() != Some(0.0),
        Some(Json::String(text)) => !text.is_empty(),
        Some(_) => true,
    }
}
