//! The names on the map. They are real text that is drawn last, so they are sharp at every zoom and upright
//! however the map is moved. The most important names are placed first, and a name that would touch another
//! is left out.

use crate::{
    chart::{self, MapColor, Pane, Viewpoint},
    mvt::{DataLayer, Feature, Shape},
    themed::{DataTile, Theme, mix_colors, to_map_color},
    tiles::Tiles,
};
use cairo::{Context, Format, ImageSurface, LineCap, LineJoin, PathSegment};
use ostrobar_pill::texts::first_filled;
use pangocairo::{functions as text, pango};
use std::{collections::HashMap, f64::consts::PI, sync::Arc};

/// A point on a flat map of the whole world, from 0 to 1 in both directions.
type WorldPoint = (f64, f64);

/// What a name belongs to, which decides how it looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum NameKind {
    Country,
    City,
    Town,
    Village,
    Quarter,
    Water,
    Road,
    Park,
    Stop,
    Sight,
    Number,
}

impl NameKind {
    /// Returns the size of the text in pixels at a screen scale of 100 %, and whether it is bold.
    fn font_size(self) -> (f64, bool) {
        match self {
            Self::Country => (15.0, true),
            Self::City => (17.0, true),
            Self::Town => (14.0, true),
            Self::Village => (12.5, true),
            Self::Quarter => (12.0, false),
            Self::Water | Self::Road | Self::Park | Self::Stop | Self::Sight => (11.5, false),
            Self::Number => (10.0, false),
        }
    }

    fn text_color(self, theme: &Theme) -> MapColor {
        let theme_text = to_map_color(theme.text);
        match self {
            Self::Country | Self::City | Self::Town | Self::Village => theme_text,
            Self::Water => mix_colors(to_map_color(theme.blue), theme_text, 0.45),
            Self::Park => mix_colors(to_map_color(theme.green), theme_text, 0.45),
            Self::Quarter | Self::Road => mix_colors(theme.ground_color(), theme_text, 0.85),
            Self::Stop | Self::Sight | Self::Number => mix_colors(theme.ground_color(), theme_text, 0.75),
        }
    }

    /// Whether there is a dot at the place, with the name under it.
    fn has_dot(self) -> bool {
        matches!(self, Self::Stop | Self::Sight)
    }
}

#[derive(Debug, Clone)]
pub struct MapName {
    text: Arc<str>,
    kind: NameKind,
    /// How important the name is. The smallest number is the most important.
    priority: i32,
    /// The lowest zoom that the name is shown at.
    min_zoom: f64,
    /// A single point, or the line that the name follows.
    points: Vec<WorldPoint>,
}

/// Whether the names need this key from the map data.
pub fn is_needed_key(key: &str, language: &str) -> bool {
    ["name", "name:latin", "ref", "housenumber", "rank", "class"].contains(&key)
        || key.strip_prefix("name:") == Some(language)
}

/// Returns the names in a data tile. They are in `language` where the data has that.
pub fn read_names(layers: &[DataLayer], &(z, x, y): &DataTile, language: &str) -> Vec<MapName> {
    let tiles_across = f64::from(1_u32 << z);
    let to_world = |(px, py): (f32, f32)| {
        ((f64::from(x) + f64::from(px)) / tiles_across, (f64::from(y) + f64::from(py)) / tiles_across)
    };
    let keys = [format!("name:{language}"), "name".into(), "name:latin".into()];
    let mut names = Vec::new();
    for layer in layers {
        for feature in &layer.features {
            let Some((kind, priority, min_zoom)) = classify(&layer.name, feature) else { continue };
            let name = match layer.name.as_str() {
                "housenumber" => feature.text("housenumber"),
                // A street's name is written as on its signs, not in the user's language.
                "transportation_name" => first_filled([feature.text("name"), feature.text("ref")]),
                _ => first_filled(keys.iter().map(|key| feature.text(key))),
            };
            if name.is_empty() || name.chars().count() > 80 {
                continue;
            }
            let text: Arc<str> = name.into();
            for part in &feature.parts {
                // A point outside the tile belongs to the tile beside it, and comes with that one.
                let is_inside = |(x, y): (f32, f32)| (0.0..1.0).contains(&x) && (0.0..1.0).contains(&y);
                if feature.shape == Shape::Points && !part.first().is_some_and(|point| is_inside(*point)) {
                    continue;
                }
                let points = part.iter().map(|point| to_world(*point)).collect();
                names.push(MapName { text: text.clone(), kind, priority, min_zoom, points });
            }
        }
    }
    names
}

