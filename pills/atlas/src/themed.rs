//! Draws the map in the theme's colours. This file says what is drawn from a vector tile, in which colour,
//! and how wide. The data comes from OpenStreetMap, sorted as OpenMapTiles does it:
//! <https://openmaptiles.org/schema>. The names are drawn on top of this, by `names`.

use crate::{
    chart::MapColor,
    mvt::{DataLayer, Feature, Shape},
    tiles::TILE_SIDE,
};
use DrawStyle::{Area, DashedLine, Line, RoadEdgeLine};
use cairo::{Context, Format, ImageSurface, LineCap, LineJoin};

/// The closest zoom that the server has data for. At closer zooms the same data is drawn larger, and stays
/// just as sharp.
pub const MAX_DATA_ZOOM: u8 = 14;

/// The keys that the drawing needs from the map data.
pub const NEEDED_KEYS: [&str; 4] = ["class", "admin_level", "maritime", "brunnel"];

/// A data tile: its zoom, column and row.
pub type DataTile = (u8, u32, u32);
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

pub fn to_map_color(rgb: Rgb) -> MapColor {
    let [r, g, b] = rgb.map(|value| f64::from(value) / 255.0);
    (r, g, b)
}

/// What something on the map is. Each role has its own brightness, so that they can be told apart without
/// seeing their hues. The colours are in [`Theme::from_colors`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeatureKind {
    BuiltUpArea,
    Grounds,
    Grass,
    Park,
    Wood,
    Ice,
    Water,
    Stream,
    Building,
    Airfield,
    RoadEdge,
    Motorway,
    MajorRoad,
    MediumRoad,
    MinorRoad,
    Path,
    Rail,
    Tunnel,
    Border,
}

pub fn mix_colors(a: MapColor, b: MapColor, share: f64) -> MapColor {
    let mix_channel = |a: f64, b: f64| a + (b - a) * share;
    (mix_channel(a.0, b.0), mix_channel(a.1, b.1), mix_channel(a.2, b.2))
}

impl Theme {
    /// Picks the colours by their names in the theme. A colour that the theme doesn't have gets the colour of
    /// the text.
    pub fn from_colors(color: impl Fn(&str) -> Option<Rgb>) -> Self {
        let text = color("text").unwrap_or([128; 3]);
        let color_or_text = |name: &str| color(name).unwrap_or(text);
        Self {
            ground: color("bg").unwrap_or([0; 3]),
            text,
            blue: color_or_text("blue"),
            green: color_or_text("green"),
            yellow: color_or_text("yellow"),
            orange: color_or_text("orange"),
        }
    }

    pub fn ground_color(&self) -> MapColor {
        to_map_color(self.ground)
    }

    /// Makes the colours for a light map from a dark theme, or for a dark map from a light theme. The ground
    /// and the text trade lightness. The other colours keep their hue but are changed to stand out from the
    /// new ground.
    pub fn with_brightness(&self, is_light: bool) -> Self {
        const MAX_GREY_SATURATION: f64 = 0.25;
        const MAX_COLOR_SATURATION: f64 = 0.55;
        let adjust_lightness = |color: Rgb, min_lightness: f64, max_lightness: f64| {
            let (hue, lightness, saturation) = to_hls(color);
            from_hls(
                hue,
                (1.0 - lightness).clamp(min_lightness, max_lightness),
                saturation.min(MAX_GREY_SATURATION),
            )
        };
        let stand_out = |color: Rgb| {
            let (hue, lightness, saturation) = to_hls(color);
            let new_lightness = if is_light { lightness.min(0.42) } else { lightness.max(0.62) };
            if new_lightness.to_bits() == lightness.to_bits() {
                color
            } else {
                from_hls(hue, new_lightness, saturation.min(MAX_COLOR_SATURATION))
            }
        };
        Self {
            ground: if is_light {
                adjust_lightness(self.ground, 0.93, 0.97)
            } else {
                adjust_lightness(self.ground, 0.11, 0.16)
            },
            text: if is_light {
                adjust_lightness(self.text, 0.0, 0.3)
            } else {
                adjust_lightness(self.text, 0.75, 1.0)
            },
            blue: stand_out(self.blue),
            green: stand_out(self.green),
            yellow: stand_out(self.yellow),
            orange: stand_out(self.orange),
        }
    }

