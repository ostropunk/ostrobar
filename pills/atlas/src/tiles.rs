//! The map's tiles: other drawings of OpenStreetMap's data, each from its makers' free server, kept on disk for a while.

use cairo::{Context, Format, ImageSurface};
use ostrobar_pill::{Waker, Work, now, web};
use std::{
    collections::{HashMap, HashSet},
    env, fs, io,
    path::{Path, PathBuf},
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
/// In memory: a quarter of a megabyte each.
const KEPT: usize = 240;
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

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Tile {
    pub layer: &'static str,
    pub z: u8,
    pub x: u32,
    pub y: u32,
    /// Made dark.
    pub dark: bool,
}

impl Tile {
    fn path(&self) -> String {
        format!("{}/{}/{}.png", self.z, self.x, self.y)
    }
}

/// What came of some: their pixels, or none.
type Came = (bool, Vec<(Tile, Option<Vec<u8>>)>);

#[derive(Default)]
pub struct Tiles {
    here: HashMap<Tile, (ImageSurface, u64)>,
    used: u64,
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

    /// Those that are missing, the most wanted first. `osm`: where the standard layer is.
    pub fn want(&mut self, missing: &[Tile], osm: &str) {
        let Some(work) = &self.work else { return };
        let now = now();
        self.failed.retain(|_, until| *until > now);
        let open = missing.iter().filter(|t| !self.coming.contains(t) && !self.failed.contains_key(t));
        let (kept, away): (Vec<_>, Vec<_>) = open.cloned().partition(|tile| is_fresh(&file(tile, osm)));
        if !kept.is_empty() {
            self.coming.extend(kept.iter().cloned());
            let osm = osm.to_owned();
            work.start(move || (false, kept.into_iter().map(|t| read(t, &osm)).collect()));
        }
        for some in away.chunks(BATCH) {
            if self.busy >= CONNECTIONS {
                break;
            }
            self.busy += 1;
            self.coming.extend(some.iter().cloned());
            let (some, osm) = (some.to_vec(), osm.to_owned());
            work.start(move || {
                fetch(&some, &osm);
                (true, some.into_iter().map(|t| read(t, &osm)).collect())
            });
        }
    }

    /// True: there are more of them now, or others can be asked for.
    pub fn take(&mut self) -> bool {
        let mut any = false;
        while let Some((fetched, all)) = self.work.as_ref().and_then(Work::take) {
            any = true;
            self.busy -= usize::from(fetched);
            for (tile, pixels) in all {
                self.coming.remove(&tile);
                let picture = pixels.and_then(|pixels| {
                    ImageSurface::create_for_data(pixels, Format::ARgb32, TILE, TILE, TILE * 4).ok()
                });
                match picture {
                    Some(picture) => _ = self.here.insert(tile, (picture, self.used)),
                    None => _ = self.failed.insert(tile, now() + PAUSE),
                }
            }
        }
        if self.here.len() > KEPT {
            let mut all: Vec<_> = self.here.values().map(|(_, used)| *used).collect();
            all.sort_unstable();
            let oldest = all[all.len() - KEPT];
            self.here.retain(|_, (_, used)| *used >= oldest);
        }
        any
    }

    /// No map is seen.
    pub fn clear(&mut self) {
        self.here.clear();
    }
}

fn folder() -> Option<PathBuf> {
    let set = env::var_os("XDG_CACHE_HOME").map(PathBuf::from).filter(|path| path.is_absolute());
    set.or_else(|| env::home_dir().map(|home| home.join(".cache")))
        .map(|cache| cache.join("ostrobar-rs/atlas"))
}

/// Another server's tiles aren't mistaken for these.
fn file(tile: &Tile, osm: &str) -> PathBuf {
    let its = LAYERS.iter().find(|layer| layer.id == tile.layer).map_or("", |layer| layer.address);
    let name = if tile.layer == "osm" && osm != its {
        osm.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect()
    } else {
        tile.layer.to_owned()
    };
    folder().unwrap_or_default().join(name).join(tile.path())
}

fn is_fresh(file: &Path) -> bool {
    let age = fs::metadata(file).and_then(|about| about.modified()).map(|at| at.elapsed());
    age.is_ok_and(|age| age.is_ok_and(|age| age < FRESH))
}

/// Into their files. One that can't be had leaves the old one there.
fn fetch(all: &[Tile], osm: &str) {
    let files: Vec<_> = all.iter().map(|tile| file(tile, osm)).collect();
    let asked = all.iter().zip(&files).filter_map(|(tile, file)| {
        fs::create_dir_all(file.parent()?).ok()?;
        let layer = LAYERS.iter().find(|layer| layer.id == tile.layer)?;
        let from = if layer.id == "osm" { osm } else { layer.address };
        Some((format!("{}/{}", from.trim_end_matches('/'), tile.path()), file.with_extension("part")))
    });
    let asked: Vec<_> = asked.collect();
    if let Err(e) = web::save_all(&asked, &web::agent("atlas")) {
        eprintln!("some of the map can't be had: {e}");
    }
    for file in &files {
        // (nothing came for it: that's told already)
        let _ = fs::rename(file.with_extension("part"), file);
    }
}

fn read(tile: Tile, osm: &str) -> (Tile, Option<Vec<u8>>) {
    let pixels = fs::File::open(file(&tile, osm)).ok().and_then(|mut file| pixels(&mut file, tile.dark));
    (tile, pixels)
}

fn pixels(png: &mut impl io::Read, dark: bool) -> Option<Vec<u8>> {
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
        let tile = Tile { layer: "osm", z: 1, x: 0, y: 1, dark: true };
        assert!(file(&tile, LAYERS[0].address).ends_with("osm/1/0/1.png"));
        assert!(file(&tile, "https://x.org/t/").ends_with("https___x_org_t_/1/0/1.png"));
    }
}
