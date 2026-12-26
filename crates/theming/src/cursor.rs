//! The mouse cursor. It is Bibata's SVG drawings in the theme's colours, both as vectors for Hyprland
//! (hyprcursor) and as pictures for apps that draw the cursor themselves (XCursor). It can also be an
//! installed cursor theme, used as it is.
//!
//! Bibata (GPL-3.0) isn't included with the bar. It is downloaded the first time it is needed. If there is a
//! copy in `theming/cursor/`, that one is used instead.

use crate::{
    desk::{ChangeResult, Desk, read_or_empty, remove_file, write_if_changed},
    result_with_problems,
    theme_request::ThemeRequest,
};
use ostrobar_core::theme;
use ostrobar_pill::web;
use resvg::{
    tiny_skia::{Pixmap, Transform},
    usvg,
};
use std::{
    env, fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::Mutex,
    thread,
};

/// The version of Bibata to download. It could be a release instead, but it has to be something that never
/// changes.
const BIBATA_COMMIT: &str = "ddb09273cde49faeb6a32282660ff4293f52d6e0";
const ARCHIVE_URL: &str = "https://codeload.github.com/ful1e5/Bibata_Cursor/tar.gz/";
const BUILD_FILE: &str = "configs/normal/x.build.toml";
/// The folders with the drawings. They are for the rounded cursor for right-handed users.
const DRAWING_FOLDERS: [&str; 4] =
    ["svg/groups/shared", "svg/groups/hand", "svg/groups/modern", "svg/groups/modern-arrow"];

/// The name of a cursor theme that stays the same, whatever colours it has. Hyprland is told this name at
/// login.
const STABLE_THEME: &str = "ostrobar-cursor";
const EARLIER_THEME_FILE: &str = "cursor-before";
/// The file in the runtime folder with the name of the theme that this login session has been told about.
const TOLD_THEME_FILE: &str = "ostrobar-cursor";
const DEFAULT_THEME: &str = "Adwaita";
const DEFAULT_SIZE: &str = "24";
/// The sizes of the pictures: the usual ones, and those for screens with a scale from 1.25 to 4.
const PICTURE_SIZES: [u32; 8] = [20, 24, 28, 32, 40, 48, 64, 96];
/// The width of a drawing. The position of the cursor's tip is given on this scale.
const DRAWING_WIDTH: f64 = 256.0;
/// A version number to increase when the cursors are made in another way, so that they are made again.
const FORMAT_VERSION: u32 = 1;
/// The position of each hue on the colour wheel, in degrees.
const HUE_DEGREES: [(&str, f64); 7] = [
    ("red", 0.0),
    ("orange", 30.0),
    ("yellow", 55.0),
    ("green", 120.0),
    ("aqua", 165.0),
    ("blue", 210.0),
    ("purple", 285.0),
];

type Rgb = [u8; 3];

pub fn update_files(desk: &Desk, theme_request: Option<&ThemeRequest>) -> ChangeResult {
    let icons = desk.data.join("icons");
    let stable_folder = icons.join(STABLE_THEME);
    let Some(theme_request) = theme_request else {
        let existed = stable_folder.exists();
        remove_old_themes(&icons, None)?;
        remove_folder(&stable_folder)?;
        return Ok(existed);
    };
    let chosen_theme = theme_request.cursor.theme.trim();
    let is_installed = chosen_theme.is_empty() || is_theme_installed(desk, chosen_theme);
    if !chosen_theme.is_empty() && is_installed {
        let has_changed = link_stable_theme(&stable_folder, chosen_theme, false)?;
        remove_old_themes(&icons, None)?;
        return Ok(has_changed | save_earlier_and_check_if_new(desk, chosen_theme)?);
    }
    let colors = PointerColors::new(theme_request)?;
    let name = colors.theme_name();
    let mut has_changed = false;
    if !icons.join(&name).join("index.theme").exists() {
        make_theme(&find_or_download_drawings(desk)?, &icons.join(&name), &name, &colors)?;
        has_changed = true;
    }
    has_changed |= link_stable_theme(&stable_folder, &name, true)?;
    remove_old_themes(&icons, Some(&name))?;
    has_changed |= save_earlier_and_check_if_new(desk, &name)?;
    let mut problems = Vec::new();
    if !is_installed {
        problems.push(format!("no cursor theme \"{chosen_theme}\": the bar's own instead"));
    }
    result_with_problems(has_changed, &problems, || reload(desk, Some(theme_request)))
}

