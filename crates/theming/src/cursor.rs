//! The mouse pointer. It is Bibata's SVG drawings in the theme's colours, both as vectors for Hyprland
//! (hyprcursor) and as pictures for apps that draw the pointer themselves (XCursor). It can also be an
//! installed pointer theme, used as it is.
//!
//! Bibata (GPL-3.0) isn't included with the bar. It is downloaded the first time it is needed. If there is a
//! copy in `theming/cursor/`, that one is used instead.

use crate::{
    desk::{Desk, Done, read, remove, write},
    order::Order,
};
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
const COMMIT: &str = "ddb09273cde49faeb6a32282660ff4293f52d6e0";
const ARCHIVE: &str = "https://codeload.github.com/ful1e5/Bibata_Cursor/tar.gz/";
const CONFIG: &str = "configs/normal/x.build.toml";
/// The folders with the drawings. They are for the rounded pointer for right-handed users.
const GROUPS: [&str; 4] =
    ["svg/groups/shared", "svg/groups/hand", "svg/groups/modern", "svg/groups/modern-arrow"];

/// The name of a pointer theme that stays the same, whatever colours it has. Hyprland is told this name at
/// login.
const STABLE: &str = "ostrobar-cursor";
const BEFORE: &str = "cursor-before";
/// The file in the runtime folder with the name of the theme that this login session has been told about.
const TOLD: &str = "ostrobar-cursor";
const USUAL: &str = "Adwaita";
const USUAL_SIZE: &str = "24";
/// The sizes of the pictures: the usual ones, and those for screens with a scale from 1.25 to 4.
const SIZES: [u32; 8] = [20, 24, 28, 32, 40, 48, 64, 96];
/// The width of a drawing. The position of the pointer's tip is given on this scale.
const DRAWN: f64 = 256.0;
/// A version number to increase when the pointers are made in another way, so that they are made again.
const MADE: u32 = 1;
/// The position of each hue on the colour wheel, in degrees.
const HUES: [(&str, f64); 7] = [
    ("red", 0.0),
    ("orange", 30.0),
    ("yellow", 55.0),
    ("green", 120.0),
    ("aqua", 165.0),
    ("blue", 210.0),
    ("purple", 285.0),
];

type Rgb = [u8; 3];

pub fn files(desk: &Desk, order: Option<&Order>) -> Done {
    let icons = desk.data.join("icons");
    let stable = icons.join(STABLE);
    let Some(order) = order else {
        let was = stable.exists();
        tidy(&icons, None)?;
        remove_folder(&stable)?;
        return Ok(was);
    };
    let named = order.cursor.theme.trim();
    let is_there = named.is_empty() || installed(desk, named);
    if !named.is_empty() && is_there {
        let changed = settle(&stable, named, false)?;
        tidy(&icons, None)?;
        return Ok(changed | is_news(desk, named)?);
    }
    let paint = Paint::new(order)?;
    let name = paint.name();
    let mut changed = false;
    if !icons.join(&name).join("index.theme").exists() {
        make(&source(desk)?, &icons.join(&name), &name, &paint)?;
        changed = true;
    }
    changed |= settle(&stable, &name, true)?;
    tidy(&icons, Some(&name))?;
    changed |= is_news(desk, &name)?;
    if is_there { Ok(changed) } else { Err(format!("no cursor theme \"{named}\": the bar's own instead")) }
}

/// Tells Hyprland, and GTK, whose apps draw the pointer themselves.
pub fn tell(desk: &Desk, order: Option<&Order>) {
    let kept = desk.out.join(BEFORE);
    let name = match order {
        Some(_) => inherits(&desk.data.join("icons").join(STABLE)),
        None => read(&kept).ok().map(|name| name.trim().to_owned()).filter(|name| !name.is_empty()),
    };
    let name = name.unwrap_or_else(|| USUAL.into());
    let size = desk.ask(&["gsettings", "get", "org.gnome.desktop.interface", "cursor-size"]);
    let size = size.or_else(|| env::var("XCURSOR_SIZE").ok());
    let size = size.filter(|size| size.parse::<u32>().is_ok_and(|size| size > 0));
    desk.run(&["hyprctl", "setcursor", &name, size.as_deref().unwrap_or(USUAL_SIZE)]);
    desk.run(&["gsettings", "set", "org.gnome.desktop.interface", "cursor-theme", &name]);
    if let Some(told) = desk.runtime.as_ref().filter(|_| desk.live).map(|folder| folder.join(TOLD)) {
        // If this can't be written, the pointer is just set once more at the next start.
        _ = if order.is_some() { write(&told, &name) } else { remove(&told) };
    }
    if order.is_none() {
        _ = remove(&kept);
    }
}

