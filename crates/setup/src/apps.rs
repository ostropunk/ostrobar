//! The apps that follow the theme: which ones do, which packages they need, and the line that makes an app
//! read the theme.

use crate::{
    ask::Item,
    hyprland, login, lua,
    packages::{self, NeededPackages, has_program, run_succeeds},
    run::{Run, is_in_hyprland},
};
use ostrobar_core::{Object, config::Config, folders};
use ostrobar_theming::{
    desk::Desk,
    reach::{self, KnownApp, MissingLine},
};
use serde_json::{Value as Json, json};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

const APPS_SETTING: &str = "themeApps";
/// The cursor doesn't follow the theme in the default config, but it is suggested here, because the set-up
/// shows what it changes.
const CURSOR: &str = "cursor";
/// The terminal that Hyprland's example config opens. It is suggested if no terminal is installed.
const KITTY: &str = "kitty";
const TERMINALS: [&str; 9] =
    [KITTY, "foot", "alacritty", "wezterm", "ghostty", "konsole", "gnome-terminal", "xterm", "st"];
/// Where the line goes for these apps depends on the user's shell and plugins, so the user is told the line
/// and adds it.
const MANUAL_APPS: [&str; 2] = ["starship", "nvim"];
/// The entries that aren't a single program, each with the key of its name in the language files.
const TITLE_KEYS: [(&str, &str); 8] = [
    ("gtk", "gtk_apps"),
    ("qt", "qt_apps_title"),
    ("hyprland", "hyprland_s_borders"),
    ("hyprtoolkit", "hyprtoolkit_title"),
    ("hyprlock", "hyprlock_title"),
    ("wallpaper", "wallpaper_title"),
    (CURSOR, "the_cursor"),
    ("sddm", "sddm_title"),
];
const QT_THEME_VARIABLE: &str = "QT_QPA_PLATFORMTHEME";
const WALLPAPER_PROGRAM: &str = "hyprpaper";
/// The lock screen. The app, its program and its package all have this name.
pub const LOCK_SCREEN: &str = "hyprlock";
/// The browsers that the autoconfig can be installed in, and their folders. LibreWolf is left out, because it
/// has an autoconfig of its own and accepts only one.
const AUTOCONFIG_BROWSERS: [(&str, &str); 4] = [
    ("firefox", "/usr/lib/firefox"),
    ("zen", "/opt/zen-browser-bin"),
    ("floorp", "/usr/lib/floorp"),
    ("waterfox", "/opt/waterfox"),
];
/// The files of the autoconfig, and the copies of them that root has installed.
const AUTOCONFIG_FILES: [(&str, &str); 4] = [
    ("ostrobar.cfg", "/usr/local/share/ostrobar-autoconfig/ostrobar.cfg"),
    ("autoconfig.js", "/usr/local/share/ostrobar-autoconfig/autoconfig.js"),
    ("put-in.sh", "/usr/local/share/ostrobar-autoconfig/put-in.sh"),
    ("ostrobar-autoconfig.hook", "/etc/pacman.d/hooks/ostrobar-autoconfig.hook"),
];
const BROWSER_FILES: [&str; 2] = ["ostrobar.cfg", "defaults/pref/ostrobar-autoconfig.js"];
/// The most lines of a text that are shown before it is written.
const MAX_SHOWN_LINES: usize = 12;

/// The names of the chosen apps, as in `"themeApps"`.
pub type ChosenApps = BTreeSet<String>;

/// Something to write: `block` is added at the end of the file. If the file doesn't exist, it is made with
/// the text in `new_file_text`, or with `block` if that is None.
struct PlannedText {
    title: String,
    file: PathBuf,
    block: String,
    new_file_text: Option<String>,
}

impl PlannedText {
    /// Returns the text to write, and whether writing it makes a new file.
    fn text_to_write(&self) -> (&str, bool) {
        let is_new = !self.file.exists();
        (self.new_file_text.as_deref().filter(|_| is_new).unwrap_or(&self.block).trim_matches('\n'), is_new)
    }
}

fn theming_desk(run: &Run) -> Option<Desk> {
    Desk::new(run.folders.app_themes_folder(), run.folders.theme_templates_folder())
}