/// Returns what kind a name is, how important it is, and the lowest zoom it is shown at. Returns None for
/// what gets no name on the map.
fn classify(layer: &str, feature: &Feature) -> Option<(NameKind, i32, f64)> {
    let rank = feature.number("rank").map_or(30, |rank| rank as i32);
    let class = feature.text("class");
    Some(match layer {
        "place" => match class {
            "continent" => return None,
            "country" => (NameKind::Country, rank, 0.0),
            "state" | "province" => (NameKind::Quarter, 300 + rank, 5.0),
            "city" => (NameKind::City, 10 + rank, 0.0),
            "town" => (NameKind::Town, 100 + rank, 8.0),
            "village" => (NameKind::Village, 200 + rank, 10.5),
            "suburb" | "island" => (NameKind::Quarter, 250 + rank, 11.5),
            _ => (NameKind::Quarter, 400 + rank, 13.5),
        },
        "water_name" => (NameKind::Water, if class == "ocean" || class == "sea" { 50 } else { 450 }, 0.0),
        "waterway" => (NameKind::Water, 480, 12.0),
        "aerodrome_label" => (NameKind::Sight, 350, 10.0),
        "transportation_name" => match class {
            "motorway" | "trunk" => (NameKind::Road, 500, 11.0),
            "primary" => (NameKind::Road, 510, 12.5),
            "secondary" => (NameKind::Road, 520, 13.5),
            "tertiary" => (NameKind::Road, 530, 14.0),
            "minor" => (NameKind::Road, 600, 15.0),
            "ferry" | "rail" | "transit" => return None,
            _ => (NameKind::Road, 700, 16.5),
        },
        "park" => (NameKind::Park, 540 + rank, 12.5),
        "mountain_peak" => (NameKind::Sight, 560 + rank, 11.0),
        "poi" if class == "railway" => (NameKind::Stop, 490 + rank, 13.5),
        "poi" if class == "bus" => (NameKind::Stop, 800 + rank, 16.5),
        "poi" if class == "park" => (NameKind::Park, 560 + rank, 14.0),
        "poi" => (NameKind::Sight, 620 + rank, 15.5 + f64::from(rank.min(40)) / 20.0),
        "housenumber" => (NameKind::Number, 900, 18.0),
        _ => return None,
    })
}

/// How far apart a street's name is repeated along the street, in pixels at 100 %.
const REPEAT_DISTANCE: f64 = 420.0;
/// The shortest distance between two places with the same name, in pixels at 100 %.
const MIN_SAME_NAME_DISTANCE: f64 = 220.0;
/// The sharpest bend that is allowed between two pieces of the line under a name, in radians.
const MAX_BEND: f64 = 0.45;
/// How wide a name at a point may be before it continues on the next line, in pixels at 100 %.
const MAX_NAME_WIDTH: f64 = 130.0;
const DOT_RADIUS: f64 = 2.6;
const HALO_WIDTH: f64 = 3.0;
/// How many texts' sizes are remembered.
const MAX_CACHED_SIZES: usize = 20_000;

/// What the names were placed for. If any of it changes, they are placed again.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacementBasis {
    pub zoom: f64,
    pub scale: f64,
    pub theme: Theme,
    pub data_tiles: Vec<DataTile>,
    pub nearby_area: NearbyArea,
}

impl PlacementBasis {
    /// Whether a name's picture for one of them can be used for the other.
    fn can_share_pictures(&self, other: &Self) -> bool {
        self.has_same_look(other) && self.zoom.to_bits() == other.zoom.to_bits()
    }

    fn has_same_look(&self, other: &Self) -> bool {
        self.theme == other.theme && self.scale.to_bits() == other.scale.to_bits()
    }
}

/// The part of the map in and around the pane, in pixels of the whole world's map, rounded out to whole
/// squares. Only names in this part are placed, because a data tile can be many times as large.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NearbyArea {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

impl NearbyArea {
    /// The side of a square, in pixels at 100 %.
    const SQUARE_SIDE: f64 = 1024.0;
    /// How far outside the pane names are placed too, because they can reach into it.
    const OUTSIDE_MARGIN: f64 = 256.0;

