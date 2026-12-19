//! Screenshots, and where captures are written.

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

/// None: the user cancelled. It's copied too.
pub fn take(of: Of, file: &Path) -> Result<bool, String> {
    let how: &[&str] = match of {
        // (the screen stands still meanwhile)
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
    // (it stays, for whoever pastes it: what the pill says to the bar isn't its to hold)
    tool.args(["-t", "image/png"]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut tool = tool.spawn()?;
    if let Some(mut to) = tool.stdin.take() {
        to.write_all(picture)?;
    }
    tool.wait().map(|_| ())
}

/// The folder a setting says, or the desktop's own ("PICTURES"), and `within` that; made if it isn't there. None: nothing can be
/// written there.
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

/// One that isn't there, by the time: "2026-12-19_03-20-05.png", "…-2.png".
pub fn fresh(folder: &Path, stamp: &str, kind: &str) -> PathBuf {
    let more = std::iter::once(String::new()).chain((2_u32..).map(|n| format!("-{n}")));
    let mut all = more.map(|more| folder.join(format!("{stamp}{more}.{kind}")));
    all.find(|path| !path.exists()).unwrap_or_else(|| folder.join(format!("{stamp}.{kind}")))
}