fn app_title(run: &Run, app: &str, own_title: &str) -> String {
    let entry = TITLE_KEYS.iter().find(|(name, _)| *name == app);
    entry.map_or_else(|| own_title.to_owned(), |(_, key)| run.t(key, &[]))
}

/// Whether an app follows the bar's theme. An app that the config doesn't name does.
pub fn is_app_themed(config: &Config, app: &str) -> bool {
    config.get(APPS_SETTING, app).and_then(Json::as_bool).unwrap_or(true)
}

/// Returns every app and its title.
pub fn app_titles(run: &Run) -> Vec<(&'static str, String)> {
    reach::known_apps().iter().map(|app| (app.app, app_title(run, app.app, app.title))).collect()
}

/// Returns every app, and those of their packages that aren't installed.
fn apps_and_missing_packages() -> (Vec<KnownApp>, Vec<String>) {
    let apps = reach::known_apps();
    let absent_packages =
        packages::missing_packages(apps.iter().flat_map(|app| app.packages.iter().copied()));
    (apps, absent_packages)
}

/// Whether something an app needs isn't installed. If the app is a program of its own and it is installed,
/// nothing is missing, whichever package it came from.
fn lacks_packages(app: &KnownApp, absent_packages: &[String]) -> bool {
    let is_installed_program = app.is_installed && !app.title.is_empty();
    !is_installed_program
        && (!app.is_installed
            || app
                .packages
                .iter()
                .any(|package| absent_packages.iter().any(|absent_package| absent_package == package)))
}

pub fn choose_apps(run: &Run) -> ChosenApps {
    println!("{}\n", run.t("they_take_the_bar_s_colours", &[]));
    let (apps, absent_packages) = apps_and_missing_packages();
    let own_setting = run.own_object(APPS_SETTING);
    let is_suggested = |app: &str| {
        run.is_app_themed(app) || app == CURSOR && own_setting.get(app) != Some(&Json::Bool(false))
    };
    let mut suggested: ChosenApps = apps
        .iter()
        .filter(|app| !lacks_packages(app, &absent_packages) && is_suggested(app.app))
        .map(|app| app.app.to_owned())
        .collect();
    if !TERMINALS.into_iter().any(has_program) {
        suggested.insert(KITTY.into());
    }
    let to_item = |app: &KnownApp| {
        let note = if lacks_packages(app, &absent_packages) {
            run.t("not_installed_choosing_it_installs_it", &[])
        } else {
            String::new()
        };
        Item::new(app.app, &app_title(run, app.app, app.title), &note)
    };
    let items: Vec<_> = apps.iter().map(to_item).collect();
    run.choose_many(&format!("{}.", run.t("the_apps_that_follow_the_theme", &[])), &items, suggested)
}

/// Returns what changes in `"themeApps"`, where null removes a value that is the same as the default. An app
/// that is neither installed nor chosen is left as it is, so that it follows the theme if it is installed
/// later.
pub fn setting_changes(run: &Run, chosen_apps: &ChosenApps) -> Object {
    let (apps, absent_packages) = apps_and_missing_packages();
    let default_setting = run.default_object(APPS_SETTING);
    let mut changes = Object::new();
    for app in apps {
        let is_chosen = chosen_apps.contains(app.app);
        if run.is_app_themed(app.app) == is_chosen || !is_chosen && lacks_packages(&app, &absent_packages) {
            continue;
        }
        let is_default = default_setting.get(app.app).and_then(Json::as_bool).unwrap_or(true) == is_chosen;
        changes.insert(app.app.into(), if is_default { Json::Null } else { json!(is_chosen) });
    }
    changes
}

/// Adds the packages that the chosen apps need to `needed`.
pub fn add_needed_packages(run: &Run, chosen_apps: &ChosenApps, needed: &mut NeededPackages) {
    for app in reach::known_apps().iter().filter(|app| chosen_apps.contains(app.app)) {
        if app.is_installed && !app.title.is_empty()
            || app.app == login::SDDM && login::needs_no_login_screen()
        {
            continue;
        }
        let reason = run.t("themeapps", &[("who", app_title(run, app.app, app.title).into())]);
        for package in app.packages {
            needed.entry((*package).into()).or_default().push(reason.clone());
        }
    }
}

