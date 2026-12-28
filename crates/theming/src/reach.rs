//! Which of the apps are installed, and whether the theme reaches them. Some apps only read the theme if
//! there is a line for it in their own config.

use crate::{
    desk::{Desk, is_installed},
    mozilla, sddm,
};
use ostrobar_core::home_folder;
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
};

/// Limits for searching a config, which can consist of several files: how many folders deep to look, the
/// largest file to read in bytes, and how many files to read.
const MAX_DEPTH: usize = 4;
const MAX_FILE_BYTES: u64 = 256 * 1024;
const MAX_FILES: usize = 300;

/// An installed app, for a program that shows a list of them.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct InstalledApp {
    /// The app's name in `"themeApps"`.
    pub app: &'static str,
    /// The name to show, if the app is a program. It is empty for the others, because their names are in the
    /// language files.
    pub title: &'static str,
    /// What is missing for the theme to reach the app: a line, and the file to add it to. If there is no
    /// file, the line is a command to run once.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub needs: Option<MissingLine>,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct MissingLine {
    pub file: String,
    pub line: String,
    /// The path of the file. It is empty for a command.
    #[serde(skip)]
    pub path: PathBuf,
}

/// How an app gets to read the theme.
enum ThemeAccess {
    /// The bar takes care of it, so the user doesn't have to do anything.
    Automatic,
    /// A line in the app's own config is needed. The values are the file in the config folder, a text that
    /// such a line contains, and the line itself. `{}` in the line is the folder with the theme's files.
    ConfigLine(&'static str, &'static str, &'static str),
    /// A line is needed in a file that the shell reads. The values are a text that such a line contains, and
    /// the line itself.
    ShellLine(&'static str, &'static str),
    LoginScreen,
}
use ThemeAccess::{Automatic, ConfigLine, LoginScreen, ShellLine};

const SHELL_FILES: [&str; 5] = [".bash_profile", ".bashrc", ".profile", ".zshrc", ".zprofile"];
const HYPRLAND_CONFIG: &str = "hypr/hyprland.lua";

/// An app: its name in the config, the name to show, the programs that show that it is installed, its
/// packages, and how it gets to read the theme. One of the programs is enough. If there are none, the app
/// always counts as installed.
type AppRow = (&'static str, &'static str, &'static [&'static str], &'static [&'static str], ThemeAccess);

