//! Which of the apps are installed, and whether the theme reaches them: some read it by a line in their own config.

use crate::{
    desk::{Desk, is_installed},
    mozilla, sddm,
};
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
};

/// A config can be in several files: so deep they're looked for, and so big and so many are read.
const DEEP: usize = 4;
const BIGGEST: u64 = 256 * 1024;
const MOST: usize = 300;

/// An installed app, for who shows them.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Reached {
    /// As in `"themeApps"`.
    pub app: &'static str,
    /// What it's called, for a program: the others have a name in the user's language.
    pub title: &'static str,
    /// Something's missing: what to add, and to which file. Without a file it's a command, to be run once.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub needs: Option<Needs>,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Needs {
    pub file: String,
    pub line: String,
    /// The file itself; empty for a command.
    #[serde(skip)]
    pub path: PathBuf,
}

/// How it comes to read the theme.
enum How {
    /// The bar sees to it.
    Itself,
    /// The file to add the line to, under the config folder, what's in such a line, and the line: `{}` is the theme's
    /// folder.
    Line(&'static str, &'static str, &'static str),
    /// The same in a file that the shell reads.
    Shell(&'static str, &'static str),
    LoginScreen,
}
use How::{Itself, Line, LoginScreen, Shell};

const SHELLS: [&str; 5] = [".bash_profile", ".bashrc", ".profile", ".zshrc", ".zprofile"];
const HYPRLAND: &str = "hypr/hyprland.lua";

/// Its name, what it's called, the programs that show it's there (any of them; none: it always is), its packages, and how.
type Row = (&'static str, &'static str, &'static [&'static str], &'static [&'static str], How);

