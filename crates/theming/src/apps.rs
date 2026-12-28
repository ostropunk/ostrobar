//! The list of apps that can follow the theme. This file also handles the apps that need little: a file made
//! from a template, a link to it, and a signal to the app if it is running.

use crate::{
    App, chromium, cursor,
    desk::{ChangeResult, Desk, is_installed, read_or_empty, split_section},
    fastfetch, gtk, hyprlock, mozilla, qt, sddm,
    theme_request::ThemeRequest,
    wallpaper, yazi,
};
use std::os::unix::fs::FileTypeExt;

pub const ALL: [App; 28] = [
    App { name: "kitty", update_files: update_kitty, reload: reload_kitty },
    App { name: "hyprland", update_files: update_hyprland, reload: reload_hyprland },
    App { name: "gtk", update_files: gtk::update_files, reload: gtk::reload },
    App { name: "qt", update_files: qt::update_files, reload: needs_no_reload },
    App { name: "starship", update_files: update_starship, reload: needs_no_reload },
    App { name: "cava", update_files: update_cava, reload: reload_cava },
    App { name: "nvim", update_files: update_nvim, reload: reload_nvim },
    App { name: "yazi", update_files: yazi::update_files, reload: needs_no_reload },
    App { name: "mpv", update_files: update_mpv, reload: needs_no_reload },
    App { name: "qutebrowser", update_files: update_qutebrowser, reload: reload_qutebrowser },
    App { name: "swayimg", update_files: update_swayimg, reload: needs_no_reload },
    App { name: "apertiph", update_files: update_apertiph, reload: needs_no_reload },
    App { name: "hyprtoolkit", update_files: update_hyprtoolkit, reload: needs_no_reload },
    App { name: "fastfetch", update_files: fastfetch::update_files, reload: needs_no_reload },
    App { name: "hyprlock", update_files: hyprlock::update_files, reload: needs_no_reload },
    App {
        name: "firefox",
        update_files: |desk, theme_request| mozilla::update_files(&mozilla::FIREFOX, desk, theme_request),
        reload: needs_no_reload,
    },
    App {
        name: "librewolf",
        update_files: |desk, theme_request| mozilla::update_files(&mozilla::LIBREWOLF, desk, theme_request),
        reload: needs_no_reload,
    },
    App {
        name: "floorp",
        update_files: |desk, theme_request| mozilla::update_files(&mozilla::FLOORP, desk, theme_request),
        reload: needs_no_reload,
    },
    App {
        name: "waterfox",
        update_files: |desk, theme_request| mozilla::update_files(&mozilla::WATERFOX, desk, theme_request),
        reload: needs_no_reload,
    },
    App {
        name: "zen",
        update_files: |desk, theme_request| mozilla::update_files(&mozilla::ZEN, desk, theme_request),
        reload: needs_no_reload,
    },
    App {
        name: "thunderbird",
        update_files: |desk, theme_request| mozilla::update_files(&mozilla::THUNDERBIRD, desk, theme_request),
        reload: needs_no_reload,
    },
    App {
        name: "chromium",
        update_files: |desk, theme_request| chromium::update_files(&chromium::CHROMIUM, desk, theme_request),
        reload: needs_no_reload,
    },
    App {
        name: "chrome",
        update_files: |desk, theme_request| chromium::update_files(&chromium::CHROME, desk, theme_request),
        reload: needs_no_reload,
    },
    App {
        name: "brave",
        update_files: |desk, theme_request| chromium::update_files(&chromium::BRAVE, desk, theme_request),
        reload: needs_no_reload,
    },
    App {
        name: "edge",
        update_files: |desk, theme_request| chromium::update_files(&chromium::EDGE, desk, theme_request),
        reload: needs_no_reload,
    },
    App { name: "cursor", update_files: cursor::update_files, reload: cursor::reload },
    // The wallpaper comes late because its picture may have to be downloaded. The login screen comes after it
    // because it uses the same picture.
    App { name: "wallpaper", update_files: wallpaper::update_files, reload: wallpaper::reload },
    App { name: "sddm", update_files: sddm::update_files, reload: needs_no_reload },
];

/// Used for apps that notice when their file changes, or that read it the next time they start.
fn needs_no_reload(_: &Desk, _: Option<&ThemeRequest>) {}

