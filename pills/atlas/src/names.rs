//! The names on the map. They are real text that is drawn last, so they are sharp at every zoom and upright
//! however the map is moved. The most important names are placed first, and a name that would touch another
//! is left out.

use crate::{
    chart::{self, Ink, Look, Pane},
    mvt::{Feature, Shape, Sheet},
    themed::{Data, Theme, ink, mix},
    tiles::Tiles,
};
use cairo::{Context, Format, ImageSurface, LineCap, LineJoin, PathSegment};
use ostrobar_pill::texts::first_filled;
use pangocairo::{functions as text, pango};
use std::{collections::HashMap, f64::consts::PI, sync::Arc};

/// A point on a flat map of the whole world, from 0 to 1 in both directions.
type Flat = (f64, f64);

/// What a name belongs to, which decides how it looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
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

impl Kind {
    /// Returns the size of the text in pixels at a screen scale of 100 %, and whether it is bold.
    fn size(self) -> (f64, bool) {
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

    fn ink(self, theme: &Theme) -> Ink {
        let text = ink(theme.text);
        match self {
            Self::Country | Self::City | Self::Town | Self::Village => text,
            Self::Water => mix(ink(theme.blue), text, 0.45),
            Self::Park => mix(ink(theme.green), text, 0.45),
            Self::Quarter | Self::Road => mix(theme.ground(), text, 0.85),
            Self::Stop | Self::Sight | Self::Number => mix(theme.ground(), text, 0.75),
        }
    }

    /// Whether there is a dot at the place, with the name under it.
    fn has_dot(self) -> bool {
        matches!(self, Self::Stop | Self::Sight)
    }
}

#[derive(Debug, Clone)]
pub struct Name {
    text: Arc<str>,
    kind: Kind,
    /// How important the name is. The smallest number is the most important.
    order: i32,
    /// The lowest zoom that the name is shown at.
    from: f64,
    /// A single point, or the line that the name follows.
    at: Vec<Flat>,
}

/// Whether the names need this key from the map data.
pub fn is_read(key: &str, language: &str) -> bool {
    ["name", "name:latin", "ref", "housenumber", "rank", "class"].contains(&key)
        || key.strip_prefix("name:") == Some(language)
}

/// Returns the names in a data tile. They are in `language` where the data has that.
pub fn gather(sheets: &[Sheet], &(z, x, y): &Data, language: &str) -> Vec<Name> {
    let count = f64::from(1_u32 << z);
    let flat = |(px, py): (f32, f32)| {
        ((f64::from(x) + f64::from(px)) / count, (f64::from(y) + f64::from(py)) / count)
    };
    let keys = [format!("name:{language}"), "name".into(), "name:latin".into()];
    let mut all = Vec::new();
    for sheet in sheets {
        for one in &sheet.features {
            let Some((kind, order, from)) = sort(&sheet.name, one) else { continue };
            let its = match sheet.name.as_str() {
                "housenumber" => one.text("housenumber"),
                // A street's name is written as on its signs, not in the user's language.
                "transportation_name" => first_filled([one.text("name"), one.text("ref")]),
                _ => first_filled(keys.iter().map(|key| one.text(key))),
            };
            if its.is_empty() || its.chars().count() > 80 {
                continue;
            }
            let text: Arc<str> = its.into();
            for part in &one.parts {
                // A point outside the tile belongs to the tile beside it, and comes with that one.
                let here = |(x, y): (f32, f32)| (0.0..1.0).contains(&x) && (0.0..1.0).contains(&y);
                if one.shape == Shape::Points && !part.first().is_some_and(|at| here(*at)) {
                    continue;
                }
                let at = part.iter().map(|at| flat(*at)).collect();
                all.push(Name { text: text.clone(), kind, order, from, at });
            }
        }
    }
    all
}

/// Returns what kind a name is, how important it is, and the lowest zoom it is shown at. Returns None for
/// what gets no name on the map.
fn sort(sheet: &str, one: &Feature) -> Option<(Kind, i32, f64)> {
    let rank = one.number("rank").map_or(30, |rank| rank as i32);
    let class = one.text("class");
    Some(match sheet {
        "place" => match class {
            "continent" => return None,
            "country" => (Kind::Country, rank, 0.0),
            "state" | "province" => (Kind::Quarter, 300 + rank, 5.0),
            "city" => (Kind::City, 10 + rank, 0.0),
            "town" => (Kind::Town, 100 + rank, 8.0),
            "village" => (Kind::Village, 200 + rank, 10.5),
            "suburb" | "island" => (Kind::Quarter, 250 + rank, 11.5),
            _ => (Kind::Quarter, 400 + rank, 13.5),
        },
        "water_name" => (Kind::Water, if class == "ocean" || class == "sea" { 50 } else { 450 }, 0.0),
        "waterway" => (Kind::Water, 480, 12.0),
        "aerodrome_label" => (Kind::Sight, 350, 10.0),
        "transportation_name" => match class {
            "motorway" | "trunk" => (Kind::Road, 500, 11.0),
            "primary" => (Kind::Road, 510, 12.5),
            "secondary" => (Kind::Road, 520, 13.5),
            "tertiary" => (Kind::Road, 530, 14.0),
            "minor" => (Kind::Road, 600, 15.0),
            "ferry" | "rail" | "transit" => return None,
            _ => (Kind::Road, 700, 16.5),
        },
        "park" => (Kind::Park, 540 + rank, 12.5),
        "mountain_peak" => (Kind::Sight, 560 + rank, 11.0),
        "poi" if class == "railway" => (Kind::Stop, 490 + rank, 13.5),
        "poi" if class == "bus" => (Kind::Stop, 800 + rank, 16.5),
        "poi" if class == "park" => (Kind::Park, 560 + rank, 14.0),
        "poi" => (Kind::Sight, 620 + rank, 15.5 + f64::from(rank.min(40)) / 20.0),
        "housenumber" => (Kind::Number, 900, 18.0),
        _ => return None,
    })
}

/// How far apart a street's name is repeated along the street, in pixels at 100 %.
const APART: f64 = 420.0;
/// The shortest distance between two places with the same name, in pixels at 100 %.
const AGAIN: f64 = 220.0;
/// The sharpest bend that is allowed between two pieces of the line under a name, in radians.
const BEND: f64 = 0.45;
/// How wide a name at a point may be before it continues on the next line, in pixels at 100 %.
const WIDEST: f64 = 130.0;
const DOT: f64 = 2.6;
const HALO: f64 = 3.0;
/// How many texts' sizes are remembered.
const MEASURED: usize = 20_000;

/// What the names were placed for. If any of it changes, they are placed again.
#[derive(Debug, Clone, PartialEq)]
pub struct Basis {
    pub zoom: f64,
    pub scale: f64,
    pub theme: Theme,
    pub data: Vec<Data>,
    pub near: Near,
}

impl Basis {
    /// Whether a name's picture for one of them can be used for the other.
    fn has_its_pictures(&self, other: &Self) -> bool {
        self.has_its_looks(other) && self.zoom.to_bits() == other.zoom.to_bits()
    }

