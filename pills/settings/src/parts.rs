//! The parts the pages are made of.

use ostrobar_pill::Words;
use ostrobar_protocol::{
    drawing::{Fill, Paint, Shape},
    look::{Align, Color, TextSize},
    node::{Choice, Kind, Node},
};

pub fn column(gap: f32, children: Vec<Node>) -> Node {
    Kind::Column { gap, align: Align::Fill, children }.into()
}

pub fn line(gap: f32, children: Vec<Node>) -> Node {
    Kind::Line { gap, align: Align::Center, wrap: false, children }.into()
}

pub fn heading(text: String) -> Node {
    Kind::Heading { text }.into()
}

pub fn text(text: String, color: &str, bold: bool) -> Node {
    let color = Some(Color::theme(color));
    Kind::Text { text, size: TextSize::Body, color, bold, wrap: false }.into()
}

/// Help under a setting.
pub fn faint(said: String) -> Node {
    small(said, "textFaint")
}

pub fn small(text: String, color: &str) -> Node {
    let color = Some(Color::theme(color));
    Kind::Text { text, size: TextSize::Small, color, bold: false, wrap: true }.into()
}

/// A line with something at its end; one to click when it has an action.
pub fn row(label: &str, value: String, icon: &str, action: String) -> Node {
    let id = format!("row {label} {action}");
    let action = Some(action).filter(|a| !a.is_empty());
    Node::from(Kind::Row { label: label.into(), value, icon: icon.into(), color: None, action }).id(id)
}

pub fn field(label: String, placeholder: String, text: String, action: &str) -> Node {
    Node::from(Kind::TextField { label, placeholder, text, action: action.into(), edited: None }).id(action)
}

pub fn button(label: String, icon: &str, action: &str) -> Node {
    Kind::Button { label, icon: icon.into(), action: action.into(), accent: false }.into()
}

pub fn chip(label: String, icon: &str, on: bool, action: String) -> Node {
    Kind::Chip { label, icon: icon.into(), on, action }.into()
}

pub fn toggle(label: String, on: bool, action: &str) -> Node {
    Node::from(Kind::Toggle { label, icon: String::new(), on, action: action.into() }).id(action)
}

/// One of some, each by its value and what it's called.
pub fn choice(label: String, options: Vec<(String, String)>, value: &str, action: &str) -> Node {
    let options = options.into_iter().map(|(value, label)| Choice { value, label }).collect();
    Node::from(Kind::DropDown { label, options, value: value.into(), action: action.into() }).id(action)
}

/// A number, in words on the right; back to the theme's when it's the user's own.
pub fn slider(words: &Words, label: String, at: &crate::Size, unit: &str, step: f64) -> Node {
    let action = format!("size:{}", at.key);
    let slider = Kind::Slider {
        label: label.clone(),
        value: at.value,
        min: at.least,
        max: at.most,
        step,
        text: Some(format!("{} {unit}", at.value)),
        color: None,
        action: action.clone(),
    };
    let mut parts = vec![Node::from(slider).id(action).grow()];
    if at.own {
        let said = format!("{label}: {}", words.t("reset", &[]));
        parts.push(button(String::new(), "restart", &format!("reset:{}", at.key)).spoken(said));
    }
    line(1.0, parts).id(format!("row:{}", at.key))
}

/// A theme at a glance: its background with its hues on it.
pub fn swatch(colors: &std::collections::BTreeMap<String, String>) -> Node {
    let color = |name: &str| colors.get(name).map(|hex| Color::Data { data: hex.clone() });
    let fill = |name: &str| Paint { fill: color(name).map(Fill::Color), ..Paint::default() };
    let border = Paint { stroke: color("border"), stroke_width: Some(1.0), ..fill("bg") };
    let mut shapes =
        vec![Shape::Rect { x: 0.5, y: 0.5, width: 57.0, height: 17.0, radius: 8.5, paint: border }];
    for (i, hue) in ["red", "yellow", "green", "aqua", "blue", "purple"].iter().enumerate() {
        shapes.push(Shape::Circle { x: 9.0 + 8.0 * i as f32, y: 9.0, radius: 3.0, paint: fill(hue) });
    }
    Node::from(Kind::Drawing { width: 58.0, height: 18.0, shapes, areas: Vec::new() }).spoken("")
}