/// Tells Hyprland, and GTK, whose apps draw the cursor themselves.
pub fn reload(desk: &Desk, theme_request: Option<&ThemeRequest>) {
    let earlier_theme_file = desk.output.join(EARLIER_THEME_FILE);
    let name = match theme_request {
        Some(_) => inherited_theme(&desk.data.join("icons").join(STABLE_THEME)),
        None => read_or_empty(&earlier_theme_file)
            .ok()
            .map(|name| name.trim().to_owned())
            .filter(|name| !name.is_empty()),
    };
    let name = name.unwrap_or_else(|| DEFAULT_THEME.into());
    let cursor_size =
        desk.command_output(&["gsettings", "get", "org.gnome.desktop.interface", "cursor-size"]);
    let cursor_size = cursor_size.or_else(|| env::var("XCURSOR_SIZE").ok());
    let cursor_size = cursor_size.filter(|size| size.parse::<u32>().is_ok_and(|pixels| pixels > 0));
    desk.run_command(&["hyprctl", "setcursor", &name, cursor_size.as_deref().unwrap_or(DEFAULT_SIZE)]);
    desk.run_command(&["gsettings", "set", "org.gnome.desktop.interface", "cursor-theme", &name]);
    if let Some(told_theme_file) =
        desk.runtime.as_ref().filter(|_| desk.is_live).map(|folder| folder.join(TOLD_THEME_FILE))
    {
        // If this can't be written, the cursor is just set once more at the next start.
        _ = if theme_request.is_some() {
            write_if_changed(&told_theme_file, &name)
        } else {
            remove_file(&told_theme_file)
        };
    }
    if theme_request.is_none() {
        _ = remove_file(&earlier_theme_file);
    }
}

/// Whether this login session hasn't been told about this cursor theme. The first time, this also saves
/// which cursor the user had before the bar's.
fn save_earlier_and_check_if_new(desk: &Desk, name: &str) -> ChangeResult {
    let earlier_theme_file = desk.output.join(EARLIER_THEME_FILE);
    if !desk.is_live {
        return Ok(false);
    }
    if !earlier_theme_file.exists() {
        let current_theme =
            desk.command_output(&["gsettings", "get", "org.gnome.desktop.interface", "cursor-theme"]);
        let current_theme = current_theme.map(|output| output.trim_matches('\'').to_owned());
        let mut candidates = current_theme.into_iter().chain(env::var("XCURSOR_THEME").ok());
        let earlier_theme = candidates.find(|name| !name.is_empty() && !name.starts_with(STABLE_THEME));
        write_if_changed(&earlier_theme_file, earlier_theme.as_deref().unwrap_or(DEFAULT_THEME))?;
    }
    let told_theme =
        desk.runtime.as_ref().map(|folder| read_or_empty(&folder.join(TOLD_THEME_FILE))).transpose()?;
    Ok(told_theme.as_deref() != Some(name))
}

/// Makes the theme with the fixed name point to this one. `has_vectors` tells whether the theme has vectors too.
/// They need a link of their own, because "Inherits" doesn't work for them.
fn link_stable_theme(stable_folder: &Path, theme_name: &str, has_vectors: bool) -> ChangeResult {
    let index = format!(
        "[Icon Theme]\nName={STABLE_THEME}\nComment=The cursor ostrobar has chosen\nInherits={theme_name}\n"
    );
    let mut has_changed = write_if_changed(&stable_folder.join("index.theme"), &index)?;
    let (manifest, link) = (stable_folder.join("manifest.hl"), stable_folder.join("hyprcursors"));
    let target = Path::new("..").join(theme_name).join("hyprcursors");
    if !has_vectors {
        return Ok(has_changed | remove_file(&manifest)? | remove_file(&link)?);
    }
    has_changed |= write_if_changed(&manifest, &self::manifest_text(STABLE_THEME))?;
    if fs::read_link(&link).ok().as_ref() != Some(&target) {
        remove_file(&link)?;
        std::os::unix::fs::symlink(&target, &link).map_err(describe_error(&link))?;
        has_changed = true;
    }
    Ok(has_changed)
}

fn inherited_theme(theme: &Path) -> Option<String> {
    let index = read_or_empty(&theme.join("index.theme")).ok()?;
    index.lines().find_map(|line| line.strip_prefix("Inherits=")).map(Into::into)
}

/// Removes the cursor themes that were made earlier, except `kept_theme`.
fn remove_old_themes(icons: &Path, kept_theme: Option<&str>) -> Result<(), String> {
    for entry in icons.read_dir().into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let is_made = name.strip_prefix(STABLE_THEME).is_some_and(|rest| rest.starts_with('-'));
        if is_made && Some(name.as_str()) != kept_theme {
            remove_folder(&entry.path())?;
        }
    }
    Ok(())
}

