//! The map's tiles. Most layers are pictures made from OpenStreetMap's data, which come from their makers'
//! free servers. The standard layer can also be drawn here in the theme's colours, from OpenFreeMap's data.
//! What is fetched is kept on disk for a while.

use crate::{
    mvt::{self, DataLayer},
    names::{self, MapName},
    themed::{self, DataTile, Theme, TilePart},
};
use cairo::{Context, Format, ImageSurface};
use ostrobar_pill::{Waker, Work, file, now, web};
use serde_json::Value as Json;
use std::{
    collections::{HashMap, HashSet},
    env, fs, io,
    path::{Path, PathBuf},
    sync::Arc,
    thread,
    time::{Duration, SystemTime},
};

/// The side of a tile, in pixels.
pub const TILE_SIDE: i32 = 256;
/// The closest zoom for all layers. If a layer has no tiles that close, its closest ones are enlarged.
pub const MAX_ZOOM: u8 = 19;
/// How long a file on disk is used. An older one is fetched again when it is needed.
const MAX_FILE_AGE: Duration = Duration::from_secs(7 * 24 * 3600);
/// How many files are fetched in one go from a server.
const FILES_PER_FETCH: usize = 4;
/// How many connections are used at once. OpenStreetMap's rules allow two at most.
const MAX_CONNECTIONS: usize = 2;
/// How long to wait before a tile that couldn't be fetched is asked for again, in milliseconds.
const RETRY_DELAY_MS: i64 = 60_000;
/// The most pixels that are kept in memory, which is 240 tiles of the usual size. A pixel is four bytes.
const MAX_CACHED_PIXELS: i64 = 240 * (TILE_SIDE * TILE_SIDE) as i64;
/// How many data files stay in memory after they have been read. When the user zooms in, more tiles are drawn
/// from the same files.
const MAX_CACHED_DATA_FILES: usize = 8;
/// The most threads that share the drawing.
const MAX_DRAWING_THREADS: usize = 4;
/// The most that each layer may take up on disk, in bytes.
const MAX_LAYER_BYTES: u64 = 50 * 1024 * 1024;

pub struct Layer {
    pub id: &'static str,
    /// The key of its translated name.
    pub name_key: &'static str,
    pub icon: &'static str,
    address: &'static str,
    /// The closest zoom that its server has.
    pub max_tile_zoom: u8,
    pub credits: &'static [Credit],
}

/// The name of who made something, and the address of their page.
pub type Credit = (&'static str, &'static str);

pub const OSM_CREDIT: Credit = ("© OpenStreetMap contributors", "https://www.openstreetmap.org/copyright");

/// The credits for the standard layer when it is drawn here in the theme's colours.
pub const THEMED_CREDITS: [Credit; 3] = [
    OSM_CREDIT,
    ("OpenFreeMap", "https://openfreemap.org"),
    ("© OpenMapTiles", "https://www.openmaptiles.org"),
];
/// The folder for the data that is drawn here in the theme's colours.
const DATA_FOLDER: &str = "themed";
/// Says where the data is now. The address changes each time the data is made anew.
const DATA_INFO_ADDRESS: &str = "https://tiles.openfreemap.org/planet";
/// The data's address must begin with this.
const DATA_SERVER: &str = "https://tiles.openfreemap.org/";
/// How long the data's address is used before it is asked for again.
const MAX_DATA_INFO_AGE: Duration = Duration::from_secs(24 * 3600);

