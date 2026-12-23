//! Draws the map in the theme's colours. This file says what is drawn from a vector tile, in which colour,
//! and how wide. The data comes from OpenStreetMap, sorted as OpenMapTiles does it:
//! <https://openmaptiles.org/schema>. The names are drawn on top of this, by `names`.

use crate::{
    chart::Ink,
    mvt::{Feature, Shape, Sheet},
    tiles::TILE,
};
use Drawn::{Area, Around, Dashes, Line};
use cairo::{Context, Format, ImageSurface, LineCap, LineJoin};

/// The closest zoom that the server has data for. At closer zooms the same data is drawn larger, and stays
/// just as sharp.
pub const CLOSEST: u8 = 14;

/// The keys that the drawing needs from the map data.
pub const READ: [&str; 4] = ["class", "admin_level", "maritime", "brunnel"];

/// A data tile: its zoom, column and row.
pub type Data = (u8, u32, u32);
type Rgb = [u8; 3];

/// The theme's colours that the map is made from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Theme {
    pub ground: Rgb,
    pub text: Rgb,
    pub blue: Rgb,
    pub green: Rgb,
    pub yellow: Rgb,
    pub orange: Rgb,
}

pub fn ink(rgb: Rgb) -> Ink {
    let [r, g, b] = rgb.map(|value| f64::from(value) / 255.0);
    (r, g, b)
}

/// What something on the map is. Each role has its own brightness, so that they can be told apart without
/// seeing their hues. The colours are in [`Theme::of`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Town,
    Grounds,
    Grass,
    Park,
    Wood,
    Ice,
    Water,
    Stream,
    Building,
    Airfield,
    Casing,
    Motorway,
    Major,
    Middle,
    Minor,
    Path,
    Rail,
    Tunnel,
    Border,
}

pub fn mix(a: Ink, b: Ink, part: f64) -> Ink {
    let one = |a: f64, b: f64| a + (b - a) * part;
    (one(a.0, b.0), one(a.1, b.1), one(a.2, b.2))
}

impl Theme {
    /// Picks the colours by their names in the theme. A colour that the theme doesn't have gets the colour of
    /// the text.
    pub fn named(color: impl Fn(&str) -> Option<Rgb>) -> Self {
        let text = color("text").unwrap_or([128; 3]);
        let one = |name: &str| color(name).unwrap_or(text);
        Self {
            ground: color("bg").unwrap_or([0; 3]),
            text,
            blue: one("blue"),
            green: one("green"),
            yellow: one("yellow"),
            orange: one("orange"),
        }
    }

    pub fn ground(&self) -> Ink {
        ink(self.ground)
    }

    /// Makes the colours for a light map from a dark theme, or for a dark map from a light theme. The ground
    /// and the text trade lightness. The other colours keep their hue but are changed to stand out from the
    /// new ground.
    pub fn turned(&self, light: bool) -> Self {
        const GREY: f64 = 0.25;
        const FULL: f64 = 0.55;
        let shade = |color: Rgb, low: f64, high: f64| {
            let (hue, lightness, full) = hls(color);
            rgb(hue, (1.0 - lightness).clamp(low, high), full.min(GREY))
        };
        let stand_out = |color: Rgb| {
            let (hue, lightness, full) = hls(color);
            let its = if light { lightness.min(0.42) } else { lightness.max(0.62) };
            if its.to_bits() == lightness.to_bits() { color } else { rgb(hue, its, full.min(FULL)) }
        };
        Self {
            ground: if light { shade(self.ground, 0.93, 0.97) } else { shade(self.ground, 0.11, 0.16) },
            text: if light { shade(self.text, 0.0, 0.3) } else { shade(self.text, 0.75, 1.0) },
            blue: stand_out(self.blue),
            green: stand_out(self.green),
            yellow: stand_out(self.yellow),
            orange: stand_out(self.orange),
        }
    }

    pub fn of(&self, role: Role) -> Ink {
        let [text, blue, green] = [self.text, self.blue, self.green].map(ink);
        let [yellow, orange] = [self.yellow, self.orange].map(ink);
        let (to, part) = match role {
            Role::Town => (text, 0.03),
            Role::Grounds => (text, 0.07),
            Role::Grass => (green, 0.15),
            Role::Park => (green, 0.19),
            Role::Wood => (green, 0.24),
            Role::Ice => (text, 0.10),
            Role::Water => (blue, 0.38),
            Role::Stream => (blue, 0.50),
            Role::Building => (text, 0.12),
            Role::Airfield => (text, 0.15),
            Role::Casing => (text, 0.30),
            Role::Motorway => (orange, 0.62),
            Role::Major => (yellow, 0.50),
            Role::Middle => (yellow, 0.30),
            Role::Minor => (text, 0.22),
            Role::Path => (text, 0.32),
            Role::Rail => (text, 0.40),
            Role::Tunnel => (text, 0.14),
            Role::Border => (text, 0.35),
        };
        mix(self.ground(), to, part)
    }
}

