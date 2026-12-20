//! The map's tiles: other drawings of OpenStreetMap's data, each from its makers' free server, kept on disk for a while. Those in the
//! theme's colours are drawn here, from OpenFreeMap's data.

use crate::{
    mvt::{self, Sheet},
    names::{self, Name},
    themed::{self, Data, Part, Theme},
};
use cairo::{Context, Format, ImageSurface};
use ostrobar_pill::{Waker, Work, file as kept, now, web};
use serde_json::Value as Json;
use std::{
    collections::{HashMap, HashSet},
    env, fs, io,
    path::{Path, PathBuf},
    sync::Arc,
    thread,
    time::{Duration, SystemTime},
};

/// A tile's side, in pixels.
pub const TILE: i32 = 256;
/// Closer than a layer's last tiles, those are enlarged.
pub const NEAREST: u8 = 19;
/// Older ones are fetched again when they're seen.
const FRESH: Duration = Duration::from_secs(7 * 24 * 3600);
/// So many at a time from a server, over so many connections (OpenStreetMap's rules: two at most).
const BATCH: usize = 4;
const CONNECTIONS: usize = 2;
/// One that couldn't be had isn't asked for again until then, in milliseconds.
const PAUSE: i64 = 60_000;
/// In memory, in pixels of four bytes: 240 of the usual size.
const KEPT: i64 = 240 * (TILE * TILE) as i64;
/// So many data files stay read: a closer look draws more from the same.
const READ: usize = 8;
/// Drawing is shared by so many threads at most.
const HANDS: usize = 4;
/// On disk, for each layer, in bytes.
const ON_DISK: u64 = 50 * 1024 * 1024;

pub struct Layer {
    pub id: &'static str,
    /// Its name's key, and its icon.
    pub name: &'static str,
    pub icon: &'static str,
    address: &'static str,
    /// Its server has none closer.
    pub max: u8,
    pub credits: &'static [Credit],
}

/// Who made something, and their page.
pub type Credit = (&'static str, &'static str);

pub const OSM: Credit = ("© OpenStreetMap contributors", "https://www.openstreetmap.org/copyright");

/// The standard layer's, in the theme's colours.
pub const THEMED: [Credit; 3] =
    [OSM, ("OpenFreeMap", "https://openfreemap.org"), ("© OpenMapTiles", "https://www.openmaptiles.org")];
/// The folder of its data, and where that's fetched from: the address changes as the data is made anew.
const DATA: &str = "themed";
const WHERE: &str = "https://tiles.openfreemap.org/planet";
const SERVER: &str = "https://tiles.openfreemap.org/";
const WHERE_FRESH: Duration = Duration::from_secs(24 * 3600);

pub const LAYERS: [Layer; 5] = [
    Layer {
        id: "osm",
        name: "standard",
        icon: "map",
        address: "https://tile.openstreetmap.org/",
        max: 19,
        credits: &[OSM],
    },
    Layer {
        id: "topo",
        name: "terrain",
        icon: "terrain",
        address: "https://tile.opentopomap.org/",
        max: 17,
        credits: &[OSM, ("OpenTopoMap (CC BY-SA)", "https://opentopomap.org/about")],
    },
    Layer {
        id: "cycle",
        name: "cycling",
        icon: "bike",
        address: "https://a.tile-cyclosm.openstreetmap.fr/cyclosm/",
        max: 19,
        credits: &[
            OSM,
            ("CyclOSM", "https://www.cyclosm.org"),
            ("OSM France", "https://www.openstreetmap.fr"),
        ],
    },
    Layer {
        id: "transit",
        name: "public_transport",
        icon: "bus",
        address: "https://tile.memomaps.de/tilegen/",
        max: 18,
        credits: &[OSM, ("ÖPNVKarte, memomaps.de (CC BY-SA)", "https://memomaps.de")],
    },
    Layer {
        id: "hot",
        name: "humanitarian",
        icon: "people",
        address: "https://a.tile.openstreetmap.fr/hot/",
        max: 19,
        credits: &[
            OSM,
            ("Humanitarian OSM Team", "https://www.hotosm.org"),
            ("OSM France", "https://www.openstreetmap.fr"),
        ],
    },
];