pub const LAYERS: [Layer; 5] = [
    Layer {
        id: "osm",
        name_key: "standard",
        icon: "map",
        address: "https://tile.openstreetmap.org/",
        max_tile_zoom: 19,
        credits: &[OSM_CREDIT],
    },
    Layer {
        id: "topo",
        name_key: "terrain",
        icon: "terrain",
        address: "https://tile.opentopomap.org/",
        max_tile_zoom: 17,
        credits: &[OSM_CREDIT, ("OpenTopoMap (CC BY-SA)", "https://opentopomap.org/about")],
    },
    Layer {
        id: "cycle",
        name_key: "cycling",
        icon: "bike",
        address: "https://a.tile-cyclosm.openstreetmap.fr/cyclosm/",
        max_tile_zoom: 19,
        credits: &[
            OSM_CREDIT,
            ("CyclOSM", "https://www.cyclosm.org"),
            ("OSM France", "https://www.openstreetmap.fr"),
        ],
    },
    Layer {
        id: "transit",
        name_key: "public_transport",
        icon: "bus",
        address: "https://tile.memomaps.de/tilegen/",
        max_tile_zoom: 18,
        credits: &[OSM_CREDIT, ("ÖPNVKarte, memomaps.de (CC BY-SA)", "https://memomaps.de")],
    },
    Layer {
        id: "hot",
        name_key: "humanitarian",
        icon: "people",
        address: "https://a.tile.openstreetmap.fr/hot/",
        max_tile_zoom: 19,
        credits: &[
            OSM_CREDIT,
            ("Humanitarian OSM Team", "https://www.hotosm.org"),
            ("OSM France", "https://www.openstreetmap.fr"),
        ],
    },
];

/// The colours that a tile is shown in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TileStyle {
    Original,
    /// The picture from the server, made dark.
    Dark,
    /// Drawn here in the theme's colours. The number is the tile's side in pixels.
    Themed(Theme, i32),
}

