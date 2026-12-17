//! The parts most views are made of.

use ostrobar_protocol::{
    look::{Align, Color, TextSize},
    node::{Kind, Node},
};

/// One under the other, as wide as the card.
pub fn column(gap: f32, children: Vec<Node>) -> Node {
    aligned(gap, Align::Fill, children)
}

/// One under the other, each as wide as it is.
pub fn aligned(gap: f32, align: Align, children: Vec<Node>) -> Node {
    Kind::Column { gap, align, children }.into()
}

/// Side by side.
pub fn line(gap: f32, children: Vec<Node>) -> Node {
    Kind::Line { gap, align: Align::Center, wrap: false, children }.into()
}

/// `color`: one of the theme's, by name.
pub fn text(text: impl Into<String>, size: TextSize, color: &str) -> Node {
    Kind::Text { text: text.into(), size, color: Some(Color::theme(color)), bold: false, wrap: false }.into()
}

pub fn bold(text: impl Into<String>, size: TextSize, color: &str) -> Node {
    Kind::Text { text: text.into(), size, color: Some(Color::theme(color)), bold: true, wrap: false }.into()
}

/// Small text over several lines.
pub fn small(text: impl Into<String>, color: &str) -> Node {
    let color = Some(Color::theme(color));
    Kind::Text { text: text.into(), size: TextSize::Small, color, bold: false, wrap: true }.into()
}

pub fn glyph(icon: &str, size: TextSize, color: &str) -> Node {
    Kind::Glyph { icon: icon.into(), size, color: Some(Color::theme(color)) }.into()
}

pub fn button(label: impl Into<String>, icon: &str, action: &str) -> Node {
    Kind::Button { label: label.into(), icon: icon.into(), action: action.into(), accent: false }.into()
}

/// Its first letter a capital.
pub fn capital(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}