/// Whether this login session hasn't been told about this pointer theme. The first time, this also saves
/// which pointer the user had before the bar's.
fn is_news(desk: &Desk, name: &str) -> Done {
    let kept = desk.out.join(BEFORE);
    if !desk.live {
        return Ok(false);
    }
    if !kept.exists() {
        let said = desk.ask(&["gsettings", "get", "org.gnome.desktop.interface", "cursor-theme"]);
        let said = said.map(|said| said.trim_matches('\'').to_owned());
        let mut before = said.into_iter().chain(env::var("XCURSOR_THEME").ok());
        let before = before.find(|name| !name.is_empty() && !name.starts_with(STABLE));
        write(&kept, before.as_deref().unwrap_or(USUAL))?;
    }
    let told = desk.runtime.as_ref().map(|folder| read(&folder.join(TOLD))).transpose()?;
    Ok(told.as_deref() != Some(name))
}

/// Makes the theme with the fixed name point to this one. `vectors` tells whether the theme has vectors too.
/// They need a link of their own, because "Inherits" doesn't work for them.
fn settle(stable: &Path, name: &str, vectors: bool) -> Done {
    let index =
        format!("[Icon Theme]\nName={STABLE}\nComment=The cursor ostrobar has chosen\nInherits={name}\n");
    let mut changed = write(&stable.join("index.theme"), &index)?;
    let (manifest, link) = (stable.join("manifest.hl"), stable.join("hyprcursors"));
    let to = Path::new("..").join(name).join("hyprcursors");
    if !vectors {
        return Ok(changed | remove(&manifest)? | remove(&link)?);
    }
    changed |= write(&manifest, &self::manifest(STABLE))?;
    if fs::read_link(&link).ok().as_ref() != Some(&to) {
        remove(&link)?;
        std::os::unix::fs::symlink(&to, &link).map_err(wrong(&link))?;
        changed = true;
    }
    Ok(changed)
}

fn inherits(theme: &Path) -> Option<String> {
    let index = read(&theme.join("index.theme")).ok()?;
    index.lines().find_map(|line| line.strip_prefix("Inherits=")).map(Into::into)
}

/// Removes the pointer themes that were made earlier, except `keep`.
fn tidy(icons: &Path, keep: Option<&str>) -> Result<(), String> {
    for one in icons.read_dir().into_iter().flatten().flatten() {
        let name = one.file_name().to_string_lossy().into_owned();
        let is_made = name.strip_prefix(STABLE).is_some_and(|rest| rest.starts_with('-'));
        if is_made && Some(name.as_str()) != keep {
            remove_folder(&one.path())?;
        }
    }
    Ok(())
}

fn remove_folder(path: &Path) -> Result<(), String> {
    match fs::remove_dir_all(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(wrong(path)(e)),
        _ => Ok(()),
    }
}

fn wrong(path: &Path) -> impl Fn(io::Error) -> String {
    move |e| format!("{}: {e}", path.display())
}

fn installed(desk: &Desk, name: &str) -> bool {
    let shared = env::var("XDG_DATA_DIRS").ok().filter(|dirs| !dirs.is_empty());
    let shared = shared.unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let shared = shared.split(':').map(|folder| Path::new(folder).join("icons"));
    let mut all = [desk.data.join("icons"), desk.home.join(".icons")].into_iter().chain(shared);
    !name.contains('/')
        && all.any(|icons| ["cursors", "manifest.hl"].iter().any(|has| icons.join(name).join(has).exists()))
}