/// Makes or removes a single file that the app's own config includes.
fn update_single_file(desk: &Desk, theme_request: Option<&ThemeRequest>, name: &str) -> ChangeResult {
    match theme_request {
        Some(theme_request) => desk.make_file(name, name, theme_request),
        None => desk.remove_files(&[name]),
    }
}

fn update_kitty(desk: &Desk, theme_request: Option<&ThemeRequest>) -> ChangeResult {
    update_single_file(desk, theme_request, "kitty.conf")
}

fn reload_kitty(desk: &Desk, _: Option<&ThemeRequest>) {
    desk.run_command(&["pkill", "-USR1", "-x", "kitty"]);
}

fn update_hyprland(desk: &Desk, theme_request: Option<&ThemeRequest>) -> ChangeResult {
    update_single_file(desk, theme_request, "hyprland.lua")
}

fn reload_hyprland(desk: &Desk, theme_request: Option<&ThemeRequest>) {
    match theme_request {
        Some(_) => desk.run_command(&["hyprctl", "eval", &lua_to_run(desk, "hyprland.lua")]),
        None => desk.run_command(&["hyprctl", "reload", "config-only"]),
    }
}

/// Returns the Lua code that runs one of the files made here.
fn lua_to_run(desk: &Desk, name: &str) -> String {
    format!("dofile({:?})", desk.output.join(name))
}

/// Copies the user's starship.toml, with the theme's colours as its palette. Starship reads the file at every
/// prompt.
fn update_starship(desk: &Desk, theme_request: Option<&ThemeRequest>) -> ChangeResult {
    let Some(theme_request) = theme_request else { return desk.remove_files(&["starship.toml"]) };
    let (_, own_config) =
        split_section(&read_or_empty(&desk.config.join("starship.toml"))?, "palettes.ostrobar");
    let palette = desk.fill_template("starship.toml", theme_request)?;
    crate::desk::write_if_changed(
        &desk.output.join("starship.toml"),
        &format!("{}\n\n{palette}", own_config.trim_end()),
    )
}

fn update_cava(desk: &Desk, theme_request: Option<&ThemeRequest>) -> ChangeResult {
    let link = desk.config.join("cava/themes/ostrobar");
    match theme_request {
        Some(theme_request) => Ok(desk.make_file("cava", "cava", theme_request)? | desk.link(&link, "cava")?),
        None => Ok(desk.unlink(&link, "cava")? | desk.remove_files(&["cava"])?),
    }
}

fn reload_cava(desk: &Desk, _: Option<&ThemeRequest>) {
    desk.run_command(&["pkill", "-USR2", "-x", "cava"]);
}

fn update_nvim(desk: &Desk, theme_request: Option<&ThemeRequest>) -> ChangeResult {
    update_single_file(desk, theme_request, "nvim.lua")
}

/// Tells every open nvim through its socket. The change is sent as an expression and not as key presses, so
/// it doesn't disturb what the user is doing there.
fn reload_nvim(desk: &Desk, theme_request: Option<&ThemeRequest>) {
    let lua = match theme_request {
        Some(_) => lua_to_run(desk, "nvim.lua"),
        None => "vim.cmd.colorscheme(\"default\")".into(),
    };
    let entries =
        desk.runtime.iter().filter_map(|runtime_folder| runtime_folder.read_dir().ok()).flatten().flatten();
    for file in entries {
        let name = file.file_name().to_string_lossy().into_owned();
        let is_nvim = name.starts_with("nvim.") && name.ends_with(".0");
        if is_nvim && file.file_type().is_ok_and(|file_type| file_type.is_socket()) {
            let (socket, expression) = (file.path(), format!("execute('lua {lua}')"));
            desk.run_command(&["nvim", "--server", &socket.to_string_lossy(), "--remote-expr", &expression]);
        }
    }
}

