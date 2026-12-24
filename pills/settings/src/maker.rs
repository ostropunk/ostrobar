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
const APART: f64 = 0.1;
/// The harmonies, which decide the hues that go with the first colour.
///
/// `chord` is H. G. Maratta's colour chord (Denman Ross, The Painter's Palette, 1919): on a circle of 12
/// hues, it takes those that are a fourth and a fifth further on. `chordMirror` goes the other way round.
/// `monochrome` has a single hue, and its colours differ in lightness alone (after Ostwald).
pub const HARMONIES: [&str; 7] =
    ["complementary", "analogous", "triadic", "split", "monochrome", "chord", "chordMirror"];
/// How far the named hues are moved towards the harmony's hues when the palette is `set`, as a share of the
/// way. Robert Henri's students laid out their palettes like that. `SET_KEEP` is for error, success and
/// warning, which move less, so that red still looks red.
const SET_PULL: f64 = 0.5;
const SET_KEEP: f64 = 0.25;
/// The hues that have a name in the theme, in degrees.
const HUES: [(&str, f64); 7] = [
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
const PAINTER: [f64; 12] = [25.0, 40.0, 55.0, 75.0, 95.0, 120.0, 145.0, 197.5, 250.0, 280.0, 310.0, 347.5];
/// When the user sets the second colour of a pair by hand, the first one gets the same value, unless it is
/// set by hand too.
const FOLLOWS: [(&str, &str); 5] = [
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
    pub light: bool,
    /// Whether the named hues are moved towards the harmony, see `SET_PULL`.
    pub set: bool,
    /// The colours that the user has set by hand, which are used unchanged.
    pub pins: Colors,
}

/// The result of checking a theme. The numbers are the contrast against the raised background. `ok` is whether
/// the texts and the accent are readable and error, success and warning differ enough in lightness.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Checks {
    pub text: f64,
    pub accent: f64,
    pub faint: f64,
    pub ok: bool,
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
pub fn read(hex: &str) -> Option<Rgb> {
    let hex = hex.trim();
    let hex = hex.strip_prefix('#').unwrap_or(hex);
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let part = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok().map(|v| f64::from(v) / 255.0);
    Some([part(0)?, part(2)?, part(4)?])
}

pub fn hex(rgb: Rgb) -> String {
    let [r, g, b] = rgb.map(|part| (part.clamp(0.0, 1.0) * 255.0).round() as u8);
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn linear(c: f64) -> f64 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn from_linear(c: f64) -> f64 {
    if c <= 0.003_130_8 { 12.92 * c } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

/// Converts a colour to Björn Ottosson's OKLab, as lightness, chroma and hue.
pub fn oklch(rgb: Rgb) -> Oklch {
    let [r, g, b] = rgb.map(linear);
    let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
    let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
    let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
    let lightness = 0.210_454_255_3 * l + 0.793_617_785_0 * m - 0.004_072_046_8 * s;
    let a = 1.977_998_495_1 * l - 2.428_592_205_0 * m + 0.450_593_709_9 * s;
    let b = 0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766_0 * s;
    Oklch { l: lightness, c: a.hypot(b), h: b.atan2(a).to_degrees().rem_euclid(360.0) }
}

fn rgb_of(l: f64, c: f64, h: f64) -> Rgb {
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
    .map(from_linear)
}

/// Returns the colour with this lightness, chroma and hue. If the screen can't show it, the chroma is lowered
/// until it can.
pub fn color(l: f64, c: f64, h: f64) -> String {
    let l = l.clamp(0.0, 1.0);
    let fits = |rgb: Rgb| rgb.iter().all(|part| (-0.0005..=1.0005).contains(part));
    let whole = rgb_of(l, c, h);
    if fits(whole) {
        return hex(whole);
    }
    let (mut low, mut high) = (0.0, c);
    for _ in 0..20 {
        let middle = (low + high) / 2.0;
        if fits(rgb_of(l, middle, h)) { low = middle } else { high = middle }
    }
    hex(rgb_of(l, low, h))
}

pub fn hsv([r, g, b]: Rgb) -> Hsv {
    let most = r.max(g).max(b);
    let range = most - r.min(g).min(b);
    let h = if range == 0.0 {
        0.0
    } else if most == r {
        (g - b) / range
    } else if most == g {
        (b - r) / range + 2.0
    } else {
        (r - g) / range + 4.0
    };
    Hsv { h: (h * 60.0).rem_euclid(360.0), s: if most == 0.0 { 0.0 } else { range / most }, v: most }
}

pub fn from_hsv(Hsv { h, s, v }: Hsv) -> Rgb {
    [5.0, 3.0, 1.0].map(|n| {
        let k = (n + h / 60.0) % 6.0;
        v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)
    })
}

/// Reads one of the theme's own colours, which are always valid.
fn seen(hex: &str) -> Oklch {
    oklch(read(hex).unwrap_or_default())
}

// ── how it reads ──

fn contrast(a: &str, b: &str) -> f64 {
    let luminance = |hex| {
        let [r, g, b] = read(hex).unwrap_or_default().map(linear);
        0.2126 * r + 0.7152 * g + 0.0722 * b
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Makes a colour lighter or darker in small steps until `right` accepts it.
fn until(mut l: f64, c: f64, h: f64, darker: bool, right: impl Fn(&str, f64) -> bool) -> String {
    let mut now = color(l, c, h);
    for _ in 0..100 {
        if right(&now, l) {
            break;
        }
        l = (l + if darker { -0.01 } else { 0.01 }).clamp(0.0, 1.0);
        now = color(l, c, h);
    }
    now
}

/// Moves a colour's lightness away from the background `on` until the contrast is at least `least`.
fn readable(l: f64, c: f64, h: f64, on: &str, least: f64, darker: bool) -> String {
    until(l, c, h, darker, |hex, _| contrast(hex, on) >= least)
}

/// Moves a colour's lightness further until it differs enough from all the others.
fn apart(hex: &str, others: &[&str], darker: bool) -> String {
    let Oklch { l, c, h } = seen(hex);
    until(l, c, h, darker, |_, l| others.iter().all(|other| (l - seen(other).l).abs() >= APART))
}

// ── the hues ──

/// Returns the place of a hue on the painter's circle, from 0 to 12. Both 0 and 12 are red.
fn to_painter(h: f64) -> f64 {
    let h = h.rem_euclid(360.0);
    let place = |i: usize| {
        let (from, to) = (PAINTER[i], if i < 11 { PAINTER[i + 1] } else { PAINTER[0] + 360.0 });
        let h = if h < from { h + 360.0 } else { h };
        (h < to).then_some(i as f64 + (h - from) / (to - from))
    };
    (0..12).find_map(place).unwrap_or_default()
}

fn from_painter(at: f64) -> f64 {
    let at = at.rem_euclid(12.0);
    let i = (at.floor() as usize).min(11);
    let (from, to) = (PAINTER[i], if i < 11 { PAINTER[i + 1] } else { PAINTER[0] + 360.0 });
    (from + (at - i as f64) * (to - from)) % 360.0
}

/// Returns the first hue and the two that go with it in this harmony.
fn harmony(h: f64, name: &str) -> [f64; 3] {
    let turned = |by: f64| (h + by).rem_euclid(360.0);
    let on = |steps: f64| from_painter(to_painter(h) + steps);
    match name {
        "analogous" => [h, turned(30.0), turned(-30.0)],
        "triadic" => [h, turned(120.0), turned(240.0)],
        "split" => [h, turned(150.0), turned(210.0)],
        "monochrome" => [h, h, h],
        "chord" => [h, on(3.0), on(7.0)],
        "chordMirror" => [h, on(-3.0), on(-7.0)],
        _ => [h, turned(180.0), turned(180.0)],
    }
}

/// Moves a hue towards the nearest of the three, along the painter's circle. `share` is how much of the way
/// it moves.
fn pulled(h: f64, hues: [f64; 3], share: f64) -> f64 {
    let at = to_painter(h);
    let ways = hues.map(|hue| (to_painter(hue) - at + 18.0) % 12.0 - 6.0);
    let nearest = ways.into_iter().min_by(|a, b| a.abs().total_cmp(&b.abs())).unwrap_or_default();
    from_painter(at + nearest * share)
}

// ── the theme ──

/// Works out every colour of a theme.
pub fn make(recipe: &Recipe) -> (Colors, Checks) {
    let light = recipe.light;
    let of = |on_light: f64, on_dark: f64| if light { on_light } else { on_dark };
    let base = seen(&recipe.base);
    let h = base.h;
    let hues = harmony(h, &recipe.harmony);
    let chroma = base.c.clamp(0.04, 0.16);
    // Backgrounds and texts have only a trace of the colour.
    let tint = (0.01 + base.c * 0.12).clamp(0.01, 0.03);
    let hue = |name: &str, share: f64| {
        let own = HUES.iter().find(|(hue, _)| *hue == name).map_or(0.0, |(_, h)| *h);
        if recipe.set { pulled(own, hues, share) } else { own }
    };
    let mut all = Colors::new();
    let mut put = |name: &str, color: String| {
        all.insert(name.into(), color.clone());
        color
    };
    // In a dark theme, the backgrounds that are higher up are lighter. In a light theme, they are darker.
    let bg = put("bg", color(of(0.97, 0.28), tint, h));
    let on = put("bgRaised", color(of(0.935, 0.31), tint, h));
    for (name, l) in [("bgHigh", of(0.90, 0.35)), ("border", of(0.86, 0.39)), ("bgSelect", of(0.82, 0.43))] {
        put(name, color(l, tint, h));
    }
    let text = put("text", readable(of(0.25, 0.92), tint, h, &on, 7.0, light));
    put("textSoft", readable(of(0.38, 0.82), tint, h, &on, 4.5, light));
    put("textDim", readable(of(0.45, 0.74), tint, h, &on, 4.5, light));
    put("textFaint", readable(of(0.55, 0.64), tint, h, &on, 3.0, light));
    let plain = chroma.min(0.15);
    for name in ["orange", "aqua", "blue", "purple"] {
        put(name, readable(of(0.52, 0.74), plain, hue(name, SET_PULL), &on, 3.0, light));
    }
    // In a dark theme red is the darkest of the three and yellow the lightest. In a light theme it is the
    // other way round.
    let vivid = (chroma + 0.03).min(0.17);
    let red = readable(of(0.60, 0.64), vivid, hue("red", SET_KEEP), &on, 3.0, light);
    let green = readable(of(0.48, 0.76), plain, hue("green", SET_KEEP), &on, 3.0, light);
    let green = apart(&green, &[&red], light);
    let yellow = readable(of(0.38, 0.88), plain, hue("yellow", SET_KEEP), &on, 3.0, light);
    let yellow = apart(&yellow, &[&red, &green], light);
    for (names, color) in
        [(["red", "error"], red), (["green", "success"], green), (["yellow", "warning"], yellow)]
    {
        names.into_iter().for_each(|name| _ = put(name, color.clone()));
    }
    let accent = put("accent", readable(of(0.50, 0.76), chroma, hues[0], &on, 4.5, light));
    let mono = recipe.harmony == "monochrome";
    let highlight = if mono {
        readable(of(0.38, 0.88), chroma * 0.6, h, &on, 3.0, light)
    } else {
        readable(of(0.50, 0.76), chroma, hues[1], &on, 3.0, light)
    };
    put("highlight", apart(&highlight, &[&accent], light));
    put("textOnAccent", bg);
    put("buttonText", text.clone());
    let hover = if mono {
        apart(&readable(of(0.44, 0.82), chroma * 0.8, h, &on, 3.0, light), &[&accent], light)
    } else {
        readable(of(0.50, 0.80), chroma, hues[2], &on, 3.0, light)
    };
    put("buttonHover", hover);
    // These are backgrounds with text on them, so their lightness moves away from the text's.
    put("focused", readable(of(0.85, 0.45), 0.05, h, &text, 4.5, !light));
    put("urgent", readable(of(0.85, 0.50), if mono { 0.14 } else { 0.10 }, hues[1], &text, 4.5, !light));
    put("muted", readable(of(0.86, 0.45), 0.06, hue("blue", SET_PULL), &text, 4.5, !light));

    let pins: Colors =
        recipe.pins.iter().filter_map(|(name, color)| Some((name.clone(), hex(read(color)?)))).collect();
    for (name, color) in &pins {
        if let Some(own) = all.get_mut(name) {
            own.clone_from(color);
        }
    }
    for (name, after) in FOLLOWS {
        if let Some(color) = pins.get(after).filter(|_| !pins.contains_key(name)) {
            all.insert(name.into(), color.clone());
        }
    }
    let checks = checks(&all);
    (all, checks)
}

fn checks(all: &Colors) -> Checks {
    let one = |name: &str| all.get(name).map(String::as_str).unwrap_or_default();
    let reads = |name: &str| (contrast(one(name), one("bgRaised")) * 10.0).round() / 10.0;
    let between = |a: &str, b: &str| (seen(one(a)).l - seen(one(b)).l).abs();
    let apart = [("error", "success"), ("success", "warning"), ("error", "warning")];
    let apart = apart.iter().all(|(a, b)| between(a, b) >= APART - 0.005);
    let (text, accent, faint) = (reads("text"), reads("accent"), reads("textFaint"));
    let ok = text >= 7.0 && reads("textSoft") >= 4.5 && faint >= 3.0 && accent >= 4.5 && apart;
    Checks { text, accent, faint, ok }
}

// ── what a colour is called ──

/// The names of the colours, each with three limits. Below the first lightness the colour is called "dark",
/// above the second "light", and below the third, a chroma, "greyish". The limits follow the xkcd colour
/// survey (xkcd.com/color/rgb.txt, CC0).
const NAMED: [(&str, f64, f64, f64); 9] = [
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
pub fn name(rgb: Rgb) -> String {
    let Oklch { l, c, h } = oklch(rgb);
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
    let (_, dark, light, dull) = NAMED.into_iter().find(|(name, ..)| *name == hue).unwrap_or(NAMED[0]);
    let how = if l < dark {
        "dark_"
    } else if l > light {
        "light_"
    } else if c < dull {
        "greyish_"
    } else {
        ""
    };
    format!("{how}{hue}")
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

    fn near(a: f64, b: f64) -> bool {
        ((a - b + 540.0) % 360.0 - 180.0).abs() < 0.01
    }

    #[test]
    fn a_colour_there_and_back() {
        for one in [
            "#83c092", "#e67e80", "#ffb000", "#2d353b", "#fdf6e3", "#000000", "#ffffff", "#010203", "#ff00ff",
        ] {
            let Oklch { l, c, h } = seen(one);
            assert_eq!(color(l, c, h), one);
            assert_eq!(hex(from_hsv(hsv(read(one).unwrap()))), one);
        }
        assert!(read("red").is_none() && read("#12345").is_none() && read(" 83C092").is_some());
        assert!((contrast("#000000", "#ffffff") - 21.0).abs() < 0.01);
        for h in 0..720 {
            let h = f64::from(h) / 2.0;
            assert!(near(from_painter(to_painter(h)), h), "{h}");
        }
    }

    #[test]
    fn the_harmonies() {
        let chord = harmony(25.0, "chord");
        assert!(near(chord[1], PAINTER[3]) && near(chord[2], PAINTER[7]), "{chord:?}");
        let mirror = harmony(25.0, "chordMirror");
        assert!(near(mirror[1], PAINTER[9]) && near(mirror[2], PAINTER[5]), "{mirror:?}");
        assert!(near(pulled(250.0, [145.0; 3], 0.5), PAINTER[7]));
        assert!(near(pulled(95.0, [30.0, 95.0, 200.0], 0.5), 95.0), "it's on one: it stays");
        assert!(near(pulled(25.0, [347.5, 145.0, 250.0], 0.5), from_painter(11.5)));
    }

    #[test]
    fn colours_set_by_hand() {
        let pins = |all: &[(&str, &str)]| all.iter().map(|(a, b)| ((*a).into(), (*b).into())).collect();
        let mut recipe = Recipe {
            base: "#83c092".into(),
            harmony: "triadic".into(),
            light: false,
            set: false,
            pins: pins(&[("red", "#FF0000"), ("accent", "#123456"), ("text", "nope"), ("sky", "#ffffff")]),
        };
        let (all, checks) = make(&recipe);
        assert_eq!((all["red"].as_str(), all["accent"].as_str()), ("#ff0000", "#123456"));
        assert_eq!(all["error"], "#ff0000", "it follows");
        assert!(read(&all["text"]).is_some() && !all.contains_key("sky") && !checks.ok);
        recipe.pins = pins(&[("red", "#ff0000"), ("error", "#00ff00")]);
        let (all, _) = make(&recipe);
        assert_eq!((all["red"].as_str(), all["error"].as_str()), ("#ff0000", "#00ff00"));
    }

    /// Checks the names of some well-known colours.
    #[test]
    fn what_they_are_called() {
        let named = |one: &str| name(read(one).unwrap());
        for (one, name) in [
            ("#00ff00", "light_green"),
            ("#000000", "black"),
            ("#ffffff", "white"),
            ("#808080", "grey"),
            ("#ff0000", "red"),
            ("#0000ff", "blue"),
            ("#83c092", "green"),
        ] {
            assert_eq!(named(one), name, "{one}");
        }
    }

    /// Whatever a theme is made from, it has every colour, is readable, and has colours that differ in
    /// brightness.
    #[test]
    fn every_theme_can_be_used() {
        let mut bases: Vec<_> = ["#000000", "#ffffff", "#808080"].map(String::from).into();
        for h in (0..360).step_by(15) {
            bases.extend([(0.7, 0.15), (0.6, 0.05), (0.85, 0.08)].map(|(l, c)| color(l, c, f64::from(h))));
        }
        let all = bases.iter().flat_map(|base| {
            HARMONIES.iter().flat_map(move |harmony| {
                [(false, false), (false, true), (true, false), (true, true)].map(|(light, set)| Recipe {
                    base: base.clone(),
                    harmony: (*harmony).into(),
                    light,
                    set,
                    pins: Colors::new(),
                })
            })
        });
        for recipe in all {
            let (all, checks) = make(&recipe);
            let one = |name: &str| all[name].as_str();
            let l = |name: &str| seen(one(name)).l;
            assert_eq!(all.len(), 27, "{recipe:?}");
            assert!(checks.ok, "{recipe:?} {checks:?}");
            for (least, names) in [
                (7.0, &["text"][..]),
                (4.5, &["textSoft", "textDim", "accent"]),
                (
                    3.0,
                    &["textFaint", "red", "orange", "yellow", "green", "aqua", "blue", "purple", "highlight"],
                ),
            ] {
                names.iter().for_each(|name| {
                    assert!(contrast(one(name), one("bgRaised")) >= least, "{name} {recipe:?}")
                });
            }
            for under in ["focused", "urgent", "muted"] {
                assert!(contrast(one("text"), one(under)) >= 4.5, "{under} {recipe:?}");
            }
            for (a, b) in
                [("error", "success"), ("success", "warning"), ("error", "warning"), ("accent", "highlight")]
            {
                assert!((l(a) - l(b)).abs() >= APART - 0.005, "{a} {b} {recipe:?}");
            }
            assert_eq!(recipe.light, l("bg") > 0.6, "{recipe:?}");
            let error = seen(one("error"));
            let off = ((to_painter(error.h) - to_painter(25.0) + 18.0) % 12.0 - 6.0).abs();
            assert!(error.c <= 0.03 || off <= 1.5, "red is still red: {recipe:?}");
        }
    }
}