/// Returns the folder with the SVG drawings, and downloads them if they aren't there.
fn source(desk: &Desk) -> Result<PathBuf, String> {
    let (shipped, kept) = (desk.templates.join("cursor"), desk.data.join("ostrobar/cursor"));
    let is_there = |folder: &&PathBuf| folder.join(CONFIG).is_file();
    if let Some(folder) = [&shipped, &kept].into_iter().find(is_there) {
        return Ok(folder.clone());
    }
    if !desk.live {
        return Err("Bibata's SVGs aren't there, and only the user's own desktop fetches them".into());
    }
    let new = kept.with_extension("new");
    remove_folder(&new)?;
    fs::create_dir_all(&new).map_err(wrong(&new))?;
    let done = fetch(&new);
    let done = done.and_then(|()| {
        remove_folder(&kept)?;
        fs::rename(&new, &kept).map_err(wrong(&kept))
    });
    if let Err(e) = done {
        _ = remove_folder(&new);
        return Err(format!("Bibata's SVGs can't be fetched: {e}"));
    }
    Ok(kept)
}

/// Downloads Bibata, and unpacks only its licence and the parts that are used.
fn fetch(into: &Path) -> Result<(), String> {
    let archive = into.join("bibata.tar.gz");
    web::save(&format!("{ARCHIVE}{COMMIT}"), &web::agent("theme"), &archive).map_err(|e| e.to_string())?;
    let mut tar = Command::new("tar");
    tar.args(["--extract", "--gzip", "--strip-components=1", "--wildcards", "--file"]).arg(&archive);
    tar.arg("--directory").arg(into);
    tar.args(["LICENSE", CONFIG].iter().chain(&GROUPS).map(|part| format!("*/{part}")));
    let done = tar.output().map_err(|e| format!("tar: {e}"))?;
    if !done.status.success() {
        return Err(format!("tar: {}", String::from_utf8_lossy(&done.stderr).trim()));
    }
    remove(&archive).map(|_| ())
}

/// A pointer shape: its drawings in order, the position of its tip, and its other names.
#[derive(Debug, Clone, Default, PartialEq)]
struct Shape {
    name: String,
    drawings: Vec<PathBuf>,
    /// The position of the tip, as a share of the drawing's width and height.
    point: (f64, f64),
    /// How long each drawing is shown in an animation, in ms.
    delay: u32,
    names: Vec<String>,
}

/// Reads the shapes from Bibata's build file. It has a table for each pointer, with only the values that
/// differ from the usual ones.
fn shapes(folder: &Path) -> Result<Vec<Shape>, String> {
    let text = read(&folder.join(CONFIG))?;
    let usual = Shape { point: (0.5, 0.5), delay: 40, ..Shape::default() };
    let mut all: Vec<Shape> = Vec::new();
    for table in text.split("\n[cursors.").skip(1) {
        let Some((name, text)) = table.split_once(']') else { continue };
        if name == "fallback_settings" {
            continue;
        }
        let quoted = |text: &str| -> Vec<String> {
            let parts: Vec<_> = text.split(['"', '\'']).collect();
            parts.chunks(2).filter_map(|two| two.get(1)).map(|part| (*part).to_owned()).collect()
        };
        // A list can continue on several lines.
        let value = |key: &str| {
            let after = text.split_once(&format!("\n{key} = "))?.1;
            Some(if after.starts_with('[') { after.split(']').next()? } else { after.lines().next()? })
        };
        let place = |key: &str, usual: f64| {
            value(key).and_then(|at| at.trim().parse::<f64>().ok()).map_or(usual, |at| at / DRAWN)
        };
        let picture = value("png").and_then(|png| quoted(png).pop()).unwrap_or_default();
        let picture = picture.trim_end_matches(".png").trim_end_matches("-*");
        let drawings = drawings(folder, picture);
        if drawings.is_empty() {
            return Err(format!("Bibata's SVGs: none for {name}"));
        }
        let own = value("x11_name").and_then(|name| quoted(name).pop());
        all.push(Shape {
            name: own.unwrap_or_else(|| name.into()),
            drawings,
            point: (place("x_hotspot", usual.point.0), place("y_hotspot", usual.point.1)),
            names: value("x11_symlinks").map(quoted).unwrap_or_default(),
            ..usual.clone()
        });
    }
    let is_name = |name: &String| !name.is_empty() && !name.contains('/') && !name.starts_with('.');
    let named = all.iter().all(|shape| is_name(&shape.name) && shape.names.iter().all(is_name));
    if all.is_empty() || !named { Err(format!("{CONFIG} can't be read")) } else { Ok(all) }
}