/// Makes each chosen app read the theme. The user is asked once for all of them, or about each of them.
/// `locks_screen` is whether a chosen pill locks the screen.
pub fn connect_apps(run: &mut Run, chosen_apps: &ChosenApps, locks_screen: bool) -> Result<(), String> {
    let Some(desk) = theming_desk(run) else { return Ok(()) };
    println!("{}", run.t("most_read_the_theme_s_file", &[]));
    let (mut planned, mut manual_notes, mut automatic_apps) = (Vec::new(), Vec::new(), Vec::new());
    let lua_file = hyprland::config_file(run);
    let installed = reach::installed_apps(&desk);
    for app in installed.iter().filter(|app| chosen_apps.contains(app.app)) {
        let name = app_title(run, app.app, app.title);
        match &app.needs {
            None => automatic_apps.push(name),
            // The login screen is handled last, together with how Hyprland starts.
            Some(missing_line) if missing_line.path.as_os_str().is_empty() => {}
            Some(missing_line) if missing_line.path == lua_file && !lua_file.exists() => {}
            Some(missing_line) => match plan_config_line(run, app.app, &name, missing_line) {
                Ok(planned_text) => planned.push(planned_text),
                Err(note) => manual_notes.push(note),
            },
        }
    }
    // Without a config, the lock is a bare screen, so it gets one even if it isn't to follow the theme.
    let lock_config = run.config_folder().join("hypr/hyprlock.conf");
    if locks_screen && has_program(LOCK_SCREEN) && !chosen_apps.contains(LOCK_SCREEN) && !lock_config.exists()
    {
        planned.push(plan_lock_screen(run, lock_config, None)?);
    }
    let needs_wallpaper = chosen_apps.contains("wallpaper") && has_program(WALLPAPER_PROGRAM);
    if needs_wallpaper && lua_file.exists() {
        if lua::starts_program(&hyprland::config_text(run), WALLPAPER_PROGRAM) {
            let name = ("name", "hyprland.lua".into());
            println!("  ✓ {}", run.t("hyprpaper_at_login_starts_it_already", &[name]));
        } else {
            let title = run.t("hyprpaper_at_login", &[]);
            let block = lua::login_block("the wallpaper", &[WALLPAPER_PROGRAM]);
            planned.push(PlannedText { title, file: lua_file, block, new_file_text: None });
        }
    }
    if !automatic_apps.is_empty() {
        let apps = ("apps", automatic_apps.join(", ").into());
        println!("  ✓ {}", run.t("nothing_to_add_the_bar_puts", &[apps]));
    }
    let written_titles = write_planned(run, planned)?;
    for note in manual_notes {
        println!("\n{note}");
    }
    if written_titles.contains(&app_title(run, "qt", "")) && std::env::var_os(QT_THEME_VARIABLE).is_none() {
        println!("\n{}", run.t("qt_apps_follow_the_theme_after", &[]));
    }
    let is_wallpaper_off = needs_wallpaper
        && !run.is_dry_run
        && is_in_hyprland()
        && !run_succeeds(&["pgrep", "-x", WALLPAPER_PROGRAM]);
    if is_wallpaper_off
        && run.ask_yes_no(&format!("\n{}", run.t("start_hyprpaper_the_wallpaper_now", &[])), true)
    {
        run.start_in_hyprland(WALLPAPER_PROGRAM);
    }
    offer_autoconfig(run, &desk, chosen_apps);
    Ok(())
}

