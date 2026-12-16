//! The bar's look: a theme's file over what it inherits, with the config's "look", "fonts" and
//! "contrast" over that.

use crate::{Object, config::Config};
use ostrobar_protocol::look::{COLORS, CardWidth, Color, TextSize};
use serde_json::Value as Json;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// What a colour that isn't there shows as: easy to spot.
    pub const MISSING: Self = Self(255, 0, 255);

    /// "#rrggbb".
    pub fn parse(s: &str) -> Option<Self> {
        let hex = s.strip_prefix('#').filter(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()))?;
        let part = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
        Some(Self(part(0)?, part(2)?, part(4)?))
    }

    pub fn hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }

    /// WCAG's relative luminance, 0 to 1.
    fn luminance(self) -> f64 {
        let linear = |v: u8| {
            let v = f64::from(v) / 255.0;
            if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * linear(self.0) + 0.7152 * linear(self.1) + 0.0722 * linear(self.2)
    }

    /// WCAG's contrast, 1 to 21.
    pub fn contrast(self, other: Self) -> f64 {
        let (a, b) = (self.luminance(), other.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    fn towards(self, to: Self, share: f64) -> Self {
        let mix = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * share).round() as u8;
        Self(mix(self.0, to.0), mix(self.1, to.1), mix(self.2, to.2))
    }
}

/// Normal text's contrast at WCAG's level AA.
pub const READABLE: f64 = 4.5;

/// The colours drawn as text: moved with "contrast": "readable" until they read.
const TEXT: [&str; 16] = [
    "text",
    "textSoft",
    "textDim",
    "textFaint",
    "accent",
    "highlight",
    "success",
    "warning",
    "error",
    "red",
    "orange",
    "yellow",
    "green",
    "aqua",
    "blue",
    "purple",
];

/// The sizes the config's "look" may set, with what each may be, in px (ms, %).
const LOOK: [(&str, f64, f64); 13] = [
    ("animation", 0.0, 1000.0),
    ("radius", 0.0, 12.0), // (at most half the pill's height: Theme::new)
    ("cardRadius", 0.0, 30.0),
    ("tabRadius", 0.0, 30.0),
    ("boxGap", 0.0, 24.0),
    ("panelGap", 6.0, 60.0),
    ("flareTop", 0.0, 20.0),
    ("flareBottom", 0.0, 30.0),
    ("panelMargin", 0.0, 200.0),
    ("barHeight", 20.0, 80.0),
    ("pillHeight", 16.0, 60.0),
    ("opacity", 30.0, 100.0),
    ("scale", 75.0, 200.0),
];

/// Every size, in px as drawn ("scale" counted in).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sizes {
    pub bar_height: i32,
    pub pill_height: i32,
    pub radius: i32,
    pub card_radius: i32,
    pub tab_radius: i32,
    pub box_gap: i32,
    pub panel_gap: i32,
    pub flare_top: i32,
    pub flare_bottom: i32,
    pub panel_margin: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    /// "everforest/dark".
    pub name: String,
    pub light: bool,
    pub sizes: Sizes,
    /// How solid a box's or card's background is, 0.3 to 1. Text and icons always are.
    pub opacity: f64,
    /// A card's opening, in ms; 0 with "reduceMotion".
    pub animation: u32,
    pub font: String,
    pub reduce_motion: bool,
    colors: BTreeMap<&'static str, Rgb>,
    icons: Object,
    text: Object,
    /// The size of the bar's own text, before the scale.
    font_size: f64,
    scale: f64,
    unit: f64,
    column: f64,
}

