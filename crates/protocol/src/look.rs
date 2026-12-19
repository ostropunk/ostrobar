//! How things look, said without a number of pixels or a fixed colour: the theme decides.

use serde::{Deserialize, Serialize};

/// The theme's colours by what they're for (roles), then its hues, for telling things apart.
pub const COLORS: [&str; 28] = [
    "bg",
    "bgRaised",
    "bgHigh",
    "bgSelect",
    "border",
    "text",
    "textSoft",
    "textDim",
    "textFaint",
    "textOnAccent",
    "accent",
    "highlight",
    "success",
    "warning",
    "error",
    "buttonText",
    "buttonHover",
    "focused",
    "urgent",
    "muted",
    "red",
    "orange",
    "yellow",
    "green",
    "aqua",
    "blue",
    "purple",
    "clear",
];

/// Steps of the theme's unit (4 px at 100 %) for gaps, margins and padding.
pub const STEPS: [f32; 9] = [0.0, 0.5, 1.0, 1.5, 2.0, 3.0, 4.0, 6.0, 8.0];

/// A colour: one of the theme's by name, or one that belongs to the data itself (a line's, a
/// calendar's): `{"data": "#1c6bba"}`. A bare `"#1c6bba"` is refused by [`crate::check`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Color {
    Theme(String),
    Data { data: String },
}

impl Color {
    pub fn theme(name: &str) -> Self {
        Self::Theme(name.into())
    }

    /// What's wrong with it, if anything is.
    pub fn problem(&self) -> Option<String> {
        match self {
            Self::Theme(name) if COLORS.contains(&name.as_str()) => None,
            Self::Theme(name) if name.starts_with('#') => Some(format!(
                "{name}: use a theme colour, or {{\"data\": \"{name}\"}} if it belongs to the data"
            )),
            Self::Theme(name) => Some(format!("no theme colour \"{name}\"")),
            Self::Data { data } if is_hex(data) => None,
            Self::Data { data } => Some(format!("\"{data}\" is not #rrggbb")),
        }
    }
}

pub(crate) fn is_hex(s: &str) -> bool {
    s.strip_prefix('#').is_some_and(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TextSize {
    Tiny,
    Small,
    #[default]
    Body,
    Medium,
    Title,
    /// For the one thing a card is about: the temperature, the timer.
    Display,
}

/// A card's or panel's width, in the theme's columns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CardWidth {
    XS,
    #[default]
    S,
    M,
    L,
    XL,
    /// All the screen has.
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
    /// As wide (or high) as there's room for.
    Fill,
}