    fn has_its_looks(&self, other: &Self) -> bool {
        self.theme == other.theme && self.scale.to_bits() == other.scale.to_bits()
    }
}

/// The part of the map in and around the pane, in pixels of the whole world's map, rounded out to whole
/// squares. Only names in this part are placed, because a data tile can be many times as large.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Near {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

impl Near {
    /// The side of a square, in pixels at 100 %.
    const SIDE: f64 = 1024.0;
    /// How far outside the pane names are placed too, because they can reach into it.
    const OUTSIDE: f64 = 256.0;

    pub fn of(look: &Look, pane: &Pane) -> Self {
        let (world, (x, y)) = (chart::world(look.zoom, pane.scale), chart::flat(look.at));
        let (side, outside) = (Self::SIDE * pane.scale, Self::OUTSIDE * pane.scale);
        let low = |at: f64, long: f64| ((at * world - long / 2.0 - outside) / side).floor() * side;
        let high = |at: f64, long: f64| ((at * world + long / 2.0 + outside) / side).ceil() * side;
        Self {
            left: low(x, pane.width),
            top: low(y, pane.height),
            right: high(x, pane.width),
            bottom: high(y, pane.height),
        }
    }

    /// Whether any of the room is in this part of the map. The world repeats sideways, so its copies count
    /// too.
    fn has(&self, [left, top, right, bottom]: Room, world: f64) -> bool {
        let across = |by: f64| left + by < self.right && right + by >= self.left;
        top < self.bottom && bottom >= self.top && [0.0, world, -world].into_iter().any(across)
    }
}

/// Identifies a name at one place. The numbers are the position in pixels, so keys can only be compared at
/// the same zoom and look.
type Key = (Arc<str>, Kind, [u64; 2]);

/// A name that has been given a place on the map.
struct Placed {
    key: Key,
    at: Flat,
    /// The way from that point to the top left corner of the picture, in pixels.
    corner: (f64, f64),
    picture: ImageSurface,
}

/// The names on the map. They are placed once for each zoom, by their position in the world and not by what
/// is visible, so that names don't come and go while the map is moved.
#[derive(Default)]
pub struct Board {
    basis: Option<Basis>,
    placed: Vec<Placed>,
    /// The sizes of the texts. They are kept for as long as the colours and the scale stay the same.
    sizes: Sizes,
}

type Sizes = HashMap<(Arc<str>, Kind), (f64, f64)>;

impl Board {
    pub fn is_for(&self, basis: &Basis) -> bool {
        self.basis.as_ref() == Some(basis)
    }