impl Theme {
    /// `file`: the theme's, merged over what it inherits ([`merged`]).
    pub fn new(name: &str, file: &Object, config: &Config) -> Self {
        let at = |object: &str, key: &str| file.get(object).and_then(|o| o.get(key));
        let number = |v: Option<&Json>, otherwise: f64| v.and_then(Json::as_f64).unwrap_or(otherwise);
        let themes = |key: &str, otherwise: f64| match key {
            "animation" => number(at("animation", "duration"), otherwise),
            "opacity" => number(file.get("opacity"), otherwise),
            _ => number(at("sizes", key), otherwise),
        };
        let tallest_radius = (themes("pillHeight", 24.0) / 2.0).floor();
        let size = |key: &str, otherwise: f64| match config.get("look", key).and_then(Json::as_f64) {
            Some(v) => clamped(key, v, tallest_radius),
            None => themes(key, otherwise),
        };
        warn_about_look(config, tallest_radius);

        let scale = size("scale", 100.0) / 100.0;
        let px = |key, otherwise| (size(key, otherwise) * scale).round() as i32;
        let font = config.get("fonts", "bar").and_then(Json::as_str).map(str::trim).filter(|f| !f.is_empty());
        let reduce_motion = config.is_on("reduceMotion");
        let object = |v: Option<&Json>| v.and_then(Json::as_object).cloned().unwrap_or_default();
        Self {
            name: name.into(),
            light: file.get("light") == Some(&Json::Bool(true)),
            sizes: Sizes {
                bar_height: px("barHeight", 34.0),
                pill_height: px("pillHeight", 24.0),
                radius: px("radius", 5.0),
                card_radius: px("cardRadius", 12.0),
                tab_radius: px("tabRadius", 8.0),
                box_gap: px("boxGap", 4.0),
                panel_gap: px("panelGap", 14.0),
                flare_top: px("flareTop", 5.0),
                flare_bottom: px("flareBottom", 9.0),
                panel_margin: px("panelMargin", 12.0),
            },
            opacity: size("opacity", 100.0) / 100.0,
            animation: if reduce_motion { 0 } else { size("animation", 280.0) as u32 },
            font: font.or_else(|| at("font", "family")?.as_str()).unwrap_or("monospace").into(),
            reduce_motion,
            colors: colors(name, file, config.text("contrast") == "readable"),
            icons: object(file.get("icons")),
            text: object(at("font", "sizes")),
            font_size: number(at("font", "size"), 14.0),
            scale,
            unit: themes("unit", 4.0),
            column: themes("column", 200.0),
        }
    }

    /// A size of one's own, at the bar's scale.
    pub fn px(&self, n: f64) -> i32 {
        (n * self.scale).round() as i32
    }

    /// A step of the unit: gaps, margins and padding.
    pub fn space(&self, step: f32) -> i32 {
        self.px(self.unit * f64::from(step))
    }

    pub fn card(&self, width: CardWidth) -> i32 {
        let columns = match width {
            CardWidth::XS => 1.5,
            CardWidth::S => 2.0,
            CardWidth::M => 3.0,
            CardWidth::L => 4.0,
            CardWidth::XL => 5.0,
        };
        self.px(self.column * columns)
    }

    pub fn text(&self, size: TextSize) -> i32 {
        let (name, otherwise) = match size {
            TextSize::Tiny => ("tiny", 10.0),
            TextSize::Small => ("small", 11.0),
            TextSize::Body => ("body", 12.0),
            TextSize::Medium => ("medium", 13.0),
            TextSize::Title => ("title", 16.0),
            TextSize::Display => ("display", 34.0),
        };
        self.px(self.text.get(name).and_then(Json::as_f64).unwrap_or(otherwise))
    }

    /// The text of the tabs on the bar.
    pub fn tab_text(&self) -> i32 {
        self.px(self.font_size)
    }

    /// The room between a tab's end and what's in it.
    pub fn tab_inset(&self) -> i32 {
        self.px(9.0)
    }

    /// Their icons: a little bigger than the text.
    pub fn tab_icon(&self) -> i32 {
        self.text
            .get("icon")
            .and_then(Json::as_f64)
            .map_or_else(|| self.tab_text() + self.px(1.0), |n| self.px(n))
    }

    /// A colour as it's drawn; none for "clear".
    pub fn color(&self, color: &Color) -> Option<Rgb> {
        match color {
            Color::Theme(name) if name == "clear" => None,
            Color::Theme(name) => Some(self.role(name)),
            Color::Data { data } => Some(Rgb::parse(data).unwrap_or(Rgb::MISSING)),
        }
    }

    /// One of the theme's, by name.
    pub fn role(&self, name: &str) -> Rgb {
        self.colors.get(name).copied().unwrap_or(Rgb::MISSING)
    }

    /// All of them as `#rrggbb`, for the pills that draw their own pixels.
    pub fn hexes(&self) -> BTreeMap<String, String> {
        self.colors.iter().map(|(name, rgb)| ((*name).into(), rgb.hex())).collect()
    }

