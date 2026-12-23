//! The wallpaper, which hyprpaper shows. It is the picture of an automation, the user's own, the theme's, or
//! a gradient in the theme's colours. The link `wallpaper` leads to the picture that is in use.
//! hyprpaper.conf uses that link, so the right picture is shown from login.

use crate::{
    desk::{Desk, Done, is_installed, read, remove, write},
    order::Order,
};
use ostrobar_pill::web;
use serde_json::Value as Json;
use std::{
    ffi::OsStr,
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

const LINK: &str = "wallpaper";
/// The file extensions of pictures, and the bytes that a picture starts with. The bytes are checked because a
/// server may send a page with an error message instead of a picture.
const KINDS: [&str; 7] = ["png", "jpg", "jpeg", "webp", "jxl", "bmp", "avif"];
const BEGINS: [(usize, &[u8]); 7] = [
    (0, b"\x89PNG"),
    (0, b"\xff\xd8\xff"),
    (8, b"WEBP"),
    (0, b"\xff\x0a"),
    (4, b"JXL "),
    (0, b"BM"),
    (4, b"ftypavif"),
];
/// The size of a gradient when the size of the screens isn't known.
const USUAL_SCREEN: (u32, u32) = (2560, 1600);
/// How much of the accent colour there is in the middle of a gradient, from 0 to 1.
const GLOW: f64 = 0.27;

/// Sets the wallpaper. This always gets the order. If the wallpaper is left out of the theme, the user's
/// "default" picture is used.
pub fn files(desk: &Desk, order: Option<&Order>) -> Done {
    let Some(order) = order.filter(|_| is_installed("hyprpaper") || !desk.live) else { return Ok(false) };
    let mut wrong = Vec::new();
    let Some(picture) = choose(desk, order, &mut wrong)? else {
        return if wrong.is_empty() { Ok(false) } else { Err(wrong.join("; ")) };
    };
    let picture = fs::canonicalize(&picture).map_err(|e| format!("{}: {e}", picture.display()))?;
    let link = desk.out.join(LINK);
    let mut changed = false;
    if fs::read_link(&link).ok().as_ref() != Some(&picture) {
        desk.link_anew_to(&link, &picture)?;
        changed = true;
    }
    tidy(&desk.out, &picture)?;
    // hyprpaper may have started with another picture, or with none.
    if let Some(shown) = desk.ask(&["hyprctl", "hyprpaper", "listactive"]) {
        let shown = shown.lines().filter_map(|line| line.split_once(": ")).map(|(_, path)| path.trim());
        let shown: Vec<_> = shown.filter(|path| path.starts_with('/')).collect();
        changed |= shown.is_empty() || shown.iter().any(|path| Path::new(path) != picture);
    }
    if wrong.is_empty() {
        return Ok(changed);
    }
    if changed {
        tell(desk, Some(order));
    }
    Err(wrong.join("; "))
}

pub fn tell(desk: &Desk, _: Option<&Order>) {
    if let Ok(picture) = fs::read_link(desk.out.join(LINK)) {
        desk.run(&["hyprctl", "hyprpaper", "wallpaper", &format!(",{}", picture.display())]);
    }
}

/// Chooses the picture. If one that is named doesn't exist, that is added to `wrong`, and the next one is
/// tried.
fn choose(desk: &Desk, order: &Order, wrong: &mut Vec<String>) -> Result<Option<PathBuf>, String> {
    let own = &order.wallpaper.pictures;
    let follows = order.follows("wallpaper");
    let scheme = order.theme.split('/').next().unwrap_or_default();
    let keys = [order.theme.as_str(), scheme, order.scheme(), "default"];
    let keys = keys.into_iter().filter(|key| follows || *key == "default");
    let named = keys.filter_map(|key| Some((key, own.get(key)?.as_str()?)));
    let now = order.wallpaper.now.as_deref().filter(|_| follows).map(|path| ("automations", path));
    for (key, path) in now.into_iter().chain(named).filter(|(_, path)| !path.trim().is_empty()) {
        match pick(&desk.home, path.trim(), &order.theme) {
            Some(picture) => return Ok(Some(picture)),
            None => wrong.push(format!("no picture at {path} ({key})")),
        }
    }
    if !follows {
        return Ok(None);
    }
    match themes(desk, order) {
        Ok(Some(picture)) => return Ok(Some(picture)),
        Ok(None) => {}
        Err(e) => wrong.push(e),
    }
    gradient(desk, order).map(Some)
}

/// Returns the picture at a path. If the path is a folder, it is one of the pictures in it, and always the
/// same one for the same theme.
fn pick(home: &Path, path: &str, theme: &str) -> Option<PathBuf> {
    let path = path.strip_prefix("~/").map_or_else(|| PathBuf::from(path), |rest| home.join(rest));
    if !path.is_dir() {
        return path.is_file().then_some(path);
    }
    let mut all: Vec<_> = path.read_dir().ok()?.flatten().map(|file| file.path()).collect();
    all.retain(|file| file.is_file() && file.extension().is_some_and(is_kind));
    all.sort();
    let at = theme.chars().map(|c| c as usize).sum::<usize>().checked_rem(all.len())?;
    Some(all.swap_remove(at))
}

fn is_kind(end: &OsStr) -> bool {
    KINDS.iter().any(|kind| end.eq_ignore_ascii_case(kind))
}

/// Returns the theme's own picture. It is downloaded the first time, and again if the theme gets another
/// address.
fn themes(desk: &Desk, order: &Order) -> Result<Option<PathBuf>, String> {
    let url = match &order.wallpaper.theme {
        Json::String(url) => url.as_str(),
        more => more["url"].as_str().unwrap_or_default(),
    };
    if url.is_empty() {
        return Ok(None);
    }
    if !url.starts_with("https://") {
        return Err(format!("the theme's \"{url}\" isn't an https:// address"));
    }
    let end = Path::new(url.split(['?', '#']).next().unwrap_or_default()).extension();
    let end = end.filter(|end| is_kind(end)).and_then(OsStr::to_str).unwrap_or("jpg").to_lowercase();
    let file = desk.data.join("ostrobar/wallpapers").join(format!("{}.{end}", order.theme.replace('/', "-")));
    let from = file.with_extension(format!("{end}.url"));
    if file.is_file() && read(&from)?.trim() == url {
        return Ok(Some(file));
    }
    if !desk.live {
        return Ok(None);
    }
    let new = file.with_extension("new");
    let fetched = fs::create_dir_all(file.parent().unwrap_or(&desk.data))
        .map_err(|e| e.to_string())
        .and_then(|()| web::save(url, &web::agent("theme"), &new).map_err(|e| e.to_string()))
        .and_then(|()| if is_picture(&new) { Ok(()) } else { Err("it isn't a picture".into()) })
        .and_then(|()| fs::rename(&new, &file).map_err(|e| e.to_string()));
    if let Err(e) = fetched {
        _ = remove(&new);
        // The picture that was downloaded before is used, if there is one.
        return if file.is_file() {
            Ok(Some(file))
        } else {
            Err(format!("the theme's picture can't be fetched: {e}"))
        };
    }
    write(&from, &format!("{url}\n"))?;
    Ok(Some(file))
}

fn is_picture(file: &Path) -> bool {
    let mut start = [0; 16];
    let read = fs::File::open(file).and_then(|mut file| file.read_exact(&mut start));
    read.is_ok() && BEGINS.iter().any(|(at, is)| start[*at..].starts_with(is))
}

/// Makes a gradient from one corner to the other, from the colour of raised surfaces to the background
/// colour, with a glow of the accent colour in the middle.
fn gradient(desk: &Desk, order: &Order) -> Result<PathBuf, String> {
    let (wide, high) = screen(desk);
    let [top, bottom, glow] = [order.rgb("bgHigh")?, order.rgb("bg")?, order.rgb("accent")?];
    let name = [top, bottom, glow].concat().iter().map(|part| format!("{part:02x}")).collect::<String>();
    let file = desk.out.join(format!("{LINK}-{wide}x{high}-{name}.png"));
    if file.is_file() {
        return Ok(file);
    }
    let mut dots = Vec::with_capacity(wide as usize * high as usize * 3);
    for y in 0..high {
        for x in 0..wide {
            let (right, down) = (f64::from(x) / f64::from(wide), f64::from(y) / f64::from(high));
            let along = f64::midpoint(right, down);
            let far = ((right - 0.5).hypot(down - 0.5) / 0.5_f64.hypot(0.5)).min(1.0);
            // The colours are made slightly uneven, so that there are no visible bands.
            let uneven = f64::from((x * 5 + y * 3) % 8 * 8 + (x * 3 + y * 7) % 8) / 64.0;
            for i in 0..3 {
                let plain = f64::from(top[i]) * (1.0 - along) + f64::from(bottom[i]) * along;
                let lit = plain + (f64::from(glow[i]) - plain) * GLOW * (1.0 - far);
                dots.push((lit + uneven).min(255.0) as u8);
            }
        }
    }
    let wrong = |e: io::Error| format!("{}: {e}", file.display());
    fs::create_dir_all(&desk.out).map_err(wrong)?;
    let new = file.with_extension("new");
    let mut picture =
        png::Encoder::new(io::BufWriter::new(fs::File::create(&new).map_err(wrong)?), wide, high);
    picture.set_color(png::ColorType::Rgb);
    let written = picture.write_header().and_then(|mut picture| {
        picture.write_image_data(&dots)?;
        picture.finish()
    });
    written.map_err(|e| format!("{}: {e}", file.display()))?;
    fs::rename(&new, &file).map_err(wrong)?;
    Ok(file)
}

/// Returns the largest width and the largest height among the screens.
fn screen(desk: &Desk) -> (u32, u32) {
    let said = desk.ask(&["hyprctl", "monitors", "-j"]).unwrap_or_default();
    let all: Vec<Json> = serde_json::from_str(&said).unwrap_or_default();
    let most = |key: &str| all.iter().filter_map(|one| one[key].as_u64()?.try_into().ok()).max();
    most("width").zip(most("height")).filter(|(w, h)| *w > 0 && *h > 0).unwrap_or(USUAL_SCREEN)
}

/// Removes the gradients that aren't shown any more.
fn tidy(out: &Path, keep: &Path) -> Result<(), String> {
    for file in out.read_dir().into_iter().flatten().flatten() {
        let is_one = file.file_name().to_string_lossy().starts_with(&format!("{LINK}-"));
        if is_one && Some(file.file_name().as_os_str()) != keep.file_name() {
            remove(&file.path())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::{desk::tests::Home, order::tests::order};
    use serde_json::json;

    fn shown(home: &Home) -> PathBuf {
        fs::read_link(home.0.out.join(LINK)).unwrap()
    }

    #[test]
    fn the_first_there_is() {
        let home = Home::new("wallpaper");
        let file = |name: &str| {
            write(&home.1.join(name), "x").unwrap();
            fs::canonicalize(home.1.join(name)).unwrap()
        };
        let (snow, nord, light) = (file("snow.png"), file("walls/b.PNG"), file("light.jpg"));
        file("walls/notes.txt");
        let mut order = order("nord/dark", false, "#ff8000");
        order.wallpaper.pictures =
            serde_json::from_value(json!({ "nord": "~/walls/", "light": light, "default": light })).unwrap();
        let set = |order: &Order| files(&home.0, Some(order));
        assert_eq!((set(&order), set(&order)), (Ok(true), Ok(false)));
        assert_eq!(shown(&home), nord);
        order.wallpaper.now = Some("~/snow.png".into());
        assert_eq!((set(&order), shown(&home)), (Ok(true), snow));
        // A picture that doesn't exist is reported, and the next one is used.
        order.wallpaper.now = Some("~/gone.png".into());
        assert!(set(&order).is_err_and(|e| e.contains("gone.png (automations)")));
        assert_eq!(shown(&home), nord);
        // When the wallpaper is left out of the theme, the user's default picture is used, whatever else
        // there is.
        order.apps.insert("wallpaper".into(), json!(false));
        assert_eq!((set(&order), shown(&home)), (Ok(true), light));
    }

    #[test]
    fn the_themes_own_or_a_gradient() {
        let home = Home::new("gradient");
        let mut order = order("nord/dark", false, "#ff8000");
        order.wallpaper.theme = json!({ "url": "https://example.org/full/default.jpg" });
        assert_eq!(files(&home.0, Some(&order)), Ok(true), "a test fetches nothing");
        let first = shown(&home);
        let picture =
            png::Decoder::new(io::BufReader::new(fs::File::open(&first).unwrap())).read_info().unwrap();
        assert_eq!((picture.info().width, picture.info().height), USUAL_SCREEN);
        order.colors.insert("accent".into(), "#00ff00".into());
        assert_eq!(files(&home.0, Some(&order)), Ok(true));
        assert!(!first.exists() && shown(&home).exists());
        // The picture that was downloaded earlier.
        let kept = home.0.data.join("ostrobar/wallpapers/nord-dark.jpg");
        write(&kept, "x").unwrap();
        write(&kept.with_extension("jpg.url"), "https://example.org/full/default.jpg\n").unwrap();
        assert_eq!(files(&home.0, Some(&order)), Ok(true));
        assert_eq!(shown(&home), fs::canonicalize(kept).unwrap());
        order.wallpaper.theme = json!("http://example.org/a.jpg");
        assert!(files(&home.0, Some(&order)).is_err());
    }

    #[test]
    fn a_page_is_no_picture() {
        let home = Home::new("picture");
        let is = |bytes: &[u8]| {
            fs::write(home.1.join("a"), bytes).unwrap();
            is_picture(&home.1.join("a"))
        };
        assert!(
            is(b"\x89PNG\r\n\x1a\n0123456789")
                && is(b"RIFF0000WEBPVP8 0000")
                && is(b"\xff\xd8\xff0123456789abcdef")
        );
        assert!(!is(b"<!DOCTYPE html><html>") && !is(b"") && !is_picture(&home.1.join("none")));
    }
}