    pub fn color_of(&self, kind: FeatureKind) -> MapColor {
        let [text, blue, green] = [self.text, self.blue, self.green].map(to_map_color);
        let [yellow, orange] = [self.yellow, self.orange].map(to_map_color);
        let (target_color, share) = match kind {
            FeatureKind::BuiltUpArea => (text, 0.03),
            FeatureKind::Grounds => (text, 0.07),
            FeatureKind::Grass => (green, 0.15),
            FeatureKind::Park => (green, 0.19),
            FeatureKind::Wood => (green, 0.24),
            FeatureKind::Ice => (text, 0.10),
            FeatureKind::Water => (blue, 0.38),
            FeatureKind::Stream => (blue, 0.50),
            FeatureKind::Building => (text, 0.12),
            FeatureKind::Airfield => (text, 0.15),
            FeatureKind::RoadEdge => (text, 0.30),
            FeatureKind::Motorway => (orange, 0.62),
            FeatureKind::MajorRoad => (yellow, 0.50),
            FeatureKind::MediumRoad => (yellow, 0.30),
            FeatureKind::MinorRoad => (text, 0.22),
            FeatureKind::Path => (text, 0.32),
            FeatureKind::Rail => (text, 0.40),
            FeatureKind::Tunnel => (text, 0.14),
            FeatureKind::Border => (text, 0.35),
        };
        mix_colors(self.ground_color(), target_color, share)
    }
}

/// Returns the hue, the lightness and the saturation, each from 0 to 1.
fn to_hls(color: Rgb) -> (f64, f64, f64) {
    let (r, g, b) = to_map_color(color);
    let (high, low) = (r.max(g).max(b), r.min(g).min(b));
    let (lightness, range) = ((high + low) / 2.0, high - low);
    if range <= 0.0 {
        return (0.0, lightness, 0.0);
    }
    let saturation = range / (1.0 - (2.0 * lightness - 1.0).abs());
    let sixth = if high <= r {
        (g - b) / range
    } else if high <= g {
        2.0 + (b - r) / range
    } else {
        4.0 + (r - g) / range
    };
    ((sixth / 6.0).rem_euclid(1.0), lightness, saturation)
}

fn from_hls(hue: f64, lightness: f64, saturation: f64) -> Rgb {
    let amplitude = saturation * lightness.min(1.0 - lightness);
    [0.0, 8.0, 4.0].map(|n: f64| {
        let k = (n + hue * 12.0).rem_euclid(12.0);
        ((lightness - amplitude * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)) * 255.0).round() as u8
    })
}

enum DrawStyle {
    Area,
    /// A line with this width at zoom 16, in pixels. The width changes with the zoom.
    Line(f64),
    /// A line that is wider than the first number by the second number on each side. It is drawn under a road
    /// as its edge.
    RoadEdgeLine(f64, f64),
    DashedLine(f64),
}

/// One thing to draw: the features in `layer` that have one of the `classes`, from the zoom `min_zoom` on. If
/// there are no classes, all the features in the layer are drawn.
struct DrawRule {
    layer: &'static str,
    classes: &'static [&'static str],
    min_zoom: u8,
    kind: FeatureKind,
    style: DrawStyle,
}

const fn rule(
    layer: &'static str,
    classes: &'static [&'static str],
    min_zoom: u8,
    kind: FeatureKind,
    style: DrawStyle,
) -> DrawRule {
    DrawRule { layer, classes, min_zoom, kind, style }
}

const ROAD_LAYER: &str = "transportation";
const MAJOR_CLASSES: &[&str] = &["trunk", "primary"];
const MEDIUM_CLASSES: &[&str] = &["secondary", "tertiary"];
const MINOR_CLASSES: &[&str] = &["minor", "busway", "raceway"];
const SERVICE_CLASSES: &[&str] = &["service"];
const MOTORWAY_WIDTH: f64 = 12.0;
const MAJOR_WIDTH: f64 = 10.0;
const MEDIUM_WIDTH: f64 = 8.5;
const MINOR_WIDTH: f64 = 6.0;
const SERVICE_WIDTH: f64 = 3.0;
const EDGE_WIDTH: f64 = 0.8;

