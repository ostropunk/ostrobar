//! The list of apps that can follow the theme. This file also handles the apps that need little: a file made
//! from a template, a link to it, and a signal to the app if it is running.

use crate::{
    App, chromium, cursor,
    desk::{Desk, Done, is_installed, read, table},
    fastfetch, gtk, hyprlock, mozilla,
    order::Order,
    qt, sddm, wallpaper, yazi,
};
use std::os::unix::fs::FileTypeExt;

pub const ALL: [App; 28] = [
    App { name: "kitty", files: kitty, tell: tell_kitty },
    App { name: "hyprland", files: hyprland, tell: tell_hyprland },
    App { name: "gtk", files: gtk::files, tell: gtk::tell },
    App { name: "qt", files: qt::files, tell: by_itself },
    App { name: "starship", files: starship, tell: by_itself },
    App { name: "cava", files: cava, tell: tell_cava },
    App { name: "nvim", files: nvim, tell: tell_nvim },
    App { name: "yazi", files: yazi::files, tell: by_itself },
    App { name: "mpv", files: mpv, tell: by_itself },
    App { name: "qutebrowser", files: qutebrowser, tell: tell_qutebrowser },
    App { name: "swayimg", files: swayimg, tell: by_itself },
    App { name: "snaps", files: snaps, tell: by_itself },
    App { name: "hyprtoolkit", files: hyprtoolkit, tell: by_itself },
    App { name: "fastfetch", files: fastfetch::files, tell: by_itself },
    App { name: "hyprlock", files: hyprlock::files, tell: by_itself },
    App {
        name: "firefox",
        files: |desk, order| mozilla::files(&mozilla::FIREFOX, desk, order),
        tell: by_itself,
    },
    App {
        name: "librewolf",
        files: |desk, order| mozilla::files(&mozilla::LIBREWOLF, desk, order),
        tell: by_itself,
    },
    App {
        name: "floorp",
        files: |desk, order| mozilla::files(&mozilla::FLOORP, desk, order),
        tell: by_itself,
    },
    App {
        name: "waterfox",
        files: |desk, order| mozilla::files(&mozilla::WATERFOX, desk, order),
        tell: by_itself,
    },
    App { name: "zen", files: |desk, order| mozilla::files(&mozilla::ZEN, desk, order), tell: by_itself },
    App {
        name: "thunderbird",
        files: |desk, order| mozilla::files(&mozilla::THUNDERBIRD, desk, order),
        tell: by_itself,
    },
    App {
        name: "chromium",
        files: |desk, order| chromium::files(&chromium::CHROMIUM, desk, order),
        tell: by_itself,
    },
    App {
        name: "chrome",
        files: |desk, order| chromium::files(&chromium::CHROME, desk, order),
        tell: by_itself,
    },
    App {
        name: "brave",
        files: |desk, order| chromium::files(&chromium::BRAVE, desk, order),
        tell: by_itself,
    },
    App { name: "edge", files: |desk, order| chromium::files(&chromium::EDGE, desk, order), tell: by_itself },
    App { name: "cursor", files: cursor::files, tell: cursor::tell },
    // The wallpaper comes late because its picture may have to be downloaded. The login screen comes after it
    // because it uses the same picture.
    App { name: "wallpaper", files: wallpaper::files, tell: wallpaper::tell },
    App { name: "sddm", files: sddm::files, tell: by_itself },
];

/// Used for apps that notice when their file changes, or that read it the next time they start.
fn by_itself(_: &Desk, _: Option<&Order>) {}

/// Makes or removes a single file that the app's own config includes.
fn one(desk: &Desk, order: Option<&Order>, name: &str) -> Done {
    match order {
        Some(order) => desk.make(name, name, order),
        None => desk.unmake(&[name]),
    }
}

fn kitty(desk: &Desk, order: Option<&Order>) -> Done {
    one(desk, order, "kitty.conf")
}

fn tell_kitty(desk: &Desk, _: Option<&Order>) {
    desk.run(&["pkill", "-USR1", "-x", "kitty"]);
}

fn hyprland(desk: &Desk, order: Option<&Order>) -> Done {
    one(desk, order, "hyprland.lua")
}

fn tell_hyprland(desk: &Desk, order: Option<&Order>) {
    match order {
        Some(_) => desk.run(&["hyprctl", "eval", &runs(desk, "hyprland.lua")]),
        None => desk.run(&["hyprctl", "reload", "config-only"]),
    }
}

/// Returns the Lua code that runs one of the files made here.
fn runs(desk: &Desk, name: &str) -> String {
    format!("dofile({:?})", desk.out.join(name))
}