/// Its colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Paint {
    AsItIs,
    /// Made dark.
    Dark,
    /// Drawn here in the theme's, so many pixels to a side.
    Themed(Theme, i32),
}

impl Paint {
    /// So many pixels to a tile's side.
    pub fn side(self) -> i32 {
        match self {
            Self::Themed(_, side) => side,
            _ => TILE,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Tile {
    pub layer: &'static str,
    pub z: u8,
    pub x: u32,
    pub y: u32,
    pub paint: Paint,
}

impl Tile {
    /// What's fetched for it: several themed ones are drawn from the same.
    fn data(&self) -> Data {
        self.named_by().unwrap_or((self.z, self.x, self.y))
    }

    /// The data its names are in, if it's drawn here.
    pub fn named_by(&self) -> Option<Data> {
        self.is_themed().then(|| Part::of(self.z, self.x, self.y).0)
    }

    fn is_themed(&self) -> bool {
        matches!(self.paint, Paint::Themed(..))
    }

    fn path(&self) -> String {
        let (z, x, y) = self.data();
        let kind = if self.is_themed() { "pbf" } else { "png" };
        format!("{z}/{x}/{y}.{kind}")
    }
}

/// Those that one file is for.
type Group = Vec<Tile>;

/// A tile with its pixels, or none.
type Drawn = (Tile, Option<Vec<u8>>);

/// What came of some.
#[derive(Default)]
struct Came {
    fetched: bool,
    tiles: Vec<Drawn>,
    data: Vec<(Data, Arc<Vec<Sheet>>, Vec<Name>)>,
}

/// What the user has set, and speaks.
#[derive(Debug, Clone, Copy)]
pub struct Wish<'a> {
    /// Where the standard layer is.
    pub osm: &'a str,
    pub language: &'a str,
}

#[derive(Default)]
pub struct Tiles {
    here: HashMap<Tile, (ImageSurface, u64)>,
    names: HashMap<Data, Vec<Name>>,
    /// The data files read last, the newest at the end.
    read: Vec<(Data, Arc<Vec<Sheet>>)>,
    used: u64,
    /// `used` at the last two drawings: what they showed isn't let go.
    drawn: (u64, u64),
    /// On their way, and those that couldn't be had, until when.
    coming: HashSet<Tile>,
    failed: HashMap<Tile, i64>,
    work: Option<Work<Came>>,
    busy: usize,
}

impl Tiles {
    pub fn new(waker: Waker) -> Self {
        Self { work: Some(Work::new(waker)), ..Self::default() }
    }

    pub fn get(&mut self, tile: &Tile) -> Option<ImageSurface> {
        self.used += 1;
        let (picture, used) = self.here.get_mut(tile)?;
        *used = self.used;
        Some(picture.clone())
    }

    /// The names in these data tiles, as far as they're here.
    pub fn names<'a>(&'a self, all: &'a [Data]) -> impl Iterator<Item = &'a Name> {
        all.iter().filter_map(|data| self.names.get(data)).flatten()
    }

    pub fn has_names(&self, data: &Data) -> bool {
        self.names.contains_key(data)
    }

    /// Some are on their way.
    pub fn is_busy(&self) -> bool {
        !self.coming.is_empty()
    }

    /// Those that a drawing missed, the most wanted first.
    pub fn want(&mut self, missing: &[Tile], wish: Wish) {
        let Some(work) = &self.work else { return };
        let now = now();
        self.drawn = (self.drawn.1, self.used);
        self.failed.retain(|_, until| *until > now);
        let open = missing.iter().filter(|t| !self.coming.contains(t) && !self.failed.contains_key(t));
        // (what its file is on its way for already is drawn when that's here)
        let is_coming =
            |tile: &&Tile| self.coming.iter().any(|t| t.layer == tile.layer && t.data() == tile.data());
        let mut groups: Vec<Group> = Vec::new();
        for tile in open
            .filter(|tile| !tile.is_themed() || find(&self.read, &tile.data()).is_some() || !is_coming(tile))
        {
            match groups.iter_mut().find(|group| group[0].data() == tile.data()) {
                Some(group) => group.push(tile.clone()),
                None => groups.push(vec![tile.clone()]),
            }
        }
        groups.retain(|group| {
            let Some(sheets) = group[0].named_by().and_then(|data| find(&self.read, &data)) else {
                return true;
            };
            self.coming.extend(group.iter().cloned());
            let (group, sheets) = (group.clone(), sheets.clone());
            work.start(move || Came { tiles: draw(group, &sheets), ..Came::default() });
            false
        });
        let (osm, language) = (wish.osm.to_owned(), wish.language.to_owned());
        let (kept, away): (Vec<_>, Vec<_>) =
            groups.into_iter().partition(|group| is_fresh(&file(&group[0], &osm)));
        // (drawing takes longer than reading: those that are drawn here are so side by side)
        let is_drawn = kept.first().is_some_and(|group| group[0].is_themed());
        for some in kept.chunks(if is_drawn { 1 } else { kept.len().max(1) }) {
            self.coming.extend(some.iter().flatten().cloned());
            let (some, osm, language) = (some.to_vec(), osm.clone(), language.clone());
            work.start(move || read(some, &osm, &language));
        }
        for some in away.chunks(BATCH) {
            if self.busy >= CONNECTIONS {
                break;
            }
            self.busy += 1;
            self.coming.extend(some.iter().flatten().cloned());
            let (some, osm, language) = (some.to_vec(), osm.clone(), language.clone());
            work.start(move || {
                fetch(&some, &osm);
                Came { fetched: true, ..read(some, &osm, &language) }
            });
        }
    }

    /// True: there are more of them now, or others can be asked for.
    pub fn take(&mut self) -> bool {
        let mut any = false;
        while let Some(came) = self.work.as_ref().and_then(Work::take) {
            any = true;
            self.busy -= usize::from(came.fetched);
            for (data, sheets, names) in came.data {
                self.names.insert(data, names);
                self.read.retain(|(its, _)| *its != data);
                self.read.push((data, sheets));
            }
            self.read.drain(..self.read.len().saturating_sub(READ));
            for (tile, pixels) in came.tiles {
                self.coming.remove(&tile);
                let side = tile.paint.side();
                let picture = pixels.and_then(|pixels| {
                    ImageSurface::create_for_data(pixels, Format::ARgb32, side, side, side * 4).ok()
                });
                match picture {
                    Some(picture) => _ = self.here.insert(tile, (picture, self.used)),
                    None => _ = self.failed.insert(tile, now() + PAUSE),
                }
            }
        }
        self.let_go();
        any
    }

    /// The oldest, when there are too many; what's on the maps stays.
    fn let_go(&mut self) {
        let size = |tile: &Tile| i64::from(tile.paint.side()).pow(2);
        let mut over = self.here.keys().map(size).sum::<i64>() - KEPT;
        if over <= 0 {
            return;
        }
        let old = self.here.iter().filter(|(_, (_, used))| *used <= self.drawn.0);
        let mut old: Vec<_> = old.map(|(tile, (_, used))| (*used, tile.clone())).collect();
        old.sort_unstable_by_key(|(used, _)| *used);
        for (_, tile) in old {
            if over <= 0 {
                break;
            }
            over -= size(&tile);
            self.here.remove(&tile);
        }
        let named: HashSet<_> = self.here.keys().filter_map(Tile::named_by).collect();
        self.names.retain(|data, _| named.contains(data));
    }

    /// No map is seen.
    pub fn clear(&mut self) {
        self.here.clear();
        self.names.clear();
        self.read.clear();
    }
}

fn find<'a>(read: &'a [(Data, Arc<Vec<Sheet>>)], data: &Data) -> Option<&'a Arc<Vec<Sheet>>> {
    read.iter().find(|(its, _)| its == data).map(|(_, sheets)| sheets)
}

