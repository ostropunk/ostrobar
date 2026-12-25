//! Works out all the colours of a theme from a single one. This is done in OKLCH, which describes lightness,
//! chroma and hue as the eye sees them. The colours follow two rules:
//! - They are readable, measured with WCAG's contrast. Text has at least 7:1 against its background, softer
//!   texts and the accent 4.5:1, and the faintest text and the hues 3:1.
//! - Colours with different meanings differ in brightness and not only in hue. This applies to error, success
//!   and warning, and to the accent and the highlight.

use std::collections::BTreeMap;

pub type Colors = BTreeMap<String, String>;
type Rgb = [f64; 3];

/// The smallest difference in lightness between colours with different meanings.
const MIN_LIGHTNESS_DIFFERENCE: f64 = 0.1;
/// The harmonies, which decide the hues that go with the first colour.
///
/// `chord` is H. G. Maratta's colour chord (Denman Ross, The Painter's Palette, 1919): on a circle of 12
/// hues, it takes those that are a fourth and a fifth further on. `chordMirror` goes the other way round.
/// `monochrome` has a single hue, and its colours differ in lightness alone (after Ostwald).
pub const HARMONIES: [&str; 7] =
    ["complementary", "analogous", "triadic", "split", "monochrome", "chord", "chordMirror"];
/// How far the named hues are moved towards the harmony's hues when `has_matching_colors` is true, as a share
/// of the way. Robert Henri's students laid out their palettes like that. `MEANING_HUE_SHIFT` is for error,
/// success and warning, which move less, so that red still looks red.
const HUE_SHIFT: f64 = 0.5;
const MEANING_HUE_SHIFT: f64 = 0.25;
/// The hues that have a name in the theme, in degrees.
const NAMED_HUES: [(&str, f64); 7] = [
    ("red", 25.0),
    ("orange", 55.0),
    ("yellow", 95.0),
    ("green", 145.0),
    ("aqua", 190.0),
    ("blue", 250.0),
    ("purple", 310.0),
];
/// Ross's circle of 12 hues from red to violet-red, in degrees. The steps are uneven, as on a painter's
/// colour circle. The hues that have no name in the theme are placed halfway between their neighbours.
const PAINTER_HUES: [f64; 12] =
    [25.0, 40.0, 55.0, 75.0, 95.0, 120.0, 145.0, 197.5, 250.0, 280.0, 310.0, 347.5];
/// When the user sets the second colour of a pair by hand, the first one gets the same value, unless it is
/// set by hand too.
const COPIED_COLORS: [(&str, &str); 5] = [
    ("error", "red"),
    ("success", "green"),
    ("warning", "yellow"),
    ("textOnAccent", "bg"),
    ("buttonText", "text"),
];

/// What a theme is made from.
#[derive(Debug, Clone, PartialEq)]
pub struct Recipe {
    pub base: String,
    pub harmony: String,
    pub is_light: bool,
    /// Whether the named hues are moved towards the harmony, see `HUE_SHIFT`.
    pub has_matching_colors: bool,
    /// The colours that the user has set by hand, which are used unchanged.
    pub fixed_colors: Colors,
}

/// The result of checking a theme. The numbers are the contrast against the raised background. `ok` is whether
/// the texts and the accent are readable and error, success and warning differ enough in lightness.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReadabilityChecks {
    pub text_contrast: f64,
    pub accent_contrast: f64,
    pub faint_contrast: f64,
    pub is_readable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Oklch {
    pub l: f64,
    pub c: f64,
    pub h: f64,
}

/// A colour as in a colour picker. The hue is in degrees, and the other two go from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hsv {
    pub h: f64,
    pub s: f64,
    pub v: f64,
}

// ── a colour as it's written, and as it's seen ──

/// Reads a colour such as "#rrggbb". The # can be left out.
pub fn parse_hex(hex: &str) -> Option<Rgb> {
    let hex = hex.trim();
    let hex = hex.strip_prefix('#').unwrap_or(hex);
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let read_channel = |start: usize| {
        u8::from_str_radix(&hex[start..start + 2], 16).ok().map(|value| f64::from(value) / 255.0)
    };
    Some([read_channel(0)?, read_channel(2)?, read_channel(4)?])
}