/// Returns the line to add to the app's file. If it can't simply go at the end, returns an error with a note
/// that tells the user what to do.
fn plan_config_line(
    run: &Run,
    app: &str,
    title: &str,
    missing_line: &MissingLine,
) -> Result<PlannedText, String> {
    let MissingLine { path, line, .. } = missing_line;
    let path_value = || ("home_path", run.short_path(path).into());
    let text = folders::read_file(path).ok().flatten();
    let has_line_starting = |line_start: &str| {
        text.iter().flat_map(|text| text.lines()).any(|line| line.replace(' ', "").starts_with(line_start))
    };
    if MANUAL_APPS.contains(&app) {
        return Err(match app {
            "nvim" => run.t("nvim_at_the_end_of_your", &[("lua", line.as_str().into())]),
            _ => run.t("starship_in_your_shell_s_startup", &[("toml", line.as_str().into())]),
        });
    }
    if app == "cava" && (has_line_starting("[color]") || has_line_starting("theme=")) {
        return Err(run.t("cava_in_under_color_set_theme", &[path_value()]));
    }
    // swayimg would lose its default settings if it got a file of its own.
    if app == "swayimg" && text.is_none() {
        return Err(run.t("swayimg_with_an_init_lua_of", &[path_value(), ("line", line.as_str().into())]));
    }
    if app == LOCK_SCREEN {
        if text.is_some() {
            let theme_file = run.folders.app_themes_folder().join("hyprlock.conf");
            let theme_path = ("home_path", run.short_path(&theme_file).into());
            return Err(run.t("the_lock_screen_your_hyprlock_conf", &[theme_path]));
        }
        return plan_lock_screen(run, path.clone(), Some(line));
    }
    let comment_sign = if path.extension().is_some_and(|extension| extension == "lua") { "--" } else { "#" };
    let extra_note = if app == "wallpaper" { ": take out a wallpaper block of your own" } else { "" };
    let block = format!("\n{comment_sign} the bar's theme (ostrobar setup){extra_note}\n{line}\n");
    let new_file_text = match app {
        "qutebrowser" => Some(format!(
            "# What you set in qutebrowser itself is read first; your own settings go between the two.\nconfig.load_autoconfig()\n{block}"
        )),
        "wallpaper" => Some(format!("{}\nsplash = false\n", block.trim_start())),
        _ => None,
    };
    Ok(PlannedText { title: title.into(), file: path.clone(), block, new_file_text })
}

/// Returns a complete config for hyprlock, for when there is none. If `theme_line` is None, the config doesn't read
/// the theme and has the colours of the example.
fn plan_lock_screen(
    run: &Run,
    config_file: PathBuf,
    theme_line: Option<&str>,
) -> Result<PlannedText, String> {
    let example_file = run.folders.theme_templates_folder().join("apps/hyprlock/hyprlock.conf");
    let text = folders::read_file(&example_file).ok().flatten();
    let text = text.ok_or_else(|| format!("{}: it can't be read", example_file.display()))?;
    let lines = text.lines().filter_map(|example_line| {
        if example_line.starts_with("source =") { theme_line } else { Some(example_line) }
    });
    let text: String = lines.flat_map(|output_line| [output_line, "\n"]).collect();
    Ok(PlannedText {
        title: run.t("hyprlock_title", &[]),
        file: config_file,
        block: text,
        new_file_text: None,
    })
}

/// Writes what the user agrees to, and returns the names of what was written.
fn write_planned(run: &mut Run, planned: Vec<PlannedText>) -> Result<Vec<String>, String> {
    let mut written_titles = Vec::new();
    if planned.is_empty() {
        return Ok(written_titles);
    }
    println!("\n{}", run.t("these_get_a_line_or_are", &[]));
    for planned_text in &planned {
        let (text, is_new) = planned_text.text_to_write();
        let line_count = ("count", text.lines().count().into());
        let placement =
            if is_new { run.t("new_file", &[]) } else { run.t("lines_at_the_end", &[line_count]) };
        println!("  {}: {}  {placement}", planned_text.title, run.short_path(&planned_text.file));
    }
    if run.is_dry_run {
        planned.iter().for_each(|planned_text| show_planned(run, planned_text));
        println!("{}", run.t("dry_run_not_written", &[]));
        return Ok(written_titles);
    }
    let answer = loop {
        match run.ask_for_text(&run.t("all_of_them_a_one_by", &[])).to_lowercase().chars().next() {
            None => break 'a',
            Some(answer) if "aon".contains(answer) => break answer,
            Some(_) => {}
        }
    };
    let planned_count = planned.len();
    for planned_text in planned {
        if answer == 'n' {
            break;
        }
        if answer == 'o' {
            show_planned(run, &planned_text);
            if !run.ask_yes_no(&format!("  {}", run.t("add_it", &[])), true) {
                continue;
            }
        }
        let (text, is_new) = planned_text.text_to_write();
        if is_new {
            run.make_file(&planned_text.title, &planned_text.file, &format!("{text}\n"))?;
        } else {
            run.add_to_file(&planned_text.title, &planned_text.file, &planned_text.block)?;
        }
        written_titles.push(planned_text.title);
    }
    if written_titles.len() < planned_count {
        println!("  {}", run.t("the_ones_left_out_docs_reference", &[]));
    }
    Ok(written_titles)
}