fn folder() -> Option<PathBuf> {
    let set = env::var_os("XDG_CACHE_HOME").map(PathBuf::from).filter(|path| path.is_absolute());
    set.or_else(|| env::home_dir().map(|home| home.join(".cache")))
        .map(|cache| cache.join("ostrobar-rs/atlas"))
}

/// Another server's tiles aren't mistaken for these.
fn file(tile: &Tile, osm: &str) -> PathBuf {
    let its = LAYERS.iter().find(|layer| layer.id == tile.layer).map_or("", |layer| layer.address);
    let name = if tile.is_themed() {
        DATA.into()
    } else if tile.layer == "osm" && osm != its {
        osm.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect()
    } else {
        tile.layer.to_owned()
    };
    folder().unwrap_or_default().join(name).join(tile.path())
}

fn is_fresh(file: &Path) -> bool {
    is_younger(file, FRESH)
}

fn is_younger(file: &Path, than: Duration) -> bool {
    let age = fs::metadata(file).and_then(|about| about.modified()).map(|at| at.elapsed());
    age.is_ok_and(|age| age.is_ok_and(|age| age < than))
}

/// Into their files. One that can't be had leaves the old one there.
fn fetch(all: &[Group], osm: &str) {
    let themed = all.iter().any(|group| group[0].is_themed());
    let data = if themed { data_address() } else { None };
    let files: Vec<_> = all.iter().map(|group| file(&group[0], osm)).collect();
    let asked = all.iter().zip(&files).filter_map(|(group, file)| {
        let tile = &group[0];
        fs::create_dir_all(file.parent()?).ok()?;
        let address = if let Some((z, x, y)) = tile.named_by() {
            let its = data.as_ref()?.replace("{z}", &z.to_string());
            its.replace("{x}", &x.to_string()).replace("{y}", &y.to_string())
        } else {
            let layer = LAYERS.iter().find(|layer| layer.id == tile.layer)?;
            let from = if layer.id == "osm" { osm } else { layer.address };
            format!("{}/{}", from.trim_end_matches('/'), tile.path())
        };
        Some((address, file.with_extension("part")))
    });
    let asked: Vec<_> = asked.collect();
    if let Err(e) = web::save_all(&asked, &web::agent("atlas")) {
        eprintln!("some of the map can't be had: {e}");
    }
    let came = files.iter().filter(|file| fs::rename(file.with_extension("part"), file).is_ok()).count();
    if themed && came == 0 {
        // (the data may have moved: where it is is asked again)
        let _ = fs::remove_file(where_file());
    }
}