    /// Whether the current names have the same colours and scale, even if they were placed for another part
    /// of the map or another zoom. They can then stand in for the new ones.
    pub fn is_like(&self, basis: &Basis) -> bool {
        self.basis.as_ref().is_some_and(|its| its.has_its_looks(basis)) && !self.placed.is_empty()
    }

    pub fn place(&mut self, basis: Basis, tiles: &Tiles) -> Result<(), cairo::Error> {
        let (before, placed) = (self.basis.take(), std::mem::take(&mut self.placed));
        let is_same = |same: fn(&Basis, &Basis) -> bool| before.as_ref().is_some_and(|its| same(its, &basis));
        let drawn = if is_same(Basis::has_its_pictures) { placed } else { Vec::new() };
        if !is_same(Basis::has_its_looks) || self.sizes.len() > MEASURED {
            self.sizes.clear();
        }
        let world = chart::world(basis.zoom, basis.scale);
        let mut placing = Placing::new(&basis, world, drawn, std::mem::take(&mut self.sizes))?;
        let is_wanted =
            |name: &&Name| basis.zoom >= name.from && basis.near.has(room_of(&name.at, world), world);
        let mut wanted: Vec<_> = tiles.names(&basis.data).filter(is_wanted).collect();
        wanted.sort_by(|a, b| {
            (a.order, &a.text).cmp(&(b.order, &b.text)).then(a.at[0].0.total_cmp(&b.at[0].0))
        });
        for name in wanted {
            placing.add(name)?;
        }
        (self.placed, self.sizes) = (placing.placed, placing.sizes);
        self.basis = Some(basis);
        Ok(())
    }

    pub fn draw(&self, to: &Context, look: &Look, pane: &Pane) -> Result<(), cairo::Error> {
        for name in &self.placed {
            let (x, y) = look.place_flat(pane, name.at);
            let (left, top) = ((x + name.corner.0).round(), (y + name.corner.1).round());
            let (wide, high) = (f64::from(name.picture.width()), f64::from(name.picture.height()));
            if left < pane.width && top < pane.height && left + wide > 0.0 && top + high > 0.0 {
                to.set_source_surface(&name.picture, left, top)?;
                to.paint()?;
            }
        }
        Ok(())
    }
}

/// A rectangle: left, top, right and bottom.
type Room = [f64; 4];

/// Returns the rectangle around a line or a point, in pixels.
fn room_of(line: &[Flat], world: f64) -> Room {
    let nothing = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    line.iter().fold(nothing, |[left, top, right, bottom], (x, y)| {
        let (x, y) = (x * world, y * world);
        [left.min(x), top.min(y), right.max(x), bottom.max(y)]
    })
}

/// The side of the squares that taken room is sorted into, in pixels. Only the squares that a new name
/// touches have to be checked.
const SQUARE: f64 = 128.0;

struct Placing {
    scale: f64,
    theme: Theme,
    near: Near,
    /// The side of the whole world's map, in pixels.
    world: f64,
    /// The names from before whose pictures can be used again.
    drawn: HashMap<Key, Placed>,
    sizes: Sizes,
    /// Used to make the paths of the texts. Nothing is drawn on it.
    pen: Context,
    taken: HashMap<(i64, i64), Vec<Room>>,
    said: HashMap<Arc<str>, Vec<(f64, f64)>>,
    placed: Vec<Placed>,
}

impl Placing {
    fn new(basis: &Basis, world: f64, drawn: Vec<Placed>, sizes: Sizes) -> Result<Self, cairo::Error> {
        Ok(Self {
            scale: basis.scale,
            theme: basis.theme,
            near: basis.near,
            world,
            drawn: drawn.into_iter().map(|one| (one.key.clone(), one)).collect(),
            sizes,
            pen: Context::new(ImageSurface::create(Format::ARgb32, 1, 1)?)?,
            taken: HashMap::new(),
            said: HashMap::new(),
            placed: Vec::new(),
        })
    }