pub fn to_hex(rgb: Rgb) -> String {
    let [r, g, b] = rgb.map(|channel| (channel.clamp(0.0, 1.0) * 255.0).round() as u8);
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn to_linear(channel: f64) -> f64 {
    if channel <= 0.04045 { channel / 12.92 } else { ((channel + 0.055) / 1.055).powf(2.4) }
}

fn from_linear_channel(channel: f64) -> f64 {
    if channel <= 0.003_130_8 { 12.92 * channel } else { 1.055 * channel.powf(1.0 / 2.4) - 0.055 }
}

/// Converts a colour to Björn Ottosson's OKLab, as lightness, chroma and hue.
pub fn rgb_to_oklch(rgb: Rgb) -> Oklch {
    let [r, g, b] = rgb.map(to_linear);
    let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
    let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
    let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
    let lightness = 0.210_454_255_3 * l + 0.793_617_785_0 * m - 0.004_072_046_8 * s;
    let a = 1.977_998_495_1 * l - 2.428_592_205_0 * m + 0.450_593_709_9 * s;
    let b = 0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766_0 * s;
    Oklch { l: lightness, c: a.hypot(b), h: b.atan2(a).to_degrees().rem_euclid(360.0) }
}

fn oklch_to_rgb(l: f64, c: f64, h: f64) -> Rgb {
    let (b, a) = h.to_radians().sin_cos();
    let (a, b) = (a * c, b * c);
    let x = (l + 0.396_337_777_4 * a + 0.215_803_757_3 * b).powi(3);
    let y = (l - 0.105_561_345_8 * a - 0.063_854_172_8 * b).powi(3);
    let z = (l - 0.089_484_177_5 * a - 1.291_485_548_0 * b).powi(3);
    [
        4.076_741_662_1 * x - 3.307_711_591_3 * y + 0.230_969_929_2 * z,
        -1.268_438_004_6 * x + 2.609_757_401_1 * y - 0.341_319_396_5 * z,
        -0.004_196_086_3 * x - 0.703_418_614_7 * y + 1.707_614_701_0 * z,
    ]
    .map(from_linear_channel)
}

/// Returns the colour with this lightness, chroma and hue. If the screen can't show it, the chroma is lowered
/// until it can.
pub fn oklch_to_hex(l: f64, c: f64, h: f64) -> String {
    let l = l.clamp(0.0, 1.0);
    let is_displayable = |rgb: Rgb| rgb.iter().all(|channel| (-0.0005..=1.0005).contains(channel));
    let full_color = oklch_to_rgb(l, c, h);
    if is_displayable(full_color) {
        return to_hex(full_color);
    }
    let (mut low, mut high) = (0.0, c);
    for _ in 0..20 {
        let middle = (low + high) / 2.0;
        if is_displayable(oklch_to_rgb(l, middle, h)) { low = middle } else { high = middle }
    }
    to_hex(oklch_to_rgb(l, low, h))
}

pub fn rgb_to_hsv([r, g, b]: Rgb) -> Hsv {
    let max_channel = r.max(g).max(b);
    let range = max_channel - r.min(g).min(b);
    let h = if range == 0.0 {
        0.0
    } else if max_channel == r {
        (g - b) / range
    } else if max_channel == g {
        (b - r) / range + 2.0
    } else {
        (r - g) / range + 4.0
    };
    Hsv {
        h: (h * 60.0).rem_euclid(360.0),
        s: if max_channel == 0.0 { 0.0 } else { range / max_channel },
        v: max_channel,
    }
}

pub fn hsv_to_rgb(Hsv { h, s, v }: Hsv) -> Rgb {
    [5.0, 3.0, 1.0].map(|n| {
        let k = (n + h / 60.0) % 6.0;
        v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)
    })
}

/// Reads one of the theme's own colours, which are always valid.
fn hex_to_oklch(hex: &str) -> Oklch {
    rgb_to_oklch(parse_hex(hex).unwrap_or_default())
}