/// The user's mpv.conf includes the first file, and mpv finds the other two through links. If mpv is left out
/// of the theme, the first file stays but is empty, because mpv would complain if a file that it includes
/// didn't exist.
fn update_mpv(desk: &Desk, theme_request: Option<&ThemeRequest>) -> ChangeResult {
    const OPTION_FILES: [(&str, &str); 2] =
        [("osc.conf", "mpv-osc.conf"), ("console.conf", "mpv-console.conf")];
    let mut has_changed = match theme_request {
        Some(theme_request) => desk.make_file("mpv.conf", "mpv.conf", theme_request)?,
        None if desk.output.join("mpv.conf").exists() => crate::desk::write_if_changed(
            &desk.output.join("mpv.conf"),
            "# mpv: left out of the bar's theme\n",
        )?,
        None => false,
    };
    for (option, name) in OPTION_FILES {
        let link = desk.config.join("mpv/script-opts").join(option);
        has_changed |= match theme_request {
            Some(theme_request) => desk.make_file(name, name, theme_request)? | desk.link(&link, name)?,
            None => desk.unlink(&link, name)? | desk.remove_files(&[name])?,
        };
    }
    Ok(has_changed)
}

fn update_qutebrowser(desk: &Desk, theme_request: Option<&ThemeRequest>) -> ChangeResult {
    update_single_file(desk, theme_request, "qutebrowser.py")
}

/// Only tells qutebrowser if it is running, because the command would start it otherwise. `--clear` also
/// removes the theme's colours.
fn reload_qutebrowser(desk: &Desk, theme_request: Option<&ThemeRequest>) {
    if desk.command_output(&["pgrep", "-x", "qutebrowser"]).is_some() {
        let command = if theme_request.is_some() { ":config-source" } else { ":config-source --clear" };
        desk.run_command(&["qutebrowser", command]);
    }
}

fn update_swayimg(desk: &Desk, theme_request: Option<&ThemeRequest>) -> ChangeResult {
    update_single_file(desk, theme_request, "swayimg.lua")
}

/// Apertiph uses GTK 4's colours, but only those of the current theme. It reads its file again whenever the file
/// changes. It was called Snaps before, so what the bar made for Snaps is removed.
fn update_apertiph(desk: &Desk, theme_request: Option<&ThemeRequest>) -> ChangeResult {
    const STYLE_FILE: &str = "apertiph.css";
    let link = desk.config.join("apertiph/style.css");
    if theme_request.is_some() && !is_installed("apertiph") {
        return Ok(false);
    }
    let has_changed = match theme_request {
        Some(theme_request) => {
            desk.make_file(STYLE_FILE, "gtk4.css", theme_request)? | desk.link(&link, STYLE_FILE)?
        }
        None => desk.unlink(&link, STYLE_FILE)? | desk.remove_files(&[STYLE_FILE])?,
    };
    // Apertiph may have brought a link to the old file along, which has just been replaced.
    let old_link = desk.config.join("snaps/style.css");
    Ok(has_changed | desk.unlink(&old_link, "snaps.css")? | desk.remove_files(&["snaps.css"])?)
}

