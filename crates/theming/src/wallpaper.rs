//! The wallpaper, which hyprpaper shows. It is the picture of an automation, the user's own, the theme's, or
//! a gradient in the theme's colours. The link `wallpaper` leads to the picture that is in use.
//! hyprpaper.conf uses that link, so the right picture is shown from login.

use crate::{
    desk::{ChangeResult, Desk, is_installed, read_or_empty, remove_file, write_if_changed},
    theme_request::ThemeRequest,
};
use ostrobar_core::home_folder::expand;
use ostrobar_pill::web;
use serde_json::Value as Json;
use std::{
    ffi::OsStr,
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

const LINK_NAME: &str = "wallpaper";
/// The file extensions of pictures, and the bytes that a picture starts with. The bytes are checked because a
/// server may send a page with an error message instead of a picture.
const PICTURE_EXTENSIONS: [&str; 7] = ["png", "jpg", "jpeg", "webp", "jxl", "bmp", "avif"];
const PICTURE_SIGNATURES: [(usize, &[u8]); 7] = [
    (0, b"\x89PNG"),
    (0, b"\xff\xd8\xff"),
    (8, b"WEBP"),
    (0, b"\xff\x0a"),
    (4, b"JXL "),
    (0, b"BM"),
    (4, b"ftypavif"),
];
/// The size of a gradient when the size of the screens isn't known.
const DEFAULT_SCREEN_SIZE: (u32, u32) = (2560, 1600);
/// How much of the accent colour there is in the middle of a gradient, from 0 to 1.
const GLOW_STRENGTH: f64 = 0.27;

/// Sets the wallpaper. This always gets the request. If the wallpaper is left out of the theme, the user's
/// "default" picture is used.
pub fn update_files(desk: &Desk, theme_request: Option<&ThemeRequest>) -> ChangeResult {
    let Some(theme_request) = theme_request.filter(|_| is_installed("hyprpaper") || !desk.is_live) else {
        return Ok(false);
    };
    let mut problems = Vec::new();
    let Some(picture) = choose_picture(desk, theme_request, &mut problems)? else {
        return if problems.is_empty() { Ok(false) } else { Err(problems.join("; ")) };
    };
    let picture = fs::canonicalize(&picture).map_err(|e| format!("{}: {e}", picture.display()))?;
    let link = desk.output.join(LINK_NAME);
    let mut has_changed = false;
    if fs::read_link(&link).ok().as_ref() != Some(&picture) {
        desk.replace_link_to(&link, &picture)?;
        has_changed = true;
    }
    remove_old_gradients(&desk.output, &picture)?;
    // hyprpaper may have started with another picture, or with none.
    if let Some(active_output) = desk.command_output(&["hyprctl", "hyprpaper", "listactive"]) {
        let active_lines =
            active_output.lines().filter_map(|line| line.split_once(": ")).map(|(_, path)| path.trim());
        let active_pictures: Vec<_> = active_lines.filter(|path| path.starts_with('/')).collect();
        has_changed |=
            active_pictures.is_empty() || active_pictures.iter().any(|path| Path::new(path) != picture);
    }
    if problems.is_empty() {
        return Ok(has_changed);
    }
    if has_changed {
        reload(desk, Some(theme_request));
    }
    Err(problems.join("; "))
}

pub fn reload(desk: &Desk, _: Option<&ThemeRequest>) {
    if let Ok(picture) = fs::read_link(desk.output.join(LINK_NAME)) {
        desk.run_command(&["hyprctl", "hyprpaper", "wallpaper", &format!(",{}", picture.display())]);
    }
}

/// Chooses the picture. If one that is named doesn't exist, that is added to `problems`, and the next one is
/// tried.
fn choose_picture(
    desk: &Desk,
    theme_request: &ThemeRequest,
    problems: &mut Vec<String>,
) -> Result<Option<PathBuf>, String> {
    let own_pictures = &theme_request.wallpaper.pictures;
    let is_themed = theme_request.is_app_themed("wallpaper");
    let scheme = theme_request.theme.split('/').next().unwrap_or_default();
    let keys = [theme_request.theme.as_str(), scheme, theme_request.light_or_dark(), "default"];
    let keys = keys.into_iter().filter(|key| is_themed || *key == "default");
    let named_paths = keys.filter_map(|key| Some((key, own_pictures.get(key)?.as_str()?)));
    let automation_path = theme_request
        .wallpaper
        .from_automation
        .as_deref()
        .filter(|_| is_themed)
        .map(|path| ("automations", path));
    for (key, path) in
        automation_path.into_iter().chain(named_paths).filter(|(_, path)| !path.trim().is_empty())
    {
        match picture_at(&desk.home, path.trim(), &theme_request.theme) {
            Some(picture) => return Ok(Some(picture)),
            None => problems.push(format!("no picture at {path} ({key})")),
        }
    }
    if !is_themed {
        return Ok(None);
    }
    match theme_picture(desk, theme_request) {
        Ok(Some(picture)) => return Ok(Some(picture)),
        Ok(None) => {}
        Err(e) => problems.push(e),
    }
    make_gradient(desk, theme_request).map(Some)
}

/// Returns the picture at a path. If the path is a folder, it is one of the pictures in it, and always the
/// same one for the same theme.
fn picture_at(home: &Path, path: &str, theme: &str) -> Option<PathBuf> {
    let path = expand(path, home);
    if !path.is_dir() {
        return path.is_file().then_some(path);
    }
    let mut pictures: Vec<_> = path.read_dir().ok()?.flatten().map(|file| file.path()).collect();
    pictures.retain(|file| file.is_file() && file.extension().is_some_and(is_picture_extension));
    pictures.sort();
    let index =
        theme.chars().map(|character| character as usize).sum::<usize>().checked_rem(pictures.len())?;
    Some(pictures.swap_remove(index))
}

fn is_picture_extension(extension: &OsStr) -> bool {
    PICTURE_EXTENSIONS.iter().any(|known_extension| extension.eq_ignore_ascii_case(known_extension))
}

/// Returns the theme's own picture. It is downloaded the first time, and again if the theme gets another
/// address.
fn theme_picture(desk: &Desk, theme_request: &ThemeRequest) -> Result<Option<PathBuf>, String> {
    let url = match &theme_request.wallpaper.theme {
        Json::String(url) => url.as_str(),
        details => details["url"].as_str().unwrap_or_default(),
    };
    if url.is_empty() {
        return Ok(None);
    }
    if !url.starts_with("https://") {
        return Err(format!("the theme's \"{url}\" isn't an https:// address"));
    }
    let url_extension = Path::new(url.split(['?', '#']).next().unwrap_or_default()).extension();
    let extension = url_extension
        .filter(|candidate| is_picture_extension(candidate))
        .and_then(OsStr::to_str)
        .unwrap_or("jpg")
        .to_lowercase();
    let file = desk
        .data
        .join("ostrobar/wallpapers")
        .join(format!("{}.{extension}", theme_request.theme.replace('/', "-")));
    let url_file = file.with_extension(format!("{extension}.url"));
    if file.is_file() && read_or_empty(&url_file)?.trim() == url {
        return Ok(Some(file));
    }
    if !desk.is_live {
        return Ok(None);
    }
    let new_file = file.with_extension("new");
    let result = fs::create_dir_all(file.parent().unwrap_or(&desk.data))
        .map_err(|e| e.to_string())
        .and_then(|()| web::download(url, &web::user_agent("theme"), &new_file).map_err(|e| e.to_string()))
        .and_then(|()| if is_picture(&new_file) { Ok(()) } else { Err("it isn't a picture".into()) })
        .and_then(|()| fs::rename(&new_file, &file).map_err(|e| e.to_string()));
    if let Err(e) = result {
        _ = remove_file(&new_file);
        // The picture that was downloaded before is used, if there is one.
        return if file.is_file() {
            Ok(Some(file))
        } else {
            Err(format!("the theme's picture can't be fetched: {e}"))
        };
    }
    write_if_changed(&url_file, &format!("{url}\n"))?;
    Ok(Some(file))
}

fn is_picture(file: &Path) -> bool {
    let mut start = [0; 16];
    let result = fs::File::open(file).and_then(|mut file| file.read_exact(&mut start));
    result.is_ok()
        && PICTURE_SIGNATURES.iter().any(|(offset, signature)| start[*offset..].starts_with(signature))
}

/// Makes a gradient from one corner to the other, from the colour of raised surfaces to the background
/// colour, with a glow of the accent colour in the middle.
fn make_gradient(desk: &Desk, theme_request: &ThemeRequest) -> Result<PathBuf, String> {
    let (width, height) = largest_screen_size(desk);
    let [top, bottom, glow] =
        [theme_request.rgb("bgHigh")?, theme_request.rgb("bg")?, theme_request.rgb("accent")?];
    let name =
        [top, bottom, glow].concat().iter().map(|channel| format!("{channel:02x}")).collect::<String>();
    let file = desk.output.join(format!("{LINK_NAME}-{width}x{height}-{name}.png"));
    if file.is_file() {
        return Ok(file);
    }
    let mut pixels = Vec::with_capacity(width as usize * height as usize * 3);
    for y in 0..height {
        for x in 0..width {
            let (x_share, y_share) = (f64::from(x) / f64::from(width), f64::from(y) / f64::from(height));
            let blend = f64::midpoint(x_share, y_share);
            let distance = ((x_share - 0.5).hypot(y_share - 0.5) / 0.5_f64.hypot(0.5)).min(1.0);
            // The colours are made slightly uneven, so that there are no visible bands.
            let noise = f64::from((x * 5 + y * 3) % 8 * 8 + (x * 3 + y * 7) % 8) / 64.0;
            for i in 0..3 {
                let base = f64::from(top[i]) * (1.0 - blend) + f64::from(bottom[i]) * blend;
                let color = base + (f64::from(glow[i]) - base) * GLOW_STRENGTH * (1.0 - distance);
                pixels.push((color + noise).min(255.0) as u8);
            }
        }
    }
    let to_message = |e: io::Error| format!("{}: {e}", file.display());
    fs::create_dir_all(&desk.output).map_err(to_message)?;
    let new_file = file.with_extension("new");
    let mut encoder = png::Encoder::new(
        io::BufWriter::new(fs::File::create(&new_file).map_err(to_message)?),
        width,
        height,
    );
    encoder.set_color(png::ColorType::Rgb);
    let result = encoder.write_header().and_then(|mut writer| {
        writer.write_image_data(&pixels)?;
        writer.finish()
    });
    result.map_err(|e| format!("{}: {e}", file.display()))?;
    fs::rename(&new_file, &file).map_err(to_message)?;
    Ok(file)
}

/// Returns the largest width and the largest height among the screens.
fn largest_screen_size(desk: &Desk) -> (u32, u32) {
    let output = desk.command_output(&["hyprctl", "monitors", "-j"]).unwrap_or_default();
    let screens: Vec<Json> = serde_json::from_str(&output).unwrap_or_default();
    let largest = |key: &str| screens.iter().filter_map(|screen| screen[key].as_u64()?.try_into().ok()).max();
    largest("width").zip(largest("height")).filter(|(w, h)| *w > 0 && *h > 0).unwrap_or(DEFAULT_SCREEN_SIZE)
}

/// Removes the gradients that aren't shown any more.
fn remove_old_gradients(folder: &Path, kept_picture: &Path) -> Result<(), String> {
    for file in folder.read_dir().into_iter().flatten().flatten() {
        let is_gradient = file.file_name().to_string_lossy().starts_with(&format!("{LINK_NAME}-"));
        if is_gradient && Some(file.file_name().as_os_str()) != kept_picture.file_name() {
            remove_file(&file.path())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::{desk::tests::TestHome, theme_request::tests::sample_theme_request};
    use serde_json::json;

    fn linked_picture(home: &TestHome) -> PathBuf {
        fs::read_link(home.desk.output.join(LINK_NAME)).unwrap()
    }

    #[test]
    fn the_first_existing_picture_is_used() {
        let home = TestHome::new("wallpaper");
        let make_file = |name: &str| {
            write_if_changed(&home.folder.join(name), "x").unwrap();
            fs::canonicalize(home.folder.join(name)).unwrap()
        };
        let (snow, nord, light) = (make_file("snow.png"), make_file("walls/b.PNG"), make_file("light.jpg"));
        make_file("walls/notes.txt");
        let mut theme_request = sample_theme_request("nord/dark", false, "#ff8000");
        theme_request.wallpaper.pictures =
            serde_json::from_value(json!({ "nord": "~/walls/", "light": light, "default": light })).unwrap();
        let update = |theme_request: &ThemeRequest| update_files(&home.desk, Some(theme_request));
        assert_eq!((update(&theme_request), update(&theme_request)), (Ok(true), Ok(false)));
        assert_eq!(linked_picture(&home), nord);
        theme_request.wallpaper.from_automation = Some("~/snow.png".into());
        assert_eq!((update(&theme_request), linked_picture(&home)), (Ok(true), snow));
        // A picture that doesn't exist is reported, and the next one is used.
        theme_request.wallpaper.from_automation = Some("~/gone.png".into());
        assert!(update(&theme_request).is_err_and(|e| e.contains("gone.png (automations)")));
        assert_eq!(linked_picture(&home), nord);
        // When the wallpaper is left out of the theme, the user's default picture is used, whatever else
        // there is.
        theme_request.apps.insert("wallpaper".into(), json!(false));
        assert_eq!((update(&theme_request), linked_picture(&home)), (Ok(true), light));
    }

    #[test]
    fn the_theme_picture_or_a_gradient_is_used() {
        let home = TestHome::new("gradient");
        let mut theme_request = sample_theme_request("nord/dark", false, "#ff8000");
        theme_request.wallpaper.theme = json!({ "url": "https://example.org/full/default.jpg" });
        assert_eq!(update_files(&home.desk, Some(&theme_request)), Ok(true), "a test fetches nothing");
        let first_picture = linked_picture(&home);
        let picture = png::Decoder::new(io::BufReader::new(fs::File::open(&first_picture).unwrap()))
            .read_info()
            .unwrap();
        assert_eq!((picture.info().width, picture.info().height), DEFAULT_SCREEN_SIZE);
        theme_request.colors.insert("accent".into(), "#00ff00".into());
        assert_eq!(update_files(&home.desk, Some(&theme_request)), Ok(true));
        assert!(!first_picture.exists() && linked_picture(&home).exists());
        // The picture that was downloaded earlier.
        let downloaded_picture = home.desk.data.join("ostrobar/wallpapers/nord-dark.jpg");
        write_if_changed(&downloaded_picture, "x").unwrap();
        write_if_changed(
            &downloaded_picture.with_extension("jpg.url"),
            "https://example.org/full/default.jpg\n",
        )
        .unwrap();
        assert_eq!(update_files(&home.desk, Some(&theme_request)), Ok(true));
        assert_eq!(linked_picture(&home), fs::canonicalize(downloaded_picture).unwrap());
        theme_request.wallpaper.theme = json!("http://example.org/a.jpg");
        assert!(update_files(&home.desk, Some(&theme_request)).is_err());
    }

    #[test]
    fn a_web_page_is_not_a_picture() {
        let home = TestHome::new("picture");
        let is_picture_data = |bytes: &[u8]| {
            fs::write(home.folder.join("a"), bytes).unwrap();
            is_picture(&home.folder.join("a"))
        };
        assert!(
            is_picture_data(b"\x89PNG\r\n\x1a\n0123456789")
                && is_picture_data(b"RIFF0000WEBPVP8 0000")
                && is_picture_data(b"\xff\xd8\xff0123456789abcdef")
        );
        assert!(
            !is_picture_data(b"<!DOCTYPE html><html>")
                && !is_picture_data(b"")
                && !is_picture(&home.folder.join("none"))
        );
    }
}