    fn add(&mut self, name: &Name) -> Result<(), cairo::Error> {
        let line: Vec<_> = name.at.iter().map(|(x, y)| (x * self.world, y * self.world)).collect();
        match line[..] {
            [at] => self.add_at(name, at),
            _ => self.add_along(name, &line),
        }
    }

    /// Whether the same name is already nearby.
    fn is_said(&self, text: &Arc<str>, middle: (f64, f64)) -> bool {
        let again = AGAIN * self.scale;
        let is_near = |at: &(f64, f64)| (at.0 - middle.0).hypot(at.1 - middle.1) < again;
        self.said.get(text).is_some_and(|said| said.iter().any(is_near))
    }

    /// Returns the width and height of a name.
    fn size(&mut self, name: &Name, widest: Option<f64>) -> (f64, f64) {
        let key = (name.text.clone(), name.kind);
        if let Some(size) = self.sizes.get(&key) {
            return *size;
        }
        let (_, its) = self.lay(name, widest).pixel_extents();
        let size = (f64::from(its.width()), f64::from(its.height()));
        self.sizes.insert(key, size);
        size
    }

    /// Adds a name at its place, which is in pixels of the whole world's map. If the name was drawn before,
    /// that picture is used, and otherwise `path` makes the outline of a new one.
    ///
    /// The outline is relative to the name's place, not to the corner of the world. Cairo's coordinates end
    /// at about 8 million, and the world is wider than that from zoom 15 on.
    fn put(
        &mut self,
        name: &Name,
        at: (f64, f64),
        path: impl FnOnce(&Self) -> Result<(), cairo::Error>,
    ) -> Result<(), cairo::Error> {
        let key = (name.text.clone(), name.kind, [at.0.to_bits(), at.1.to_bits()]);
        let its = match self.drawn.remove(&key) {
            Some(its) => its,
            None => {
                path(self)?;
                self.finish(key, at)?
            }
        };
        self.placed.push(its);
        Ok(())
    }

    /// Reserves the rooms if they are all free. Returns whether they were.
    fn take(&mut self, text: &Arc<str>, middle: (f64, f64), rooms: &[Room]) -> bool {
        let meets = |a: &Room, b: &Room| a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3];
        let squares = |room: &Room| {
            let [left, top, right, bottom] = room.map(|at| (at / SQUARE).floor() as i64);
            (left..=right).flat_map(move |x| (top..=bottom).map(move |y| (x, y)))
        };
        let is_taken = |room: &Room| {
            squares(room).any(|at| self.taken.get(&at).is_some_and(|all| all.iter().any(|b| meets(room, b))))
        };
        if rooms.iter().any(is_taken) {
            return false;
        }
        for room in rooms {
            squares(room).for_each(|at| self.taken.entry(at).or_default().push(*room));
        }
        self.said.entry(text.clone()).or_default().push(middle);
        true
    }

    fn lay(&self, name: &Name, widest: Option<f64>) -> pango::Layout {
        let (size, bold) = name.kind.size();
        let mut font = pango::FontDescription::from_string("sans-serif");
        font.set_absolute_size(size * self.scale * f64::from(pango::SCALE));
        font.set_weight(if bold { pango::Weight::Bold } else { pango::Weight::Medium });
        let layout = text::create_layout(&self.pen);
        layout.set_font_description(Some(&font));
        layout.set_alignment(pango::Alignment::Center);
        if let Some(widest) = widest {
            layout.set_width((widest * self.scale) as i32 * pango::SCALE);
            layout.set_wrap(pango::WrapMode::Word);
        }
        layout.set_text(&name.text);
        layout
    }