fn remove_folder(path: &Path) -> Result<(), String> {
    match fs::remove_dir_all(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(describe_error(path)(e)),
        _ => Ok(()),
    }
}

fn describe_error(path: &Path) -> impl Fn(io::Error) -> String {
    move |e| format!("{}: {e}", path.display())
}

fn is_theme_installed(desk: &Desk, name: &str) -> bool {
    let shared_folders = env::var("XDG_DATA_DIRS").ok().filter(|folders| !folders.is_empty());
    let shared_folders = shared_folders.unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let shared_folders = shared_folders.split(':').map(|folder| Path::new(folder).join("icons"));
    let mut icon_folders =
        [desk.data.join("icons"), desk.home.join(".icons")].into_iter().chain(shared_folders);
    !name.contains('/')
        && icon_folders.any(|icons| {
            ["cursors", "manifest.hl"].iter().any(|content| icons.join(name).join(content).exists())
        })
}

/// Returns the folder with the SVG drawings, and downloads them if they aren't there.
fn find_or_download_drawings(desk: &Desk) -> Result<PathBuf, String> {
    let (shipped_folder, downloaded_folder) =
        (desk.templates.join("cursor"), desk.data.join("ostrobar/cursor"));
    let has_drawings = |folder: &&PathBuf| folder.join(BUILD_FILE).is_file();
    if let Some(folder) = [&shipped_folder, &downloaded_folder].into_iter().find(has_drawings) {
        return Ok(folder.clone());
    }
    if !desk.is_live {
        return Err("Bibata's SVGs aren't there, and only the user's own desktop fetches them".into());
    }
    let new_folder = downloaded_folder.with_extension("new");
    remove_folder(&new_folder)?;
    fs::create_dir_all(&new_folder).map_err(describe_error(&new_folder))?;
    let result = download_drawings(&new_folder);
    let result = result.and_then(|()| {
        remove_folder(&downloaded_folder)?;
        fs::rename(&new_folder, &downloaded_folder).map_err(describe_error(&downloaded_folder))
    });
    if let Err(e) = result {
        _ = remove_folder(&new_folder);
        return Err(format!("Bibata's SVGs can't be fetched: {e}"));
    }
    Ok(downloaded_folder)
}

/// Downloads Bibata, and unpacks only its licence and the parts that are used.
fn download_drawings(folder: &Path) -> Result<(), String> {
    let archive = folder.join("bibata.tar.gz");
    web::download(&format!("{ARCHIVE_URL}{BIBATA_COMMIT}"), &web::user_agent("theme"), &archive)
        .map_err(|e| e.to_string())?;
    let mut tar = Command::new("tar");
    tar.args(["--extract", "--gzip", "--strip-components=1", "--wildcards", "--file"]).arg(&archive);
    tar.arg("--directory").arg(folder);
    tar.args(["LICENSE", BUILD_FILE].iter().chain(&DRAWING_FOLDERS).map(|part| format!("*/{part}")));
    let output = tar.output().map_err(|e| format!("tar: {e}"))?;
    if !output.status.success() {
        return Err(format!("tar: {}", String::from_utf8_lossy(&output.stderr).trim()));
    }
    remove_file(&archive).map(|_| ())
}

/// A cursor shape: its drawings in order, the position of its tip, and its other names.
#[derive(Debug, Clone, Default, PartialEq)]
struct PointerShape {
    name: String,
    drawings: Vec<PathBuf>,
    /// The position of the tip, as a share of the drawing's width and height.
    tip: (f64, f64),
    /// How long each drawing is shown in an animation, in ms.
    delay_ms: u32,
    aliases: Vec<String>,
}

