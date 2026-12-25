//! The look of the bar. It is a theme's file on top of the theme that it inherits from, and the user's
//! "look", "fonts" and "contrast" on top of that.

use crate::{Object, config::Config};
use ostrobar_protocol::look::{COLORS, CardWidth, Color, TextSize};
use serde::Serialize;
use serde_json::Value as Json;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// The colour that is shown when a colour is missing. It is easy to notice.
    pub const MISSING: Self = Self(255, 0, 255);

    /// Reads a colour in the form "#rrggbb".
    pub fn parse(text: &str) -> Option<Self> {
        let hex = text
            .strip_prefix('#')
            .filter(|digits| digits.len() == 6 && digits.bytes().all(|digit| digit.is_ascii_hexdigit()))?;
        let channel = |start: usize| u8::from_str_radix(&hex[start..start + 2], 16).ok();
        Some(Self(channel(0)?, channel(2)?, channel(4)?))
    }

    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }

    /// Returns the relative luminance as WCAG defines it, from 0 to 1.
    fn luminance(self) -> f64 {
        let linear_light = |channel: u8| {
            let fraction = f64::from(channel) / 255.0;
            if fraction <= 0.03928 { fraction / 12.92 } else { ((fraction + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * linear_light(self.0) + 0.7152 * linear_light(self.1) + 0.0722 * linear_light(self.2)
    }

    /// Returns the contrast between two colours as WCAG defines it, from 1 to 21.
    pub fn contrast(self, other: Self) -> f64 {
        let (own_luminance, other_luminance) = (self.luminance(), other.luminance());
        (own_luminance.max(other_luminance) + 0.05) / (own_luminance.min(other_luminance) + 0.05)
    }

    fn mixed_with(self, other: Self, fraction: f64) -> Self {
        let mix_channel =
            |from: u8, to: u8| (f64::from(from) + (f64::from(to) - f64::from(from)) * fraction).round() as u8;
        Self(mix_channel(self.0, other.0), mix_channel(self.1, other.1), mix_channel(self.2, other.2))
    }
}

/// The contrast that WCAG requires for normal text at level AA.
pub const READABLE_CONTRAST: f64 = 4.5;

/// The colours that text is drawn in. With "contrast" set to "readable", they are changed until they are easy
/// to read.
const TEXT_COLORS: [&str; 16] = [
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

/// The sizes that can be set in "look" in the config. Each has its lowest value, its highest value, and the
/// value to use when neither the config nor the theme has one. The values are in px, except "animation",
/// which is in ms, and "opacity" and "scale", which are in percent.
const LOOK_SIZES: [(&str, f64, f64, f64); 12] = [
    ("animation", 0.0, 1000.0, 280.0),
    ("radius", 0.0, 12.0, 5.0), // At most half the height of a pill, see `max_box_radius`.
    ("cardRadius", 0.0, 30.0, 5.0),
    ("tabRadius", 0.0, 30.0, 5.0),
    ("boxGap", 0.0, 24.0, 4.0),
    ("panelGap", 6.0, 60.0, 14.0),
    ("flare", 0.0, 30.0, 7.0),
    ("panelMargin", 0.0, 200.0, 12.0),
    ("barHeight", 20.0, 80.0, 34.0),
    ("pillHeight", 16.0, 60.0, 24.0),
    ("opacity", 30.0, 100.0, 100.0),
    ("scale", 75.0, 200.0, 100.0),
];

/// Every size in px as it is drawn, with "scale" already included.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sizes {
    pub bar_height: i32,
    pub pill_height: i32,
    pub radius: i32,
    pub card_radius: i32,
    pub tab_radius: i32,
    pub box_gap: i32,
    pub panel_gap: i32,
    pub flare: i32,
    pub panel_margin: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    /// The name with its scheme and variant, such as "everforest/dark".
    pub name: String,
    pub is_light: bool,
    pub sizes: Sizes,
    /// How solid the background of boxes and cards is, from 0.3 to 1. Text and icons are always solid.
    pub opacity: f64,
    /// How long it takes for a card to open, in ms. It is 0 with "reduceMotion".
    pub animation_ms: u32,
    pub font: String,
    pub reduce_motion: bool,
    colors: BTreeMap<&'static str, Rgb>,
    icons: Object,
    text_sizes: Object,
    /// The size of the text on the bar, before it is scaled.
    font_size: f64,
    scale: f64,
    /// The theme's unit for spacing, and the width of a column in a card, both before they are scaled.
    spacing_unit: f64,
    column_width: f64,
}

impl Theme {
    /// Makes the theme. `file` is the theme's file, already merged with what it inherits ([`merge_objects`]).
    pub fn new(name: &str, file: &Object, config: &Config) -> Self {
        let value_at = |object: &str, key: &str| file.get(object).and_then(|members| members.get(key));
        let number_or =
            |value: Option<&Json>, fallback: f64| value.and_then(Json::as_f64).unwrap_or(fallback);
        let max_radius = max_box_radius(file, config);
        let size_of = |key: &str| look_size(file, config, key, max_radius).0;
        warn_about_look(config, max_radius);

        let scale = size_of("scale") / 100.0;
        let scaled_size = |key| (size_of(key) * scale).round() as i32;
        let own_font =
            config.get("fonts", "bar").and_then(Json::as_str).map(str::trim).filter(|font| !font.is_empty());
        let reduce_motion = config.is_on("reduceMotion");
        let object_or_empty =
            |value: Option<&Json>| value.and_then(Json::as_object).cloned().unwrap_or_default();
        Self {
            name: name.into(),
            is_light: file.get("light") == Some(&Json::Bool(true)),
            sizes: Sizes {
                bar_height: scaled_size("barHeight"),
                pill_height: scaled_size("pillHeight"),
                radius: scaled_size("radius"),
                card_radius: scaled_size("cardRadius"),
                tab_radius: scaled_size("tabRadius"),
                box_gap: scaled_size("boxGap"),
                panel_gap: scaled_size("panelGap"),
                flare: scaled_size("flare"),
                panel_margin: scaled_size("panelMargin"),
            },
            opacity: size_of("opacity") / 100.0,
            animation_ms: if reduce_motion { 0 } else { size_of("animation") as u32 },
            font: own_font.or_else(|| value_at("font", "family")?.as_str()).unwrap_or("monospace").into(),
            reduce_motion,
            colors: read_colors(name, file, config.text_setting("contrast") == "readable"),
            icons: object_or_empty(file.get("icons")),
            text_sizes: object_or_empty(value_at("font", "sizes")),
            font_size: number_or(value_at("font", "size"), 14.0),
            scale,
            spacing_unit: number_or(value_at("sizes", "unit"), 4.0),
            column_width: number_or(value_at("sizes", "column"), 200.0),
        }
    }

    /// Returns a size in px at the bar's scale.
    pub fn scaled_px(&self, size: f64) -> i32 {
        (size * self.scale).round() as i32
    }

    /// Returns a number of the theme's spacing units in px. They are used for gaps, margins and padding.
    pub fn spacing(&self, steps: f32) -> i32 {
        self.scaled_px(self.spacing_unit * f64::from(steps))
    }

    pub fn card_width(&self, width: CardWidth) -> i32 {
        let columns = match width {
            CardWidth::XS => 1.5,
            CardWidth::S => 2.0,
            CardWidth::M => 3.0,
            CardWidth::L => 4.0,
            CardWidth::XL => 5.0,
            // This is wider than any screen, and the card is then limited to the width of the screen.
            CardWidth::Full => 40.0,
        };
        self.scaled_px(self.column_width * columns)
    }

    pub fn text_size(&self, size: TextSize) -> i32 {
        let (name, fallback) = match size {
            TextSize::Tiny => ("tiny", 10.0),
            TextSize::Small => ("small", 11.0),
            TextSize::Body => ("body", 12.0),
            TextSize::Medium => ("medium", 13.0),
            TextSize::Title => ("title", 16.0),
            TextSize::Display => ("display", 34.0),
        };
        self.scaled_px(self.text_sizes.get(name).and_then(Json::as_f64).unwrap_or(fallback))
    }

    /// Returns the size of the text in the tabs on the bar.
    pub fn tab_text_size(&self) -> i32 {
        self.scaled_px(self.font_size)
    }

    /// Returns the space between the edge of a tab and what is in it.
    pub fn tab_padding(&self) -> i32 {
        self.scaled_px(9.0)
    }

    /// Returns the size of the icons in the tabs. They are a little bigger than the text.
    pub fn tab_icon_size(&self) -> i32 {
        self.text_sizes
            .get("icon")
            .and_then(Json::as_f64)
            .map_or_else(|| self.tab_text_size() + self.scaled_px(1.0), |size| self.scaled_px(size))
    }

    /// Returns a colour as it is drawn, or None for "clear".
    pub fn color(&self, color: &Color) -> Option<Rgb> {
        match color {
            Color::Theme(name) if name == "clear" => None,
            Color::Theme(name) => Some(self.color_named(name)),
            Color::Data { data } => Some(Rgb::parse(data).unwrap_or(Rgb::MISSING)),
        }
    }

    /// Returns one of the theme's colours by name.
    pub fn color_named(&self, name: &str) -> Rgb {
        self.colors.get(name).copied().unwrap_or(Rgb::MISSING)
    }

    /// Returns the background for a tab with a colour of its own, and the text colour that can be read on it.
    /// On a light theme the background is made paler, because the colours of light themes are too dark for
    /// black text and too light for white text.
    pub fn tab_colors(&self, color: &Color) -> (Rgb, Rgb) {
        let color = self.color(color).unwrap_or(self.color_named("bg"));
        if self.is_light {
            (
                self.color_named("bg").mixed_with(color, 0.4),
                self.color_named("text").mixed_with(Rgb(0, 0, 0), 0.5),
            )
        } else {
            (color, self.color_named("textOnAccent"))
        }
    }

    /// Returns all colours as `#rrggbb`, for the pills that draw their own pixels.
    pub fn colors_as_hex(&self) -> BTreeMap<String, String> {
        self.colors.iter().map(|(name, rgb)| ((*name).into(), rgb.to_hex())).collect()
    }

    /// Returns the character of an icon, or None if the theme doesn't have it. If the theme lacks an icon
    /// that belongs to a family, such as "workspace.steam", the icon of the family is used, here "workspace".
    pub fn icon(&self, name: &str) -> Option<&str> {
        if let Some(icon) = self.icons.get(name).and_then(Json::as_str) {
            return Some(icon);
        }
        let (family, step_name) = name.rsplit_once('.')?;
        let icon_step = step_name
            .parse::<u8>()
            .ok()
            .and_then(|percent| self.icon_for_fraction(family, f64::from(percent) / 100.0));
        icon_step.or_else(|| self.icon(family))
    }

    /// Returns one step of an icon that has several, such as "battery" from empty to full. `fraction` is from 0
    /// to 1.
    pub fn icon_for_fraction(&self, name: &str, fraction: f64) -> Option<&str> {
        let steps = self.icons.get(name)?.as_array()?;
        let last_index = steps.len().checked_sub(1)?;
        steps.get((fraction.clamp(0.0, 1.0) * last_index as f64).round() as usize)?.as_str()
    }
}

/// One of the sizes in "look" in the config, as it is now.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LookSize {
    pub key: &'static str,
    pub min: f64,
    pub max: f64,
    pub value: f64,
    /// The user has set the value, so it doesn't come from the theme.
    pub is_set_by_user: bool,
}

/// Returns all sizes in "look", for a pill that lets the user change them.
pub fn look_sizes(file: &Object, config: &Config) -> Vec<LookSize> {
    let max_radius = max_box_radius(file, config);
    let describe_size = |(key, min, max, _): &(&'static str, f64, f64, f64)| {
        let (value, is_set_by_user) = look_size(file, config, key, max_radius);
        let max_value = if *key == "radius" { max.min(max_radius) } else { *max };
        LookSize { key, min: *min, max: max_value, value, is_set_by_user }
    };
    LOOK_SIZES.iter().map(describe_size).collect()
}

/// Returns the size that is used, and whether it is the user's own and not the theme's.
fn look_size(file: &Object, config: &Config, key: &str, max_radius: f64) -> (f64, bool) {
    match config.get("look", key).and_then(Json::as_f64) {
        Some(value) => (clamp_size(key, value, max_radius), true),
        // The theme's radius fits the theme's own pills, but the user may have made them lower.
        None if key == "radius" => (theme_size(file, key).min(max_radius), false),
        None => (theme_size(file, key), false),
    }
}

/// Returns a size from the theme, or the usual value if the theme doesn't have it.
fn theme_size(file: &Object, key: &str) -> f64 {
    let theme_value = match key {
        "animation" => file.get("animation").and_then(|animation| animation.get("duration")),
        "opacity" => file.get("opacity"),
        _ => file.get("sizes").and_then(|sizes| sizes.get(key)),
    };
    let fallback = LOOK_SIZES.iter().find(|(name, ..)| *name == key).map_or(0.0, |(.., default)| *default);
    theme_value.and_then(Json::as_f64).unwrap_or(fallback)
}

/// Returns the largest radius that a box can have, which is half the height of a pill.
fn max_box_radius(file: &Object, config: &Config) -> f64 {
    (look_size(file, config, "pillHeight", 0.0).0 / 2.0).floor()
}

/// Puts a theme's file on top of the one that it inherits from. Objects are merged key by key, and all other
/// values are replaced as a whole.
pub fn merge_objects(mut base: Object, top: Object) -> Object {
    for (key, value) in top {
        let value = match (base.remove(&key), value) {
            (Some(Json::Object(base_object)), Json::Object(top_object)) => {
                Json::Object(merge_objects(base_object, top_object))
            }
            (_, value) => value,
        };
        base.insert(key, value);
    }
    base
}

/// Whether a text can be the name of a theme: `<scheme>/<variant>`, or a single word such as "base" for a
/// theme to inherit from. Nothing that could lead to another folder is allowed.
pub fn is_theme_name(name: &str) -> bool {
    let is_valid_part =
        |part: &str| !part.is_empty() && part.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_');
    name.split('/').count() <= 2 && name.split('/').all(is_valid_part)
}

fn read_colors(theme: &str, file: &Object, make_readable: bool) -> BTreeMap<&'static str, Rgb> {
    let mut colors: BTreeMap<_, _> = COLORS
        .into_iter()
        .filter(|name| *name != "clear")
        .map(|name| {
            let found_color = find_color(file, name, 0);
            // A theme without a name means that no theme has been read yet.
            if found_color.is_none() && !theme.is_empty() {
                log::warn!("theme \"{theme}\": no colour for \"{name}\"");
            }
            (name, found_color.unwrap_or(Rgb::MISSING))
        })
        .collect();
    if make_readable {
        let surface_color = |name| colors.get(name).copied().unwrap_or(Rgb::MISSING);
        let surfaces = ["bg", "bgRaised", "bgHigh", "border"].map(surface_color);
        for name in TEXT_COLORS {
            // The accent colour is also drawn on the colour of the border, in chips that are chosen.
            let backgrounds = if name == "accent" { &surfaces[..] } else { &surfaces[..3] };
            if let Some(color) = colors.get_mut(name) {
                *color = readable_color(*color, backgrounds);
            }
        }
    }
    colors
}

/// Looks up a colour by its name in the theme. Its value can be a colour in the palette, the name of another
/// colour in the theme, or a colour itself.
fn find_color(file: &Object, name: &str, depth: u8) -> Option<Rgb> {
    let colors = file.get("colors")?;
    let value = colors.get(name)?.as_str()?;
    if let Some(color) = file.get("palette").and_then(|palette| palette.get(value)) {
        return Rgb::parse(color.as_str()?);
    }
    if value != name && depth < 4 && colors.get(value).is_some() {
        return find_color(file, value, depth + 1);
    }
    Rgb::parse(value)
}

/// Moves a colour in small steps towards black on a light theme, or white on a dark one, until it can be read
/// on all of these backgrounds.
fn readable_color(color: Rgb, backgrounds: &[Rgb]) -> Rgb {
    let is_light = backgrounds.first().is_some_and(|bg| bg.luminance() > 0.4);
    let target = if is_light { Rgb(0, 0, 0) } else { Rgb(255, 255, 255) };
    (0..=20)
        .map(|step| color.mixed_with(target, f64::from(step) / 20.0))
        .find(|candidate| {
            backgrounds.iter().all(|background| candidate.contrast(*background) >= READABLE_CONTRAST)
        })
        .unwrap_or(target)
}

fn clamp_size(key: &str, value: f64, max_radius: f64) -> f64 {
    let value = value.round();
    LOOK_SIZES.iter().find(|(name, ..)| *name == key).map_or(value, |(_, lowest, highest, _)| {
        value.clamp(*lowest, if key == "radius" { max_radius.max(*lowest) } else { *highest })
    })
}

/// Logs the values in "look" in the config that can't be used as they are written.
fn warn_about_look(config: &Config, max_radius: f64) {
    for (key, value) in config.all_settings().get("look").and_then(Json::as_object).into_iter().flatten() {
        let Some(number) = value.as_f64() else {
            log::warn!("config.json: look.{key} isn't a number ({value}), the theme's is used");
            continue;
        };
        let used_value = clamp_size(key, number, max_radius);
        if !LOOK_SIZES.iter().any(|(name, ..)| name == key) {
            log::warn!("config.json: look.{key} isn't a size the bar has");
        } else if used_value != number {
            log::warn!("config.json: look.{key} can't be {number}, {used_value} is used");
        }
    }
}