    pub fn around(viewpoint: &Viewpoint, pane: &Pane) -> Self {
        let (world_side, (x, y)) =
            (chart::world_side(viewpoint.zoom, pane.scale), chart::to_world_point(viewpoint.center));
        let (side, outside_margin) = (Self::SQUARE_SIDE * pane.scale, Self::OUTSIDE_MARGIN * pane.scale);
        let lower_edge = |center: f64, length: f64| {
            ((center * world_side - length / 2.0 - outside_margin) / side).floor() * side
        };
        let upper_edge = |center: f64, length: f64| {
            ((center * world_side + length / 2.0 + outside_margin) / side).ceil() * side
        };
        Self {
            left: lower_edge(x, pane.width),
            top: lower_edge(y, pane.height),
            right: upper_edge(x, pane.width),
            bottom: upper_edge(y, pane.height),
        }
    }

    /// Whether any of the room is in this part of the map. The world repeats sideways, so its copies count
    /// too.
    fn overlaps(&self, [left, top, right, bottom]: Rectangle, world_side: f64) -> bool {
        let overlaps_sideways = |shift: f64| left + shift < self.right && right + shift >= self.left;
        top < self.bottom
            && bottom >= self.top
            && [0.0, world_side, -world_side].into_iter().any(overlaps_sideways)
    }
}

/// Identifies a name at one place. The numbers are the position in pixels, so keys can only be compared at
/// the same zoom and look.
type NameKey = (Arc<str>, NameKind, [u64; 2]);

/// A name that has been given a place on the map.
struct PlacedName {
    key: NameKey,
    point: WorldPoint,
    /// The way from that point to the top left corner of the picture, in pixels.
    corner: (f64, f64),
    picture: ImageSurface,
}

/// The names on the map. They are placed once for each zoom, by their position in the world and not by what
/// is visible, so that names don't come and go while the map is moved.
#[derive(Default)]
pub struct NamePlacement {
    basis: Option<PlacementBasis>,
    placed_names: Vec<PlacedName>,
    /// The sizes of the texts. They are kept for as long as the colours and the scale stay the same.
    text_sizes: TextSizes,
}

type TextSizes = HashMap<(Arc<str>, NameKind), (f64, f64)>;

impl NamePlacement {
    pub fn is_placed_for(&self, basis: &PlacementBasis) -> bool {
        self.basis.as_ref() == Some(basis)
    }

    /// Whether the current names have the same colours and scale, even if they were placed for another part
    /// of the map or another zoom. They can then stand in for the new ones.
    pub fn can_be_shown_meanwhile(&self, basis: &PlacementBasis) -> bool {
        self.basis.as_ref().is_some_and(|previous_basis| previous_basis.has_same_look(basis))
            && !self.placed_names.is_empty()
    }

    pub fn place_names(&mut self, basis: PlacementBasis, tiles: &Tiles) -> Result<(), cairo::Error> {
        let (previous_basis, previous_names) = (self.basis.take(), std::mem::take(&mut self.placed_names));
        let is_unchanged = |compare: fn(&PlacementBasis, &PlacementBasis) -> bool| {
            previous_basis.as_ref().is_some_and(|previous| compare(previous, &basis))
        };
        let reusable_names =
            if is_unchanged(PlacementBasis::can_share_pictures) { previous_names } else { Vec::new() };
        if !is_unchanged(PlacementBasis::has_same_look) || self.text_sizes.len() > MAX_CACHED_SIZES {
            self.text_sizes.clear();
        }
        let world_side = chart::world_side(basis.zoom, basis.scale);
        let mut placer =
            NamePlacer::new(&basis, world_side, reusable_names, std::mem::take(&mut self.text_sizes))?;
        let is_wanted = |name: &&MapName| {
            basis.zoom >= name.min_zoom
                && basis.nearby_area.overlaps(bounding_rectangle(&name.points, world_side), world_side)
        };
        let mut wanted_names: Vec<_> = tiles.names_in(&basis.data_tiles).filter(is_wanted).collect();
        wanted_names.sort_by(|a, b| {
            (a.priority, &a.text).cmp(&(b.priority, &b.text)).then(a.points[0].0.total_cmp(&b.points[0].0))
        });
        for name in wanted_names {
            placer.add_name(name)?;
        }
        (self.placed_names, self.text_sizes) = (placer.placed_names, placer.text_sizes);
        self.basis = Some(basis);
        Ok(())
    }