    /// An icon's character by name; none when the theme doesn't have it.
    pub fn icon(&self, name: &str) -> Option<&str> {
        self.icons.get(name)?.as_str()
    }

    /// Of an icon with steps ("battery": empty to full), the one for a share of 0 to 1.
    pub fn icon_at(&self, name: &str, share: f64) -> Option<&str> {
        let steps = self.icons.get(name)?.as_array()?;
        let last = steps.len().checked_sub(1)?;
        steps.get((share.clamp(0.0, 1.0) * last as f64).round() as usize)?.as_str()
    }
}

/// A theme's file over the one it inherits: objects key by key, anything else whole.
pub fn merged(mut base: Object, over: Object) -> Object {
    for (key, value) in over {
        let value = match (base.remove(&key), value) {
            (Some(Json::Object(a)), Json::Object(b)) => Json::Object(merged(a, b)),
            (_, value) => value,
        };
        base.insert(key, value);
    }
    base
}

/// A theme's name: `<scheme>/<variant>`, or one to inherit ("base"). Nothing that points elsewhere.
pub fn is_name(name: &str) -> bool {
    let word = |w: &str| !w.is_empty() && w.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_');
    name.split('/').count() <= 2 && name.split('/').all(word)
}

fn colors(theme: &str, file: &Object, readable: bool) -> BTreeMap<&'static str, Rgb> {
    let mut out: BTreeMap<_, _> = COLORS
        .into_iter()
        .filter(|name| *name != "clear")
        .map(|name| {
            let found = pick(file, name, 0);
            // (no theme yet: nothing's been read)
            if found.is_none() && !theme.is_empty() {
                log::warn!("theme \"{theme}\": no colour for \"{name}\"");
            }
            (name, found.unwrap_or(Rgb::MISSING))
        })
        .collect();
    if readable {
        let surface = |name| out.get(name).copied().unwrap_or(Rgb::MISSING);
        let surfaces = ["bg", "bgRaised", "bgHigh", "border"].map(surface);
        for name in TEXT {
            // (the accent is drawn on the border's colour too: a chosen chip)
            let on = if name == "accent" { &surfaces[..] } else { &surfaces[..3] };
            if let Some(color) = out.get_mut(name) {
                *color = legible(*color, on);
            }
        }
    }
    out
}

/// A colour by its role: one of the palette's, another role, or a colour itself.
fn pick(file: &Object, name: &str, depth: u8) -> Option<Rgb> {
    let colors = file.get("colors")?;
    let value = colors.get(name)?.as_str()?;
    if let Some(color) = file.get("palette").and_then(|p| p.get(value)) {
        return Rgb::parse(color.as_str()?);
    }
    if value != name && depth < 4 && colors.get(value).is_some() {
        return pick(file, value, depth + 1);
    }
    Rgb::parse(value)
}

/// Moved in small steps towards black (on a light theme) or white, until it reads on all of them.
fn legible(color: Rgb, on: &[Rgb]) -> Rgb {
    let light = on.first().is_some_and(|bg| bg.luminance() > 0.4);
    let end = if light { Rgb(0, 0, 0) } else { Rgb(255, 255, 255) };
    (0..=20)
        .map(|step| color.towards(end, f64::from(step) / 20.0))
        .find(|c| on.iter().all(|bg| c.contrast(*bg) >= READABLE))
        .unwrap_or(end)
}

fn clamped(key: &str, value: f64, tallest_radius: f64) -> f64 {
    let value = value.round();
    LOOK.iter().find(|(name, ..)| *name == key).map_or(value, |(_, low, high)| {
        value.clamp(*low, if key == "radius" { tallest_radius.max(*low) } else { *high })
    })
}

/// What in the config's "look" isn't used as it's written.
fn warn_about_look(config: &Config, tallest_radius: f64) {
    for (key, value) in config.data().get("look").and_then(Json::as_object).into_iter().flatten() {
        let Some(n) = value.as_f64() else {
            log::warn!("config.json: look.{key} isn't a number ({value}), the theme's is used");
            continue;
        };
        let used = clamped(key, n, tallest_radius);
        if !LOOK.iter().any(|(name, ..)| name == key) {
            log::warn!("config.json: look.{key} isn't a size the bar has");
        } else if used != n {
            log::warn!("config.json: look.{key} can't be {n}, {used} is used");
        }
    }
}