fn drawings(folder: &Path, name: &str) -> Vec<PathBuf> {
    for group in GROUPS {
        let one = folder.join(group).join(name);
        let file = one.with_file_name(format!("{name}.svg"));
        if file.is_file() {
            return vec![file];
        }
        let many = one.read_dir().into_iter().flatten().flatten().map(|file| file.path());
        let mut many: Vec<_> = many.filter(|path| path.extension().is_some_and(|is| is == "svg")).collect();
        if !many.is_empty() {
            many.sort();
            return many;
        }
    }
    Vec::new()
}

/// The colours that the pointers are made in.
#[derive(Hash)]
struct Paint {
    body: Rgb,
    outline: Rgb,
    hues: Vec<(&'static str, Rgb)>,
}

impl Paint {
    fn new(order: &Order) -> Result<Self, String> {
        let one = |own: &str, usual: &str| {
            let own = own.trim();
            let hex = own.strip_prefix('#').filter(|hex| hex.len() == 6).and_then(hex);
            hex.map_or_else(|| order.rgb(own).or_else(|_| order.rgb(usual)), Ok)
        };
        let hues = HUES.iter().filter_map(|(name, _)| Some((*name, order.rgb(name).ok()?))).collect();
        Ok(Self {
            body: one(&order.cursor.color, "accent")?,
            outline: one(&order.cursor.outline, "text")?,
            hues,
        })
    }

    /// Returns the name of the pointer theme. The same colours always give the same name.
    fn name(&self) -> String {
        let mut hasher = DefaultHasher::new();
        (MADE, COMMIT, SIZES, self).hash(&mut hasher);
        format!("{STABLE}-{:x}", hasher.finish())
    }

    /// Returns a drawing in these colours. In Bibata's drawings, green is the body, blue is its outline and
    /// red is the area behind the spinner.
    fn drawing(&self, svg: &str) -> String {
        let (mut out, mut rest) = (String::with_capacity(svg.len()), svg);
        while let Some((before, after)) = rest.split_once('#') {
            out += before;
            out.push('#');
            rest = after;
            let Some(color) =
                after.get(..6).filter(|_| !after[6..].starts_with(|c: char| c.is_ascii_hexdigit()))
            else {
                continue;
            };
            let Some(color) = hex(color) else { continue };
            let [r, g, b] = match color {
                [0, 255, 0] | [255, 0, 0] => self.body,
                [0, 0, 255] => self.outline,
                other => self.like(other),
            };
            out += &format!("{r:02X}{g:02X}{b:02X}");
            rest = &after[6..];
        }
        out += rest;
        let said = |[r, g, b]: Rgb| format!("\"#{r:02X}{g:02X}{b:02X}\"");
        out.replace("\"white\"", &said(self.outline)).replace("\"black\"", &said(self.body))
    }