    /// Draws the current path as a picture, in the name's colour, with a halo in the colour of the ground.
    fn finish(&self, key: Key, at: (f64, f64)) -> Result<Placed, cairo::Error> {
        let halo = HALO * self.scale;
        let (left, top, right, bottom) = self.pen.path_extents()?;
        let (left, top) = ((left - halo).floor(), (top - halo).floor());
        let (wide, high) = ((right + halo - left).ceil(), (bottom + halo - top).ceil());
        let path = self.pen.copy_path()?;
        self.pen.new_path();
        let picture = ImageSurface::create(Format::ARgb32, wide as i32, high as i32)?;
        let to = Context::new(&picture)?;
        to.translate(-left, -top);
        to.append_path(&path);
        to.set_line_join(LineJoin::Round);
        to.set_line_cap(LineCap::Round);
        let ((r, g, b), ink) = (self.theme.ground(), key.1.ink(&self.theme));
        to.set_source_rgba(r, g, b, 0.9);
        to.set_line_width(halo);
        to.stroke_preserve()?;
        to.set_source_rgb(ink.0, ink.1, ink.2);
        to.fill()?;
        let flat = (at.0 / self.world, at.1 / self.world);
        Ok(Placed { key, at: flat, corner: (left, top), picture })
    }

    fn add_at(&mut self, name: &Name, (x, y): (f64, f64)) -> Result<(), cairo::Error> {
        // Whole pixels, so that the letters are sharp.
        let (x, y) = (x.round(), y.round());
        if self.is_said(&name.text, (x, y)) {
            return Ok(());
        }
        let (wide, high) = self.size(name, Some(WIDEST));
        let has_dot = name.kind.has_dot();
        let top = y + if has_dot { 5.0 * self.scale } else { (-high / 2.0).round() };
        let edge = HALO * self.scale;
        let room = [x - wide / 2.0 - edge, top.min(y - edge), x + wide / 2.0 + edge, top + high + edge];
        if !self.take(&name.text, (x, y), &[room]) {
            return Ok(());
        }
        self.put(name, (x, y), |its| {
            if has_dot {
                its.pen.arc(0.0, 0.0, DOT * its.scale, 0.0, 2.0 * PI);
                its.pen.close_path();
            }
            let layout = its.lay(name, Some(WIDEST));
            // The layout is as wide as a name may be, with the text in its middle.
            its.pen.move_to(-f64::from(layout.width() / pango::SCALE / 2), top - y);
            text::layout_path(&its.pen, &layout);
            Ok(())
        })
    }

    /// Adds a street's name along the street, as many times as there is room for.
    fn add_along(&mut self, name: &Name, line: &[(f64, f64)]) -> Result<(), cairo::Error> {
        let track = Track::new(line);
        // A letter is about half as wide as it is high. This skips most names that are too long for their
        // street, without laying out the text.
        let least = name.text.chars().count() as f64 * name.kind.size().0 * self.scale * 0.3;
        if track.long < least {
            return Ok(());
        }
        let (wide, high) = self.size(name, None);
        let half = high / 2.0;
        if track.long < wide * 1.05 {
            return Ok(());
        }
        let times = (track.long / (APART * self.scale)).floor().max(1.0);
        for i in 0..times as u32 {
            let middle = track.long * (f64::from(i) + 0.5) / times;
            let (start, end) = (middle - wide / 2.0, middle + wide / 2.0);
            let (x, y, _) = track.at(middle);
            if !self.near.has([x, y, x, y], self.world)
                || self.is_said(&name.text, (x, y))
                || track.bends(start, end)
            {
                continue;
            }
            let rooms: Vec<_> = (0..=(wide / half).ceil() as u32)
                .map(|i| {
                    let (x, y, _) = track.at((start + f64::from(i) * half).min(end));
                    [x - half, y - half, x + half, y + half]
                })
                .collect();
            if self.take(&name.text, (x, y), &rooms) {
                self.put(name, (x, y), |its| {
                    its.bend(&its.lay(name, None), &track, (start, end), (x, y), half)
                })?;
            }
        }
        Ok(())
    }