fn show_planned(run: &Run, planned_text: &PlannedText) {
    let (text, _) = planned_text.text_to_write();
    println!("\n  {}, {}:", planned_text.title, run.short_path(&planned_text.file));
    text.lines().take(MAX_SHOWN_LINES).for_each(|line| run.show_added_line(line));
    let hidden_line_count = text.lines().count().saturating_sub(MAX_SHOWN_LINES);
    if hidden_line_count > 0 {
        println!("    {}", run.t("more_lines", &[("count", hidden_line_count.into())]));
    }
}

/// Tells the user what the Firefox family of browsers still needs. They read the theme from a profile, which
/// is made when the browser is first started. They only show a new theme at once with the autoconfig, which
/// root has to install.
fn offer_autoconfig(run: &Run, desk: &Desk, chosen_apps: &ChosenApps) {
    let known_apps = reach::known_apps();
    let installed_apps: Vec<_> =
        known_apps.iter().filter(|app| app.is_installed && chosen_apps.contains(app.app)).collect();
    for app in installed_apps.iter().filter(|app| !reach::was_started(desk, app.app)) {
        println!("\n{}", run.t("hasn_t_been_started_yet_start", &[("title", app.title.into())]));
    }
    let browsers: Vec<(&str, &Path)> = installed_apps
        .iter()
        .filter_map(|app| {
            let (_, folder) = AUTOCONFIG_BROWSERS.iter().find(|(name, _)| *name == app.app)?;
            Some((app.title, Path::new(*folder)))
        })
        .filter(|(_, folder)| folder.join("defaults/pref").is_dir())
        .collect();
    if browsers.is_empty() {
        return;
    }
    let and_text = run.t("and", &[]);
    let join_titles = |titles: Vec<&str>| titles.join(&and_text);
    let joined_titles = join_titles(browsers.iter().map(|(title, _)| *title).collect());
    let names_value = || [("names", joined_titles.as_str().into())];
    let shipped_folder = run.folders.theme_templates_folder().join("apps/autoconfig");
    let is_same_file = |(name, copy): &(&str, &str)| {
        std::fs::read(copy).is_ok_and(|copy| {
            std::fs::read(shipped_folder.join(name)).is_ok_and(|shipped_copy| shipped_copy == copy)
        })
    };
    let titles_without: Vec<_> = browsers
        .iter()
        .filter(|(_, folder)| !BROWSER_FILES.iter().all(|file| folder.join(file).exists()))
        .map(|(title, _)| *title)
        .collect();
    let is_current = AUTOCONFIG_FILES.iter().all(is_same_file);
    if is_current && titles_without.is_empty() {
        println!("\n  ✓ {}", run.t("live_colours_ostrobar_s_autoconfig_is", &names_value()));
        return;
    }
    let is_single = browsers.len() == 1;
    let text_by_count = |single_key: &str, plural_key: &str| {
        run.t(if is_single { single_key } else { plural_key }, &names_value())
    };
    println!(
        "\n{}: {}",
        run.bold_text(&run.t("live", &names_value())),
        text_by_count("without_more_takes_a_new_theme", "without_more_take_a_new_theme")
    );
    let folders: Vec<_> = browsers.iter().map(|(_, folder)| folder.display().to_string()).collect();
    let values = [("names", joined_titles.as_str().into()), ("folders", folders.join(", ").into())];
    println!("{}", run.t("ostrobar_s_autoconfig_theming_apps_autoconfig", &values));
    if is_current {
        println!("{}", run.t("it_s_installed_but_not_in", &[("bar", join_titles(titles_without).into())]));
    } else if AUTOCONFIG_FILES.iter().any(|(_, copy)| Path::new(copy).exists()) {
        println!("{}", run.t("an_earlier_version_of_it_is", &[]));
    }
    let script = shipped_folder.join("install.sh").display().to_string();
    if !run.is_dry_run && run.ask_yes_no(&run.t("install_it_now_sudo_asks_for", &[]), false) {
        if run.run_command(&["sudo", "sh", &script]) {
            println!("  {}", run.t("restart_apps", &names_value()));
        }
    } else {
        println!("  {}", run.t("later", &[("script", format!("sudo sh {script}").into())]));
    }
}
