//! The map itself: which part of the world it shows, and how that is drawn.

use crate::{
    names::{Basis, Board, Near},
    themed::Data,
    tiles::{self, Layer, Paint, TILE, Tile, Tiles},
};
use cairo::{Context, Extend, Filter, Format, ImageSurface, LineCap, LineJoin};
use std::f64::consts::{PI, TAU};

/// A latitude and a longitude, in degrees.
pub type Point = (f64, f64);

pub const FARTHEST: f64 = 2.0;
/// The latitude where the map ends, as in all maps with the Web Mercator projection.
const POLE: f64 = 85.051_128;
/// When a tile isn't there yet, an enlarged part of a tile from a lower zoom stands in for it. This is how
/// many zoom levels down to look for one.
const STAND_IN: u8 = 4;
/// The space left free on each side of a route, as a part of the pane's shorter side.
const MARGIN: f64 = 0.12;

/// The point in the middle of the map, and the zoom.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub at: Point,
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
    pub paint: Paint,
    pub place: Option<Point>,
    pub here: Option<Point>,
    pub route: &'a [Point],
    pub inks: Inks,
}

pub type Ink = (f64, f64, f64);

#[derive(Debug, Clone, Copy)]
pub struct Inks {
    pub ground: Ink,
    pub edge: Ink,
    pub route: Ink,
    pub here: Ink,
    pub place: Ink,
}

/// Reads a colour that is written as "#rrggbb".
pub fn rgb(hex: &str) -> Option<[u8; 3]> {
    let one = |at: usize| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok();
    Some([one(1)?, one(3)?, one(5)?])
}

/// Returns where a point is on a flat map of the whole world, from 0 to 1 in both directions.
pub fn flat((lat, lon): Point) -> (f64, f64) {
    let lat = lat.clamp(-POLE, POLE).to_radians();
    ((lon + 180.0) / 360.0, (1.0 - lat.tan().asinh() / PI) / 2.0)
}

fn round((x, y): (f64, f64)) -> Point {
    let lat = (PI * (1.0 - 2.0 * y.clamp(0.0, 1.0))).sinh().atan().to_degrees();
    (lat, x.rem_euclid(1.0) * 360.0 - 180.0)
}

/// Returns the side of the whole world's map in pixels.
pub fn world(zoom: f64, scale: f64) -> f64 {
    f64::from(TILE) * zoom.exp2() * scale
}

impl Look {
    /// Returns the side of the whole world's map in pixels, at this zoom in a pane.
    fn world(&self, pane: &Pane) -> f64 {
        world(self.zoom, pane.scale)
    }

    /// Returns where a point is in the pane, in pixels.
    pub fn place(&self, pane: &Pane, at: Point) -> (f64, f64) {
        self.place_flat(pane, flat(at))
    }

    /// Does the same as [`Look::place`], for a point that [`flat`] has already converted.
    pub fn place_flat(&self, pane: &Pane, (x, y): (f64, f64)) -> (f64, f64) {
        let (world, (cx, cy)) = (self.world(pane), flat(self.at));
        // The world repeats to the left and right. This picks the copy of the point that is nearest to the
        // middle.
        let dx = (x - cx + 0.5).rem_euclid(1.0) - 0.5;
        (pane.width / 2.0 + dx * world, pane.height / 2.0 + (y - cy) * world)
    }

    /// Returns the point of the world at a position in the pane.
    pub fn at(&self, pane: &Pane, (x, y): (f64, f64)) -> Point {
        let (world, (cx, cy)) = (self.world(pane), flat(self.at));
        round((cx + (x - pane.width / 2.0) / world, cy + (y - pane.height / 2.0) / world))
    }

    /// Returns the view moved by this many pixels.
    pub fn moved(&self, pane: &Pane, dx: f64, dy: f64) -> Self {
        Self { at: self.at(pane, (pane.width / 2.0 + dx, pane.height / 2.0 + dy)), ..*self }
    }