const ALL: [AppRow; 28] = [
    ("gtk", "", &[], &["adw-gtk-theme", "papirus-icon-theme"], Automatic),
    (
        "qt",
        "",
        &["qt5ct", "qt6ct"],
        &["qt5ct", "qt6ct-kde", "papirus-icon-theme"],
        ConfigLine(HYPRLAND_CONFIG, "QT_QPA_PLATFORMTHEME", r#"hl.env("QT_QPA_PLATFORMTHEME", "qt5ct")"#),
    ),
    (
        "hyprland",
        "",
        &["hyprctl"],
        &["hyprland"],
        ConfigLine(
            HYPRLAND_CONFIG,
            "ostrobar/theme/hyprland.lua",
            r#"pcall(dofile, os.getenv("HOME") .. "{}/hyprland.lua")"#,
        ),
    ),
    ("hyprtoolkit", "", &["hyprctl"], &["hyprtoolkit"], Automatic),
    (
        "hyprlock",
        "",
        &["hyprlock"],
        &["hyprlock"],
        ConfigLine("hypr/hyprlock.conf", "ostrobar/theme/hyprlock.conf", "source = ~{}/hyprlock.conf"),
    ),
    (
        "wallpaper",
        "",
        &["hyprpaper"],
        &["hyprpaper"],
        ConfigLine(
            "hypr/hyprpaper.conf",
            "ostrobar/theme/wallpaper",
            "wallpaper {\n    monitor =\n    path = ~{}/wallpaper\n}",
        ),
    ),
    (
        "cursor",
        "",
        &["hyprctl"],
        &[],
        ConfigLine(
            HYPRLAND_CONFIG,
            "\"ostrobar-cursor\"",
            "hl.env(\"XCURSOR_THEME\", \"ostrobar-cursor\")\nhl.env(\"HYPRCURSOR_THEME\", \"ostrobar-cursor\")",
        ),
    ),
    ("sddm", "", &["sddm"], &["sddm"], LoginScreen),
    (
        "kitty",
        "kitty",
        &["kitty"],
        &["kitty"],
        ConfigLine("kitty/kitty.conf", "ostrobar/theme/kitty.conf", "include ${HOME}{}/kitty.conf"),
    ),
    (
        "starship",
        "starship",
        &["starship"],
        &["starship"],
        ShellLine("ostrobar/theme/starship.toml", "export STARSHIP_CONFIG=$HOME{}/starship.toml"),
    ),
    (
        "cava",
        "cava",
        &["cava"],
        &["cava"],
        ConfigLine("cava/config", "'ostrobar'", "[color]\ntheme = 'ostrobar'"),
    ),
    ("fastfetch", "fastfetch", &["fastfetch"], &["fastfetch"], Automatic),
    (
        "nvim",
        "Neovim",
        &["nvim"],
        &["neovim"],
        ConfigLine(
            "nvim/init.lua",
            "ostrobar/theme/nvim.lua",
            r#"pcall(dofile, os.getenv("HOME") .. "{}/nvim.lua")"#,
        ),
    ),
    ("yazi", "yazi", &["yazi"], &["yazi"], Automatic),
    (
        "mpv",
        "mpv",
        &["mpv"],
        &["mpv"],
        ConfigLine("mpv/mpv.conf", "ostrobar/theme/mpv.conf", r#"include="~{}/mpv.conf""#),
    ),
    (
        "qutebrowser",
        "qutebrowser",
        &["qutebrowser"],
        &["qutebrowser"],
        ConfigLine(
            "qutebrowser/config.py",
            "ostrobar/theme/qutebrowser.py",
            "import os\n_theme = os.path.expanduser(\"~{}/qutebrowser.py\")\nif os.path.exists(_theme):\n    config.source(_theme)",
        ),
    ),
    (
        "swayimg",
        "swayimg",
        &["swayimg"],
        &["swayimg"],
        ConfigLine(
            "swayimg/init.lua",
            "ostrobar/theme/swayimg.lua",
            r#"pcall(dofile, os.getenv("HOME") .. "{}/swayimg.lua")"#,
        ),
    ),
    ("apertiph", "Apertiph", &["apertiph"], &["apertiph"], Automatic),
    ("firefox", "Firefox", &["firefox"], &["firefox"], Automatic),
    ("zen", "Zen", &["zen-browser", "zen"], &["zen-browser-bin"], Automatic),
    ("librewolf", "LibreWolf", &["librewolf"], &["librewolf-bin"], Automatic),
    ("floorp", "Floorp", &["floorp"], &["floorp-bin"], Automatic),
    ("waterfox", "Waterfox", &["waterfox"], &["waterfox-bin"], Automatic),
    ("thunderbird", "Thunderbird", &["thunderbird"], &["thunderbird"], Automatic),
    ("chromium", "Chromium", &["chromium"], &["chromium"], Automatic),
    ("chrome", "Chrome", &["google-chrome-stable", "google-chrome"], &["google-chrome"], Automatic),
    ("brave", "Brave", &["brave", "brave-browser"], &["brave-bin"], Automatic),
    ("edge", "Edge", &["microsoft-edge-stable", "microsoft-edge"], &["microsoft-edge-stable-bin"], Automatic),
];

/// An app, installed or not, for a program that lets the user choose among them.
pub struct KnownApp {
    pub app: &'static str,
    pub title: &'static str,
    pub packages: &'static [&'static str],
    pub is_installed: bool,
}

pub fn known_apps() -> Vec<KnownApp> {
    let to_known_app = |&(app, title, programs, packages, _): &(_, _, &[&str], _, _)| KnownApp {
        app,
        title,
        packages,
        is_installed: is_any_installed(programs, is_installed),
    };
    ALL.iter().map(to_known_app).collect()
}

fn is_any_installed(programs: &[&str], is_installed: impl Fn(&str) -> bool) -> bool {
    programs.is_empty() || programs.iter().any(|program| is_installed(program))
}

/// Whether the app has a place for the theme yet. Firefox and the apps that are based on it make theirs the
/// first time they are started.
pub fn was_started(desk: &Desk, app: &str) -> bool {
    mozilla::ALL
        .iter()
        .find(|mozilla_app| mozilla_app.name == app)
        .is_none_or(|mozilla_app| mozilla_app.was_started(desk))
}

pub fn installed_apps(desk: &Desk) -> Vec<InstalledApp> {
    apps_installed_by(desk, is_installed)
}

fn apps_installed_by(desk: &Desk, is_installed: impl Fn(&str) -> bool) -> Vec<InstalledApp> {
    let installed = ALL.iter().filter(|(_, _, programs, ..)| is_any_installed(programs, &is_installed));
    installed
        .map(|(app, title, .., access)| InstalledApp { app, title, needs: missing_line(desk, access) })
        .collect()
}

fn missing_line(desk: &Desk, access: &ThemeAccess) -> Option<MissingLine> {
    // If the theme's folder is in the home folder, the line is written relative to that. Otherwise it gets
    // the full path.
    let fill_folder = |line: &str| match desk.output.strip_prefix(&desk.home) {
        Ok(relative_folder) => line.replace("{}", &format!("/{}", relative_folder.display())),
        Err(_) => {
            let line = line.replace(r#"os.getenv("HOME") .. "{}"#, "\"{}");
            let line =
                ["~{}", "${HOME}{}", "$HOME{}"].iter().fold(line, |line, home| line.replace(home, "{}"));
            line.replace("{}", &desk.output.to_string_lossy())
        }
    };
    let shorten = |path: &Path| home_folder::shorten(path, &desk.home);
    match access {
        Automatic => None,
        ConfigLine(file, marker, line) => {
            let file = desk.config.join(file);
            // The line can also be in another file in the same folder, which the main file reads.
            let folder = file.parent().unwrap_or(&file);
            (!has_line_in_files(folder, marker)).then(|| MissingLine {
                file: shorten(&file),
                line: fill_folder(line),
                path: file,
            })
        }
        ShellLine(marker, line) => {
            let files = SHELL_FILES.iter().map(|file| desk.home.join(file));
            let shell_files: Vec<_> =
                files.chain([desk.config.join("fish"), desk.config.join("zsh")]).collect();
            let file = shell_files.iter().find(|file| file.is_file()).unwrap_or(&shell_files[0]);
            let is_mentioned = shell_files.iter().any(|path| has_line_in_files(path, marker));
            (!is_mentioned).then(|| MissingLine {
                file: shorten(file),
                line: fill_folder(line),
                path: file.clone(),
            })
        }
        LoginScreen => (!sddm::is_set_up()).then(|| {
            let script = desk.templates.join("apps/sddm/install.sh");
            MissingLine {
                file: String::new(),
                line: format!("sudo sh '{}'", script.display()),
                path: PathBuf::new(),
            }
        }),
    }
}

/// Whether the text is on a line that isn't a comment, in this file or in any file in this folder.
fn has_line_in_files(path: &Path, marker: &str) -> bool {
    let mut files_left = MAX_FILES;
    let mut waiting: Vec<(PathBuf, usize)> = vec![(path.into(), 0)];
    while let Some((path, depth)) = waiting.pop() {
        let Ok(metadata) = fs::metadata(&path) else { continue };
        if metadata.is_dir() {
            if depth < MAX_DEPTH {
                let entries = path.read_dir().into_iter().flatten().flatten();
                waiting.extend(entries.map(|entry| (entry.path(), depth + 1)));
            }
            continue;
        }
        if files_left == 0 {
            return false;
        }
        files_left -= 1;
        if metadata.is_file()
            && metadata.len() <= MAX_FILE_BYTES
            && fs::read(&path).is_ok_and(|text| has_code_line(&text, marker))
        {
            return true;
        }
    }
    false
}

fn has_code_line(text: &[u8], marker: &str) -> bool {
    let is_comment = |line: &str| {
        ["#", "--", "//", ";"].iter().any(|comment_sign| line.trim_start().starts_with(comment_sign))
    };
    String::from_utf8_lossy(text).lines().any(|line| line.contains(marker) && !is_comment(line))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::{apps, desk::tests::TestHome};

    #[test]
    fn both_app_lists_match() {
        let sorted = |mut names: Vec<&'static str>| {
            names.sort_unstable();
            names
        };
        let reach_names = sorted(ALL.iter().map(|(name, ..)| *name).collect());
        assert_eq!(reach_names, sorted(apps::ALL.iter().map(|app| app.name).collect()));
    }

    #[test]
    fn a_missing_line_is_reported() {
        let home = TestHome::new("reach");
        let desk = &home.desk;
        let missing_line_of = |app: &str| {
            apps_installed_by(desk, |_| true)
                .into_iter()
                .find(|candidate| candidate.app == app)
                .unwrap()
                .needs
        };
        assert!(missing_line_of("gtk").is_none() && missing_line_of("firefox").is_none());
        assert!(missing_line_of("kitty").unwrap().file.ends_with("kitty/kitty.conf"));
        let write_config =
            |file: &str, text: &str| crate::desk::write_if_changed(&desk.config.join(file), text).unwrap();
        // A line that is added as the user is told to add it is found.
        for app in ["kitty", "nvim", "mpv", "cava", "qt", "cursor", "hyprland", "wallpaper", "qutebrowser"] {
            let file = match ALL.iter().find(|(name, ..)| *name == app).unwrap().4 {
                ConfigLine(file, ..) => file,
                _ => unreachable!("{app}"),
            };
            let line = missing_line_of(app).unwrap().line;
            assert!(!line.contains("{}"), "{line}");
            let before = fs::read_to_string(desk.config.join(file)).unwrap_or_default();
            // The path is replaced by a shorter one that ends in the same way.
            let line = line.replace(&*desk.output.to_string_lossy(), "/x/ostrobar/theme");
            write_config(file, &format!("{before}{line}\n"));
            assert_eq!(missing_line_of(app), None, "{app}: {line}");
        }
        write_config("swayimg/init.lua", "-- pcall(dofile, \"/x/ostrobar/theme/swayimg.lua\")\n");
        assert!(missing_line_of("swayimg").is_some(), "a comment doesn't do it");
        write_config("swayimg/lua/more.lua", "pcall(dofile, \"/x/ostrobar/theme/swayimg.lua\")\n");
        assert!(missing_line_of("swayimg").is_none(), "another of its files does");
        assert_eq!(apps_installed_by(desk, |_| false).len(), 1, "GTK is there as long as the bar is");
    }
}
