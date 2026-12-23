//! Drawings: shapes that the bar draws for a pill, in the theme's colours and sharp at every scale.
//!
//! A drawing has its own coordinates, from 0 to `width` and `height`. The bar scales it to the space it gets.

use crate::look::{Color, TextSize};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Shape {
    Rect {
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        #[serde(default)]
        radius: f32,
        #[serde(flatten)]
        paint: Paint,
    },
    Circle {
        x: f32,
        y: f32,
        radius: f32,
        #[serde(flatten)]
        paint: Paint,
    },
    /// `d` is written as in an SVG path, with lines, curves and arcs.
    Path {
        d: String,
        #[serde(flatten)]
        paint: Paint,
    },
    Text {
        x: f32,
        y: f32,
        text: String,
        #[serde(default)]
        size: TextSize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<Color>,
        #[serde(default)]
        anchor: Anchor,
    },
    /// A shape from a newer version. It isn't drawn.
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Anchor {
    #[default]
    Start,
    Middle,
    End,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Paint {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<Fill>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke: Option<Color>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke_width: Option<f32>,
    /// From 0, which is invisible, to 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Fill {
    /// The colours are spread evenly from the point `from` to the point `to`.
    Gradient {
        colors: Vec<Color>,
        from: [f32; 2],
        to: [f32; 2],
    },
    Color(Color),
}

/// A part of a drawing that can be pressed. The keyboard stops at it, and a screen reader calls it a button.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub action: String,
    /// What a screen reader calls the area. It is required, because a drawing has no text to read.
    pub spoken: String,
}