/// What is drawn, from the bottom to the top.
const DRAW_RULES: &[DrawRule] = &[
    rule("landuse", &["residential", "suburb", "neighbourhood"], 0, FeatureKind::BuiltUpArea, Area),
    rule("landcover", &["farmland", "wetland"], 0, FeatureKind::BuiltUpArea, Area),
    rule("landcover", &["grass"], 0, FeatureKind::Grass, Area),
    rule("landcover", &["wood"], 0, FeatureKind::Wood, Area),
    rule("landcover", &["ice"], 0, FeatureKind::Ice, Area),
    rule("landcover", &["sand", "rock"], 0, FeatureKind::Grounds, Area),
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
        FeatureKind::Grounds,
        Area,
    ),
    rule("park", &[], 8, FeatureKind::Park, Area),
    rule("landuse", &["cemetery", "pitch", "playground", "track", "garden"], 12, FeatureKind::Grass, Area),
    rule("waterway", &[], 8, FeatureKind::Stream, Line(3.0)),
    rule("water", &[], 0, FeatureKind::Water, Area),
    rule("aeroway", &["runway", "taxiway"], 11, FeatureKind::Airfield, Line(16.0)),
    rule("aeroway", &["aerodrome", "apron", "helipad"], 11, FeatureKind::Airfield, Area),
    rule(ROAD_LAYER, &["pier"], 13, FeatureKind::BuiltUpArea, Line(5.0)),
    rule("building", &[], 15, FeatureKind::Building, Area),
    rule(ROAD_LAYER, &["ferry"], 10, FeatureKind::Stream, DashedLine(1.2)),
    rule(ROAD_LAYER, &["path", "track"], 15, FeatureKind::Path, DashedLine(1.6)),
    rule(ROAD_LAYER, SERVICE_CLASSES, 15, FeatureKind::RoadEdge, RoadEdgeLine(SERVICE_WIDTH, EDGE_WIDTH)),
    rule(ROAD_LAYER, MINOR_CLASSES, 14, FeatureKind::RoadEdge, RoadEdgeLine(MINOR_WIDTH, EDGE_WIDTH)),
    rule(ROAD_LAYER, MEDIUM_CLASSES, 12, FeatureKind::RoadEdge, RoadEdgeLine(MEDIUM_WIDTH, EDGE_WIDTH)),
    rule(ROAD_LAYER, MAJOR_CLASSES, 10, FeatureKind::RoadEdge, RoadEdgeLine(MAJOR_WIDTH, EDGE_WIDTH)),
    rule(ROAD_LAYER, &["motorway"], 9, FeatureKind::RoadEdge, RoadEdgeLine(MOTORWAY_WIDTH, EDGE_WIDTH)),
    rule(ROAD_LAYER, SERVICE_CLASSES, 15, FeatureKind::MinorRoad, Line(SERVICE_WIDTH)),
    rule(ROAD_LAYER, MINOR_CLASSES, 12, FeatureKind::MinorRoad, Line(MINOR_WIDTH)),
    rule(ROAD_LAYER, MEDIUM_CLASSES, 9, FeatureKind::MediumRoad, Line(MEDIUM_WIDTH)),
    rule(ROAD_LAYER, &["rail", "transit"], 11, FeatureKind::Rail, Line(1.8)),
    rule(ROAD_LAYER, MAJOR_CLASSES, 6, FeatureKind::MajorRoad, Line(MAJOR_WIDTH)),
    rule(ROAD_LAYER, &["motorway"], 5, FeatureKind::Motorway, Line(MOTORWAY_WIDTH)),
    rule("boundary", &[], 0, FeatureKind::Border, DashedLine(2.0)),
];

/// Which part of a data tile a drawn tile shows. The data is enlarged `scale` times, and `column` and `row`
/// say which piece of it this is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TilePart {
    pub zoom: u8,
    pub scale: u32,
    pub column: u32,
    pub row: u32,
}