    pub fn draw(&self, context: &Context, viewpoint: &Viewpoint, pane: &Pane) -> Result<(), cairo::Error> {
        for name in &self.placed_names {
            let (x, y) = viewpoint.position_of_world_point(pane, name.point);
            let (left, top) = ((x + name.corner.0).round(), (y + name.corner.1).round());
            let (width, height) = (f64::from(name.picture.width()), f64::from(name.picture.height()));
            if left < pane.width && top < pane.height && left + width > 0.0 && top + height > 0.0 {
                context.set_source_surface(&name.picture, left, top)?;
                context.paint()?;
            }
        }
        Ok(())
    }
}

/// A rectangle: left, top, right and bottom.
type Rectangle = [f64; 4];

/// Returns the rectangle around a line or a point, in pixels.
fn bounding_rectangle(points: &[WorldPoint], world_side: f64) -> Rectangle {
    let empty = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    points.iter().fold(empty, |[left, top, right, bottom], (x, y)| {
        let (x, y) = (x * world_side, y * world_side);
        [left.min(x), top.min(y), right.max(x), bottom.max(y)]
    })
}

/// The side of the squares that taken room is sorted into, in pixels. Only the squares that a new name
/// touches have to be checked.
const OCCUPIED_SQUARE_SIDE: f64 = 128.0;

struct NamePlacer {
    scale: f64,
    theme: Theme,
    nearby_area: NearbyArea,
    /// The side of the whole world's map, in pixels.
    world_side: f64,
    /// The names from before whose pictures can be used again.
    reusable_names: HashMap<NameKey, PlacedName>,
    text_sizes: TextSizes,
    /// Used to make the paths of the texts. Nothing is drawn on it.
    path_context: Context,
    occupied: HashMap<(i64, i64), Vec<Rectangle>>,
    name_points: HashMap<Arc<str>, Vec<(f64, f64)>>,
    placed_names: Vec<PlacedName>,
}

impl NamePlacer {
    fn new(
        basis: &PlacementBasis,
        world_side: f64,
        reusable_names: Vec<PlacedName>,
        text_sizes: TextSizes,
    ) -> Result<Self, cairo::Error> {
        Ok(Self {
            scale: basis.scale,
            theme: basis.theme,
            nearby_area: basis.nearby_area,
            world_side,
            reusable_names: reusable_names
                .into_iter()
                .map(|placed_name| (placed_name.key.clone(), placed_name))
                .collect(),
            text_sizes,
            path_context: Context::new(ImageSurface::create(Format::ARgb32, 1, 1)?)?,
            occupied: HashMap::new(),
            name_points: HashMap::new(),
            placed_names: Vec::new(),
        })
    }

    fn add_name(&mut self, name: &MapName) -> Result<(), cairo::Error> {
        let points: Vec<_> =
            name.points.iter().map(|(x, y)| (x * self.world_side, y * self.world_side)).collect();
        match points[..] {
            [point] => self.add_at_point(name, point),
            _ => self.add_along_line(name, &points),
        }
    }

    /// Whether the same name is already nearby.
    fn is_name_nearby(&self, text: &Arc<str>, middle: (f64, f64)) -> bool {
        let min_distance = MIN_SAME_NAME_DISTANCE * self.scale;
        let is_near = |point: &(f64, f64)| (point.0 - middle.0).hypot(point.1 - middle.1) < min_distance;
        self.name_points.get(text).is_some_and(|points| points.iter().any(is_near))
    }

    /// Returns the width and height of a name.
    fn text_size(&mut self, name: &MapName, max_width: Option<f64>) -> (f64, f64) {
        let key = (name.text.clone(), name.kind);
        if let Some(size) = self.text_sizes.get(&key) {
            return *size;
        }
        let (_, extents) = self.layout_text(name, max_width).pixel_extents();
        let size = (f64::from(extents.width()), f64::from(extents.height()));
        self.text_sizes.insert(key, size);
        size
    }