/// Returns the hue, the lightness and the saturation, each from 0 to 1.
fn hls(color: Rgb) -> (f64, f64, f64) {
    let (r, g, b) = ink(color);
    let (high, low) = (r.max(g).max(b), r.min(g).min(b));
    let (lightness, range) = ((high + low) / 2.0, high - low);
    if range <= 0.0 {
        return (0.0, lightness, 0.0);
    }
    let full = range / (1.0 - (2.0 * lightness - 1.0).abs());
    let sixth = if high <= r {
        (g - b) / range
    } else if high <= g {
        2.0 + (b - r) / range
    } else {
        4.0 + (r - g) / range
    };
    ((sixth / 6.0).rem_euclid(1.0), lightness, full)
}

fn rgb(hue: f64, lightness: f64, full: f64) -> Rgb {
    let reach = full * lightness.min(1.0 - lightness);
    [0.0, 8.0, 4.0].map(|n: f64| {
        let k = (n + hue * 12.0).rem_euclid(12.0);
        ((lightness - reach * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)) * 255.0).round() as u8
    })
}

enum Drawn {
    Area,
    /// A line with this width at zoom 16, in pixels. The width changes with the zoom.
    Line(f64),
    /// A line that is wider than the first number by the second number on each side. It is drawn under a road
    /// as its edge.
    Around(f64, f64),
    Dashes(f64),
}

/// One thing to draw: the features in `sheet` that have one of the `classes`, from the zoom `from` on. If
/// there are no classes, all the features in the sheet are drawn.
struct Rule {
    sheet: &'static str,
    classes: &'static [&'static str],
    from: u8,
    role: Role,
    drawn: Drawn,
}

const fn rule(
    sheet: &'static str,
    classes: &'static [&'static str],
    from: u8,
    role: Role,
    drawn: Drawn,
) -> Rule {
    Rule { sheet, classes, from, role, drawn }
}

const ROADS: &str = "transportation";
const MAJOR: &[&str] = &["trunk", "primary"];
const MIDDLE: &[&str] = &["secondary", "tertiary"];
const MINOR: &[&str] = &["minor", "busway", "raceway"];
const SERVICE: &[&str] = &["service"];
const MOTORWAY_WIDE: f64 = 12.0;
const MAJOR_WIDE: f64 = 10.0;
const MIDDLE_WIDE: f64 = 8.5;
const MINOR_WIDE: f64 = 6.0;
const SERVICE_WIDE: f64 = 3.0;
const EDGE: f64 = 0.8;

/// What is drawn, from the bottom to the top.
const MAP: &[Rule] = &[
    rule("landuse", &["residential", "suburb", "neighbourhood"], 0, Role::Town, Area),
    rule("landcover", &["farmland", "wetland"], 0, Role::Town, Area),
    rule("landcover", &["grass"], 0, Role::Grass, Area),
    rule("landcover", &["wood"], 0, Role::Wood, Area),
    rule("landcover", &["ice"], 0, Role::Ice, Area),
    rule("landcover", &["sand", "rock"], 0, Role::Grounds, Area),
    rule(
        "landuse",
        &[
            "school",
            "university",
            "college",
            "kindergarten",
            "library",
            "hospital",
            "industrial",
            "commercial",
            "retail",
            "railway",
            "military",
            "stadium",
            "theme_park",
            "zoo",
            "bus_station",
            "quarry",
        ],
        10,
        Role::Grounds,
        Area,
    ),
    rule("park", &[], 8, Role::Park, Area),
    rule("landuse", &["cemetery", "pitch", "playground", "track", "garden"], 12, Role::Grass, Area),
    rule("waterway", &[], 8, Role::Stream, Line(3.0)),
    rule("water", &[], 0, Role::Water, Area),
    rule("aeroway", &["runway", "taxiway"], 11, Role::Airfield, Line(16.0)),
    rule("aeroway", &["aerodrome", "apron", "helipad"], 11, Role::Airfield, Area),
    rule(ROADS, &["pier"], 13, Role::Town, Line(5.0)),
    rule("building", &[], 15, Role::Building, Area),
    rule(ROADS, &["ferry"], 10, Role::Stream, Dashes(1.2)),
    rule(ROADS, &["path", "track"], 15, Role::Path, Dashes(1.6)),
    rule(ROADS, SERVICE, 15, Role::Casing, Around(SERVICE_WIDE, EDGE)),
    rule(ROADS, MINOR, 14, Role::Casing, Around(MINOR_WIDE, EDGE)),
    rule(ROADS, MIDDLE, 12, Role::Casing, Around(MIDDLE_WIDE, EDGE)),
    rule(ROADS, MAJOR, 10, Role::Casing, Around(MAJOR_WIDE, EDGE)),
    rule(ROADS, &["motorway"], 9, Role::Casing, Around(MOTORWAY_WIDE, EDGE)),
    rule(ROADS, SERVICE, 15, Role::Minor, Line(SERVICE_WIDE)),
    rule(ROADS, MINOR, 12, Role::Minor, Line(MINOR_WIDE)),
    rule(ROADS, MIDDLE, 9, Role::Middle, Line(MIDDLE_WIDE)),
    rule(ROADS, &["rail", "transit"], 11, Role::Rail, Line(1.8)),
    rule(ROADS, MAJOR, 6, Role::Major, Line(MAJOR_WIDE)),
    rule(ROADS, &["motorway"], 5, Role::Motorway, Line(MOTORWAY_WIDE)),
    rule("boundary", &[], 0, Role::Border, Dashes(2.0)),
];

