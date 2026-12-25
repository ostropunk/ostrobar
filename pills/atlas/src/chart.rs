//! The map itself: which part of the world it shows, and how that is drawn.

use crate::{
    names::{NamePlacement, NearbyArea, PlacementBasis},
    themed::DataTile,
    tiles::{self, Layer, TILE_SIDE, Tile, TileStyle, Tiles},
};
use cairo::{Context, Extend, Filter, Format, ImageSurface, LineCap, LineJoin};
use std::f64::consts::{PI, TAU};

/// A latitude and a longitude, in degrees.
pub type Point = (f64, f64);

pub const MIN_ZOOM: f64 = 2.0;
/// The latitude where the map ends, as in all maps with the Web Mercator projection.
const MAX_LATITUDE: f64 = 85.051_128;
/// When a tile isn't there yet, an enlarged part of a tile from a lower zoom stands in for it. This is how
/// many zoom levels down to look for one.
const MAX_LOWER_ZOOM_LEVELS: u8 = 4;
/// The space left free on each side of a route, as a part of the pane's shorter side.
const ROUTE_MARGIN: f64 = 0.12;

/// The point in the middle of the map, and the zoom.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewpoint {
    pub center: Point,
    pub zoom: f64,
}

/// The area that a map has on a card, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pane {
    pub width: f64,
    pub height: f64,
    /// How many pixels there are to one unit of the screen's layout.
    pub scale: f64,
}

/// What is drawn on a map.
pub struct Scene<'a> {
    pub layer: &'a Layer,
    pub style: TileStyle,
    pub place_point: Option<Point>,
    pub computer_point: Option<Point>,
    pub route: &'a [Point],
    pub colors: MapColors,
}

pub type MapColor = (f64, f64, f64);

#[derive(Debug, Clone, Copy)]
pub struct MapColors {
    pub ground: MapColor,
    pub edge: MapColor,
    pub route: MapColor,
    pub computer: MapColor,
    pub place: MapColor,
}

/// Reads a colour that is written as "#rrggbb".
pub fn read_rgb(hex: &str) -> Option<[u8; 3]> {
    let channel = |index: usize| u8::from_str_radix(hex.get(index..index + 2)?, 16).ok();
    Some([channel(1)?, channel(3)?, channel(5)?])
}

/// Returns where a point is on a flat map of the whole world, from 0 to 1 in both directions.
pub fn to_world_point((lat, lon): Point) -> (f64, f64) {
    let lat = lat.clamp(-MAX_LATITUDE, MAX_LATITUDE).to_radians();
    ((lon + 180.0) / 360.0, (1.0 - lat.tan().asinh() / PI) / 2.0)
}

fn from_world_point((x, y): (f64, f64)) -> Point {
    let lat = (PI * (1.0 - 2.0 * y.clamp(0.0, 1.0))).sinh().atan().to_degrees();
    (lat, x.rem_euclid(1.0) * 360.0 - 180.0)
}

/// Returns the side of the whole world's map in pixels.
pub fn world_side(zoom: f64, scale: f64) -> f64 {
    f64::from(TILE_SIDE) * zoom.exp2() * scale
}

impl Viewpoint {
    /// Returns the side of the whole world's map in pixels, at this zoom in a pane.
    fn world_side(&self, pane: &Pane) -> f64 {
        world_side(self.zoom, pane.scale)
    }

    /// Returns where a point is in the pane, in pixels.
    pub fn position_of(&self, pane: &Pane, point: Point) -> (f64, f64) {
        self.position_of_world_point(pane, to_world_point(point))
    }

    /// Does the same as [`Viewpoint::position_of`], for a point that [`to_world_point`] has already converted.
    pub fn position_of_world_point(&self, pane: &Pane, (x, y): (f64, f64)) -> (f64, f64) {
        let (world_side, (center_x, center_y)) = (self.world_side(pane), to_world_point(self.center));
        // The world repeats to the left and right. This picks the copy of the point that is nearest to the
        // middle.
        let dx = (x - center_x + 0.5).rem_euclid(1.0) - 0.5;
        (pane.width / 2.0 + dx * world_side, pane.height / 2.0 + (y - center_y) * world_side)
    }

    /// Returns the point of the world at a position in the pane.
    pub fn point_at(&self, pane: &Pane, (x, y): (f64, f64)) -> Point {
        let (world_side, (center_x, center_y)) = (self.world_side(pane), to_world_point(self.center));
        from_world_point((
            center_x + (x - pane.width / 2.0) / world_side,
            center_y + (y - pane.height / 2.0) / world_side,
        ))
    }

    /// Returns the view moved by this many pixels.
    pub fn moved_by(&self, pane: &Pane, dx: f64, dy: f64) -> Self {
        Self { center: self.point_at(pane, (pane.width / 2.0 + dx, pane.height / 2.0 + dy)), ..*self }
    }