impl TileStyle {
    /// Returns the side of the tile's picture, in pixels.
    pub fn side(self) -> i32 {
        match self {
            Self::Themed(_, side) => side,
            _ => TILE_SIDE,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Tile {
    pub layer: &'static str,
    pub z: u8,
    pub x: u32,
    pub y: u32,
    pub style: TileStyle,
}

impl Tile {
    /// Returns which file is fetched for the tile. Several themed tiles can be drawn from the same file.
    fn file_tile(&self) -> DataTile {
        self.data_tile().unwrap_or((self.z, self.x, self.y))
    }

    /// Returns the data tile that has the names for this tile. Returns None if the tile isn't drawn here,
    /// because its names are then in the picture.
    pub fn data_tile(&self) -> Option<DataTile> {
        self.is_themed().then(|| TilePart::for_tile(self.z, self.x, self.y).0)
    }

    fn is_themed(&self) -> bool {
        matches!(self.style, TileStyle::Themed(..))
    }

    fn path(&self) -> String {
        let (z, x, y) = self.file_tile();
        let kind = if self.is_themed() { "pbf" } else { "png" };
        format!("{z}/{x}/{y}.{kind}")
    }
}

/// Tiles that are made from the same file.
type TileGroup = Vec<Tile>;

/// A tile and its pixels. The pixels are None if it couldn't be read or drawn.
type DrawnTile = (Tile, Option<Vec<u8>>);

/// What a thread has fetched, read or drawn.
#[derive(Default)]
struct WorkResult {
    /// The value of `clear_count` when the thread started.
    clear_count: u64,
    /// It was fetched from a server, so a connection is free again.
    is_fetched: bool,
    tiles: Vec<DrawnTile>,
    data_files: Vec<(DataTile, Arc<Vec<DataLayer>>, Vec<MapName>)>,
}

/// The settings and the language that the tiles depend on.
#[derive(Debug, Clone, Copy)]
pub struct TileSettings<'a> {
    /// The address of the server for the standard layer.
    pub osm_server: &'a str,
    pub language: &'a str,
}

#[derive(Default)]
pub struct Tiles {
    cached: HashMap<Tile, (ImageSurface, u64)>,
    names: HashMap<DataTile, Vec<MapName>>,
    /// The data files that were read last, with the newest at the end.
    data_files: Vec<(DataTile, Arc<Vec<DataLayer>>)>,
    /// Goes up each time a tile is used. Each tile in `cached` has the number of its last use.
    use_count: u64,
    /// The value of `use_count` after each of the last two drawings. Tiles that have been used since the first of
    /// them are on the map, so they aren't removed.
    last_drawings: (u64, u64),
    /// The tiles that are being fetched or drawn.
    pending: HashSet<Tile>,
    /// How many times the tiles have been cleared. What was on its way then may have the old language, so it isn't used.
    clear_count: u64,
    /// The tiles that couldn't be had, and when they may be asked for again.
    retry_at: HashMap<Tile, i64>,
    work: Option<Work<WorkResult>>,
    /// How many connections are in use.
    open_connections: usize,
}

impl Tiles {
    pub fn new(waker: Waker) -> Self {
        Self { work: Some(Work::new(waker)), ..Self::default() }
    }

    pub fn get(&mut self, tile: &Tile) -> Option<ImageSurface> {
        self.use_count += 1;
        let (picture, last_use) = self.cached.get_mut(tile)?;
        *last_use = self.use_count;
        Some(picture.clone())
    }

    /// Returns the names in these data tiles, for those that have been read.
    pub fn names_in<'a>(&'a self, data_tiles: &'a [DataTile]) -> impl Iterator<Item = &'a MapName> {
        data_tiles.iter().filter_map(|data| self.names.get(data)).flatten()
    }

    pub fn has_names(&self, data: &DataTile) -> bool {
        self.names.contains_key(data)
    }

    /// Whether some tiles are still being fetched or drawn.
    pub fn is_busy(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Fetches, reads or draws the tiles that were missing in a drawing. The most wanted come first in
    /// `missing_tiles`.
    pub fn request(&mut self, missing_tiles: &[Tile], settings: TileSettings) {
        let Some(work) = &self.work else { return };
        let clear_count = self.clear_count;
        self.last_drawings = (self.last_drawings.1, self.use_count);
        let to_request = missing_tiles
            .iter()
            .filter(|tile| !self.pending.contains(tile) && !self.retry_at.contains_key(tile));
        // If a tile's file is already on its way, the tile is drawn after the file has arrived.
        let is_file_pending = |tile: &&Tile| {
            self.pending.iter().any(|pending_tile| {
                pending_tile.layer == tile.layer && pending_tile.file_tile() == tile.file_tile()
            })
        };
        let mut groups: Vec<TileGroup> = Vec::new();
        for tile in to_request.filter(|tile| {
            !tile.is_themed()
                || find_layers(&self.data_files, &tile.file_tile()).is_some()
                || !is_file_pending(tile)
        }) {
            match groups.iter_mut().find(|group| group[0].file_tile() == tile.file_tile()) {
                Some(group) => group.push(tile.clone()),
                None => groups.push(vec![tile.clone()]),
            }
        }
        groups.retain(|group| {
            let Some(layers) = group[0].data_tile().and_then(|data| find_layers(&self.data_files, &data))
            else {
                return true;
            };
            self.pending.extend(group.iter().cloned());
            let (group, layers) = (group.clone(), layers.clone());
            work.start(move || WorkResult {
                clear_count,
                tiles: draw_group(group, &layers),
                ..WorkResult::default()
            });
            false
        });
        let (osm_server, language) = (settings.osm_server.to_owned(), settings.language.to_owned());
        let (on_disk, to_fetch): (Vec<_>, Vec<_>) =
            groups.into_iter().partition(|group| is_fresh(&tile_file(&group[0], &osm_server)));
        // Drawing takes longer than reading a picture, so each file that is drawn from gets its own thread.
        let needs_drawing = on_disk.first().is_some_and(|group| group[0].is_themed());
        for groups in on_disk.chunks(if needs_drawing { 1 } else { on_disk.len().max(1) }) {
            self.pending.extend(groups.iter().flatten().cloned());
            let (groups, osm_server, language) = (groups.to_vec(), osm_server.clone(), language.clone());
            work.start(move || WorkResult {
                clear_count,
                ..read_and_draw_groups(groups, &osm_server, &language)
            });
        }
        for groups in to_fetch.chunks(FILES_PER_FETCH) {
            if self.open_connections >= MAX_CONNECTIONS {
                break;
            }
            self.open_connections += 1;
            self.pending.extend(groups.iter().flatten().cloned());
            let (groups, osm_server, language) = (groups.to_vec(), osm_server.clone(), language.clone());
            work.start(move || {
                fetch_groups(&groups, &osm_server);
                WorkResult {
                    clear_count,
                    is_fetched: true,
                    ..read_and_draw_groups(groups, &osm_server, &language)
                }
            });
        }
    }

    /// Returns when a tile that couldn't be had may be asked for again.
    pub fn next_retry_at(&self) -> Option<i64> {
        self.retry_at.values().copied().min()
    }

    /// Forgets the tiles that may be asked for again now. Returns true if there were any, and the map must then be
    /// drawn again to ask for them.
    pub fn take_due_retries(&mut self) -> bool {
        let (now, waiting_count) = (now(), self.retry_at.len());
        self.retry_at.retain(|_, retry_at| *retry_at > now);
        self.retry_at.len() < waiting_count
    }

    /// Takes in what the threads have finished. Returns true if there was anything: there may be new tiles,
    /// or room to ask for more.
    pub fn take_results(&mut self) -> bool {
        let mut has_results = false;
        while let Some(result) = self.work.as_ref().and_then(Work::take_result) {
            has_results = true;
            self.open_connections -= usize::from(result.is_fetched);
            if result.clear_count != self.clear_count {
                result.tiles.iter().for_each(|(tile, _)| _ = self.pending.remove(tile));
                continue;
            }
            for (data, layers, names) in result.data_files {
                self.names.insert(data, names);
                self.data_files.retain(|(cached_data, _)| *cached_data != data);
                self.data_files.push((data, layers));
            }
            self.data_files.drain(..self.data_files.len().saturating_sub(MAX_CACHED_DATA_FILES));
            for (tile, pixels) in result.tiles {
                self.pending.remove(&tile);
                let side = tile.style.side();
                let picture = pixels.and_then(|pixels| {
                    ImageSurface::create_for_data(pixels, Format::ARgb32, side, side, side * 4).ok()
                });
                match picture {
                    Some(picture) => _ = self.cached.insert(tile, (picture, self.use_count)),
                    None => _ = self.retry_at.insert(tile, now() + RETRY_DELAY_MS),
                }
            }
        }
        self.remove_unused_tiles();
        has_results
    }

    /// Removes the tiles that haven't been used for the longest time when there are too many. Those in the
    /// latest drawing stay.
    fn remove_unused_tiles(&mut self) {
        let size = |tile: &Tile| i64::from(tile.style.side()).pow(2);
        let mut excess_pixels = self.cached.keys().map(size).sum::<i64>() - MAX_CACHED_PIXELS;
        if excess_pixels <= 0 {
            return;
        }
        let old_tiles = self.cached.iter().filter(|(_, (_, last_use))| *last_use <= self.last_drawings.0);
        let mut old_tiles: Vec<_> =
            old_tiles.map(|(tile, (_, last_use))| (*last_use, tile.clone())).collect();
        old_tiles.sort_unstable_by_key(|(last_use, _)| *last_use);
        for (_, tile) in old_tiles {
            if excess_pixels <= 0 {
                break;
            }
            excess_pixels -= size(&tile);
            self.cached.remove(&tile);
        }
        let used_data: HashSet<_> = self.cached.keys().filter_map(Tile::data_tile).collect();
        self.names.retain(|data, _| used_data.contains(data));
    }

    /// Forgets all the tiles, to free the memory when no map is visible, or because they have the wrong language or
    /// come from the wrong server.
    pub fn clear(&mut self) {
        self.clear_count += 1;
        self.cached.clear();
        self.names.clear();
        self.data_files.clear();
    }
}

fn find_layers<'a>(
    data_files: &'a [(DataTile, Arc<Vec<DataLayer>>)],
    data: &DataTile,
) -> Option<&'a Arc<Vec<DataLayer>>> {
    data_files.iter().find(|(file_data, _)| file_data == data).map(|(_, layers)| layers)
}

fn cache_folder() -> Option<PathBuf> {
    // The tests never touch the user's own map.
    if cfg!(test) {
        return Some(env::temp_dir().join(format!("ostrobar-atlas-{}", std::process::id())));
    }
    let configured = env::var_os("XDG_CACHE_HOME").map(PathBuf::from).filter(|path| path.is_absolute());
    configured
        .or_else(|| env::home_dir().map(|home| home.join(".cache")))
        .map(|cache| cache.join("ostrobar/atlas"))
}

/// Returns where the tile is kept on disk. If the user has chosen another server for the standard layer, it
/// gets its own folder, so that the servers' tiles aren't mixed up.
fn tile_file(tile: &Tile, osm_server: &str) -> PathBuf {
    let layer_address = LAYERS.iter().find(|layer| layer.id == tile.layer).map_or("", |layer| layer.address);
    let folder_name = if tile.is_themed() {
        DATA_FOLDER.into()
    } else if tile.layer == "osm" && osm_server != layer_address {
        osm_server.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect()
    } else {
        tile.layer.to_owned()
    };
    cache_folder().unwrap_or_default().join(folder_name).join(tile.path())
}

fn is_fresh(file: &Path) -> bool {
    is_younger(file, MAX_FILE_AGE)
}

fn is_younger(file: &Path, max_age: Duration) -> bool {
    let age = fs::metadata(file).and_then(|metadata| metadata.modified()).map(|modified| modified.elapsed());
    age.is_ok_and(|age| age.is_ok_and(|age| age < max_age))
}

/// Fetches files to the disk. If one can't be fetched, the old one stays.
fn fetch_groups(groups: &[TileGroup], osm_server: &str) {
    let has_themed = groups.iter().any(|group| group[0].is_themed());
    let address_pattern = if has_themed { data_address_pattern() } else { None };
    let files: Vec<_> = groups.iter().map(|group| tile_file(&group[0], osm_server)).collect();
    let downloads = groups.iter().zip(&files).filter_map(|(group, file)| {
        let tile = &group[0];
        fs::create_dir_all(file.parent()?).ok()?;
        let address = if let Some((z, x, y)) = tile.data_tile() {
            let address = address_pattern.as_ref()?.replace("{z}", &z.to_string());
            address.replace("{x}", &x.to_string()).replace("{y}", &y.to_string())
        } else {
            let layer = LAYERS.iter().find(|layer| layer.id == tile.layer)?;
            let server = if layer.id == "osm" { osm_server } else { layer.address };
            format!("{}/{}", server.trim_end_matches('/'), tile.path())
        };
        Some((address, file.with_extension("part")))
    });
    let downloads: Vec<_> = downloads.collect();
    if let Err(e) = web::download_all(&downloads, &web::user_agent("atlas")) {
        eprintln!("some of the map can't be had: {e}");
    }
    let fetched_count =
        files.iter().filter(|file| fs::rename(file.with_extension("part"), file).is_ok()).count();
    if has_themed && fetched_count == 0 {
        // The data may have moved, so the next time its address is asked for again.
        let _ = fs::remove_file(data_info_file());
    }
}

fn data_info_file() -> PathBuf {
    cache_folder().unwrap_or_default().join(DATA_FOLDER).join("data-info.json")
}

/// Returns the current address of the data, with "{z}", "{x}" and "{y}" in it. If it can't be fetched, the
/// address from before is used.
fn data_address_pattern() -> Option<String> {
    let file = data_info_file();
    // Other servers are refused, so that nobody else is told where the user looks.
    let address_in = |info: &Json| {
        info["tiles"][0].as_str().filter(|text| text.starts_with(DATA_SERVER)).map(str::to_owned)
    };
    let previous_address = address_in(&file::read(&file));
    if previous_address.is_some() && is_younger(&file, MAX_DATA_INFO_AGE) {
        return previous_address;
    }
    match web::get(DATA_INFO_ADDRESS, &web::user_agent("atlas")) {
        Ok(text) => {
            let info: Json = serde_json::from_str(&text).unwrap_or_default();
            let new_address = address_in(&info);
            if new_address.is_some() {
                file::save(&file, &info);
            }
            new_address.or(previous_address)
        }
        Err(e) => {
            eprintln!("where the map's data is can't be had: {e}");
            previous_address
        }
    }
}

fn read_and_draw_groups(groups: Vec<TileGroup>, osm_server: &str, language: &str) -> WorkResult {
    let mut result = WorkResult::default();
    for group in groups {
        let file = tile_file(&group[0], osm_server);
        if let Some(data) = group[0].data_tile() {
            let Some(layers) = read_layers_or_remove_file(&file, language) else {
                result.tiles.extend(group.into_iter().map(|tile| (tile, None)));
                continue;
            };
            result.tiles.extend(draw_group(group, &layers));
            let names = names::read_names(&layers, &data, language);
            result.data_files.push((data, Arc::new(layers), names));
        } else {
            result.tiles.extend(group.into_iter().map(|tile| {
                let png_file = fs::File::open(&file).ok();
                let pixels =
                    png_file.and_then(|mut png| read_pixels(&mut png, tile.style == TileStyle::Dark));
                (tile, pixels)
            }));
        }
    }
    result
}

fn read_layers_or_remove_file(file: &Path, language: &str) -> Option<Vec<DataLayer>> {
    let bytes = fs::read(file).ok()?;
    let layers = mvt::read_tile(&bytes, |key| {
        themed::NEEDED_KEYS.contains(&key) || names::is_needed_key(key, language)
    });
    if layers.is_none() {
        // The file is broken. Without this it would be used for a week, but now it is fetched again.
        let _ = fs::remove_file(file);
    }
    layers
}

/// Draws tiles from the same data file, on several threads.
fn draw_group(group: TileGroup, layers: &[DataLayer]) -> Vec<DrawnTile> {
    let draw_one = |tile: Tile| {
        let TileStyle::Themed(theme, side) = &tile.style else { return (tile, None) };
        let (_, part) = TilePart::for_tile(tile.z, tile.x, tile.y);
        let pixels = themed::draw_tile(layers, &part, theme, *side).ok();
        (tile, pixels)
    };
    let thread_count = thread::available_parallelism().map_or(1, usize::from).min(MAX_DRAWING_THREADS);
    let shares = group.chunks(group.len().div_ceil(thread_count).max(1)).map(<[Tile]>::to_vec);
    thread::scope(|scope| {
        let threads: Vec<_> =
            shares.map(|share| scope.spawn(|| share.into_iter().map(draw_one).collect::<Vec<_>>())).collect();
        threads.into_iter().filter_map(|thread| thread.join().ok()).flatten().collect()
    })
}

fn read_pixels(png: &mut impl io::Read, is_dark: bool) -> Option<Vec<u8>> {
    let picture = ImageSurface::create_from_png(png).ok()?;
    if picture.width() <= 0 || picture.height() <= 0 {
        return None;
    }
    let mut scaled = ImageSurface::create(Format::ARgb32, TILE_SIDE, TILE_SIDE).ok()?;
    {
        let context = Context::new(&scaled).ok()?;
        // Some servers have tiles that are twice as large.
        context.scale(
            f64::from(TILE_SIDE) / f64::from(picture.width()),
            f64::from(TILE_SIDE) / f64::from(picture.height()),
        );
        context.set_source_surface(&picture, 0.0, 0.0).ok()?;
        context.paint().ok()?;
    }
    scaled.flush();
    let mut pixels = scaled.data().ok()?.to_vec();
    if is_dark {
        pixels.as_chunks_mut().0.iter_mut().for_each(darken);
    }
    Some(pixels)
}

/// Makes light colours dark and dark colours light, and keeps the hue of each.
fn darken(pixel: &mut [u8; 4]) {
    const BRIGHTNESS: f32 = 0.92;
    let [b, g, r] = [0, 1, 2].map(|i| 255.0 - f32::from(pixel[i]));
    let inverted = [
        0.426 * r + 1.430 * g - 0.856 * b,
        0.426 * r + 0.430 * g + 0.144 * b,
        -0.574 * r + 1.430 * g + 0.144 * b,
    ];
    for (channel, value) in pixel.iter_mut().zip(inverted) {
        *channel = (value.clamp(0.0, 255.0) * BRIGHTNESS) as u8;
    }
}

/// Removes the oldest files of each layer that takes up more than it may. This takes a while.
pub fn remove_oldest_files() {
    let layers = cache_folder().and_then(|folder| fs::read_dir(folder).ok()).into_iter().flatten().flatten();
    for layer in layers {
        let mut files = Vec::new();
        collect_files(&layer.path(), &mut files);
        files.sort_by_key(|(modified, ..)| std::cmp::Reverse(*modified));
        let mut total_bytes = 0;
        for (_, bytes, file) in files {
            total_bytes += bytes;
            if total_bytes > MAX_LAYER_BYTES {
                // If it fails, it is tried again the next time.
                let _ = fs::remove_file(file);
            }
        }
    }
}

fn collect_files(folder: &Path, files: &mut Vec<(SystemTime, u64, PathBuf)>) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        match entry.metadata() {
            Ok(metadata) if metadata.is_dir() => collect_files(&entry.path(), files),
            Ok(metadata) => files.push((
                metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                metadata.len(),
                entry.path(),
            )),
            Err(_) => {}
        }
    }
}