/// Which part of a data tile a drawn tile shows. The data is enlarged `times` times, and `column` and `row`
/// say which piece of it this is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Part {
    pub zoom: u8,
    pub times: u32,
    pub column: u32,
    pub row: u32,
}

impl Part {
    /// Returns the data for a tile of 256 pixels, and which part of the data the tile shows. A data tile is
    /// made for 512 pixels, so the data comes from one zoom level lower.
    pub fn of(z: u8, x: u32, y: u32) -> (Data, Self) {
        let from = z.saturating_sub(1).min(CLOSEST);
        let up = z - from;
        let (column, row) = (x - ((x >> up) << up), y - ((y >> up) << up));
        ((from, x >> up, y >> up), Self { zoom: z, times: 1 << up, column, row })
    }
}

/// Draws a tile and returns its pixels. `side` is its width and height in pixels.
pub fn draw(sheets: &[Sheet], part: &Part, theme: &Theme, side: i32) -> Result<Vec<u8>, cairo::Error> {
    let mut picture = ImageSurface::create(Format::ARgb32, side, side)?;
    {
        let to = Context::new(&picture)?;
        source(&to, theme.ground());
        to.paint()?;
        to.set_line_join(LineJoin::Round);
        for rule in MAP.iter().filter(|rule| part.zoom >= rule.from) {
            let sheet = sheets.iter().filter(|sheet| sheet.name == rule.sheet);
            let shape = if matches!(rule.drawn, Area) { Shape::Areas } else { Shape::Lines };
            let wanted = |one: &&Feature| {
                one.shape == shape
                    && (rule.classes.is_empty() || rule.classes.contains(&one.text("class")))
                    && is_shown(one)
            };
            let features = sheet.flat_map(|sheet| &sheet.features).filter(wanted);
            rule.paint(&to, features, part, theme, f64::from(side))?;
        }
    }
    picture.flush();
    Ok(picture.data().map_err(|_| cairo::Error::SurfaceFinished)?.to_vec())
}

/// Whether a feature is drawn. Of the borders, only those on land between countries and between their largest
/// parts are. Everything else is drawn.
fn is_shown(one: &Feature) -> bool {
    one.number("admin_level").is_none_or(|level| level <= 4.0) && one.number("maritime") != Some(1.0)
}

fn source(to: &Context, (r, g, b): Ink) {
    to.set_source_rgb(r, g, b);
}

/// Returns how many times as wide a line is as at zoom 16.
fn wider(zoom: u8) -> f64 {
    ((f64::from(zoom) - 16.0) * 0.6).exp2()
}

impl Rule {
    fn paint<'a>(
        &self,
        to: &Context,
        features: impl Iterator<Item = &'a Feature>,
        part: &Part,
        theme: &Theme,
        side: f64,
    ) -> Result<(), cairo::Error> {
        let px = side / f64::from(TILE);
        let wide = |wide: f64| (wide * wider(part.zoom)).max(0.7) * px;
        let (width, dashes, cap) = match self.drawn {
            Area => (0.0, 0.0, LineCap::Butt),
            Line(its) => (wide(its), 0.0, LineCap::Round),
            Around(its, edge) => (wide(its) + 2.0 * edge * px, 0.0, LineCap::Butt),
            Dashes(its) => (wide(its), 3.0 * wide(its).max(px), LineCap::Butt),
        };
        let free = (width / side) as f32;
        let mut tunnels = Vec::new();
        for one in features {
            if one.text("brunnel") == "tunnel" {
                tunnels.push(one);
            } else {
                way(to, one, part, side, free);
            }
        }
        to.set_line_width(width);
        to.set_line_cap(cap);
        let dashes = Some(dashes).filter(|long| *long > 0.0);
        to.set_dash(dashes.as_slice(), 0.0);
        let finish = |role: Role| {
            source(to, theme.of(role));
            if matches!(self.drawn, Area) { to.fill() } else { to.stroke() }
        };
        finish(self.role)?;
        // Tunnels are only drawn faintly.
        if !matches!(self.drawn, Around(..)) {
            tunnels.iter().for_each(|one| way(to, one, part, side, free));
            finish(Role::Tunnel)?;
        }
        Ok(())
    }
}