    /// Returns the view with another zoom. The point under `position` stays where it is in the pane.
    pub fn zoomed(&self, pane: &Pane, zoom: f64, max_zoom: f64, position: (f64, f64)) -> Self {
        let point_under = self.point_at(pane, position);
        let new = Self { zoom: zoom.clamp(MIN_ZOOM, max_zoom), ..*self };
        let (x, y) = new.position_of(pane, point_under);
        new.moved_by(pane, x - position.0, y - position.1)
    }

    /// Returns the view that shows a whole route. Returns None if the route is empty.
    pub fn showing_route(route: &[Point], pane: &Pane, max_zoom: f64) -> Option<Self> {
        let points = route.iter().map(|point| to_world_point(*point));
        let first_point = to_world_point(*route.first()?);
        let (low, high) = points.fold((first_point, first_point), |(low, high), (x, y)| {
            ((low.0.min(x), low.1.min(y)), (high.0.max(x), high.1.max(y)))
        });
        let margin = 2.0 * ROUTE_MARGIN * pane.width.min(pane.height);
        let fitting_zoom = |available: f64, size: f64| {
            ((available - margin) / pane.scale / f64::from(TILE_SIDE) / size.max(1e-9)).log2()
        };
        let zoom = fitting_zoom(pane.width, high.0 - low.0).min(fitting_zoom(pane.height, high.1 - low.1));
        let center = from_world_point(((low.0 + high.0) / 2.0, (low.1 + high.1) / 2.0));
        Some(Self { center, zoom: zoom.clamp(MIN_ZOOM, max_zoom) })
    }
}

/// Draws the map. Returns its pixels and the tiles that were missing, with those nearest the middle first.
pub fn draw(
    viewpoint: &Viewpoint,
    pane: &Pane,
    scene: &Scene,
    tiles: &mut Tiles,
    name_placement: &mut NamePlacement,
) -> Result<(Vec<u8>, Vec<Tile>), cairo::Error> {
    let (width, height) = (pane.width as i32, pane.height as i32);
    let mut picture = ImageSurface::create(Format::ARgb32, width, height)?;
    let mut missing = Vec::new();
    {
        let context = Context::new(&picture)?;
        set_color(&context, scene.colors.ground, 1.0);
        context.paint()?;
        let data_tiles = draw_ground(&context, viewpoint, pane, scene, tiles, &mut missing)?;
        draw_route(&context, viewpoint, pane, scene)?;
        draw_names(&context, viewpoint, pane, scene, tiles, name_placement, data_tiles)?;
        draw_places(&context, viewpoint, pane, scene)?;
    }
    picture.flush();
    // With four bytes per pixel, Cairo adds no padding at the end of a row.
    let pixels = picture.data().map_err(|_| cairo::Error::SurfaceFinished)?.to_vec();
    Ok((pixels, missing))
}

fn set_color(context: &Context, (r, g, b): MapColor, alpha: f64) {
    context.set_source_rgba(r, g, b, alpha);
}

/// Draws the tiles. Returns the data tiles that hold the names, for tiles that are drawn here in the theme's
/// colours.
fn draw_ground(
    context: &Context,
    viewpoint: &Viewpoint,
    pane: &Pane,
    scene: &Scene,
    tiles: &mut Tiles,
    missing_tiles: &mut Vec<Tile>,
) -> Result<Vec<DataTile>, cairo::Error> {
    let mut data_tiles = Vec::new();
    let z = (viewpoint.zoom.round() as u8).min(scene.layer.max_tile_zoom);
    let tiles_across = 1_i64 << z;
    let side = viewpoint.world_side(pane) / tiles_across as f64;
    let (center_x, center_y) = to_world_point(viewpoint.center);
    let left = center_x * viewpoint.world_side(pane) - pane.width / 2.0;
    let top = center_y * viewpoint.world_side(pane) - pane.height / 2.0;
    let tile_range =
        |start: f64, length: f64| (start / side).floor() as i64..=((start + length) / side).floor() as i64;
    for y in tile_range(top, pane.height).filter(|y| (0..tiles_across).contains(y)) {
        for x in tile_range(left, pane.width) {
            let tile = Tile {
                layer: scene.layer.id,
                z,
                x: x.rem_euclid(tiles_across) as u32,
                y: y as u32,
                style: scene.style,
            };
            data_tiles.extend(tile.data_tile().filter(|data_tile| !data_tiles.contains(data_tile)));
            // Whole pixels, so that no line shows between two tiles.
            let edge = |i: i64, start: f64| (i as f64 * side - start).round();
            let (x0, y0, x1, y1) = (edge(x, left), edge(y, top), edge(x + 1, left), edge(y + 1, top));
            if tiles.get(&tile).is_none() {
                missing_tiles.push(tile.clone());
            }
            let Some((picture, (px, py, part_side))) =
                (0..=MAX_LOWER_ZOOM_LEVELS.min(z)).find_map(|levels_up| {
                    let parent_tile = Tile {
                        z: z - levels_up,
                        x: tile.x >> levels_up,
                        y: tile.y >> levels_up,
                        ..tile.clone()
                    };
                    let part_side = f64::from(scene.style.side()) / f64::from(1_u32 << levels_up);
                    let offset_in_parent =
                        |i: u32| f64::from(i - ((i >> levels_up) << levels_up)) * part_side;
                    Some((
                        tiles.get(&parent_tile)?,
                        (offset_in_parent(tile.x), offset_in_parent(tile.y), part_side),
                    ))
                })
            else {
                continue;
            };
            context.save()?;
            context.rectangle(x0, y0, x1 - x0, y1 - y0);
            context.clip();
            context.translate(x0, y0);
            context.scale((x1 - x0) / part_side, (y1 - y0) / part_side);
            context.set_source_surface(&picture, -px, -py)?;
            let source = context.source();
            source.set_extend(Extend::Pad);
            let is_unscaled = (x1 - x0 - part_side).abs() < 0.5;
            source.set_filter(if is_unscaled { Filter::Nearest } else { Filter::Good });
            context.paint()?;
            context.restore()?;
        }
    }
    let middle = (center_x * tiles_across as f64, center_y * tiles_across as f64);
    missing_tiles.sort_by_key(|tile| {
        let (dx, dy) = (f64::from(tile.x) + 0.5 - middle.0, f64::from(tile.y) + 0.5 - middle.1);
        (dx.hypot(dy) * 100.0) as i64
    });
    Ok(data_tiles)
}