fn where_file() -> PathBuf {
    folder().unwrap_or_default().join(DATA).join("where.json")
}

/// Where the data is now, with "{z}", "{x}" and "{y}" in it.
fn data_address() -> Option<String> {
    let file = where_file();
    // (nobody else is told where the user looks)
    let address = |its: &Json| {
        its["tiles"][0].as_str().filter(|address| address.starts_with(SERVER)).map(str::to_owned)
    };
    let before = address(&kept::read(&file));
    if before.is_some() && is_younger(&file, WHERE_FRESH) {
        return before;
    }
    match web::get(WHERE, &web::agent("atlas")) {
        Ok(text) => {
            let its: Json = serde_json::from_str(&text).unwrap_or_default();
            let new = address(&its);
            if new.is_some() {
                kept::keep(&file, &its);
            }
            new.or(before)
        }
        Err(e) => {
            eprintln!("where the map's data is can't be had: {e}");
            before
        }
    }
}

fn read(all: Vec<Group>, osm: &str, language: &str) -> Came {
    let mut came = Came::default();
    for group in all {
        let file = file(&group[0], osm);
        if let Some(data) = group[0].named_by() {
            let Some(sheets) = sheets(&file, language) else {
                came.tiles.extend(group.into_iter().map(|tile| (tile, None)));
                continue;
            };
            came.tiles.extend(draw(group, &sheets));
            let names = names::gather(&sheets, &data, language);
            came.data.push((data, Arc::new(sheets), names));
        } else {
            came.tiles.extend(group.into_iter().map(|tile| {
                let pixels = fs::File::open(&file).ok();
                let pixels = pixels.and_then(|mut png| pixels_of(&mut png, tile.paint == Paint::Dark));
                (tile, pixels)
            }));
        }
    }
    came
}

fn sheets(file: &Path, language: &str) -> Option<Vec<Sheet>> {
    let bytes = fs::read(file).ok()?;
    let sheets = mvt::read(&bytes, |key| themed::READ.contains(&key) || names::is_read(key, language));
    if sheets.is_none() {
        // (it isn't used for a week: it's fetched anew)
        let _ = fs::remove_file(file);
    }
    sheets
}