/// Adds the parts of a feature that are inside the picture to the path. `free` is how far outside the edge a
/// line can be and still show.
fn way(to: &Context, one: &Feature, part: &Part, side: f64, free: f32) {
    let times = part.times as f32;
    let (left, top) = (part.column as f32, part.row as f32);
    let place = |(x, y): (f32, f32)| (x * times - left, y * times - top);
    for points in &one.parts {
        let outside = |is: fn((f32, f32), f32) -> bool| points.iter().all(|at| is(place(*at), free));
        if outside(|at, free| at.0 < -free)
            || outside(|at, free| at.1 < -free)
            || outside(|at, free| at.0 > 1.0 + free)
            || outside(|at, free| at.1 > 1.0 + free)
        {
            continue;
        }
        for (i, at) in points.iter().enumerate() {
            let (x, y) = place(*at);
            let (x, y) = (f64::from(x) * side, f64::from(y) * side);
            if i == 0 { to.move_to(x, y) } else { to.line_to(x, y) }
        }
        if one.shape == Shape::Areas {
            to.close_path();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tile_is_a_part_of_the_datas() {
        assert_eq!(Part::of(0, 0, 0), ((0, 0, 0), Part { zoom: 0, times: 1, column: 0, row: 0 }));
        assert_eq!(Part::of(15, 11, 6), ((14, 5, 3), Part { zoom: 15, times: 2, column: 1, row: 0 }));
        assert_eq!(Part::of(17, 43, 24), ((14, 5, 3), Part { zoom: 17, times: 8, column: 3, row: 0 }));
    }

    #[test]
    fn its_colours_are_those_a_pill_is_told() {
        let named = |name: &str| match name {
            "bg" => Some([1; 3]),
            "text" => Some([2; 3]),
            "blue" => Some([3; 3]),
            _ => None,
        };
        let theme = Theme::named(named);
        assert_eq!((theme.ground, theme.text, theme.blue, theme.green), ([1; 3], [2; 3], [3; 3], [2; 3]));
    }

    #[test]
    fn a_dark_theme_has_a_light_map_too() {
        let grey = [128; 3];
        let theme = Theme {
            ground: [0x2e, 0x34, 0x40],
            text: [0xd8, 0xde, 0xe9],
            blue: [0x88, 0xc0, 0xd0],
            green: [0xa3, 0xbe, 0x8c],
            yellow: grey,
            orange: grey,
        };
        let light = |color: Rgb| hls(color).1;
        let turned = theme.turned(true);
        assert!(light(turned.ground) > 0.9 && light(turned.text) < 0.31, "{turned:?}");
        let (hue, its) = (hls(theme.blue).0, hls(turned.blue));
        assert!((hue - its.0).abs() < 0.01 && its.1 < 0.43, "{turned:?}");
        for color in [theme.ground, theme.blue, grey, [255, 0, 0], [0; 3], [255; 3]] {
            let (hue, lightness, full) = hls(color);
            assert_eq!(rgb(hue, lightness, full), color);
        }
    }

    #[test]
    fn what_is_drawn_differs_in_brightness() {
        // The user may not be able to tell red from green, or either of them from the ground.
        let theme = Theme {
            ground: [0; 3],
            text: [255; 3],
            blue: [0x8c, 0xc4, 0xff],
            green: [0x7e, 0xe7, 0x87],
            yellow: [0xff, 0xe0, 0x66],
            orange: [0xff, 0xad, 0x5c],
        };
        let bright = |role| {
            let (r, g, b) = theme.of(role);
            0.2126 * r + 0.7152 * g + 0.0722 * b
        };
        for (a, b) in [(Role::Water, Role::Park), (Role::Park, Role::Town), (Role::Water, Role::Building)] {
            assert!((bright(a) - bright(b)).abs() > 0.05, "{a:?} {b:?}");
        }
    }
}
