//! Takes screenshots, and finds the folders where captures are saved.

use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Of {
    Area,
    Window,
    Screen,
}

impl Of {
    pub fn read(word: &str) -> Option<Self> {
        Some(match word {
            "area" => Self::Area,
            "window" => Self::Window,
            "screen" => Self::Screen,
            _ => return None,
        })
    }
}

/// Takes a screenshot, saves it in `file` and copies it to the clipboard. Returns false if the user
/// cancelled.
pub fn take(of: Of, file: &Path) -> Result<bool, String> {
    let how: &[&str] = match of {
        // The screen is frozen while the user draws the area.
        Of::Area => &["-z", "-m", "region"],
        Of::Window => &["-m", "window"],
        Of::Screen => &["-m", "active", "-m", "output"],
    };
    let shot = Command::new("hyprshot").args(["-s", "--raw"]).args(how).stdin(Stdio::null()).output();
    let shot = shot.map_err(|e| format!("hyprshot: {e}"))?.stdout;
    if shot.is_empty() {
        return Ok(false);
    }
    fs::write(file, &shot).map_err(|e| e.to_string())?;
    if let Err(e) = copy(&shot) {
        eprintln!("the screenshot isn't copied: {e}");
    }
    Ok(true)
}

fn copy(picture: &[u8]) -> io::Result<()> {
    let mut tool = Command::new("wl-copy");
    // `wl-copy` keeps running, so that the picture can be pasted. It must not keep the pill's stdout open,
    // because that is the pill's connection to the bar.
    tool.args(["-t", "image/png"]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut tool = tool.spawn()?;
    if let Some(mut to) = tool.stdin.take() {
        to.write_all(picture)?;
    }
    tool.wait().map(|_| ())
}

/// Returns the folder that a setting names, and creates it if it isn't there. If the setting is empty, it is
/// the folder `within` in one of the desktop's own folders, such as "PICTURES". If nothing can be written
/// there, the folder is returned as the error.
pub fn folder(setting: &str, desktops: &str, within: &str) -> Result<PathBuf, PathBuf> {
    let home = env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let folder = match setting.trim() {
        "" => desktop(desktops).unwrap_or_else(|| home.clone()).join(within),
        setting => match setting.strip_prefix('~') {
            Some(rest) => home.join(rest.trim_start_matches('/')),
            None => setting.into(),
        },
    };
    let can = fs::create_dir_all(&folder).is_ok()
        && rustix::fs::access(&folder, rustix::fs::Access::WRITE_OK).is_ok();
    if can { Ok(folder) } else { Err(folder) }
}

fn desktop(name: &str) -> Option<PathBuf> {
    let said = Command::new("xdg-user-dir").arg(name).stdin(Stdio::null()).output().ok()?;
    let path = PathBuf::from(String::from_utf8(said.stdout).ok()?.trim());
    path.is_absolute().then_some(path)
}

/// Returns a file name that isn't used yet, made from the time: "2026-12-19_03-20-05.png", or
/// "2026-12-19_03-20-05-2.png" if that is taken.
pub fn fresh(folder: &Path, stamp: &str, kind: &str) -> PathBuf {
    let more = std::iter::once(String::new()).chain((2_u32..).map(|n| format!("-{n}")));
    let mut all = more.map(|more| folder.join(format!("{stamp}{more}.{kind}")));
    all.find(|path| !path.exists()).unwrap_or_else(|| folder.join(format!("{stamp}.{kind}")))
}