/// Those of one data file, side by side.
fn draw(group: Group, sheets: &[Sheet]) -> Vec<Drawn> {
    let one = |tile: Tile| {
        let Paint::Themed(theme, side) = &tile.paint else { return (tile, None) };
        let (_, part) = Part::of(tile.z, tile.x, tile.y);
        let pixels = themed::draw(sheets, &part, theme, *side).ok();
        (tile, pixels)
    };
    let hands = thread::available_parallelism().map_or(1, usize::from).min(HANDS);
    let shares = group.chunks(group.len().div_ceil(hands).max(1)).map(<[Tile]>::to_vec);
    thread::scope(|scope| {
        let all: Vec<_> =
            shares.map(|share| scope.spawn(|| share.into_iter().map(one).collect::<Vec<_>>())).collect();
        all.into_iter().filter_map(|its| its.join().ok()).flatten().collect()
    })
}

fn pixels_of(png: &mut impl io::Read, dark: bool) -> Option<Vec<u8>> {
    let picture = ImageSurface::create_from_png(png).ok()?;
    if picture.width() <= 0 || picture.height() <= 0 {
        return None;
    }
    let mut whole = ImageSurface::create(Format::ARgb32, TILE, TILE).ok()?;
    {
        let to = Context::new(&whole).ok()?;
        // (some servers have them twice as large)
        to.scale(f64::from(TILE) / f64::from(picture.width()), f64::from(TILE) / f64::from(picture.height()));
        to.set_source_surface(&picture, 0.0, 0.0).ok()?;
        to.paint().ok()?;
    }
    whole.flush();
    let mut pixels = whole.data().ok()?.to_vec();
    if dark {
        pixels.as_chunks_mut().0.iter_mut().for_each(darken);
    }
    Some(pixels)
}

/// Light becomes dark and dark light, each colour with its own hue.
fn darken(pixel: &mut [u8; 4]) {
    const DIM: f32 = 0.92;
    let [b, g, r] = [0, 1, 2].map(|i| 255.0 - f32::from(pixel[i]));
    let turned = [
        0.426 * r + 1.430 * g - 0.856 * b,
        0.426 * r + 0.430 * g + 0.144 * b,
        -0.574 * r + 1.430 * g + 0.144 * b,
    ];
    for (to, value) in pixel.iter_mut().zip(turned) {
        *to = (value.clamp(0.0, 255.0) * DIM) as u8;
    }
}

/// The oldest go when a layer has more than it may. It takes a while.
pub fn tidy() {
    let layers = folder().and_then(|folder| fs::read_dir(folder).ok()).into_iter().flatten().flatten();
    for layer in layers {
        let mut all = Vec::new();
        gather(&layer.path(), &mut all);
        all.sort_by_key(|(at, ..)| std::cmp::Reverse(*at));
        let mut size = 0;
        for (_, long, file) in all {
            size += long;
            if size > ON_DISK {
                // (it's tried again the next time)
                let _ = fs::remove_file(file);
            }
        }
    }
}

fn gather(folder: &Path, all: &mut Vec<(SystemTime, u64, PathBuf)>) {
    for one in fs::read_dir(folder).into_iter().flatten().flatten() {
        match one.metadata() {
            Ok(about) if about.is_dir() => gather(&one.path(), all),
            Ok(about) => {
                all.push((about.modified().unwrap_or(SystemTime::UNIX_EPOCH), about.len(), one.path()))
            }
            Err(_) => {}
        }
    }
}

/// Where the user has looked is forgotten.
pub fn forget() {
    let gone = folder().map_or(Ok(()), fs::remove_dir_all);
    if let Err(e) = gone.or_else(|e| if e.kind() == io::ErrorKind::NotFound { Ok(()) } else { Err(e) }) {
        eprintln!("the kept map isn't removed: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_keeps_the_hue() {
        let mut white = [255, 255, 255, 255];
        darken(&mut white);
        assert_eq!(white, [0, 0, 0, 255]);
        // (blue, green, red: water stays blue)
        let mut water = [223, 211, 170, 255];
        darken(&mut water);
        assert!(water[0] > water[2], "{water:?}");
    }

    #[test]
    fn another_server_has_its_own_folder() {
        let tile = Tile { layer: "osm", z: 1, x: 0, y: 1, paint: Paint::Dark };
        assert!(file(&tile, LAYERS[0].address).ends_with("osm/1/0/1.png"));
        assert!(file(&tile, "https://x.org/t/").ends_with("https___x_org_t_/1/0/1.png"));
    }
}