const ALL: [Row; 28] = [
    ("gtk", "", &[], &["adw-gtk-theme", "papirus-icon-theme"], Itself),
    (
        "qt",
        "",
        &["qt5ct", "qt6ct"],
        &["qt5ct", "qt6ct-kde", "papirus-icon-theme"],
        Line(HYPRLAND, "QT_QPA_PLATFORMTHEME", r#"hl.env("QT_QPA_PLATFORMTHEME", "qt5ct")"#),
    ),
    (
        "hyprland",
        "",
        &["hyprctl"],
        &["hyprland"],
        Line(
            HYPRLAND,
            "ostrobar-rs/theme/hyprland.lua",
            r#"pcall(dofile, os.getenv("HOME") .. "{}/hyprland.lua")"#,
        ),
    ),
    ("hyprtoolkit", "", &["hyprctl"], &["hyprtoolkit"], Itself),
    (
        "hyprlock",
        "",
        &["hyprlock"],
        &["hyprlock"],
        Line("hypr/hyprlock.conf", "ostrobar-rs/theme/hyprlock.conf", "source = ~{}/hyprlock.conf"),
    ),
    (
        "wallpaper",
        "",
        &["hyprpaper"],
        &["hyprpaper"],
        Line(
            "hypr/hyprpaper.conf",
            "ostrobar-rs/theme/wallpaper",
            "wallpaper {\n    monitor =\n    path = ~{}/wallpaper\n}",
        ),
    ),
    (
        "cursor",
        "",
        &["hyprctl"],
        &[],
        Line(
            HYPRLAND,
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
        Line("kitty/kitty.conf", "ostrobar-rs/theme/kitty.conf", "include ${HOME}{}/kitty.conf"),
    ),
    (
        "starship",
        "starship",
        &["starship"],
        &["starship"],
        Shell("ostrobar-rs/theme/starship.toml", "export STARSHIP_CONFIG=$HOME{}/starship.toml"),
    ),
    ("cava", "cava", &["cava"], &["cava"], Line("cava/config", "'ostrobar'", "[color]\ntheme = 'ostrobar'")),
    ("fastfetch", "fastfetch", &["fastfetch"], &["fastfetch"], Itself),
    (
        "nvim",
        "Neovim",
        &["nvim"],
        &["neovim"],
        Line(
            "nvim/init.lua",
            "ostrobar-rs/theme/nvim.lua",
            r#"pcall(dofile, os.getenv("HOME") .. "{}/nvim.lua")"#,
        ),
    ),
    ("yazi", "yazi", &["yazi"], &["yazi"], Itself),
    (
        "mpv",
        "mpv",
        &["mpv"],
        &["mpv"],
        Line("mpv/mpv.conf", "ostrobar-rs/theme/mpv.conf", r#"include="~{}/mpv.conf""#),
    ),
    (
        "qutebrowser",
        "qutebrowser",
        &["qutebrowser"],
        &["qutebrowser"],
        Line(
            "qutebrowser/config.py",
            "ostrobar-rs/theme/qutebrowser.py",
            "import os\n_theme = os.path.expanduser(\"~{}/qutebrowser.py\")\nif os.path.exists(_theme):\n    config.source(_theme)",
        ),
    ),
    (
        "swayimg",
        "swayimg",
        &["swayimg"],
        &["swayimg"],
        Line(
            "swayimg/init.lua",
            "ostrobar-rs/theme/swayimg.lua",
            r#"pcall(dofile, os.getenv("HOME") .. "{}/swayimg.lua")"#,
        ),
    ),
    ("snaps", "Snaps", &["snaps"], &["snaps"], Itself),
    ("firefox", "Firefox", &["firefox"], &["firefox"], Itself),
    ("zen", "Zen", &["zen-browser", "zen"], &["zen-browser-bin"], Itself),
    ("librewolf", "LibreWolf", &["librewolf"], &["librewolf-bin"], Itself),
    ("floorp", "Floorp", &["floorp"], &["floorp-bin"], Itself),
    ("waterfox", "Waterfox", &["waterfox"], &["waterfox-bin"], Itself),
    ("thunderbird", "Thunderbird", &["thunderbird"], &["thunderbird"], Itself),
    ("chromium", "Chromium", &["chromium"], &["chromium"], Itself),
    ("chrome", "Chrome", &["google-chrome-stable", "google-chrome"], &["google-chrome"], Itself),
    ("brave", "Brave", &["brave", "brave-browser"], &["brave-bin"], Itself),
    ("edge", "Edge", &["microsoft-edge-stable", "microsoft-edge"], &["microsoft-edge-stable-bin"], Itself),
];

/// An app, there or not, for who chooses among them.
pub struct Known {
    pub app: &'static str,
    pub title: &'static str,
    pub packages: &'static [&'static str],
    pub is_installed: bool,
}

pub fn every() -> Vec<Known> {
    let one = |&(app, title, programs, packages, _): &(_, _, &[&str], _, _)| Known {
        app,
        title,
        packages,
        is_installed: is_there(programs, is_installed),
    };
    ALL.iter().map(one).collect()
}

fn is_there(programs: &[&str], is_installed: impl Fn(&str) -> bool) -> bool {
    programs.is_empty() || programs.iter().any(|program| is_installed(program))
}

/// Whether it has a place for the theme yet: Firefox and its kin make theirs at their first start.
pub fn was_started(desk: &Desk, app: &str) -> bool {
    mozilla::ALL.iter().find(|one| one.name == app).is_none_or(|one| one.was_started(desk))
}

pub fn installed(desk: &Desk) -> Vec<Reached> {
    installed_by(desk, is_installed)
}

fn installed_by(desk: &Desk, is_installed: impl Fn(&str) -> bool) -> Vec<Reached> {
    let there = ALL.iter().filter(|(_, _, programs, ..)| is_there(programs, &is_installed));
    there.map(|(app, title, .., how)| Reached { app, title, needs: needs(desk, how) }).collect()
}

fn needs(desk: &Desk, how: &How) -> Option<Needs> {
    // (under the home folder, as the lines have it: else as it is)
    let written = |line: &str| match desk.out.strip_prefix(&desk.home) {
        Ok(under) => line.replace("{}", &format!("/{}", under.display())),
        Err(_) => {
            let line = line.replace(r#"os.getenv("HOME") .. "{}"#, "\"{}");
            let line =
                ["~{}", "${HOME}{}", "$HOME{}"].iter().fold(line, |line, home| line.replace(home, "{}"));
            line.replace("{}", &desk.out.to_string_lossy())
        }
    };
    let short = |path: &Path| match path.strip_prefix(&desk.home) {
        Ok(under) => format!("~/{}", under.display()),
        Err(_) => path.display().to_string(),
    };
    match how {
        Itself => None,
        Line(file, has, line) => {
            let file = desk.config.join(file);
            // (or in another beside it, which that one reads)
            let folder = file.parent().unwrap_or(&file);
            (!mentions(folder, has)).then(|| Needs { file: short(&file), line: written(line), path: file })
        }
        Shell(has, line) => {
            let files = SHELLS.iter().map(|file| desk.home.join(file));
            let all: Vec<_> = files.chain([desk.config.join("fish"), desk.config.join("zsh")]).collect();
            let file = all.iter().find(|file| file.is_file()).unwrap_or(&all[0]);
            let has = all.iter().any(|path| mentions(path, has));
            (!has).then(|| Needs { file: short(file), line: written(line), path: file.clone() })
        }
        LoginScreen => (!sddm::is_set_up()).then(|| {
            let script = desk.templates.join("apps/sddm/install.sh");
            Needs {
                file: String::new(),
                line: format!("sudo sh '{}'", script.display()),
                path: PathBuf::new(),
            }
        }),
    }
}

/// A line that isn't a comment has it: in the file, or in one of the folder's.
fn mentions(path: &Path, what: &str) -> bool {
    let mut left = MOST;
    let mut all: Vec<(PathBuf, usize)> = vec![(path.into(), 0)];
    while let Some((path, deep)) = all.pop() {
        let Ok(about) = fs::metadata(&path) else { continue };
        if about.is_dir() {
            if deep < DEEP {
                let inside = path.read_dir().into_iter().flatten().flatten();
                all.extend(inside.map(|one| (one.path(), deep + 1)));
            }
            continue;
        }
        if left == 0 {
            return false;
        }
        left -= 1;
        if about.is_file() && about.len() <= BIGGEST && fs::read(&path).is_ok_and(|text| says(&text, what)) {
            return true;
        }
    }
    false
}

fn says(text: &[u8], what: &str) -> bool {
    let is_comment =
        |line: &str| ["#", "--", "//", ";"].iter().any(|sign| line.trim_start().starts_with(sign));
    String::from_utf8_lossy(text).lines().any(|line| line.contains(what) && !is_comment(line))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::{apps, desk::tests::Home};

    #[test]
    fn every_app_is_there() {
        let names = |mut all: Vec<&'static str>| {
            all.sort_unstable();
            all
        };
        let these = names(ALL.iter().map(|(name, ..)| *name).collect());
        assert_eq!(these, names(apps::ALL.iter().map(|app| app.name).collect()));
    }

    #[test]
    fn a_line_thats_missing() {
        let home = Home::new("reach");
        let desk = &home.0;
        let one =
            |app: &str| installed_by(desk, |_| true).into_iter().find(|one| one.app == app).unwrap().needs;
        assert!(one("gtk").is_none() && one("firefox").is_none());
        assert!(one("kitty").unwrap().file.ends_with("kitty/kitty.conf"));
        let write = |file: &str, text: &str| crate::desk::write(&desk.config.join(file), text).unwrap();
        // as it's told to be written it's found
        for app in ["kitty", "nvim", "mpv", "cava", "qt", "cursor", "hyprland", "wallpaper", "qutebrowser"] {
            let file = match ALL.iter().find(|(name, ..)| *name == app).unwrap().4 {
                Line(file, ..) => file,
                _ => unreachable!("{app}"),
            };
            let line = one(app).unwrap().line;
            assert!(!line.contains("{}"), "{line}");
            let before = fs::read_to_string(desk.config.join(file)).unwrap_or_default();
            // (a test's folders have no "ostrobar-rs" in them)
            let line = line.replace(&*desk.out.to_string_lossy(), "/x/ostrobar-rs/theme");
            write(file, &format!("{before}{line}\n"));
            assert_eq!(one(app), None, "{app}: {line}");
        }
        write("swayimg/init.lua", "-- pcall(dofile, \"/x/ostrobar-rs/theme/swayimg.lua\")\n");
        assert!(one("swayimg").is_some(), "a comment doesn't do it");
        write("swayimg/lua/more.lua", "pcall(dofile, \"/x/ostrobar-rs/theme/swayimg.lua\")\n");
        assert!(one("swayimg").is_none(), "another of its files does");
        assert_eq!(installed_by(desk, |_| false).len(), 1, "GTK is there as long as the bar is");
    }
}