// ── how it reads ──

fn contrast(a: &str, b: &str) -> f64 {
    let luminance = |hex| {
        let [r, g, b] = parse_hex(hex).unwrap_or_default().map(to_linear);
        0.2126 * r + 0.7152 * g + 0.0722 * b
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Makes a colour lighter or darker in small steps until `is_accepted` accepts it.
fn shift_lightness(
    mut l: f64,
    c: f64,
    h: f64,
    is_darker: bool,
    is_accepted: impl Fn(&str, f64) -> bool,
) -> String {
    let mut current_color = oklch_to_hex(l, c, h);
    for _ in 0..100 {
        if is_accepted(&current_color, l) {
            break;
        }
        l = (l + if is_darker { -0.01 } else { 0.01 }).clamp(0.0, 1.0);
        current_color = oklch_to_hex(l, c, h);
    }
    current_color
}

/// Moves a colour's lightness away from the background `background` until the contrast is at least `min_contrast`.
fn readable_color(l: f64, c: f64, h: f64, background: &str, min_contrast: f64, is_darker: bool) -> String {
    shift_lightness(l, c, h, is_darker, |hex, _| contrast(hex, background) >= min_contrast)
}

/// Moves a colour's lightness further until it differs enough from all the others.
fn distinct_color(hex: &str, others: &[&str], is_darker: bool) -> String {
    let Oklch { l, c, h } = hex_to_oklch(hex);
    shift_lightness(l, c, h, is_darker, |_, l| {
        others.iter().all(|other| (l - hex_to_oklch(other).l).abs() >= MIN_LIGHTNESS_DIFFERENCE)
    })
}

// ── the hues ──

/// Returns the place of a hue on the painter's circle, from 0 to 12. Both 0 and 12 are red.
fn hue_to_painter(h: f64) -> f64 {
    let h = h.rem_euclid(360.0);
    let place_between = |index: usize| {
        let (start, end) =
            (PAINTER_HUES[index], if index < 11 { PAINTER_HUES[index + 1] } else { PAINTER_HUES[0] + 360.0 });
        let h = if h < start { h + 360.0 } else { h };
        (h < end).then_some(index as f64 + (h - start) / (end - start))
    };
    (0..12).find_map(place_between).unwrap_or_default()
}

fn painter_to_hue(place: f64) -> f64 {
    let place = place.rem_euclid(12.0);
    let index = (place.floor() as usize).min(11);
    let (start, end) =
        (PAINTER_HUES[index], if index < 11 { PAINTER_HUES[index + 1] } else { PAINTER_HUES[0] + 360.0 });
    (start + (place - index as f64) * (end - start)) % 360.0
}

/// Returns the first hue and the two that go with it in this harmony.
fn harmony_hues(h: f64, harmony: &str) -> [f64; 3] {
    let turned_hue = |degrees: f64| (h + degrees).rem_euclid(360.0);
    let painter_hue = |steps: f64| painter_to_hue(hue_to_painter(h) + steps);
    match harmony {
        "analogous" => [h, turned_hue(30.0), turned_hue(-30.0)],
        "triadic" => [h, turned_hue(120.0), turned_hue(240.0)],
        "split" => [h, turned_hue(150.0), turned_hue(210.0)],
        "monochrome" => [h, h, h],
        "chord" => [h, painter_hue(3.0), painter_hue(7.0)],
        "chordMirror" => [h, painter_hue(-3.0), painter_hue(-7.0)],
        _ => [h, turned_hue(180.0), turned_hue(180.0)],
    }
}

/// Moves a hue towards the nearest of the three, along the painter's circle. `share` is how much of the way
/// it moves.
fn shifted_hue(h: f64, hues: [f64; 3], share: f64) -> f64 {
    let place = hue_to_painter(h);
    let distances = hues.map(|hue| (hue_to_painter(hue) - place + 18.0) % 12.0 - 6.0);
    let nearest = distances.into_iter().min_by(|a, b| a.abs().total_cmp(&b.abs())).unwrap_or_default();
    painter_to_hue(place + nearest * share)
}

// ── the theme ──

/// Works out every colour of a theme.
pub fn make_theme(recipe: &Recipe) -> (Colors, ReadabilityChecks) {
    let is_light = recipe.is_light;
    let by_lightness = |on_light: f64, on_dark: f64| if is_light { on_light } else { on_dark };
    let base = hex_to_oklch(&recipe.base);
    let base_hue = base.h;
    let harmony_hues = harmony_hues(base_hue, &recipe.harmony);
    let chroma = base.c.clamp(0.04, 0.16);
    // Backgrounds and texts have only a trace of the colour.
    let tint = (0.01 + base.c * 0.12).clamp(0.01, 0.03);
    let named_hue = |name: &str, share: f64| {
        let original_hue = NAMED_HUES.iter().find(|(hue, _)| *hue == name).map_or(0.0, |(_, h)| *h);
        if recipe.has_matching_colors { shifted_hue(original_hue, harmony_hues, share) } else { original_hue }
    };
    let mut colors = Colors::new();
    let mut add_color = |name: &str, color: String| {
        colors.insert(name.into(), color.clone());
        color
    };
    // In a dark theme, the backgrounds that are higher up are lighter. In a light theme, they are darker.
    let background = add_color("bg", oklch_to_hex(by_lightness(0.97, 0.28), tint, base_hue));
    let raised_background = add_color("bgRaised", oklch_to_hex(by_lightness(0.935, 0.31), tint, base_hue));
    for (name, lightness) in [
        ("bgHigh", by_lightness(0.90, 0.35)),
        ("border", by_lightness(0.86, 0.39)),
        ("bgSelect", by_lightness(0.82, 0.43)),
    ] {
        add_color(name, oklch_to_hex(lightness, tint, base_hue));
    }
    // Makes a colour that can be read on the bar's cards.
    let readable = |lightness: f64, chroma: f64, hue: f64, min_contrast: f64| {
        readable_color(lightness, chroma, hue, &raised_background, min_contrast, is_light)
    };
    let text_color = add_color("text", readable(by_lightness(0.25, 0.92), tint, base_hue, 7.0));
    add_color("textSoft", readable(by_lightness(0.38, 0.82), tint, base_hue, 4.5));
    add_color("textDim", readable(by_lightness(0.45, 0.74), tint, base_hue, 4.5));
    add_color("textFaint", readable(by_lightness(0.55, 0.64), tint, base_hue, 3.0));
    let hue_chroma = chroma.min(0.15);
    for name in ["orange", "aqua", "blue", "purple"] {
        add_color(name, readable(by_lightness(0.52, 0.74), hue_chroma, named_hue(name, HUE_SHIFT), 3.0));
    }
    // In a dark theme red is the darkest of the three and yellow the lightest. In a light theme it is the
    // other way round.
    let red_chroma = (chroma + 0.03).min(0.17);
    let red = readable(by_lightness(0.60, 0.64), red_chroma, named_hue("red", MEANING_HUE_SHIFT), 3.0);
    let green = readable(by_lightness(0.48, 0.76), hue_chroma, named_hue("green", MEANING_HUE_SHIFT), 3.0);
    let green = distinct_color(&green, &[&red], is_light);
    let yellow = readable(by_lightness(0.38, 0.88), hue_chroma, named_hue("yellow", MEANING_HUE_SHIFT), 3.0);
    let yellow = distinct_color(&yellow, &[&red, &green], is_light);
    for (color_names, color) in
        [(["red", "error"], red), (["green", "success"], green), (["yellow", "warning"], yellow)]
    {
        color_names.into_iter().for_each(|name| _ = add_color(name, color.clone()));
    }
    let accent_color = add_color("accent", readable(by_lightness(0.50, 0.76), chroma, harmony_hues[0], 4.5));
    let is_monochrome = recipe.harmony == "monochrome";
    let highlight = if is_monochrome {
        readable(by_lightness(0.38, 0.88), chroma * 0.6, base_hue, 3.0)
    } else {
        readable(by_lightness(0.50, 0.76), chroma, harmony_hues[1], 3.0)
    };
    add_color("highlight", distinct_color(&highlight, &[&accent_color], is_light));
    add_color("textOnAccent", background);
    add_color("buttonText", text_color.clone());
    let hover_color = if is_monochrome {
        distinct_color(
            &readable(by_lightness(0.44, 0.82), chroma * 0.8, base_hue, 3.0),
            &[&accent_color],
            is_light,
        )
    } else {
        readable(by_lightness(0.50, 0.80), chroma, harmony_hues[2], 3.0)
    };
    add_color("buttonHover", hover_color);
    let behind_text = |lightness: f64, chroma: f64, hue: f64| {
        readable_color(lightness, chroma, hue, &text_color, 4.5, !is_light)
    };
    // These are backgrounds with text on them, so their lightness moves away from the text's.
    add_color("focused", behind_text(by_lightness(0.85, 0.45), 0.05, base_hue));
    add_color(
        "urgent",
        behind_text(by_lightness(0.85, 0.50), if is_monochrome { 0.14 } else { 0.10 }, harmony_hues[1]),
    );
    add_color("muted", behind_text(by_lightness(0.86, 0.45), 0.06, named_hue("blue", HUE_SHIFT)));

    let fixed_colors: Colors = recipe
        .fixed_colors
        .iter()
        .filter_map(|(name, color)| Some((name.clone(), to_hex(parse_hex(color)?))))
        .collect();
    for (name, color) in &fixed_colors {
        if let Some(theme_color) = colors.get_mut(name) {
            theme_color.clone_from(color);
        }
    }
    for (name, source_name) in COPIED_COLORS {
        if let Some(color) = fixed_colors.get(source_name).filter(|_| !fixed_colors.contains_key(name)) {
            colors.insert(name.into(), color.clone());
        }
    }
    let checks = check_colors(&colors);
    (colors, checks)
}

fn check_colors(colors: &Colors) -> ReadabilityChecks {
    let color_of = |name: &str| colors.get(name).map(String::as_str).unwrap_or_default();
    let contrast_of = |name: &str| (contrast(color_of(name), color_of("bgRaised")) * 10.0).round() / 10.0;
    let lightness_difference =
        |a: &str, b: &str| (hex_to_oklch(color_of(a)).l - hex_to_oklch(color_of(b)).l).abs();
    let distinct_pairs = [("error", "success"), ("success", "warning"), ("error", "warning")];
    let are_distinct =
        distinct_pairs.iter().all(|(a, b)| lightness_difference(a, b) >= MIN_LIGHTNESS_DIFFERENCE - 0.005);
    let (text_contrast, accent_contrast, faint_contrast) =
        (contrast_of("text"), contrast_of("accent"), contrast_of("textFaint"));
    let is_readable = text_contrast >= 7.0
        && contrast_of("textSoft") >= 4.5
        && faint_contrast >= 3.0
        && accent_contrast >= 4.5
        && are_distinct;
    ReadabilityChecks { text_contrast, accent_contrast, faint_contrast, is_readable }
}

// ── what a colour is called ──

/// The names of the colours, each with three limits. Below the first lightness the colour is called "dark",
/// above the second "light", and below the third, a chroma, "greyish". The limits follow the xkcd colour
/// survey (xkcd.com/color/rgb.txt, CC0).
const COLOR_NAMES: [(&str, f64, f64, f64); 9] = [
    ("red", 0.47, 0.66, 0.09),
    ("orange", 0.0, 0.78, 0.0),
    ("brown", 0.37, 0.63, 0.0),
    ("yellow", 0.78, 0.972, 0.0),
    ("green", 0.50, 0.86, 0.065),
    ("turquoise", 0.50, 0.91, 0.05),
    ("blue", 0.39, 0.76, 0.06),
    ("purple", 0.37, 0.69, 0.065),
    ("pink", 0.60, 0.82, 0.06),
];

/// Returns the everyday name of a colour, as a key for translation such as "light_green".
pub fn color_name(rgb: Rgb) -> String {
    let Oklch { l, c, h } = rgb_to_oklch(rgb);
    if l < 0.17 || (l < 0.24 && c < 0.03) {
        return "black".into();
    }
    if l > 0.965 && c < 0.02 {
        return "white".into();
    }
    if c < 0.025 {
        return if l > 0.80 {
            "light_grey"
        } else if l < 0.45 {
            "dark_grey"
        } else {
            "grey"
        }
        .into();
    }
    let hue = hue_name(Oklch { l, c, h });
    let (_, dark_limit, light_limit, greyish_limit) =
        COLOR_NAMES.into_iter().find(|(name, ..)| *name == hue).unwrap_or(COLOR_NAMES[0]);
    let prefix = if l < dark_limit {
        "dark_"
    } else if l > light_limit {
        "light_"
    } else if c < greyish_limit {
        "greyish_"
    } else {
        ""
    };
    format!("{prefix}{hue}")
}

pub fn hue_name(Oklch { l, c, h }: Oklch) -> &'static str {
    match h {
        h if !(12.0..338.0).contains(&h) => match h {
            _ if l > 0.5 => "pink",
            338.0..350.0 => "purple",
            _ => "red",
        },
        h if h < 38.0 => {
            if l > 0.74 || (h < 18.0 && l > 0.64) {
                "pink"
            } else {
                "red"
            }
        }
        h if h < 100.0 && (l < 0.62 || c < 0.095) && l < 0.92 => "brown",
        h if h < 78.0 => "orange",
        h if h < 116.0 => "yellow",
        h if h < 168.0 => "green",
        h if h < 212.0 => "turquoise",
        h if h < 287.0 => "blue",
        _ => "purple",
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn is_near_hue(a: f64, b: f64) -> bool {
        ((a - b + 540.0) % 360.0 - 180.0).abs() < 0.01
    }

    #[test]
    fn colours_convert_there_and_back() {
        for color_hex in [
            "#83c092", "#e67e80", "#ffb000", "#2d353b", "#fdf6e3", "#000000", "#ffffff", "#010203", "#ff00ff",
        ] {
            let Oklch { l, c, h } = hex_to_oklch(color_hex);
            assert_eq!(oklch_to_hex(l, c, h), color_hex);
            assert_eq!(to_hex(hsv_to_rgb(rgb_to_hsv(parse_hex(color_hex).unwrap()))), color_hex);
        }
        assert!(
            parse_hex("red").is_none() && parse_hex("#12345").is_none() && parse_hex(" 83C092").is_some()
        );
        assert!((contrast("#000000", "#ffffff") - 21.0).abs() < 0.01);
        for h in 0..720 {
            let h = f64::from(h) / 2.0;
            assert!(is_near_hue(painter_to_hue(hue_to_painter(h)), h), "{h}");
        }
    }

    #[test]
    fn harmonies_give_the_right_hues() {
        let chord = harmony_hues(25.0, "chord");
        assert!(
            is_near_hue(chord[1], PAINTER_HUES[3]) && is_near_hue(chord[2], PAINTER_HUES[7]),
            "{chord:?}"
        );
        let mirror = harmony_hues(25.0, "chordMirror");
        assert!(
            is_near_hue(mirror[1], PAINTER_HUES[9]) && is_near_hue(mirror[2], PAINTER_HUES[5]),
            "{mirror:?}"
        );
        assert!(is_near_hue(shifted_hue(250.0, [145.0; 3], 0.5), PAINTER_HUES[7]));
        assert!(is_near_hue(shifted_hue(95.0, [30.0, 95.0, 200.0], 0.5), 95.0), "it's on one: it stays");
        assert!(is_near_hue(shifted_hue(25.0, [347.5, 145.0, 250.0], 0.5), painter_to_hue(11.5)));
    }

    #[test]
    fn colours_set_by_hand_are_kept() {
        let fixed_colors = |pairs: &[(&str, &str)]| {
            pairs.iter().map(|(name, hex)| ((*name).into(), (*hex).into())).collect()
        };
        let mut recipe = Recipe {
            base: "#83c092".into(),
            harmony: "triadic".into(),
            is_light: false,
            has_matching_colors: false,
            fixed_colors: fixed_colors(&[
                ("red", "#FF0000"),
                ("accent", "#123456"),
                ("text", "nope"),
                ("sky", "#ffffff"),
            ]),
        };
        let (colors, checks) = make_theme(&recipe);
        assert_eq!((colors["red"].as_str(), colors["accent"].as_str()), ("#ff0000", "#123456"));
        assert_eq!(colors["error"], "#ff0000", "it follows");
        assert!(parse_hex(&colors["text"]).is_some() && !colors.contains_key("sky") && !checks.is_readable);
        recipe.fixed_colors = fixed_colors(&[("red", "#ff0000"), ("error", "#00ff00")]);
        let (colors, _) = make_theme(&recipe);
        assert_eq!((colors["red"].as_str(), colors["error"].as_str()), ("#ff0000", "#00ff00"));
    }

    /// Checks the names of some well-known colours.
    #[test]
    fn colours_get_everyday_names() {
        let name_of = |hex: &str| color_name(parse_hex(hex).unwrap());
        for (hex, name) in [
            ("#00ff00", "light_green"),
            ("#000000", "black"),
            ("#ffffff", "white"),
            ("#808080", "grey"),
            ("#ff0000", "red"),
            ("#0000ff", "blue"),
            ("#83c092", "green"),
        ] {
            assert_eq!(name_of(hex), name, "{hex}");
        }
    }

    /// Whatever a theme is made from, it has every colour, is readable, and has colours that differ in
    /// brightness.
    #[test]
    fn every_theme_can_be_used() {
        let mut bases: Vec<_> = ["#000000", "#ffffff", "#808080"].map(String::from).into();
        for h in (0..360).step_by(15) {
            bases.extend(
                [(0.7, 0.15), (0.6, 0.05), (0.85, 0.08)].map(|(l, c)| oklch_to_hex(l, c, f64::from(h))),
            );
        }
        let recipes = bases.iter().flat_map(|base| {
            HARMONIES.iter().flat_map(move |harmony| {
                [(false, false), (false, true), (true, false), (true, true)].map(
                    |(is_light, has_set_palette)| Recipe {
                        base: base.clone(),
                        harmony: (*harmony).into(),
                        is_light,
                        has_matching_colors: has_set_palette,
                        fixed_colors: Colors::new(),
                    },
                )
            })
        });
        for recipe in recipes {
            let (colors, checks) = make_theme(&recipe);
            let color_of = |name: &str| colors[name].as_str();
            let lightness_of = |name: &str| hex_to_oklch(color_of(name)).l;
            assert_eq!(colors.len(), 27, "{recipe:?}");
            assert!(checks.is_readable, "{recipe:?} {checks:?}");
            for (min_contrast, names) in [
                (7.0, &["text"][..]),
                (4.5, &["textSoft", "textDim", "accent"]),
                (
                    3.0,
                    &["textFaint", "red", "orange", "yellow", "green", "aqua", "blue", "purple", "highlight"],
                ),
            ] {
                names.iter().for_each(|name| {
                    assert!(
                        contrast(color_of(name), color_of("bgRaised")) >= min_contrast,
                        "{name} {recipe:?}"
                    )
                });
            }
            for background in ["focused", "urgent", "muted"] {
                assert!(contrast(color_of("text"), color_of(background)) >= 4.5, "{background} {recipe:?}");
            }
            for (a, b) in
                [("error", "success"), ("success", "warning"), ("error", "warning"), ("accent", "highlight")]
            {
                assert!(
                    (lightness_of(a) - lightness_of(b)).abs() >= MIN_LIGHTNESS_DIFFERENCE - 0.005,
                    "{a} {b} {recipe:?}"
                );
            }
            assert_eq!(recipe.is_light, lightness_of("bg") > 0.6, "{recipe:?}");
            let error = hex_to_oklch(color_of("error"));
            let distance_from_red =
                ((hue_to_painter(error.h) - hue_to_painter(25.0) + 18.0) % 12.0 - 6.0).abs();
            assert!(error.c <= 0.03 || distance_from_red <= 1.5, "red is still red: {recipe:?}");
        }
    }
}