/// Reads the shapes from Bibata's build file. It has a table for each cursor, with only the values that
/// differ from the usual ones.
fn read_shapes(folder: &Path) -> Result<Vec<PointerShape>, String> {
    let build_file = read_or_empty(&folder.join(BUILD_FILE))?;
    let default_shape = PointerShape { tip: (0.5, 0.5), delay_ms: 40, ..PointerShape::default() };
    let mut shapes: Vec<PointerShape> = Vec::new();
    for section in build_file.split("\n[cursors.").skip(1) {
        let Some((name, section_text)) = section.split_once(']') else { continue };
        if name == "fallback_settings" {
            continue;
        }
        let quoted = |list_text: &str| -> Vec<String> {
            let parts: Vec<_> = list_text.split(['"', '\'']).collect();
            parts.chunks(2).filter_map(|pair| pair.get(1)).map(|part| (*part).to_owned()).collect()
        };
        // A list can continue on several lines.
        let value = |key: &str| {
            let after = section_text.split_once(&format!("\n{key} = "))?.1;
            Some(if after.starts_with('[') { after.split(']').next()? } else { after.lines().next()? })
        };
        let relative_position = |key: &str, default_position: f64| {
            value(key)
                .and_then(|pixels| pixels.trim().parse::<f64>().ok())
                .map_or(default_position, |pixels| pixels / DRAWING_WIDTH)
        };
        let picture_name = value("png").and_then(|png| quoted(png).pop()).unwrap_or_default();
        let picture_name = picture_name.trim_end_matches(".png").trim_end_matches("-*");
        let drawings = find_drawings(folder, picture_name);
        if drawings.is_empty() {
            return Err(format!("Bibata's SVGs: none for {name}"));
        }
        let x11_name = value("x11_name").and_then(|name| quoted(name).pop());
        shapes.push(PointerShape {
            name: x11_name.unwrap_or_else(|| name.into()),
            drawings,
            tip: (
                relative_position("x_hotspot", default_shape.tip.0),
                relative_position("y_hotspot", default_shape.tip.1),
            ),
            aliases: value("x11_symlinks").map(quoted).unwrap_or_default(),
            ..default_shape.clone()
        });
    }
    let is_name = |name: &String| !name.is_empty() && !name.contains('/') && !name.starts_with('.');
    let are_names_valid =
        shapes.iter().all(|shape| is_name(&shape.name) && shape.aliases.iter().all(is_name));
    if shapes.is_empty() || !are_names_valid {
        Err(format!("{BUILD_FILE} can't be read"))
    } else {
        Ok(shapes)
    }
}

fn find_drawings(folder: &Path, name: &str) -> Vec<PathBuf> {
    for group in DRAWING_FOLDERS {
        let path = folder.join(group).join(name);
        let file = path.with_file_name(format!("{name}.svg"));
        if file.is_file() {
            return vec![file];
        }
        let entries = path.read_dir().into_iter().flatten().flatten().map(|file| file.path());
        let mut svg_files: Vec<_> =
            entries.filter(|path| path.extension().is_some_and(|extension| extension == "svg")).collect();
        if !svg_files.is_empty() {
            svg_files.sort();
            return svg_files;
        }
    }
    Vec::new()
}

/// The colours that the cursors are made in.
#[derive(Hash)]
struct PointerColors {
    body: Rgb,
    outline: Rgb,
    hues: Vec<(&'static str, Rgb)>,
}

impl PointerColors {
    fn new(theme_request: &ThemeRequest) -> Result<Self, String> {
        let chosen_or_default = |chosen: &str, default_name: &str| {
            let chosen = chosen.trim();
            let hex = chosen.strip_prefix('#').filter(|hex| hex.len() == 6).and_then(parse_hex);
            hex.map_or_else(|| theme_request.rgb(chosen).or_else(|_| theme_request.rgb(default_name)), Ok)
        };
        let hues =
            HUE_DEGREES.iter().filter_map(|(name, _)| Some((*name, theme_request.rgb(name).ok()?))).collect();
        Ok(Self {
            body: chosen_or_default(&theme_request.cursor.color, "accent")?,
            outline: chosen_or_default(&theme_request.cursor.outline, "text")?,
            hues,
        })
    }

    /// Returns the name of the cursor theme. The same colours always give the same name.
    fn theme_name(&self) -> String {
        let mut hasher = DefaultHasher::new();
        (FORMAT_VERSION, BIBATA_COMMIT, PICTURE_SIZES, self).hash(&mut hasher);
        format!("{STABLE_THEME}-{:x}", hasher.finish())
    }

    /// Returns a drawing in these colours. In Bibata's drawings, green is the body, blue is its outline and
    /// red is the area behind the spinner.
    fn recolor(&self, svg: &str) -> String {
        let (mut recolored, mut rest) = (String::with_capacity(svg.len()), svg);
        while let Some((before, after)) = rest.split_once('#') {
            recolored += before;
            recolored.push('#');
            rest = after;
            let Some(digits) = after
                .get(..6)
                .filter(|_| !after[6..].starts_with(|character: char| character.is_ascii_hexdigit()))
            else {
                continue;
            };
            let Some(original) = parse_hex(digits) else { continue };
            let [r, g, b] = match original {
                [0, 255, 0] | [255, 0, 0] => self.body,
                [0, 0, 255] => self.outline,
                unknown_color => self.themed_color(unknown_color),
            };
            recolored += &format!("{r:02X}{g:02X}{b:02X}");
            rest = &after[6..];
        }
        recolored += rest;
        let quoted_hex = |[r, g, b]: Rgb| format!("\"#{r:02X}{g:02X}{b:02X}\"");
        recolored.replace("\"white\"", &quoted_hex(self.outline)).replace("\"black\"", &quoted_hex(self.body))
    }

