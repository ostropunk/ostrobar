//! Takes screenshots, and finds the folders where captures are saved.

use ostrobar_pill::{clipboard, compositor, output_of};
use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::Duration,
};

/// The reason in the notification when the screen that the user is on isn't known.
pub const NO_SCREEN: &str = "the compositor doesn't say which screen is used";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenshotTarget {
    Area,
    Window,
    Screen,
}

impl ScreenshotTarget {
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "area" => Self::Area,
            "window" => Self::Window,
            "screen" => Self::Screen,
            _ => return None,
        })
    }
}

/// The time that hyprpicker needs to freeze the screen.
const FREEZE_TIME: Duration = Duration::from_millis(200);

/// Takes a screenshot, saves it in `file` and copies it to the clipboard. Returns false if the user
/// cancelled.
pub fn take_screenshot(target: ScreenshotTarget, file: &Path) -> Result<bool, String> {
    let compositor = || compositor::current().ok_or("there is no compositor to ask");
    // The screen is frozen while the user draws the area, and until the picture has been taken.
    let _frozen = (target == ScreenshotTarget::Area).then(FrozenScreen::new);
    let target_arguments = match target {
        ScreenshotTarget::Area => select_area(&["-d"], "")?.map(|area| ["-g".to_owned(), area]),
        ScreenshotTarget::Window => {
            let windows = compositor()?.visible_window_areas().map_err(|e| e.to_string())?;
            let areas = windows
                .iter()
                .map(|window| format!("{},{} {}x{}\n", window.x, window.y, window.width, window.height));
            select_area(&["-r"], &areas.collect::<String>())?.map(|area| ["-g".to_owned(), area])
        }
        ScreenshotTarget::Screen => {
            let name = compositor()?.focused_screen().ok_or(NO_SCREEN)?;
            Some(["-o".to_owned(), name])
        }
    };
    let Some(target_arguments) = target_arguments else { return Ok(false) };
    let output = Command::new("grim").args(target_arguments).arg("-").stdin(Stdio::null()).output();
    let output = output.map_err(|e| format!("grim: {e}"))?;
    if !output.status.success() || output.stdout.is_empty() {
        return Err(format!("grim: {}", String::from_utf8_lossy(&output.stderr).trim()));
    }
    fs::write(file, &output.stdout).map_err(|e| e.to_string())?;
    if let Err(e) = clipboard::copy(&["--type", "image/png"], &output.stdout) {
        eprintln!("the screenshot isn't copied: {e}");
    }
    Ok(true)
}

/// Lets the user choose an area with slurp. `choices` has the areas to choose from, one per line. Returns the
/// area as slurp and grim write it, such as "10,20 800x600", or None if the user pressed Esc.
pub fn select_area(options: &[&str], choices: &str) -> Result<Option<String>, String> {
    let run_slurp = || {
        let mut slurp = Command::new("slurp");
        slurp.args(options).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        let mut slurp = slurp.spawn()?;
        if let Some(mut stdin) = slurp.stdin.take()
            && let Err(e) = stdin.write_all(choices.as_bytes())
            && e.kind() != io::ErrorKind::BrokenPipe
        {
            return Err(e);
        }
        slurp.wait_with_output()
    };
    let output = run_slurp().map_err(|e| format!("slurp: {e}"))?;
    let area = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    Ok(Some(area).filter(|area| output.status.success() && !area.is_empty()))
}

/// Keeps the screen still for as long as it lives. hyprpicker does that by showing a picture of the screen.
/// Without hyprpicker, the screen just goes on moving.
struct FrozenScreen(Option<Child>);

impl FrozenScreen {
    fn new() -> Self {
        let mut picker = Command::new("hyprpicker");
        picker.args(["-r", "-z"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        let picker = picker.spawn();
        if picker.is_ok() {
            thread::sleep(FREEZE_TIME);
        }
        Self(picker.ok())
    }
}

impl Drop for FrozenScreen {
    fn drop(&mut self) {
        if let Some(picker) = &mut self.0 {
            _ = picker.kill();
            _ = picker.wait();
        }
    }
}

/// Returns the folder that a setting names, and creates it if it isn't there. If the setting is empty, it is
/// the folder `subfolder` in one of the desktop's own folders, such as "PICTURES". If nothing can be written
/// there, the folder is returned as the error.
pub fn capture_folder(setting: &str, folder_name: &str, subfolder: &str) -> Result<PathBuf, PathBuf> {
    let home = env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let folder = match setting.trim() {
        "" => desktop_folder(folder_name).unwrap_or_else(|| home.clone()).join(subfolder),
        setting => match setting.strip_prefix('~') {
            Some(rest) => home.join(rest.trim_start_matches('/')),
            None => setting.into(),
        },
    };
    let is_writable = fs::create_dir_all(&folder).is_ok()
        && rustix::fs::access(&folder, rustix::fs::Access::WRITE_OK).is_ok();
    if is_writable { Ok(folder) } else { Err(folder) }
}

fn desktop_folder(name: &str) -> Option<PathBuf> {
    let path = PathBuf::from(output_of(&["xdg-user-dir", name])?);
    path.is_absolute().then_some(path)
}

/// Returns a file name that isn't used yet, made from the time: "2026-12-19_03-20-05.png", or
/// "2026-12-19_03-20-05-2.png" if that is taken.
pub fn unused_file(folder: &Path, stamp: &str, extension: &str) -> PathBuf {
    let suffixes = std::iter::once(String::new()).chain((2_u32..).map(|n| format!("-{n}")));
    let mut paths = suffixes.map(|suffix| folder.join(format!("{stamp}{suffix}.{extension}")));
    paths.find(|path| !path.exists()).unwrap_or_else(|| folder.join(format!("{stamp}.{extension}")))
}