/// Copies the user's starship.toml, with the theme's colours as its palette. Starship reads the file at every
/// prompt.
fn starship(desk: &Desk, order: Option<&Order>) -> Done {
    let Some(order) = order else { return desk.unmake(&["starship.toml"]) };
    let (_, own) = table(&read(&desk.config.join("starship.toml"))?, "palettes.ostrobar");
    let palette = desk.fill("starship.toml", order)?;
    crate::desk::write(&desk.out.join("starship.toml"), &format!("{}\n\n{palette}", own.trim_end()))
}

fn cava(desk: &Desk, order: Option<&Order>) -> Done {
    let link = desk.config.join("cava/themes/ostrobar");
    match order {
        Some(order) => Ok(desk.make("cava", "cava", order)? | desk.link(&link, "cava")?),
        None => Ok(desk.unlink(&link, "cava")? | desk.unmake(&["cava"])?),
    }
}

fn tell_cava(desk: &Desk, _: Option<&Order>) {
    desk.run(&["pkill", "-USR2", "-x", "cava"]);
}

fn nvim(desk: &Desk, order: Option<&Order>) -> Done {
    one(desk, order, "nvim.lua")
}

/// Tells every open nvim through its socket. The change is sent as an expression and not as key presses, so
/// it doesn't disturb what the user is doing there.
fn tell_nvim(desk: &Desk, order: Option<&Order>) {
    let lua = match order {
        Some(_) => runs(desk, "nvim.lua"),
        None => "vim.cmd.colorscheme(\"default\")".into(),
    };
    let folder = desk.runtime.iter().filter_map(|folder| folder.read_dir().ok()).flatten().flatten();
    for file in folder {
        let name = file.file_name().to_string_lossy().into_owned();
        let is_nvim = name.starts_with("nvim.") && name.ends_with(".0");
        if is_nvim && file.file_type().is_ok_and(|kind| kind.is_socket()) {
            let (socket, does) = (file.path(), format!("execute('lua {lua}')"));
            desk.run(&["nvim", "--server", &socket.to_string_lossy(), "--remote-expr", &does]);
        }
    }
}

/// The user's mpv.conf includes the first file, and mpv finds the other two through links. If mpv is left out
/// of the theme, the first file stays but is empty, because mpv would complain if a file that it includes
/// didn't exist.
fn mpv(desk: &Desk, order: Option<&Order>) -> Done {
    const OPTIONS: [(&str, &str); 2] = [("osc.conf", "mpv-osc.conf"), ("console.conf", "mpv-console.conf")];
    let mut changed = match order {
        Some(order) => desk.make("mpv.conf", "mpv.conf", order)?,
        None if desk.out.join("mpv.conf").exists() => {
            crate::desk::write(&desk.out.join("mpv.conf"), "# mpv: left out of the bar's theme\n")?
        }
        None => false,
    };
    for (option, name) in OPTIONS {
        let link = desk.config.join("mpv/script-opts").join(option);
        changed |= match order {
            Some(order) => desk.make(name, name, order)? | desk.link(&link, name)?,
            None => desk.unlink(&link, name)? | desk.unmake(&[name])?,
        };
    }
    Ok(changed)
}

fn qutebrowser(desk: &Desk, order: Option<&Order>) -> Done {
    one(desk, order, "qutebrowser.py")
}

/// Only tells qutebrowser if it is running, because the command would start it otherwise. `--clear` also
/// removes the theme's colours.
fn tell_qutebrowser(desk: &Desk, order: Option<&Order>) {
    if desk.ask(&["pgrep", "-x", "qutebrowser"]).is_some() {
        let does = if order.is_some() { ":config-source" } else { ":config-source --clear" };
        desk.run(&["qutebrowser", does]);
    }
}

fn swayimg(desk: &Desk, order: Option<&Order>) -> Done {
    one(desk, order, "swayimg.lua")
}

/// Snaps uses GTK 4's colours, but only those of the current theme. It reads its file again whenever the file
/// changes.
fn snaps(desk: &Desk, order: Option<&Order>) -> Done {
    let link = desk.config.join("snaps/style.css");
    match order {
        Some(_) if !is_installed("snaps") => Ok(false),
        Some(order) => Ok(desk.make("snaps.css", "gtk4.css", order)? | desk.link(&link, "snaps.css")?),
        None => Ok(desk.unlink(&link, "snaps.css")? | desk.unmake(&["snaps.css"])?),
    }
}