    /// Returns the colour to use for another colour in a drawing. A grey becomes a mix of the body, which
    /// stands for black, and the outline, which stands for white. Any other colour becomes the nearest hue of
    /// the theme.
    fn like(&self, color: Rgb) -> Rgb {
        let [r, g, b] = color.map(|part| f64::from(part) / 255.0);
        let (most, least) = (r.max(g).max(b), r.min(g).min(b));
        let (light, spread) = (f64::midpoint(most, least), most - least);
        let mixed = |a: Rgb, b: Rgb, share: f64| {
            [0, 1, 2].map(|i| (f64::from(a[i]) * (1.0 - share) + f64::from(b[i]) * share).round() as u8)
        };
        let grey = mixed(self.body, self.outline, light);
        if spread == 0.0 {
            return grey;
        }
        let strong = spread / (1.0 - (2.0 * light - 1.0).abs());
        let sixth = if most == r {
            ((g - b) / spread).rem_euclid(6.0)
        } else if most == g {
            (b - r) / spread + 2.0
        } else {
            (r - g) / spread + 4.0
        };
        let far = |name: &str| {
            let at = HUES.iter().find(|(its, _)| *its == name).map_or(0.0, |(_, at)| *at);
            let way = (at - sixth * 60.0).abs();
            way.min(360.0 - way)
        };
        let nearest = self.hues.iter().min_by(|a, b| far(a.0).total_cmp(&far(b.0)));
        // A faint colour is only changed partly.
        nearest.map_or(grey, |(_, hue)| mixed(grey, *hue, ((strong - 0.15) / 0.25).clamp(0.0, 1.0)))
    }
}

fn hex(text: &str) -> Option<Rgb> {
    let all = u32::from_str_radix(text, 16).ok().filter(|_| text.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let [_, r, g, b] = all.to_be_bytes();
    Some([r, g, b])
}

fn manifest(name: &str) -> String {
    format!(
        "name = {name}\ndescription = Bibata in ostrobar's theme\nversion = {MADE}\ncursors_directory = hyprcursors\n"
    )
}

/// Makes the whole pointer theme. It is put in its place when it is complete.
fn make(from: &Path, to: &Path, name: &str, paint: &Paint) -> Result<(), String> {
    let new = to.with_extension("new");
    remove_folder(&new)?;
    let (vectors, pictures) = (new.join("hyprcursors"), new.join("cursors"));
    for folder in [&vectors, &pictures] {
        fs::create_dir_all(folder).map_err(wrong(folder))?;
    }
    let left = Mutex::new(shapes(from)?);
    let work = || -> Result<(), String> {
        loop {
            let next = left.lock().map_err(|e| e.to_string())?.pop();
            let Some(shape) = next else { return Ok(()) };
            one(&shape, paint, &vectors, &pictures)?;
        }
    };
    let many = thread::available_parallelism().map_or(1, usize::from);
    let done = thread::scope(|scope| {
        let all: Vec<_> = (0..many).map(|_| scope.spawn(work)).collect();
        all.into_iter()
            .try_for_each(|one| one.join().unwrap_or_else(|_| Err("a cursor can't be drawn".into())))
    });
    done?;
    write(&new.join("manifest.hl"), &manifest(name))?;
    let licence =
        "Bibata by Abdulkaiz Khatri, https://github.com/ful1e5/Bibata_Cursor, GPL-3.0, in other colours";
    write(&new.join("index.theme"), &format!("[Icon Theme]\nName={name}\nComment={licence}\n"))?;
    remove_folder(to)?;
    fs::rename(&new, to).map_err(wrong(to))
}

fn one(shape: &Shape, paint: &Paint, vectors: &Path, pictures: &Path) -> Result<(), String> {
    let drawings = shape.drawings.iter().map(|path| Ok(paint.drawing(&read(path)?)));
    let drawings = drawings.collect::<Result<Vec<_>, String>>()?;
    let file = vectors.join(format!("{}.hlc", shape.name));
    fs::write(&file, packed(shape, &drawings)).map_err(wrong(&file))?;
    let file = pictures.join(&shape.name);
    fs::write(&file, drawn(shape, &drawings).map_err(|e| format!("{}: {e}", shape.name))?)
        .map_err(wrong(&file))?;
    for name in &shape.names {
        let link = pictures.join(name);
        std::os::unix::fs::symlink(&shape.name, &link).map_err(wrong(&link))?;
    }
    Ok(())
}

/// Returns a shape in hyprcursor's format, which is a ZIP file with the drawings and a description of them.
fn packed(shape: &Shape, drawings: &[String]) -> Vec<u8> {
    let (x, y) = shape.point;
    let mut meta = format!("resize_algorithm = bilinear\nhotspot_x = {x:.4}\nhotspot_y = {y:.4}\n");
    for name in &shape.names {
        meta += &format!("define_override = {name}\n");
    }
    let names: Vec<_> = (1..=drawings.len()).map(|i| format!("{i:02}.svg")).collect();
    for name in &names {
        // The size 0 means that the drawing fits every size.
        meta += &match drawings.len() {
            1 => format!("define_size = 0, {name}\n"),
            _ => format!("define_size = 0, {name}, {}\n", shape.delay),
        };
    }
    let mut all = vec![("meta.hl", meta.as_str())];
    all.extend(names.iter().map(String::as_str).zip(drawings.iter().map(String::as_str)));
    zip(&all)
}

/// Returns a ZIP file with these files, without compression.
fn zip(files: &[(&str, &str)]) -> Vec<u8> {
    const NEEDS: u16 = 20;
    // The date 1980-01-01, which is the earliest that a ZIP file can have.
    const DAY: u32 = 0x0021_0000;
    let (mut out, mut list) = (Vec::new(), Vec::new());
    for (name, text) in files {
        let (at, long) = (out.len() as u32, text.len() as u32);
        let mut about = Vec::new();
        about.extend(NEEDS.to_le_bytes());
        about.extend([0; 4]);
        about.extend(DAY.to_le_bytes());
        for number in [crc32fast::hash(text.as_bytes()), long, long] {
            about.extend(number.to_le_bytes());
        }
        about.extend((name.len() as u32).to_le_bytes());
        out.extend(b"PK\x03\x04");
        out.extend(&about);
        out.extend(name.bytes().chain(text.bytes()));
        list.extend(b"PK\x01\x02");
        list.extend(NEEDS.to_le_bytes());
        list.extend(&about);
        list.extend([0; 10]);
        list.extend(at.to_le_bytes());
        list.extend(name.bytes());
    }
    let (count, at) = (files.len() as u16, out.len() as u32);
    out.extend(&list);
    out.extend(b"PK\x05\x06\0\0\0\0");
    out.extend([count.to_le_bytes(), count.to_le_bytes()].concat());
    out.extend([(list.len() as u32).to_le_bytes(), at.to_le_bytes()].concat());
    out.extend([0; 2]);
    out
}

/// Returns a shape in XCursor's format, with every drawing in every size.
fn drawn(shape: &Shape, drawings: &[String]) -> Result<Vec<u8>, String> {
    const PICTURE: u32 = 0xfffd_0002;
    const HEAD: u32 = 16;
    const ENTRY: u32 = 12;
    const ABOUT: u32 = 36;
    let (options, resolvers) = (usvg::Options::default(), usvg::Resolvers::default());
    let trees = drawings.iter().map(|svg| usvg::Tree::from_str(svg, &options, &resolvers));
    let trees = trees.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;
    let count = (trees.len() * SIZES.len()) as u32;
    let mut out = Vec::new();
    let put = |out: &mut Vec<u8>, all: &[u32]| all.iter().for_each(|number| out.extend(number.to_le_bytes()));
    out.extend(b"Xcur");
    put(&mut out, &[HEAD, 0x1_0000, count]);
    let mut at = HEAD + ENTRY * count;
    for size in SIZES {
        for _ in &trees {
            put(&mut out, &[PICTURE, size, at]);
            at += ABOUT + 4 * size * size;
        }
    }
    for size in SIZES {
        let place = |share: f64| (share * f64::from(size)) as u32;
        for tree in &trees {
            put(&mut out, &[ABOUT, PICTURE, size, 1, size, size, place(shape.point.0), place(shape.point.1)]);
            put(&mut out, &[shape.delay]);
            let mut picture = Pixmap::new(size, size).ok_or("no room for a picture")?;
            let scale = |long: f32| size as f32 / long;
            let scale = Transform::from_scale(scale(tree.size().width()), scale(tree.size().height()));
            resvg::render(tree, scale, &mut picture.as_mut());
            // In both formats, the colours are already multiplied by the alpha value.
            for dot in picture.pixels() {
                out.write_all(&[dot.blue(), dot.green(), dot.red(), dot.alpha()])
                    .map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::{desk::tests::Home, order::tests::order};

    const ONE: &str = r##"<svg width="256" height="256" viewBox="0 0 256 256" xmlns="http://www.w3.org/2000/svg">
<rect width="256" height="256" fill="#00FF00"/><g filter="url(#a)"/><path d="M0 0" stroke="#0000FF" fill="white"/></svg>"##;

    /// Returns a home folder with simple drawings, arranged in the same way as Bibata's.
    fn with_drawings(name: &str) -> Home {
        let mut home = Home::new(name);
        home.0.templates = home.1.join("templates");
        let folder = home.0.templates.join("cursor");
        let text = "[cursors]\n[cursors.fallback_settings]\nx_hotspot = 128\ny_hotspot = 128\nx11_delay = 40\n\n\
            [cursors.arrow]\npng = 'arrow.png'\nx_hotspot = 55\ny_hotspot = 17\nx11_name = 'left_ptr'\nx11_symlinks = [\n  \
            \"default\",\n  'top_left_arrow'\n]\n\n[cursors.wait]\npng = 'wait-*.png'\nx11_name = 'wait'\n";
        write(&folder.join(CONFIG), text).unwrap();
        for file in ["modern/arrow.svg", "shared/wait/wait-02.svg", "shared/wait/wait-01.svg"] {
            write(&folder.join("svg/groups").join(file), ONE).unwrap();
        }
        home
    }

    #[test]
    fn what_bibata_says_of_each() {
        let home = with_drawings("shapes");
        let all = shapes(&home.0.templates.join("cursor")).unwrap();
        let [arrow, wait] = &all[..] else { panic!("{all:?}") };
        assert_eq!((arrow.name.as_str(), arrow.point), ("left_ptr", (55.0 / 256.0, 17.0 / 256.0)));
        assert_eq!(arrow.names, ["default", "top_left_arrow"]);
        assert_eq!((wait.point, wait.delay, wait.drawings.len()), ((0.5, 0.5), 40, 2));
        assert!(wait.drawings[0].ends_with("wait-01.svg") && wait.names.is_empty());
        assert!(shapes(&home.1).is_err());
    }

    #[test]
    fn the_themes_colours_or_your_own() {
        let mut order = order("nord/dark", false, "#ff8000");
        order.colors.insert("text".into(), "#ffffff".into());
        let paint = Paint::new(&order).unwrap();
        let drawing = paint.drawing(ONE);
        assert!(
            drawing.contains("fill=\"#FF8000\"") && drawing.contains("stroke=\"#FFFFFF\" fill=\"#FFFFFF\"")
        );
        assert!(drawing.contains("url(#a)"));
        order.colors.insert("blue".into(), "#0000aa".into());
        order.cursor.color = "#000000".into();
        order.cursor.outline = "nonsense".into();
        let own = Paint::new(&order).unwrap();
        assert_eq!((own.body, own.outline), ([0; 3], [255; 3]));
        assert_eq!((own.like([0x32, 0xA0, 0xDA]), own.like([128; 3])), ([0, 0, 0xaa], [128; 3]));
        assert_ne!(own.name(), paint.name());
    }

    #[test]
    fn made_kept_and_taken_away() {
        let home = with_drawings("cursor");
        let icons = home.0.data.join("icons");
        fs::create_dir_all(icons.join("ostrobar-cursor-old")).unwrap();
        fs::create_dir_all(icons.join("Mine/cursors")).unwrap();
        let mut order = order("nord/dark", false, "#ff8000");
        assert_eq!((files(&home.0, Some(&order)), files(&home.0, Some(&order))), (Ok(true), Ok(false)));
        let stable = icons.join(STABLE);
        let made = icons.join(inherits(&stable).unwrap());
        assert!(
            !icons.join("ostrobar-cursor-old").exists() && stable.join("hyprcursors/left_ptr.hlc").is_file()
        );
        let file = fs::read(made.join("cursors/default")).unwrap();
        let number = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap());
        assert_eq!((&file[..4], number(12), number(20)), (&b"Xcur"[..], 8, 20));
        // The second picture has the size 24. The position of its tip is rounded down to a whole pixel, as in
        // Bibata's own pointers. The colours are in the order blue, green, red.
        let second = number(16 + 12 + 8) as usize;
        assert_eq!((number(second + 16), number(second + 24), number(second + 28)), (24, 5, 1));
        assert_eq!(file[second + 36 + 4 * 300..][..4], [0, 0x80, 0xff, 0xff]);
        let wait = fs::read(made.join("cursors/wait")).unwrap();
        assert_eq!(u32::from_le_bytes(wait[12..16].try_into().unwrap()), 16);
        let list = Command::new("python3")
            .args(["-m", "zipfile", "-t"])
            .arg(made.join("hyprcursors/wait.hlc"))
            .output();
        assert!(
            list.is_ok_and(|list| String::from_utf8_lossy(&list.stdout).contains("Done")),
            "a ZIP that's whole"
        );

        order.cursor.theme = "Nowhere".into();
        assert!(files(&home.0, Some(&order)).is_err() && made.exists());
        order.cursor.theme = "Mine".into();
        assert_eq!(files(&home.0, Some(&order)), Ok(true));
        assert!(!made.exists() && !stable.join("manifest.hl").exists());
        assert_eq!(inherits(&stable).as_deref(), Some("Mine"));
        assert_eq!((files(&home.0, None), files(&home.0, None)), (Ok(true), Ok(false)));
        assert!(!stable.exists() && icons.join("Mine").exists());
    }

    #[test]
    fn a_test_fetches_nothing() {
        let mut home = Home::new("nofetch");
        home.0.templates = home.1.join("none");
        assert!(files(&home.0, Some(&order("nord/dark", false, "#ff8000"))).is_err());
    }
}
