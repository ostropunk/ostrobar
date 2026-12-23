//! Takes screenshots, and finds the folders where captures are saved.

use ostrobar_pill::compositor;
use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::Duration,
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

/// The time that hyprpicker needs to freeze the screen.
const FREEZES: Duration = Duration::from_millis(200);

/// Takes a screenshot, saves it in `file` and copies it to the clipboard. Returns false if the user
/// cancelled.
pub fn take(of: Of, file: &Path) -> Result<bool, String> {
    let compositor = || compositor::current().ok_or("there is no compositor to ask");
    // The screen is frozen while the user draws the area, and until the picture has been taken.
    let _frozen = (of == Of::Area).then(Frozen::new);
    let what = match of {
        Of::Area => select(&["-d"], "")?.map(|area| ["-g".to_owned(), area]),
        Of::Window => {
            let windows = compositor()?.seen_windows().map_err(|e| e.to_string())?;
            let areas =
                windows.iter().map(|one| format!("{},{} {}x{}\n", one.x, one.y, one.width, one.height));
            select(&["-r"], &areas.collect::<String>())?.map(|area| ["-g".to_owned(), area])
        }
        Of::Screen => {
            let name =
                compositor()?.focused_screen().ok_or("the compositor doesn't say which screen is used")?;
            Some(["-o".to_owned(), name])
        }
    };
    let Some(what) = what else { return Ok(false) };
    let shot = Command::new("grim").args(what).arg("-").stdin(Stdio::null()).output();
    let shot = shot.map_err(|e| format!("grim: {e}"))?;
    if !shot.status.success() || shot.stdout.is_empty() {
        return Err(format!("grim: {}", String::from_utf8_lossy(&shot.stderr).trim()));
    }
    fs::write(file, &shot.stdout).map_err(|e| e.to_string())?;
    if let Err(e) = copy(&shot.stdout) {
        eprintln!("the screenshot isn't copied: {e}");
    }
    Ok(true)
}

/// Lets the user choose an area with slurp. `among` has the areas to choose from, one per line. Returns the
/// area as slurp and grim write it, such as "10,20 800x600", or None if the user pressed Esc.
pub fn select(how: &[&str], among: &str) -> Result<Option<String>, String> {
    let run = || {
        let mut slurp = Command::new("slurp");
        slurp.args(how).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        let mut slurp = slurp.spawn()?;
        if let Some(mut to) = slurp.stdin.take()
            && let Err(e) = to.write_all(among.as_bytes())
            && e.kind() != io::ErrorKind::BrokenPipe
        {
            return Err(e);
        }
        slurp.wait_with_output()
    };
    let chosen = run().map_err(|e| format!("slurp: {e}"))?;
    let area = String::from_utf8_lossy(&chosen.stdout).trim().to_owned();
    Ok(Some(area).filter(|area| chosen.status.success() && !area.is_empty()))
}

/// Keeps the screen still for as long as it lives. hyprpicker does that by showing a picture of the screen.
/// Without hyprpicker, the screen just goes on moving.
struct Frozen(Option<Child>);

impl Frozen {
    fn new() -> Self {
        let mut picker = Command::new("hyprpicker");
        picker.args(["-r", "-z"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        let picker = picker.spawn();
        if picker.is_ok() {
            thread::sleep(FREEZES);
        }
        Self(picker.ok())
    }
}

impl Drop for Frozen {
    fn drop(&mut self) {
        if let Some(picker) = &mut self.0 {
            _ = picker.kill();
            _ = picker.wait();
        }
    }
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