/// The colours of Hyprland's own windows. A window that is open watches the link and not the file, so the
/// link is replaced when the file has changed.
fn hyprtoolkit(desk: &Desk, order: Option<&Order>) -> Done {
    const NAME: &str = "hyprtoolkit.conf";
    let link = desk.config.join("hypr").join(NAME);
    let Some(order) = order else { return Ok(desk.unlink(&link, NAME)? | desk.unmake(&[NAME])?) };
    let changed = desk.make(NAME, NAME, order)?;
    let linked = desk.link(&link, NAME)?;
    if changed && !linked {
        desk.link_anew(&link, NAME)?;
    }
    Ok(changed | linked)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::{apply, desk::tests::Home, order::tests::order};
    use serde_json::json;
    use std::fs;

    #[test]
    fn every_app_takes_the_theme_once_and_lets_go() {
        let home = Home::new("apps");
        let desk = &home.0;
        fs::create_dir_all(desk.config.join("yazi")).unwrap();
        let mut order = order("nord/dark", false, "#ff8000");
        // Some apps only get their files if they are installed or have been started. Snaps is left out
        // because the result would depend on the machine.
        order.apps.insert("snaps".into(), json!(false));
        // The drawings for the mouse pointer aren't in the repository.
        order.apps.insert("cursor".into(), json!(false));
        let all = ALL.len() - 13;
        let said = apply(desk, &order);
        assert!(said.iter().all(Result::is_ok), "{said:?}");
        assert_eq!(said.len(), all);
        assert_eq!(apply(desk, &order), [], "the same again");
        for file in desk.out.read_dir().unwrap().flatten().filter(|f| f.path().is_file()) {
            // A picture isn't text, so it is skipped.
            let text = String::from_utf8(fs::read(file.path()).unwrap()).unwrap_or_default();
            assert!(!text.contains("{{"), "{:?}", file.path());
        }
        order.theme = "other/dark".into();
        assert_eq!(apply(desk, &order).len(), all - 2, "all but fastfetch and the gradient say its name");
        for app in &ALL {
            order.apps.insert(app.name.into(), json!(false));
        }
        assert_eq!(apply(desk, &order).len(), all - 1, "there's no wallpaper to go back to");
        assert_eq!(apply(desk, &order), [], "let go once");
        let links =
            ["cava/themes/ostrobar", "mpv/script-opts/osc.conf", "gtk-4.0/gtk.css", "hypr/hyprtoolkit.conf"];
        assert!(links.iter().all(|link| !desk.config.join(link).is_symlink()));
    }

    #[test]
    fn ones_trouble_is_not_the_others() {
        let home = Home::new("trouble");
        let desk = &home.0;
        fs::create_dir_all(desk.config.join("hypr")).unwrap();
        fs::write(desk.config.join("hypr/hyprtoolkit.conf"), "mine").unwrap();
        let mut order = order("nord/dark", false, "#ff8000");
        order.apps.insert("nope".into(), json!(true));
        order.apps.insert("cursor".into(), json!(false));
        let wrong: Vec<_> = apply(desk, &order).into_iter().filter_map(Result::err).collect();
        assert!(
            wrong.len() == 2 && wrong[0].starts_with("nope:") && wrong[1].starts_with("hyprtoolkit:"),
            "{wrong:?}"
        );
        assert!(desk.out.join("kitty.conf").is_file());
    }

    #[test]
    fn starship_keeps_the_rest_of_the_users() {
        let home = Home::new("starship");
        let desk = &home.0;
        fs::create_dir_all(&desk.config).unwrap();
        let own = "palette = \"ostrobar\"\n\n[palettes.ostrobar]\nold = \"#111111\"\n\n[character]\nx = 1\n";
        fs::write(desk.config.join("starship.toml"), own).unwrap();
        starship(desk, Some(&order("nord/dark", false, "#ff8000"))).unwrap();
        let made = read(&desk.out.join("starship.toml")).unwrap();
        assert!(
            made.starts_with("palette = \"ostrobar\"\n\n[character]\nx = 1\n\n") && !made.contains("old"),
            "{made}"
        );
        assert_eq!(made.lines().filter(|line| *line == "[palettes.ostrobar]").count(), 1);
    }

    #[test]
    fn an_open_hyprtoolkit_window_sees_a_new_link() {
        use std::os::unix::fs::MetadataExt;
        let home = Home::new("toolkit");
        let link = home.0.config.join("hypr/hyprtoolkit.conf");
        let inode = |color| {
            hyprtoolkit(&home.0, Some(&order("nord/dark", false, color))).unwrap();
            fs::symlink_metadata(&link).unwrap().ino()
        };
        let first = inode("#ff8000");
        assert_eq!(first, inode("#ff8000"));
        assert_ne!(first, inode("#0080ff"));
    }
}
