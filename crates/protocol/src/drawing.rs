//! Free drawing: shapes the bar draws for the pill, sharp at every scale, in the theme's colours.
//! Coordinates are the drawing's own (`width` × `height`); the bar scales it to the room it gets.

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
    /// An SVG path's `d`: lines, curves and arcs.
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
    /// From a newer pill: left out.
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
    /// 0 (clear) to 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Fill {
    /// Colours from `from` to `to`, spread evenly.
    Gradient {
        colors: Vec<Color>,
        from: [f32; 2],
        to: [f32; 2],
    },
    Color(Color),
}

/// A part of a drawing that can be used: a keyboard stop, a button to a screen reader.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub action: String,
    /// What it is, in words. Required: a drawing says nothing by itself.
    pub spoken: String,
}