    /// Returns the colour to use for another colour in a drawing. A grey becomes a mix of the body, which
    /// stands for black, and the outline, which stands for white. Any other colour becomes the nearest hue of
    /// the theme.
    fn themed_color(&self, color: Rgb) -> Rgb {
        let [r, g, b] = color.map(|channel| f64::from(channel) / 255.0);
        let (highest, lowest) = (r.max(g).max(b), r.min(g).min(b));
        let (lightness, chroma) = (f64::midpoint(highest, lowest), highest - lowest);
        let mix = |a: Rgb, b: Rgb, share: f64| {
            [0, 1, 2].map(|i| (f64::from(a[i]) * (1.0 - share) + f64::from(b[i]) * share).round() as u8)
        };
        let gray = mix(self.body, self.outline, lightness);
        if chroma == 0.0 {
            return gray;
        }
        let saturation = chroma / (1.0 - (2.0 * lightness - 1.0).abs());
        let hue_sixth = if highest == r {
            ((g - b) / chroma).rem_euclid(6.0)
        } else if highest == g {
            (b - r) / chroma + 2.0
        } else {
            (r - g) / chroma + 4.0
        };
        let hue_distance = |hue_name: &str| {
            let degrees =
                HUE_DEGREES.iter().find(|(key, _)| *key == hue_name).map_or(0.0, |(_, degrees)| *degrees);
            let distance = (degrees - hue_sixth * 60.0).abs();
            distance.min(360.0 - distance)
        };
        let nearest = self.hues.iter().min_by(|a, b| hue_distance(a.0).total_cmp(&hue_distance(b.0)));
        // A faint colour is only changed partly.
        nearest.map_or(gray, |(_, hue)| mix(gray, *hue, ((saturation - 0.15) / 0.25).clamp(0.0, 1.0)))
    }
}

fn parse_hex(text: &str) -> Option<Rgb> {
    let theme::Rgb(r, g, b) = theme::Rgb::parse(&format!("#{text}"))?;
    Some([r, g, b])
}

fn manifest_text(name: &str) -> String {
    format!(
        "name = {name}\ndescription = Bibata in ostrobar's theme\nversion = {FORMAT_VERSION}\ncursors_directory = hyprcursors\n"
    )
}

/// Makes the whole cursor theme. It is put in its place when it is complete.
fn make_theme(
    source_folder: &Path,
    theme_folder: &Path,
    name: &str,
    colors: &PointerColors,
) -> Result<(), String> {
    let new_folder = theme_folder.with_extension("new");
    remove_folder(&new_folder)?;
    let (vector_folder, picture_folder) = (new_folder.join("hyprcursors"), new_folder.join("cursors"));
    for folder in [&vector_folder, &picture_folder] {
        fs::create_dir_all(folder).map_err(describe_error(folder))?;
    }
    let shapes_left = Mutex::new(read_shapes(source_folder)?);
    let make_shapes = || -> Result<(), String> {
        loop {
            let next_shape = shapes_left.lock().map_err(|e| e.to_string())?.pop();
            let Some(shape) = next_shape else { return Ok(()) };
            make_shape(&shape, colors, &vector_folder, &picture_folder)?;
        }
    };
    let thread_count = thread::available_parallelism().map_or(1, usize::from);
    let result = thread::scope(|scope| {
        let handles: Vec<_> = (0..thread_count).map(|_| scope.spawn(make_shapes)).collect();
        handles
            .into_iter()
            .try_for_each(|handle| handle.join().unwrap_or_else(|_| Err("a cursor can't be drawn".into())))
    });
    result?;
    write_if_changed(&new_folder.join("manifest.hl"), &manifest_text(name))?;
    let comment =
        "Bibata by Abdulkaiz Khatri, https://github.com/ful1e5/Bibata_Cursor, GPL-3.0, in other colours";
    write_if_changed(
        &new_folder.join("index.theme"),
        &format!("[Icon Theme]\nName={name}\nComment={comment}\n"),
    )?;
    remove_folder(theme_folder)?;
    fs::rename(&new_folder, theme_folder).map_err(describe_error(theme_folder))
}

fn make_shape(
    shape: &PointerShape,
    colors: &PointerColors,
    vector_folder: &Path,
    picture_folder: &Path,
) -> Result<(), String> {
    let recolored = shape.drawings.iter().map(|path| Ok(colors.recolor(&read_or_empty(path)?)));
    let drawings = recolored.collect::<Result<Vec<_>, String>>()?;
    let file = vector_folder.join(format!("{}.hlc", shape.name));
    fs::write(&file, hyprcursor_file(shape, &drawings)).map_err(describe_error(&file))?;
    let file = picture_folder.join(&shape.name);
    fs::write(&file, xcursor_file(shape, &drawings).map_err(|e| format!("{}: {e}", shape.name))?)
        .map_err(describe_error(&file))?;
    for alias in &shape.aliases {
        let link = picture_folder.join(alias);
        std::os::unix::fs::symlink(&shape.name, &link).map_err(describe_error(&link))?;
    }
    Ok(())
}

/// Returns a shape in hyprcursor's format, which is a ZIP file with the drawings and a description of them.
fn hyprcursor_file(shape: &PointerShape, drawings: &[String]) -> Vec<u8> {
    let (x, y) = shape.tip;
    let mut description = format!("resize_algorithm = bilinear\nhotspot_x = {x:.4}\nhotspot_y = {y:.4}\n");
    for alias in &shape.aliases {
        description += &format!("define_override = {alias}\n");
    }
    let file_names: Vec<_> = (1..=drawings.len()).map(|i| format!("{i:02}.svg")).collect();
    for file_name in &file_names {
        // The size 0 means that the drawing fits every size.
        description += &match drawings.len() {
            1 => format!("define_size = 0, {file_name}\n"),
            _ => format!("define_size = 0, {file_name}, {}\n", shape.delay_ms),
        };
    }
    let mut files = vec![("meta.hl", description.as_str())];
    files.extend(file_names.iter().map(String::as_str).zip(drawings.iter().map(String::as_str)));
    zip_archive(&files)
}

/// Returns a ZIP file with these files, without compression.
fn zip_archive(files: &[(&str, &str)]) -> Vec<u8> {
    const VERSION_NEEDED: u16 = 20;
    // The date 1980-01-01, which is the earliest that a ZIP file can have.
    const EARLIEST_DATE: u32 = 0x0021_0000;
    let (mut archive, mut directory) = (Vec::new(), Vec::new());
    for (name, text) in files {
        let (offset, length) = (archive.len() as u32, text.len() as u32);
        let mut header = Vec::new();
        header.extend(VERSION_NEEDED.to_le_bytes());
        header.extend([0; 4]);
        header.extend(EARLIEST_DATE.to_le_bytes());
        for number in [crc32fast::hash(text.as_bytes()), length, length] {
            header.extend(number.to_le_bytes());
        }
        header.extend((name.len() as u32).to_le_bytes());
        archive.extend(b"PK\x03\x04");
        archive.extend(&header);
        archive.extend(name.bytes().chain(text.bytes()));
        directory.extend(b"PK\x01\x02");
        directory.extend(VERSION_NEEDED.to_le_bytes());
        directory.extend(&header);
        directory.extend([0; 10]);
        directory.extend(offset.to_le_bytes());
        directory.extend(name.bytes());
    }
    let (file_count, directory_offset) = (files.len() as u16, archive.len() as u32);
    archive.extend(&directory);
    archive.extend(b"PK\x05\x06\0\0\0\0");
    archive.extend([file_count.to_le_bytes(), file_count.to_le_bytes()].concat());
    archive.extend([(directory.len() as u32).to_le_bytes(), directory_offset.to_le_bytes()].concat());
    archive.extend([0; 2]);
    archive
}

/// Returns a shape in XCursor's format, with every drawing in every size.
fn xcursor_file(shape: &PointerShape, drawings: &[String]) -> Result<Vec<u8>, String> {
    const PICTURE_TYPE: u32 = 0xfffd_0002;
    const FILE_HEADER_BYTES: u32 = 16;
    const ENTRY_BYTES: u32 = 12;
    const PICTURE_HEADER_BYTES: u32 = 36;
    let (options, resolvers) = (usvg::Options::default(), usvg::Resolvers::default());
    let trees = drawings.iter().map(|svg| usvg::Tree::from_str(svg, &options, &resolvers));
    let trees = trees.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;
    let picture_count = (trees.len() * PICTURE_SIZES.len()) as u32;
    let mut output = Vec::new();
    let write_numbers = |output: &mut Vec<u8>, numbers: &[u32]| {
        numbers.iter().for_each(|number| output.extend(number.to_le_bytes()))
    };
    output.extend(b"Xcur");
    write_numbers(&mut output, &[FILE_HEADER_BYTES, 0x1_0000, picture_count]);
    let mut offset = FILE_HEADER_BYTES + ENTRY_BYTES * picture_count;
    for size in PICTURE_SIZES {
        for _ in &trees {
            write_numbers(&mut output, &[PICTURE_TYPE, size, offset]);
            offset += PICTURE_HEADER_BYTES + 4 * size * size;
        }
    }
    for size in PICTURE_SIZES {
        let to_pixels = |share: f64| (share * f64::from(size)) as u32;
        for tree in &trees {
            write_numbers(
                &mut output,
                &[
                    PICTURE_HEADER_BYTES,
                    PICTURE_TYPE,
                    size,
                    1,
                    size,
                    size,
                    to_pixels(shape.tip.0),
                    to_pixels(shape.tip.1),
                ],
            );
            write_numbers(&mut output, &[shape.delay_ms]);
            let mut picture = Pixmap::new(size, size).ok_or("no room for a picture")?;
            let scale_to_size = |length: f32| size as f32 / length;
            let transform = Transform::from_scale(
                scale_to_size(tree.size().width()),
                scale_to_size(tree.size().height()),
            );
            resvg::render(tree, transform, &mut picture.as_mut());
            // In both formats, the colours are already multiplied by the alpha value.
            for pixel in picture.pixels() {
                output
                    .write_all(&[pixel.blue(), pixel.green(), pixel.red(), pixel.alpha()])
                    .map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::{desk::tests::TestHome, theme_request::tests::sample_theme_request};

    const DRAWING_SVG: &str = r##"<svg width="256" height="256" viewBox="0 0 256 256" xmlns="http://www.w3.org/2000/svg">
<rect width="256" height="256" fill="#00FF00"/><g filter="url(#a)"/><path d="M0 0" stroke="#0000FF" fill="white"/></svg>"##;

    /// Returns a home folder with simple drawings, arranged in the same way as Bibata's.
    fn home_with_drawings(name: &str) -> TestHome {
        let mut home = TestHome::new(name);
        home.desk.templates = home.folder.join("templates");
        let folder = home.desk.templates.join("cursor");
        let build_text = "[cursors]\n[cursors.fallback_settings]\nx_hotspot = 128\ny_hotspot = 128\nx11_delay = 40\n\n\
            [cursors.arrow]\npng = 'arrow.png'\nx_hotspot = 55\ny_hotspot = 17\nx11_name = 'left_ptr'\nx11_symlinks = [\n  \
            \"default\",\n  'top_left_arrow'\n]\n\n[cursors.wait]\npng = 'wait-*.png'\nx11_name = 'wait'\n";
        write_if_changed(&folder.join(BUILD_FILE), build_text).unwrap();
        for file in ["modern/arrow.svg", "shared/wait/wait-02.svg", "shared/wait/wait-01.svg"] {
            write_if_changed(&folder.join("svg/groups").join(file), DRAWING_SVG).unwrap();
        }
        home
    }

    #[test]
    fn shapes_are_read_from_the_build_file() {
        let home = home_with_drawings("shapes");
        let shapes = read_shapes(&home.desk.templates.join("cursor")).unwrap();
        let [arrow, wait] = &shapes[..] else { panic!("{shapes:?}") };
        assert_eq!((arrow.name.as_str(), arrow.tip), ("left_ptr", (55.0 / 256.0, 17.0 / 256.0)));
        assert_eq!(arrow.aliases, ["default", "top_left_arrow"]);
        assert_eq!((wait.tip, wait.delay_ms, wait.drawings.len()), ((0.5, 0.5), 40, 2));
        assert!(wait.drawings[0].ends_with("wait-01.svg") && wait.aliases.is_empty());
        assert!(read_shapes(&home.folder).is_err());
    }

    #[test]
    fn colors_come_from_the_theme_or_the_user() {
        let mut theme_request = sample_theme_request("nord/dark", false, "#ff8000");
        theme_request.colors.insert("text".into(), "#ffffff".into());
        let theme_colors = PointerColors::new(&theme_request).unwrap();
        let drawing = theme_colors.recolor(DRAWING_SVG);
        assert!(
            drawing.contains("fill=\"#FF8000\"") && drawing.contains("stroke=\"#FFFFFF\" fill=\"#FFFFFF\"")
        );
        assert!(drawing.contains("url(#a)"));
        theme_request.colors.insert("blue".into(), "#0000aa".into());
        theme_request.cursor.color = "#000000".into();
        theme_request.cursor.outline = "nonsense".into();
        let own_colors = PointerColors::new(&theme_request).unwrap();
        assert_eq!((own_colors.body, own_colors.outline), ([0; 3], [255; 3]));
        assert_eq!(
            (own_colors.themed_color([0x32, 0xA0, 0xDA]), own_colors.themed_color([128; 3])),
            ([0, 0, 0xaa], [128; 3])
        );
        assert_ne!(own_colors.theme_name(), theme_colors.theme_name());
    }

    #[test]
    fn themes_are_made_kept_and_removed() {
        let home = home_with_drawings("cursor");
        let icons = home.desk.data.join("icons");
        fs::create_dir_all(icons.join("ostrobar-cursor-old")).unwrap();
        fs::create_dir_all(icons.join("Mine/cursors")).unwrap();
        let mut theme_request = sample_theme_request("nord/dark", false, "#ff8000");
        assert_eq!(
            (update_files(&home.desk, Some(&theme_request)), update_files(&home.desk, Some(&theme_request))),
            (Ok(true), Ok(false))
        );
        let stable_folder = icons.join(STABLE_THEME);
        let made_folder = icons.join(inherited_theme(&stable_folder).unwrap());
        assert!(
            !icons.join("ostrobar-cursor-old").exists()
                && stable_folder.join("hyprcursors/left_ptr.hlc").is_file()
        );
        let file = fs::read(made_folder.join("cursors/default")).unwrap();
        let number_at = |offset: usize| u32::from_le_bytes(file[offset..offset + 4].try_into().unwrap());
        assert_eq!((&file[..4], number_at(12), number_at(20)), (&b"Xcur"[..], 8, 20));
        // The second picture has the size 24. The position of its tip is rounded down to a whole pixel, as in
        // Bibata's own cursors. The colours are in the order blue, green, red.
        let second_picture = number_at(16 + 12 + 8) as usize;
        assert_eq!(
            (number_at(second_picture + 16), number_at(second_picture + 24), number_at(second_picture + 28)),
            (24, 5, 1)
        );
        assert_eq!(file[second_picture + 36 + 4 * 300..][..4], [0, 0x80, 0xff, 0xff]);
        let wait_file = fs::read(made_folder.join("cursors/wait")).unwrap();
        assert_eq!(u32::from_le_bytes(wait_file[12..16].try_into().unwrap()), 16);
        let zip_test = Command::new("python3")
            .args(["-m", "zipfile", "-t"])
            .arg(made_folder.join("hyprcursors/wait.hlc"))
            .output();
        assert!(
            zip_test.is_ok_and(|output| String::from_utf8_lossy(&output.stdout).contains("Done")),
            "a ZIP that's whole"
        );

        theme_request.cursor.theme = "Nowhere".into();
        assert!(update_files(&home.desk, Some(&theme_request)).is_err() && made_folder.exists());
        theme_request.cursor.theme = "Mine".into();
        assert_eq!(update_files(&home.desk, Some(&theme_request)), Ok(true));
        assert!(!made_folder.exists() && !stable_folder.join("manifest.hl").exists());
        assert_eq!(inherited_theme(&stable_folder).as_deref(), Some("Mine"));
        assert_eq!((update_files(&home.desk, None), update_files(&home.desk, None)), (Ok(true), Ok(false)));
        assert!(!stable_folder.exists() && icons.join("Mine").exists());
    }

    #[test]
    fn the_bars_own_cursor_is_used_if_the_chosen_one_is_not_installed() {
        let home = home_with_drawings("missing");
        let mut theme_request = sample_theme_request("nord/dark", false, "#ff8000");
        theme_request.cursor.theme = "Nowhere".into();
        assert!(update_files(&home.desk, Some(&theme_request)).unwrap_err().contains("Nowhere"));
        let commands = home.desk.commands.take();
        assert!(commands.iter().any(|command| command.starts_with("hyprctl setcursor")), "{commands:?}");
    }

    #[test]
    fn a_test_downloads_nothing() {
        let mut home = TestHome::new("nofetch");
        home.desk.templates = home.folder.join("none");
        let result = update_files(&home.desk, Some(&sample_theme_request("nord/dark", false, "#ff8000")));
        // A download that was tried and failed has another error.
        assert!(
            matches!(&result, Err(problem) if problem.contains("only the user's own desktop")),
            "{result:?}"
        );
    }
}