impl TilePart {
    /// Returns the data for a tile of 256 pixels, and which part of the data the tile shows. A data tile is
    /// made for 512 pixels, so the data comes from one zoom level lower.
    pub fn for_tile(z: u8, x: u32, y: u32) -> (DataTile, Self) {
        let data_zoom = z.saturating_sub(1).min(MAX_DATA_ZOOM);
        let zoom_difference = z - data_zoom;
        let (column, row) = (
            x - ((x >> zoom_difference) << zoom_difference),
            y - ((y >> zoom_difference) << zoom_difference),
        );
        (
            (data_zoom, x >> zoom_difference, y >> zoom_difference),
            Self { zoom: z, scale: 1 << zoom_difference, column, row },
        )
    }
}

/// Draws a tile and returns its pixels. `side` is its width and height in pixels.
pub fn draw_tile(
    layers: &[DataLayer],
    part: &TilePart,
    theme: &Theme,
    side: i32,
) -> Result<Vec<u8>, cairo::Error> {
    let mut picture = ImageSurface::create(Format::ARgb32, side, side)?;
    {
        let context = Context::new(&picture)?;
        set_color(&context, theme.ground_color());
        context.paint()?;
        context.set_line_join(LineJoin::Round);
        for rule in DRAW_RULES.iter().filter(|rule| part.zoom >= rule.min_zoom) {
            let matching_layers = layers.iter().filter(|layer| layer.name == rule.layer);
            let shape = if matches!(rule.style, Area) { Shape::Areas } else { Shape::Lines };
            let is_wanted = |feature: &&Feature| {
                feature.shape == shape
                    && (rule.classes.is_empty() || rule.classes.contains(&feature.text("class")))
                    && is_shown(feature)
            };
            let features = matching_layers.flat_map(|layer| &layer.features).filter(is_wanted);
            rule.paint(&context, features, part, theme, f64::from(side))?;
        }
    }
    picture.flush();
    Ok(picture.data().map_err(|_| cairo::Error::SurfaceFinished)?.to_vec())
}

/// Whether a feature is drawn. Of the borders, only those on land between countries and between their largest
/// parts are. Everything else is drawn.
fn is_shown(feature: &Feature) -> bool {
    feature.number("admin_level").is_none_or(|level| level <= 4.0) && feature.number("maritime") != Some(1.0)
}

fn set_color(context: &Context, (r, g, b): MapColor) {
    context.set_source_rgb(r, g, b);
}

/// Returns how many times as wide a line is as at zoom 16.
fn line_scale(zoom: u8) -> f64 {
    ((f64::from(zoom) - 16.0) * 0.6).exp2()
}

impl DrawRule {
    fn paint<'a>(
        &self,
        context: &Context,
        features: impl Iterator<Item = &'a Feature>,
        part: &TilePart,
        theme: &Theme,
        side: f64,
    ) -> Result<(), cairo::Error> {
        let pixel = side / f64::from(TILE_SIDE);
        let line_width = |width: f64| (width * line_scale(part.zoom)).max(0.7) * pixel;
        let (width, dashes, line_cap) = match self.style {
            Area => (0.0, 0.0, LineCap::Butt),
            Line(base_width) => (line_width(base_width), 0.0, LineCap::Round),
            RoadEdgeLine(base_width, edge_width) => {
                (line_width(base_width) + 2.0 * edge_width * pixel, 0.0, LineCap::Butt)
            }
            DashedLine(base_width) => {
                (line_width(base_width), 3.0 * line_width(base_width).max(pixel), LineCap::Butt)
            }
        };
        let margin = (width / side) as f32;
        let mut tunnels = Vec::new();
        for feature in features {
            if feature.text("brunnel") == "tunnel" {
                tunnels.push(feature);
            } else {
                add_to_path(context, feature, part, side, margin);
            }
        }
        context.set_line_width(width);
        context.set_line_cap(line_cap);
        let dashes = Some(dashes).filter(|length| *length > 0.0);
        context.set_dash(dashes.as_slice(), 0.0);
        let draw_path = |kind: FeatureKind| {
            set_color(context, theme.color_of(kind));
            if matches!(self.style, Area) { context.fill() } else { context.stroke() }
        };
        draw_path(self.kind)?;
        // Tunnels are only drawn faintly.
        if !matches!(self.style, RoadEdgeLine(..)) {
            tunnels.iter().for_each(|tunnel| add_to_path(context, tunnel, part, side, margin));
            draw_path(FeatureKind::Tunnel)?;
        }
        Ok(())
    }
}