    /// Returns the view with another zoom. The point under `at` stays where it is in the pane.
    pub fn zoomed(&self, pane: &Pane, to: f64, nearest: f64, at: (f64, f64)) -> Self {
        let under = self.at(pane, at);
        let new = Self { zoom: to.clamp(FARTHEST, nearest), ..*self };
        let (x, y) = new.place(pane, under);
        new.moved(pane, x - at.0, y - at.1)
    }

    /// Returns the view that shows a whole route. Returns None if the route is empty.
    pub fn around(route: &[Point], pane: &Pane, nearest: f64) -> Option<Self> {
        let all = route.iter().map(|at| flat(*at));
        let first = flat(*route.first()?);
        let (low, high) = all.fold((first, first), |(low, high), (x, y)| {
            ((low.0.min(x), low.1.min(y)), (high.0.max(x), high.1.max(y)))
        });
        let free = 2.0 * MARGIN * pane.width.min(pane.height);
        let fits =
            |room: f64, long: f64| ((room - free) / pane.scale / f64::from(TILE) / long.max(1e-9)).log2();
        let zoom = fits(pane.width, high.0 - low.0).min(fits(pane.height, high.1 - low.1));
        let at = round(((low.0 + high.0) / 2.0, (low.1 + high.1) / 2.0));
        Some(Self { at, zoom: zoom.clamp(FARTHEST, nearest) })
    }
}

/// Draws the map. Returns its pixels and the tiles that were missing, with those nearest the middle first.
pub fn draw(
    look: &Look,
    pane: &Pane,
    scene: &Scene,
    tiles: &mut Tiles,
    board: &mut Board,
) -> Result<(Vec<u8>, Vec<Tile>), cairo::Error> {
    let (width, height) = (pane.width as i32, pane.height as i32);
    let mut picture = ImageSurface::create(Format::ARgb32, width, height)?;
    let mut missing = Vec::new();
    {
        let to = Context::new(&picture)?;
        paint(&to, scene.inks.ground, 1.0);
        to.paint()?;
        let data = ground(&to, look, pane, scene, tiles, &mut missing)?;
        way(&to, look, pane, scene)?;
        names(&to, look, pane, scene, tiles, board, data)?;
        over(&to, look, pane, scene)?;
    }
    picture.flush();
    // With four bytes per pixel, Cairo adds no padding at the end of a row.
    let pixels = picture.data().map_err(|_| cairo::Error::SurfaceFinished)?.to_vec();
    Ok((pixels, missing))
}

fn paint(to: &Context, (r, g, b): Ink, alpha: f64) {
    to.set_source_rgba(r, g, b, alpha);
}

/// Draws the tiles. Returns the data tiles that hold the names, for tiles that are drawn here in the theme's
/// colours.
fn ground(
    to: &Context,
    look: &Look,
    pane: &Pane,
    scene: &Scene,
    tiles: &mut Tiles,
    missing: &mut Vec<Tile>,
) -> Result<Vec<Data>, cairo::Error> {
    let mut data = Vec::new();
    let z = (look.zoom.round() as u8).min(scene.layer.max);
    let count = 1_i64 << z;
    let side = look.world(pane) / count as f64;
    let (cx, cy) = flat(look.at);
    let left = cx * look.world(pane) - pane.width / 2.0;
    let top = cy * look.world(pane) - pane.height / 2.0;
    let tiles_in =
        |from: f64, long: f64| (from / side).floor() as i64..=((from + long) / side).floor() as i64;
    for y in tiles_in(top, pane.height).filter(|y| (0..count).contains(y)) {
        for x in tiles_in(left, pane.width) {
            let tile = Tile {
                layer: scene.layer.id,
                z,
                x: x.rem_euclid(count) as u32,
                y: y as u32,
                paint: scene.paint,
            };
            data.extend(tile.named_by().filter(|its| !data.contains(its)));
            // Whole pixels, so that no line shows between two tiles.
            let at = |i: i64, from: f64| (i as f64 * side - from).round();
            let (x0, y0, x1, y1) = (at(x, left), at(y, top), at(x + 1, left), at(y + 1, top));
            if tiles.get(&tile).is_none() {
                missing.push(tile.clone());
            }
            let Some((picture, (px, py, part))) = (0..=STAND_IN.min(z)).find_map(|up| {
                let above = Tile { z: z - up, x: tile.x >> up, y: tile.y >> up, ..tile.clone() };
                let part = f64::from(scene.paint.side()) / f64::from(1_u32 << up);
                let within = |i: u32| f64::from(i - ((i >> up) << up)) * part;
                Some((tiles.get(&above)?, (within(tile.x), within(tile.y), part)))
            }) else {
                continue;
            };
            to.save()?;
            to.rectangle(x0, y0, x1 - x0, y1 - y0);
            to.clip();
            to.translate(x0, y0);
            to.scale((x1 - x0) / part, (y1 - y0) / part);
            to.set_source_surface(&picture, -px, -py)?;
            let source = to.source();
            source.set_extend(Extend::Pad);
            let whole = (x1 - x0 - part).abs() < 0.5;
            source.set_filter(if whole { Filter::Nearest } else { Filter::Good });
            to.paint()?;
            to.restore()?;
        }
    }
    let middle = (cx * count as f64, cy * count as f64);
    missing.sort_by_key(|tile| {
        let (dx, dy) = (f64::from(tile.x) + 0.5 - middle.0, f64::from(tile.y) + 0.5 - middle.1);
        (dx.hypot(dy) * 100.0) as i64
    });
    Ok(data)
}