/// Draws the names. They come on top of the ground and the route, so that they can be read.
fn draw_names(
    context: &Context,
    viewpoint: &Viewpoint,
    pane: &Pane,
    scene: &Scene,
    tiles: &Tiles,
    name_placement: &mut NamePlacement,
    mut data_tiles: Vec<DataTile>,
) -> Result<(), cairo::Error> {
    let TileStyle::Themed(theme, _) = scene.style else { return Ok(()) };
    let count_before = data_tiles.len();
    data_tiles.retain(|data_tile| tiles.has_names(data_tile));
    data_tiles.sort_unstable();
    let is_whole = data_tiles.len() == count_before || !tiles.is_busy();
    let nearby_area = NearbyArea::around(viewpoint, pane);
    let basis = PlacementBasis { zoom: viewpoint.zoom, scale: pane.scale, theme, data_tiles, nearby_area };
    // Until all the names have arrived, the names from before stay, because they are better than only some of
    // the new ones.
    if !name_placement.is_placed_for(&basis) && (is_whole || !name_placement.can_be_shown_meanwhile(&basis)) {
        name_placement.place_names(basis, tiles)?;
    }
    name_placement.draw(context, viewpoint, pane)
}

fn draw_route(
    context: &Context,
    viewpoint: &Viewpoint,
    pane: &Pane,
    scene: &Scene,
) -> Result<(), cairo::Error> {
    for (i, point) in scene.route.iter().enumerate() {
        let (x, y) = viewpoint.position_of(pane, *point);
        if i == 0 { context.move_to(x, y) } else { context.line_to(x, y) }
    }
    context.set_line_cap(LineCap::Round);
    context.set_line_join(LineJoin::Round);
    context.set_line_width(5.0 * pane.scale);
    set_color(context, scene.colors.route, 1.0);
    context.stroke()
}

/// Draws the places: where the user is, the route's start, and the chosen place.
fn draw_places(
    context: &Context,
    viewpoint: &Viewpoint,
    pane: &Pane,
    scene: &Scene,
) -> Result<(), cairo::Error> {
    let to_pixels = |size: f64| size * pane.scale;
    let colors = &scene.colors;
    let draw_dot = |point: Point, radius: f64, color: MapColor, alpha: f64| {
        let (x, y) = viewpoint.position_of(pane, point);
        context.arc(x, y, to_pixels(radius), 0.0, TAU);
        set_color(context, color, alpha);
        context.fill()
    };
    if let Some(computer_point) = scene.computer_point {
        draw_dot(computer_point, 15.0, colors.computer, 0.25)?;
        draw_dot(computer_point, 7.0, (1.0, 1.0, 1.0), 1.0)?;
        draw_dot(computer_point, 5.0, colors.computer, 1.0)?;
    }
    if let Some(start) = scene.route.first() {
        draw_dot(*start, 7.0, colors.edge, 1.0)?;
        draw_dot(*start, 4.5, colors.route, 1.0)?;
    }
    if let Some(place) = scene.place_point {
        draw_pin(context, viewpoint.position_of(pane, place), to_pixels(1.0), colors)?;
    }
    Ok(())
}