/// The colours of Hyprland's own windows. A window that is open watches the link and not the file, so the
/// link is replaced when the file has changed.
fn update_hyprtoolkit(desk: &Desk, theme_request: Option<&ThemeRequest>) -> ChangeResult {
    const CONFIG_FILE: &str = "hyprtoolkit.conf";
    let link = desk.config.join("hypr").join(CONFIG_FILE);
    let Some(theme_request) = theme_request else {
        return Ok(desk.unlink(&link, CONFIG_FILE)? | desk.remove_files(&[CONFIG_FILE])?);
    };
    let has_changed = desk.make_file(CONFIG_FILE, CONFIG_FILE, theme_request)?;
    let is_link_new = desk.link(&link, CONFIG_FILE)?;
    if has_changed && !is_link_new {
        desk.replace_link(&link, CONFIG_FILE)?;
    }
    Ok(has_changed | is_link_new)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::{apply_theme, desk::tests::TestHome, theme_request::tests::sample_theme_request};
    use serde_json::json;
    use std::fs;

    #[test]
    fn every_app_is_themed_and_restored_once() {
        let home = TestHome::new("apps");
        let desk = &home.desk;
        fs::create_dir_all(desk.config.join("yazi")).unwrap();
        let mut theme_request = sample_theme_request("nord/dark", false, "#ff8000");
        // Some apps only get their files if they are installed or have been started. Apertiph is left out
        // because the result would depend on the machine.
        theme_request.apps.insert("apertiph".into(), json!(false));
        // The drawings for the mouse cursor aren't in the repository.
        theme_request.apps.insert("cursor".into(), json!(false));
        let changed_count = ALL.len() - 13;
        let results = apply_theme(desk, &theme_request);
        assert!(results.iter().all(Result::is_ok), "{results:?}");
        assert_eq!(results.len(), changed_count);
        assert_eq!(apply_theme(desk, &theme_request), [], "the same again");
        for file in desk.output.read_dir().unwrap().flatten().filter(|entry| entry.path().is_file()) {
            // A picture isn't text, so it is skipped.
            let text = String::from_utf8(fs::read(file.path()).unwrap()).unwrap_or_default();
            assert!(!text.contains("{{"), "{:?}", file.path());
        }
        theme_request.theme = "other/dark".into();
        assert_eq!(
            apply_theme(desk, &theme_request).len(),
            changed_count - 2,
            "all but fastfetch and the gradient say its name"
        );
        for app in &ALL {
            theme_request.apps.insert(app.name.into(), json!(false));
        }
        assert_eq!(
            apply_theme(desk, &theme_request).len(),
            changed_count - 1,
            "there's no wallpaper to go back to"
        );
        assert_eq!(apply_theme(desk, &theme_request), [], "let go once");
        let links =
            ["cava/themes/ostrobar", "mpv/script-opts/osc.conf", "gtk-4.0/gtk.css", "hypr/hyprtoolkit.conf"];
        assert!(links.iter().all(|link| !desk.config.join(link).is_symlink()));
    }

    #[test]
    fn one_failure_does_not_stop_the_others() {
        let home = TestHome::new("trouble");
        let desk = &home.desk;
        fs::create_dir_all(desk.config.join("hypr")).unwrap();
        fs::write(desk.config.join("hypr/hyprtoolkit.conf"), "mine").unwrap();
        let mut theme_request = sample_theme_request("nord/dark", false, "#ff8000");
        theme_request.apps.insert("nope".into(), json!(true));
        theme_request.apps.insert("cursor".into(), json!(false));
        let problems: Vec<_> =
            apply_theme(desk, &theme_request).into_iter().filter_map(Result::err).collect();
        assert!(
            problems.len() == 2
                && problems[0].starts_with("nope:")
                && problems[1].starts_with("hyprtoolkit:"),
            "{problems:?}"
        );
        assert!(desk.output.join("kitty.conf").is_file());
    }

    #[test]
    fn starship_keeps_the_rest_of_the_users_config() {
        let home = TestHome::new("starship");
        let desk = &home.desk;
        fs::create_dir_all(&desk.config).unwrap();
        let own_config =
            "palette = \"ostrobar\"\n\n[palettes.ostrobar]\nold = \"#111111\"\n\n[character]\nx = 1\n";
        fs::write(desk.config.join("starship.toml"), own_config).unwrap();
        update_starship(desk, Some(&sample_theme_request("nord/dark", false, "#ff8000"))).unwrap();
        let written_config = read_or_empty(&desk.output.join("starship.toml")).unwrap();
        assert!(
            written_config.starts_with("palette = \"ostrobar\"\n\n[character]\nx = 1\n\n")
                && !written_config.contains("old"),
            "{written_config}"
        );
        assert_eq!(written_config.lines().filter(|line| *line == "[palettes.ostrobar]").count(), 1);
    }

    #[test]
    fn an_open_hyprtoolkit_window_sees_a_new_link() {
        use std::os::unix::fs::MetadataExt;
        let home = TestHome::new("toolkit");
        let link = home.desk.config.join("hypr/hyprtoolkit.conf");
        let inode_with_color = |color| {
            update_hyprtoolkit(&home.desk, Some(&sample_theme_request("nord/dark", false, color))).unwrap();
            fs::symlink_metadata(&link).unwrap().ino()
        };
        let first_inode = inode_with_color("#ff8000");
        assert_eq!(first_inode, inode_with_color("#ff8000"));
        assert_ne!(first_inode, inode_with_color("#0080ff"));
    }
    #[test]
    fn what_was_made_for_snaps_is_removed() {
        let home = TestHome::new("snaps");
        let desk = &home.desk;
        let link = desk.config.join("snaps/style.css");
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        fs::create_dir_all(&desk.output).unwrap();
        let file = desk.output.join("snaps.css");
        fs::write(&file, "old").unwrap();
        std::os::unix::fs::symlink(&file, &link).unwrap();
        assert_eq!(update_apertiph(desk, None), Ok(true));
        assert!(!file.exists() && link.symlink_metadata().is_err());
        assert_eq!(update_apertiph(desk, None), Ok(false));
    }
}