/// Draws the names. They come on top of the ground and the route, so that they can be read.
fn names(
    to: &Context,
    look: &Look,
    pane: &Pane,
    scene: &Scene,
    tiles: &Tiles,
    board: &mut Board,
    mut data: Vec<Data>,
) -> Result<(), cairo::Error> {
    let Paint::Themed(theme, _) = scene.paint else { return Ok(()) };
    let all = data.len();
    data.retain(|its| tiles.has_names(its));
    data.sort_unstable();
    let is_whole = data.len() == all || !tiles.is_busy();
    let near = Near::of(look, pane);
    let basis = Basis { zoom: look.zoom, scale: pane.scale, theme, data, near };
    // Until all the names have arrived, the names from before stay, because they are better than only some of
    // the new ones.
    if !board.is_for(&basis) && (is_whole || !board.is_like(&basis)) {
        board.place(basis, tiles)?;
    }
    board.draw(to, look, pane)
}

fn way(to: &Context, look: &Look, pane: &Pane, scene: &Scene) -> Result<(), cairo::Error> {
    for (i, at) in scene.route.iter().enumerate() {
        let (x, y) = look.place(pane, *at);
        if i == 0 { to.move_to(x, y) } else { to.line_to(x, y) }
    }
    to.set_line_cap(LineCap::Round);
    to.set_line_join(LineJoin::Round);
    to.set_line_width(5.0 * pane.scale);
    paint(to, scene.inks.route, 1.0);
    to.stroke()
}

/// Draws the places: where the user is, the route's start, and the chosen place.
fn over(to: &Context, look: &Look, pane: &Pane, scene: &Scene) -> Result<(), cairo::Error> {
    let px = |size: f64| size * pane.scale;
    let inks = &scene.inks;
    let dot = |at: Point, radius: f64, ink: Ink, alpha: f64| {
        let (x, y) = look.place(pane, at);
        to.arc(x, y, px(radius), 0.0, TAU);
        paint(to, ink, alpha);
        to.fill()
    };
    if let Some(here) = scene.here {
        dot(here, 15.0, inks.here, 0.25)?;
        dot(here, 7.0, (1.0, 1.0, 1.0), 1.0)?;
        dot(here, 5.0, inks.here, 1.0)?;
    }
    if let Some(start) = scene.route.first() {
        dot(*start, 7.0, inks.edge, 1.0)?;
        dot(*start, 4.5, inks.route, 1.0)?;
    }
    if let Some(place) = scene.place {
        pin(to, look.place(pane, place), px(1.0), inks)?;
    }
    Ok(())
}