/// Adds the parts of a feature that are inside the picture to the path. `margin` is how far outside the edge a
/// line can be and still show.
fn add_to_path(context: &Context, feature: &Feature, part: &TilePart, side: f64, margin: f32) {
    let scale = part.scale as f32;
    let (left, top) = (part.column as f32, part.row as f32);
    let to_picture = |(x, y): (f32, f32)| (x * scale - left, y * scale - top);
    for points in &feature.parts {
        let all_points =
            |test: fn((f32, f32), f32) -> bool| points.iter().all(|point| test(to_picture(*point), margin));
        if all_points(|point, margin| point.0 < -margin)
            || all_points(|point, margin| point.1 < -margin)
            || all_points(|point, margin| point.0 > 1.0 + margin)
            || all_points(|point, margin| point.1 > 1.0 + margin)
        {
            continue;
        }
        for (i, point) in points.iter().enumerate() {
            let (x, y) = to_picture(*point);
            let (x, y) = (f64::from(x) * side, f64::from(y) * side);
            if i == 0 { context.move_to(x, y) } else { context.line_to(x, y) }
        }
        if feature.shape == Shape::Areas {
            context.close_path();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tile_is_a_part_of_the_datas() {
        assert_eq!(
            TilePart::for_tile(0, 0, 0),
            ((0, 0, 0), TilePart { zoom: 0, scale: 1, column: 0, row: 0 })
        );
        assert_eq!(
            TilePart::for_tile(15, 11, 6),
            ((14, 5, 3), TilePart { zoom: 15, scale: 2, column: 1, row: 0 })
        );
        assert_eq!(
            TilePart::for_tile(17, 43, 24),
            ((14, 5, 3), TilePart { zoom: 17, scale: 8, column: 3, row: 0 })
        );
    }

    #[test]
    fn the_colours_come_from_the_theme() {
        let color = |name: &str| match name {
            "bg" => Some([1; 3]),
            "text" => Some([2; 3]),
            "blue" => Some([3; 3]),
            _ => None,
        };
        let theme = Theme::from_colors(color);
        assert_eq!((theme.ground, theme.text, theme.blue, theme.green), ([1; 3], [2; 3], [3; 3], [2; 3]));
    }

    #[test]
    fn a_dark_theme_can_have_a_light_map() {
        let grey = [128; 3];
        let theme = Theme {
            ground: [0x2e, 0x34, 0x40],
            text: [0xd8, 0xde, 0xe9],
            blue: [0x88, 0xc0, 0xd0],
            green: [0xa3, 0xbe, 0x8c],
            yellow: grey,
            orange: grey,
        };
        let lightness = |color: Rgb| to_hls(color).1;
        let light_theme = theme.with_brightness(true);
        assert!(lightness(light_theme.ground) > 0.9 && lightness(light_theme.text) < 0.31, "{light_theme:?}");
        let (hue, new_blue) = (to_hls(theme.blue).0, to_hls(light_theme.blue));
        assert!((hue - new_blue.0).abs() < 0.01 && new_blue.1 < 0.43, "{light_theme:?}");
        for color in [theme.ground, theme.blue, grey, [255, 0, 0], [0; 3], [255; 3]] {
            let (hue, lightness, saturation) = to_hls(color);
            assert_eq!(from_hls(hue, lightness, saturation), color);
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
        let brightness = |kind| {
            let (r, g, b) = theme.color_of(kind);
            0.2126 * r + 0.7152 * g + 0.0722 * b
        };
        for (a, b) in [
            (FeatureKind::Water, FeatureKind::Park),
            (FeatureKind::Park, FeatureKind::BuiltUpArea),
            (FeatureKind::Water, FeatureKind::Building),
        ] {
            assert!((brightness(a) - brightness(b)).abs() > 0.05, "{a:?} {b:?}");
        }
    }
}
