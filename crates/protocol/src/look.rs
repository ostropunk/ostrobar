//! Colours, sizes and positions as a pill names them. The theme decides the exact colours and the number of
//! pixels.

use serde::{Deserialize, Serialize};

/// The names of the theme's colours. First come those named after what they are used for, and then plain
/// hues, for telling things apart.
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

/// The steps that gaps, margins and padding can have, in units of 4 pixels at 100 %.
pub const SPACING_STEPS: [f32; 9] = [0.0, 0.5, 1.0, 1.5, 2.0, 3.0, 4.0, 6.0, 8.0];

/// A colour. It is either the name of one of the theme's colours, or a colour that belongs to the data, such
/// as a bus line's or a calendar's: `{"data": "#1c6bba"}`. [`crate::check`] refuses a plain `"#1c6bba"`.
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

    /// Describes what is wrong with the colour. Returns `None` if nothing is.
    pub fn problem(&self) -> Option<String> {
        match self {
            Self::Theme(name) if COLORS.contains(&name.as_str()) => None,
            Self::Theme(name) if name.starts_with('#') => Some(format!(
                "{name}: use a theme colour, or {{\"data\": \"{name}\"}} if it belongs to the data"
            )),
            Self::Theme(name) => Some(format!("no theme colour \"{name}\"")),
            Self::Data { data } if is_hex_color(data) => None,
            Self::Data { data } => Some(format!("\"{data}\" is not #rrggbb")),
        }
    }
}

pub(crate) fn is_hex_color(text: &str) -> bool {
    text.strip_prefix('#')
        .is_some_and(|digits| digits.len() == 6 && digits.bytes().all(|digit| digit.is_ascii_hexdigit()))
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
    /// For the one thing that a card is about, such as the temperature or a timer.
    Display,
}

/// The width of a card or panel, in the theme's columns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CardWidth {
    XS,
    #[default]
    S,
    M,
    L,
    XL,
    /// The whole width of the screen.
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
    /// Stretches over all the space there is.
    Fill,
}