    /// Makes the text's path follow the track, by moving each of its points. The result is relative to
    /// `middle`. If the track goes from right to left, the text is turned so that it still reads from the
    /// left.
    fn bend(
        &self,
        layout: &pango::Layout,
        track: &Track,
        (start, end): (f64, f64),
        middle: (f64, f64),
        half: f64,
    ) -> Result<(), cairo::Error> {
        let pen = &self.pen;
        let turned = track.at(end).0 < track.at(start).0;
        pen.move_to(0.0, 0.0);
        text::layout_path(pen, layout);
        let letters = pen.copy_path()?;
        pen.new_path();
        let to = |(x, y): (f64, f64)| {
            let (along, beside) = if turned { (end - x, half - y) } else { (start + x, y - half) };
            let (px, py, angle) = track.at(along);
            (px - middle.0 - angle.sin() * beside, py - middle.1 + angle.cos() * beside)
        };
        for piece in letters.iter() {
            match piece {
                PathSegment::MoveTo(at) => {
                    let (x, y) = to(at);
                    pen.move_to(x, y);
                }
                PathSegment::LineTo(at) => {
                    let (x, y) = to(at);
                    pen.line_to(x, y);
                }
                PathSegment::CurveTo(a, b, c) => {
                    let (a, b, c) = (to(a), to(b), to(c));
                    pen.curve_to(a.0, a.1, b.0, b.1, c.0, c.1);
                }
                PathSegment::ClosePath => pen.close_path(),
            }
        }
        Ok(())
    }
}

/// A line on which a point is found by its distance from the start.
struct Track<'a> {
    line: &'a [(f64, f64)],
    /// The distance from the start to each point of the line.
    far: Vec<f64>,
    long: f64,
}

impl<'a> Track<'a> {
    fn new(line: &'a [(f64, f64)]) -> Self {
        let mut far = vec![0.0];
        let mut long = 0.0;
        for pair in line.windows(2) {
            long += (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1);
            far.push(long);
        }
        Self { line, far, long }
    }

    /// Returns the point at that distance from the start, and the line's direction there, in radians.
    fn at(&self, along: f64) -> (f64, f64, f64) {
        let last = self.line.len().saturating_sub(2);
        let i = self.far.partition_point(|far| *far <= along).saturating_sub(1).min(last);
        let (a, b) = (self.line[i], self.line[i + 1]);
        let angle = (b.1 - a.1).atan2(b.0 - a.0);
        let on = along - self.far[i];
        (a.0 + angle.cos() * on, a.1 + angle.sin() * on, angle)
    }

    /// Whether the line bends too much between the two distances for letters to stand on it.
    fn bends(&self, start: f64, end: f64) -> bool {
        let inside = |i: &usize| self.far[*i] > start && self.far[*i] < end;
        let angle = |i: usize| {
            let (a, b) = (self.line[i], self.line[i + 1]);
            (b.1 - a.1).atan2(b.0 - a.0)
        };
        let turn = |a: f64, b: f64| ((b - a + PI).rem_euclid(2.0 * PI) - PI).abs();
        let mut all = 0.0;
        (1..self.line.len().saturating_sub(1)).filter(inside).any(|i| {
            let its = turn(angle(i - 1), angle(i));
            all += its;
            its > BEND || all > 3.0 * BEND
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    /// Cairo's coordinates end at about 8 million, and the world is wider than that from zoom 15 on.
    #[test]
    fn names_are_drawn_as_close_as_it_gets() {
        let (pane, at) = (Pane { width: 800.0, height: 600.0, scale: 2.0 }, (-40.0, 175.0));
        let theme = Theme::named(|_| None);
        for zoom in [12.0, 16.0, 19.0] {
            let look = Look { at, zoom };
            let (world, (x, y)) = (chart::world(zoom, pane.scale), chart::flat(at));
            let basis =
                Basis { zoom, scale: pane.scale, theme, data: Vec::new(), near: Near::of(&look, &pane) };
            let name = |text: &str, kind, at| Name { text: text.into(), kind, order: 0, from: 0.0, at };
            let street = vec![(x - 400.0 / world, y - 90.0 / world), (x + 400.0 / world, y - 80.0 / world)];
            let mut placing = Placing::new(&basis, world, Vec::new(), Sizes::new()).unwrap();
            placing.add(&name("Long Street", Kind::Road, street)).unwrap();
            placing.add(&name("A sight", Kind::Sight, vec![(x, y)])).unwrap();
            let [street, sight] = &placing.placed[..] else { panic!("{} of them", placing.placed.len()) };
            for one in [street, sight] {
                let (wide, high) = (f64::from(one.picture.width()), f64::from(one.picture.height()));
                assert!(
                    (20.0..400.0).contains(&wide) && (10.0..100.0).contains(&high),
                    "{zoom}: {wide} x {high}"
                );
                assert!((one.corner.0 + wide / 2.0).abs() < 4.0, "{zoom}: {:?}", one.corner);
            }
        }
    }
}