    /// Adds a name at its place, which is in pixels of the whole world's map. If the name was drawn before,
    /// that picture is used, and otherwise `make_path` makes the outline of a new one.
    ///
    /// The outline is relative to the name's place, not to the corner of the world. Cairo's coordinates end
    /// at about 8 million, and the world is wider than that from zoom 15 on.
    fn add_picture(
        &mut self,
        name: &MapName,
        point: (f64, f64),
        make_path: impl FnOnce(&Self) -> Result<(), cairo::Error>,
    ) -> Result<(), cairo::Error> {
        let key = (name.text.clone(), name.kind, [point.0.to_bits(), point.1.to_bits()]);
        let placed_name = match self.reusable_names.remove(&key) {
            Some(placed_name) => placed_name,
            None => {
                make_path(self)?;
                self.draw_picture(key, point)?
            }
        };
        self.placed_names.push(placed_name);
        Ok(())
    }

    /// Reserves the rooms if they are all free. Returns whether they were.
    fn reserve(&mut self, text: &Arc<str>, middle: (f64, f64), rectangles: &[Rectangle]) -> bool {
        let overlap = |a: &Rectangle, b: &Rectangle| a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3];
        let squares_under = |rectangle: &Rectangle| {
            let [left, top, right, bottom] =
                rectangle.map(|edge| (edge / OCCUPIED_SQUARE_SIDE).floor() as i64);
            (left..=right).flat_map(move |x| (top..=bottom).map(move |y| (x, y)))
        };
        let is_occupied = |rectangle: &Rectangle| {
            squares_under(rectangle).any(|square| {
                self.occupied
                    .get(&square)
                    .is_some_and(|rectangles| rectangles.iter().any(|other| overlap(rectangle, other)))
            })
        };
        if rectangles.iter().any(is_occupied) {
            return false;
        }
        for rectangle in rectangles {
            squares_under(rectangle)
                .for_each(|square| self.occupied.entry(square).or_default().push(*rectangle));
        }
        self.name_points.entry(text.clone()).or_default().push(middle);
        true
    }

    fn layout_text(&self, name: &MapName, max_width: Option<f64>) -> pango::Layout {
        let (size, is_bold) = name.kind.font_size();
        let mut font = pango::FontDescription::from_string("sans-serif");
        font.set_absolute_size(size * self.scale * f64::from(pango::SCALE));
        font.set_weight(if is_bold { pango::Weight::Bold } else { pango::Weight::Medium });
        let layout = text::create_layout(&self.path_context);
        layout.set_font_description(Some(&font));
        layout.set_alignment(pango::Alignment::Center);
        if let Some(max_width) = max_width {
            layout.set_width((max_width * self.scale) as i32 * pango::SCALE);
            layout.set_wrap(pango::WrapMode::Word);
        }
        layout.set_text(&name.text);
        layout
    }

    /// Draws the current path as a picture, in the name's colour, with a halo in the colour of the ground.
    fn draw_picture(&self, key: NameKey, point: (f64, f64)) -> Result<PlacedName, cairo::Error> {
        let halo = HALO_WIDTH * self.scale;
        let (left, top, right, bottom) = self.path_context.path_extents()?;
        let (left, top) = ((left - halo).floor(), (top - halo).floor());
        let (width, height) = ((right + halo - left).ceil(), (bottom + halo - top).ceil());
        let path = self.path_context.copy_path()?;
        self.path_context.new_path();
        let picture = ImageSurface::create(Format::ARgb32, width as i32, height as i32)?;
        let context = Context::new(&picture)?;
        context.translate(-left, -top);
        context.append_path(&path);
        context.set_line_join(LineJoin::Round);
        context.set_line_cap(LineCap::Round);
        let ((r, g, b), text_color) = (self.theme.ground_color(), key.1.text_color(&self.theme));
        context.set_source_rgba(r, g, b, 0.9);
        context.set_line_width(halo);
        context.stroke_preserve()?;
        context.set_source_rgb(text_color.0, text_color.1, text_color.2);
        context.fill()?;
        let world_point = (point.0 / self.world_side, point.1 / self.world_side);
        Ok(PlacedName { key, point: world_point, corner: (left, top), picture })
    }

    fn add_at_point(&mut self, name: &MapName, (x, y): (f64, f64)) -> Result<(), cairo::Error> {
        // Whole pixels, so that the letters are sharp.
        let (x, y) = (x.round(), y.round());
        if self.is_name_nearby(&name.text, (x, y)) {
            return Ok(());
        }
        let (width, height) = self.text_size(name, Some(MAX_NAME_WIDTH));
        let has_dot = name.kind.has_dot();
        let top = y + if has_dot { 5.0 * self.scale } else { (-height / 2.0).round() };
        let margin = HALO_WIDTH * self.scale;
        let rectangle =
            [x - width / 2.0 - margin, top.min(y - margin), x + width / 2.0 + margin, top + height + margin];
        if !self.reserve(&name.text, (x, y), &[rectangle]) {
            return Ok(());
        }
        self.add_picture(name, (x, y), |placer| {
            if has_dot {
                placer.path_context.arc(0.0, 0.0, DOT_RADIUS * placer.scale, 0.0, 2.0 * PI);
                placer.path_context.close_path();
            }
            let layout = placer.layout_text(name, Some(MAX_NAME_WIDTH));
            // The layout is as wide as a name may be, with the text in its middle.
            placer.path_context.move_to(-f64::from(layout.width() / pango::SCALE / 2), top - y);
            text::layout_path(&placer.path_context, &layout);
            Ok(())
        })
    }

    /// Adds a street's name along the street, as many times as there is room for.
    fn add_along_line(&mut self, name: &MapName, points: &[(f64, f64)]) -> Result<(), cairo::Error> {
        let track = Track::new(points);
        // A letter is about half as wide as it is high. This skips most names that are too long for their
        // street, without laying out the text.
        let min_length = name.text.chars().count() as f64 * name.kind.font_size().0 * self.scale * 0.3;
        if track.length < min_length {
            return Ok(());
        }
        let (width, height) = self.text_size(name, None);
        let half_height = height / 2.0;
        if track.length < width * 1.05 {
            return Ok(());
        }
        let repeat_count = (track.length / (REPEAT_DISTANCE * self.scale)).floor().max(1.0);
        for i in 0..repeat_count as u32 {
            let middle = track.length * (f64::from(i) + 0.5) / repeat_count;
            let (start, end) = (middle - width / 2.0, middle + width / 2.0);
            let (x, y, _) = track.point_at(middle);
            if !self.nearby_area.overlaps([x, y, x, y], self.world_side)
                || self.is_name_nearby(&name.text, (x, y))
                || track.bends_too_much(start, end)
            {
                continue;
            }
            let rectangles: Vec<_> = (0..=(width / half_height).ceil() as u32)
                .map(|i| {
                    let (x, y, _) = track.point_at((start + f64::from(i) * half_height).min(end));
                    [x - half_height, y - half_height, x + half_height, y + half_height]
                })
                .collect();
            if self.reserve(&name.text, (x, y), &rectangles) {
                self.add_picture(name, (x, y), |placer| {
                    placer.bend_text(
                        &placer.layout_text(name, None),
                        &track,
                        (start, end),
                        (x, y),
                        half_height,
                    )
                })?;
            }
        }
        Ok(())
    }

    /// Makes the text's path follow the track, by moving each of its points. The result is relative to
    /// `middle`. If the track goes from right to left, the text is turned so that it still reads from the
    /// left.
    fn bend_text(
        &self,
        layout: &pango::Layout,
        track: &Track,
        (start, end): (f64, f64),
        middle: (f64, f64),
        half_height: f64,
    ) -> Result<(), cairo::Error> {
        let context = &self.path_context;
        let is_turned = track.point_at(end).0 < track.point_at(start).0;
        context.move_to(0.0, 0.0);
        text::layout_path(context, layout);
        let letters = context.copy_path()?;
        context.new_path();
        let bend_point = |(x, y): (f64, f64)| {
            let (distance, offset) =
                if is_turned { (end - x, half_height - y) } else { (start + x, y - half_height) };
            let (px, py, angle) = track.point_at(distance);
            (px - middle.0 - angle.sin() * offset, py - middle.1 + angle.cos() * offset)
        };
        for piece in letters.iter() {
            match piece {
                PathSegment::MoveTo(point) => {
                    let (x, y) = bend_point(point);
                    context.move_to(x, y);
                }
                PathSegment::LineTo(point) => {
                    let (x, y) = bend_point(point);
                    context.line_to(x, y);
                }
                PathSegment::CurveTo(a, b, c) => {
                    let (a, b, c) = (bend_point(a), bend_point(b), bend_point(c));
                    context.curve_to(a.0, a.1, b.0, b.1, c.0, c.1);
                }
                PathSegment::ClosePath => context.close_path(),
            }
        }
        Ok(())
    }
}