/// Removes everything on disk, since it shows where the user has looked.
pub fn remove_all_files() {
    let result = cache_folder().map_or(Ok(()), fs::remove_dir_all);
    if let Err(e) = result.or_else(|e| if e.kind() == io::ErrorKind::NotFound { Ok(()) } else { Err(e) }) {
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
        // The order is blue, green, red. Water must stay blue.
        let mut water = [223, 211, 170, 255];
        darken(&mut water);
        assert!(water[0] > water[2], "{water:?}");
    }

    #[test]
    fn another_server_has_its_own_folder() {
        let tile = Tile { layer: "osm", z: 1, x: 0, y: 1, style: TileStyle::Dark };
        assert!(tile_file(&tile, LAYERS[0].address).ends_with("osm/1/0/1.png"));
        assert!(tile_file(&tile, "https://x.org/t/").ends_with("https___x_org_t_/1/0/1.png"));
    }

    #[test]
    fn a_tile_that_was_on_its_way_when_the_language_changed_is_not_used() {
        let waker = ostrobar_pill::Bar::stand_in().waker().expect("a waker");
        let mut tiles = Tiles::new(waker);
        let tile = Tile { layer: "osm", z: 1, x: 0, y: 1, style: TileStyle::Original };
        let mut receive_tile = |clears_meanwhile: bool| {
            tiles.pending.insert(tile.clone());
            let pixels = Some(vec![0; (TILE_SIDE * TILE_SIDE * 4) as usize]);
            let drawn = vec![(tile.clone(), pixels)];
            let clear_count = tiles.clear_count;
            let work = tiles.work.as_ref().expect("work");
            work.start(move || WorkResult { clear_count, tiles: drawn, ..WorkResult::default() });
            if clears_meanwhile {
                tiles.clear();
            }
            while !tiles.take_results() {
                thread::yield_now();
            }
            (tiles.is_busy(), tiles.get(&tile).is_some())
        };
        assert_eq!(receive_tile(true), (false, false));
        assert_eq!(receive_tile(false), (false, true));
    }

    #[test]
    fn a_missing_tile_is_asked_for_again_when_its_time_has_come() {
        let mut tiles = Tiles::default();
        let tile = |x| Tile { layer: "osm", z: 1, x, y: 0, style: TileStyle::Original };
        let later = now() + RETRY_DELAY_MS;
        tiles.retry_at = HashMap::from([(tile(0), now()), (tile(1), later)]);
        assert!(tiles.take_due_retries());
        assert_eq!(tiles.next_retry_at(), Some(later));
        assert!(!tiles.take_due_retries());
    }
}