/// Draws a pin with its tip at the place.
fn pin(to: &Context, (x, y): (f64, f64), px: f64, inks: &Inks) -> Result<(), cairo::Error> {
    let (radius, high) = (10.0 * px, 20.0 * px);
    to.new_path();
    to.move_to(x, y);
    to.curve_to(x - 2.0 * px, y - 7.0 * px, x - radius, y - 12.0 * px, x - radius, y - high);
    to.arc(x, y - high, radius, PI, TAU);
    to.curve_to(x + radius, y - 12.0 * px, x + 2.0 * px, y - 7.0 * px, x, y);
    to.close_path();
    paint(to, inks.place, 1.0);
    to.fill_preserve()?;
    to.set_line_width(1.5 * px);
    paint(to, inks.edge, 1.0);
    to.stroke()?;
    to.arc(x, y - high, 3.5 * px, 0.0, TAU);
    to.fill()
}

/// Returns the closest zoom that a layer can be shown at. Beyond its own closest tiles, those are enlarged.
pub fn nearest(layer: &Layer) -> f64 {
    f64::from(layer.max.max(tiles::NEAREST))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PANE: Pane = Pane { width: 800.0, height: 600.0, scale: 1.0 };
    const LOOK: Look = Look { at: (59.33, 18.07), zoom: 14.0 };

    fn near(a: Point, b: Point) -> bool {
        (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6
    }

    #[test]
    fn there_and_back() {
        assert_eq!(LOOK.place(&PANE, LOOK.at), (400.0, 300.0));
        let at = LOOK.at(&PANE, (10.0, 500.0));
        let (x, y) = LOOK.place(&PANE, at);
        assert!((x - 10.0).abs() < 1e-3 && (y - 500.0).abs() < 1e-3);
        let moved = LOOK.moved(&PANE, 100.0, 0.0);
        assert!(moved.at.1 > LOOK.at.1 && (moved.at.0 - LOOK.at.0).abs() < 1e-9);
    }

    #[test]
    fn what_is_under_the_pointer_stays_there() {
        let under = LOOK.at(&PANE, (100.0, 50.0));
        let closer = LOOK.zoomed(&PANE, 16.0, 19.0, (100.0, 50.0));
        assert!(near(closer.at(&PANE, (100.0, 50.0)), under) && closer.zoom == 16.0);
        assert_eq!(LOOK.zoomed(&PANE, 30.0, 19.0, (0.0, 0.0)).zoom, 19.0);
    }

    #[test]
    fn a_route_fits() {
        let route = [(59.33, 18.07), (59.4, 17.9), (59.2, 18.2)];
        let look = Look::around(&route, &PANE, 19.0).expect("a look");
        for at in route {
            let (x, y) = look.place(&PANE, at);
            assert!((50.0..750.0).contains(&x) && (50.0..550.0).contains(&y), "{x} {y}");
        }
        assert_eq!(Look::around(&[], &PANE, 19.0), None);
    }

    #[test]
    fn over_the_date_line() {
        let look = Look { at: (0.0, 179.9), zoom: 8.0 };
        let (x, _) = look.place(&PANE, (0.0, -179.9));
        assert!(x > 400.0 && x < 500.0, "{x}");
    }

    #[test]
    fn the_tiles_that_are_missing_are_told() {
        let mut tiles = Tiles::default();
        let black = (0.0, 0.0, 0.0);
        let inks = Inks { ground: (1.0, 0.0, 0.0), edge: black, route: black, here: black, place: black };
        let scene = Scene {
            layer: &tiles::LAYERS[0],
            paint: Paint::AsItIs,
            place: None,
            here: None,
            route: &[],
            inks,
        };
        let (pixels, missing) = draw(&LOOK, &PANE, &scene, &mut tiles, &mut Board::default()).expect("drawn");
        assert_eq!(pixels.len(), 800 * 600 * 4);
        assert_eq!(pixels[..4], [0, 0, 255, 255]);
        assert!((12..=20).contains(&missing.len()) && missing.iter().all(|tile| tile.z == 14));
        let (x, y) = flat(LOOK.at);
        assert_eq!((missing[0].x, missing[0].y), ((x * 16384.0) as u32, (y * 16384.0) as u32));
    }
}