/// A line on which a point is found by its distance from the start.
struct Track<'a> {
    points: &'a [(f64, f64)],
    /// The distance from the start to each point of the line.
    point_distances: Vec<f64>,
    length: f64,
}

impl<'a> Track<'a> {
    fn new(points: &'a [(f64, f64)]) -> Self {
        let mut point_distances = vec![0.0];
        let mut length = 0.0;
        for pair in points.windows(2) {
            length += (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1);
            point_distances.push(length);
        }
        Self { points, point_distances, length }
    }

    /// Returns the point at that distance from the start, and the line's direction there, in radians.
    fn point_at(&self, distance: f64) -> (f64, f64, f64) {
        let last = self.points.len().saturating_sub(2);
        let i = self
            .point_distances
            .partition_point(|point_distance| *point_distance <= distance)
            .saturating_sub(1)
            .min(last);
        let (a, b) = (self.points[i], self.points[i + 1]);
        let angle = (b.1 - a.1).atan2(b.0 - a.0);
        let distance_after_point = distance - self.point_distances[i];
        (a.0 + angle.cos() * distance_after_point, a.1 + angle.sin() * distance_after_point, angle)
    }

    /// Whether the line bends too much between the two distances for letters to stand on it.
    fn bends_too_much(&self, start: f64, end: f64) -> bool {
        let is_inside = |i: &usize| self.point_distances[*i] > start && self.point_distances[*i] < end;
        let angle = |i: usize| {
            let (a, b) = (self.points[i], self.points[i + 1]);
            (b.1 - a.1).atan2(b.0 - a.0)
        };
        let turn = |a: f64, b: f64| ((b - a + PI).rem_euclid(2.0 * PI) - PI).abs();
        let mut total_turn = 0.0;
        (1..self.points.len().saturating_sub(1)).filter(is_inside).any(|i| {
            let turn_here = turn(angle(i - 1), angle(i));
            total_turn += turn_here;
            turn_here > MAX_BEND || total_turn > 3.0 * MAX_BEND
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    /// Cairo's coordinates end at about 8 million, and the world is wider than that from zoom 15 on.
    #[test]
    fn names_are_drawn_at_the_closest_zoom() {
        let (pane, center) = (Pane { width: 800.0, height: 600.0, scale: 2.0 }, (-40.0, 175.0));
        let theme = Theme::from_colors(|_| None);
        for zoom in [12.0, 16.0, 19.0] {
            let viewpoint = Viewpoint { center, zoom };
            let (world_side, (x, y)) = (chart::world_side(zoom, pane.scale), chart::to_world_point(center));
            let basis = PlacementBasis {
                zoom,
                scale: pane.scale,
                theme,
                data_tiles: Vec::new(),
                nearby_area: NearbyArea::around(&viewpoint, &pane),
            };
            let make_name = |text: &str, kind, points| MapName {
                text: text.into(),
                kind,
                priority: 0,
                min_zoom: 0.0,
                points,
            };
            let street_points = vec![
                (x - 400.0 / world_side, y - 90.0 / world_side),
                (x + 400.0 / world_side, y - 80.0 / world_side),
            ];
            let mut placer = NamePlacer::new(&basis, world_side, Vec::new(), TextSizes::new()).unwrap();
            placer.add_name(&make_name("Long Street", NameKind::Road, street_points)).unwrap();
            placer.add_name(&make_name("A sight", NameKind::Sight, vec![(x, y)])).unwrap();
            let [street, sight] = &placer.placed_names[..] else {
                panic!("{} of them", placer.placed_names.len())
            };
            for placed_name in [street, sight] {
                let (width, height) =
                    (f64::from(placed_name.picture.width()), f64::from(placed_name.picture.height()));
                assert!(
                    (20.0..400.0).contains(&width) && (10.0..100.0).contains(&height),
                    "{zoom}: {width} x {height}"
                );
                assert!((placed_name.corner.0 + width / 2.0).abs() < 4.0, "{zoom}: {:?}", placed_name.corner);
            }
        }
    }
}