/// Draws a pin with its tip at the place.
fn draw_pin(
    context: &Context,
    (x, y): (f64, f64),
    pixel: f64,
    colors: &MapColors,
) -> Result<(), cairo::Error> {
    let (radius, height) = (10.0 * pixel, 20.0 * pixel);
    context.new_path();
    context.move_to(x, y);
    context.curve_to(x - 2.0 * pixel, y - 7.0 * pixel, x - radius, y - 12.0 * pixel, x - radius, y - height);
    context.arc(x, y - height, radius, PI, TAU);
    context.curve_to(x + radius, y - 12.0 * pixel, x + 2.0 * pixel, y - 7.0 * pixel, x, y);
    context.close_path();
    set_color(context, colors.place, 1.0);
    context.fill_preserve()?;
    context.set_line_width(1.5 * pixel);
    set_color(context, colors.edge, 1.0);
    context.stroke()?;
    context.arc(x, y - height, 3.5 * pixel, 0.0, TAU);
    context.fill()
}

/// Returns the closest zoom that a layer can be shown at. Beyond its own closest tiles, those are enlarged.
pub fn max_zoom(layer: &Layer) -> f64 {
    f64::from(layer.max_tile_zoom.max(tiles::MAX_ZOOM))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PANE: Pane = Pane { width: 800.0, height: 600.0, scale: 1.0 };
    const VIEWPOINT: Viewpoint = Viewpoint { center: (59.33, 18.07), zoom: 14.0 };

    fn is_near(a: Point, b: Point) -> bool {
        (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6
    }

    #[test]
    fn a_position_becomes_a_point_and_back() {
        assert_eq!(VIEWPOINT.position_of(&PANE, VIEWPOINT.center), (400.0, 300.0));
        let point = VIEWPOINT.point_at(&PANE, (10.0, 500.0));
        let (x, y) = VIEWPOINT.position_of(&PANE, point);
        assert!((x - 10.0).abs() < 1e-3 && (y - 500.0).abs() < 1e-3);
        let moved = VIEWPOINT.moved_by(&PANE, 100.0, 0.0);
        assert!(moved.center.1 > VIEWPOINT.center.1 && (moved.center.0 - VIEWPOINT.center.0).abs() < 1e-9);
    }

    #[test]
    fn what_is_under_the_pointer_stays_there() {
        let point_under = VIEWPOINT.point_at(&PANE, (100.0, 50.0));
        let closer_view = VIEWPOINT.zoomed(&PANE, 16.0, 19.0, (100.0, 50.0));
        assert!(is_near(closer_view.point_at(&PANE, (100.0, 50.0)), point_under) && closer_view.zoom == 16.0);
        assert_eq!(VIEWPOINT.zoomed(&PANE, 30.0, 19.0, (0.0, 0.0)).zoom, 19.0);
    }

    #[test]
    fn a_route_fits() {
        let route = [(59.33, 18.07), (59.4, 17.9), (59.2, 18.2)];
        let viewpoint = Viewpoint::showing_route(&route, &PANE, 19.0).expect("a look");
        for point in route {
            let (x, y) = viewpoint.position_of(&PANE, point);
            assert!((50.0..750.0).contains(&x) && (50.0..550.0).contains(&y), "{x} {y}");
        }
        assert_eq!(Viewpoint::showing_route(&[], &PANE, 19.0), None);
    }

    #[test]
    fn over_the_date_line() {
        let viewpoint = Viewpoint { center: (0.0, 179.9), zoom: 8.0 };
        let (x, _) = viewpoint.position_of(&PANE, (0.0, -179.9));
        assert!(x > 400.0 && x < 500.0, "{x}");
    }

    #[test]
    fn the_missing_tiles_are_returned() {
        let mut tiles = Tiles::default();
        let black = (0.0, 0.0, 0.0);
        let colors =
            MapColors { ground: (1.0, 0.0, 0.0), edge: black, route: black, computer: black, place: black };
        let scene = Scene {
            layer: &tiles::LAYERS[0],
            style: TileStyle::Original,
            place_point: None,
            computer_point: None,
            route: &[],
            colors,
        };
        let (pixels, missing) =
            draw(&VIEWPOINT, &PANE, &scene, &mut tiles, &mut NamePlacement::default()).expect("drawn");
        assert_eq!(pixels.len(), 800 * 600 * 4);
        assert_eq!(pixels[..4], [0, 0, 255, 255]);
        assert!((12..=20).contains(&missing.len()) && missing.iter().all(|tile| tile.z == 14));
        let (x, y) = to_world_point(VIEWPOINT.center);
        assert_eq!((missing[0].x, missing[0].y), ((x * 16384.0) as u32, (y * 16384.0) as u32));
    }
}
