//! The apps that follow the theme: which ones do, which packages they need, and the line that makes an app
//! read the theme.

use crate::{
    ask::Item,
    hyprland, login, lua,
    packages::{self, Needed, has_program, succeeds},
    run::{Run, is_in_hyprland},
};
use ostrobar_core::{Object, config::Config, folders};
use ostrobar_theming::{
    desk::Desk,
    reach::{self, Known, Needs},
};
use serde_json::{Value as Json, json};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

const SETTING: &str = "themeApps";
/// The cursor doesn't follow the theme in the default config, but it is suggested here, because the set-up
/// shows what it changes.
const CURSOR: &str = "cursor";
/// The terminal that Hyprland's example config opens. It is suggested if no terminal is installed.
const KITTY: &str = "kitty";
const TERMINALS: [&str; 9] =
    [KITTY, "foot", "alacritty", "wezterm", "ghostty", "konsole", "gnome-terminal", "xterm", "st"];
/// Where the line goes for these apps depends on the user's shell and plugins, so the user is told the line
/// and adds it.
const BY_HAND: [&str; 2] = ["starship", "nvim"];
/// The entries that aren't a single program, each with the key of its name in the language files.
const NAMED: [(&str, &str); 8] = [
    ("gtk", "gtk_apps"),
    ("qt", "qt_apps_title"),
    ("hyprland", "hyprland_s_borders"),
    ("hyprtoolkit", "hyprtoolkit_title"),
    ("hyprlock", "hyprlock_title"),
    ("wallpaper", "wallpaper_title"),
    (CURSOR, "the_cursor"),
    ("sddm", "sddm_title"),
];
const QT_READS: &str = "QT_QPA_PLATFORMTHEME";
const WALLPAPER: &str = "hyprpaper";
/// The lock screen. The app, its program and its package all have this name.
pub const LOCK: &str = "hyprlock";
/// The browsers that the autoconfig can be installed in, and their folders. LibreWolf is left out, because it
/// has an autoconfig of its own and accepts only one.
const BROWSERS: [(&str, &str); 4] = [
    ("firefox", "/usr/lib/firefox"),
    ("zen", "/opt/zen-browser-bin"),
    ("floorp", "/usr/lib/floorp"),
    ("waterfox", "/opt/waterfox"),
];
/// The files of the autoconfig, and the copies of them that root has installed.
const AUTOCONFIG: [(&str, &str); 4] = [
    ("ostrobar.cfg", "/usr/local/share/ostrobar-autoconfig/ostrobar.cfg"),
    ("autoconfig.js", "/usr/local/share/ostrobar-autoconfig/autoconfig.js"),
    ("put-in.sh", "/usr/local/share/ostrobar-autoconfig/put-in.sh"),
    ("ostrobar-autoconfig.hook", "/etc/pacman.d/hooks/ostrobar-autoconfig.hook"),
];
const IN_A_BROWSER: [&str; 2] = ["ostrobar.cfg", "defaults/pref/ostrobar-autoconfig.js"];
/// The most lines of a text that are shown before it is written.
const SHOWN: usize = 12;

/// The names of the chosen apps, as in `"themeApps"`.
pub type Chosen = BTreeSet<String>;

/// Something to write: `block` is added at the end of the file. If the file doesn't exist, it is made with
/// the text in `new`, or with `block` if that is None.
struct Plan {
    what: String,
    file: PathBuf,
    block: String,
    new: Option<String>,
}

impl Plan {
    /// Returns the text to write, and whether writing it makes a new file.
    fn text(&self) -> (&str, bool) {
        let is_new = !self.file.exists();
        (self.new.as_deref().filter(|_| is_new).unwrap_or(&self.block).trim_matches('\n'), is_new)
    }
}

fn desk(run: &Run) -> Option<Desk> {
    Desk::new(run.folders.theming(), run.folders.templates())
}

fn title(run: &Run, app: &str, own: &str) -> String {
    let named = NAMED.iter().find(|(name, _)| *name == app);
    named.map_or_else(|| own.to_owned(), |(_, key)| run.t(key, &[]))
}

/// Whether an app follows the bar's theme. An app that the config doesn't name does.
pub fn follows(config: &Config, app: &str) -> bool {
    config.get(SETTING, app).and_then(Json::as_bool).unwrap_or(true)
}

/// Returns every app and its title.
pub fn titles(run: &Run) -> Vec<(&'static str, String)> {
    reach::every().iter().map(|app| (app.app, title(run, app.app, app.title))).collect()
}

/// Returns every app, and those of their packages that aren't installed.
fn all() -> (Vec<Known>, Vec<String>) {
    let all = reach::every();
    let absent = packages::missing(all.iter().flat_map(|app| app.packages.iter().copied()));
    (all, absent)
}

/// Whether something an app needs isn't installed. If the app is a program of its own and it is installed,
/// nothing is missing, whichever package it came from.
fn lacks(app: &Known, absent: &[String]) -> bool {
    let is_whole = app.is_installed && !app.title.is_empty();
    !is_whole && (!app.is_installed || app.packages.iter().any(|one| absent.iter().any(|name| name == one)))
}

pub fn choose(run: &Run) -> Chosen {
    println!("{}\n", run.t("they_take_the_bar_s_colours", &[]));
    let (all, absent) = all();
    let own = run.own(SETTING);
    let is_on = |app: &str| run.follows(app) || app == CURSOR && own.get(app) != Some(&Json::Bool(false));
    let mut on: Chosen = all
        .iter()
        .filter(|app| !lacks(app, &absent) && is_on(app.app))
        .map(|app| app.app.to_owned())
        .collect();
    if !TERMINALS.into_iter().any(has_program) {
        on.insert(KITTY.into());
    }
    let item = |app: &Known| {
        let note = if lacks(app, &absent) {
            run.t("not_installed_choosing_it_installs_it", &[])
        } else {
            String::new()
        };
        Item::new(app.app, &title(run, app.app, app.title), &note)
    };
    let items: Vec<_> = all.iter().map(item).collect();
    run.many(&format!("{}.", run.t("the_apps_that_follow_the_theme", &[])), &items, on)
}

/// Returns what changes in `"themeApps"`, where null removes a value that is the same as the default. An app
/// that is neither installed nor chosen is left as it is, so that it follows the theme if it is installed
/// later.
pub fn changes(run: &Run, chosen: &Chosen) -> Object {
    let (all, absent) = all();
    let default = run.default_object(SETTING);
    let mut changes = Object::new();
    for app in all {
        let is_chosen = chosen.contains(app.app);
        if run.follows(app.app) == is_chosen || !is_chosen && lacks(&app, &absent) {
            continue;
        }
        let is_default = default.get(app.app).and_then(Json::as_bool).unwrap_or(true) == is_chosen;
        changes.insert(app.app.into(), if is_default { Json::Null } else { json!(is_chosen) });
    }
    changes
}

/// Adds the packages that the chosen apps need to `needed`.
pub fn packages(run: &Run, chosen: &Chosen, needed: &mut Needed) {
    for app in reach::every().iter().filter(|app| chosen.contains(app.app)) {
        if app.is_installed && !app.title.is_empty() || app.app == login::SDDM && login::needs_no_screen() {
            continue;
        }
        let who = run.t("themeapps", &[("who", title(run, app.app, app.title).into())]);
        for package in app.packages {
            needed.entry((*package).into()).or_default().push(who.clone());
        }
    }
}

/// Makes each chosen app read the theme. The user is asked once for all of them, or about each of them.
/// `locks` is whether a chosen pill locks the screen.
pub fn hook_up(run: &mut Run, chosen: &Chosen, locks: bool) -> Result<(), String> {
    let Some(desk) = desk(run) else { return Ok(()) };
    println!("{}", run.t("most_read_the_theme_s_file", &[]));
    let (mut plan, mut notes, mut by_itself) = (Vec::new(), Vec::new(), Vec::new());
    let lua = hyprland::file(run);
    let installed = reach::installed(&desk);
    for app in installed.iter().filter(|app| chosen.contains(app.app)) {
        let name = title(run, app.app, app.title);
        match &app.needs {
            None => by_itself.push(name),
            // The login screen is handled last, together with how Hyprland starts.
            Some(needs) if needs.path.as_os_str().is_empty() => {}
            Some(needs) if needs.path == lua && !lua.exists() => {}
            Some(needs) => match with_line(run, app.app, &name, needs) {
                Ok(one) => plan.push(one),
                Err(note) => notes.push(note),
            },
        }
    }
    // Without a config, the lock is a bare screen, so it gets one even if it isn't to follow the theme.
    let lock = run.config_folder().join("hypr/hyprlock.conf");
    if locks && has_program(LOCK) && !chosen.contains(LOCK) && !lock.exists() {
        plan.push(lock_screen(run, lock, None)?);
    }
    let wallpaper = chosen.contains("wallpaper") && has_program(WALLPAPER);
    if wallpaper && lua.exists() {
        if lua::starts(&hyprland::text(run), WALLPAPER) {
            let name = ("name", "hyprland.lua".into());
            println!("  ✓ {}", run.t("hyprpaper_at_login_starts_it_already", &[name]));
        } else {
            let what = run.t("hyprpaper_at_login", &[]);
            let block = lua::at_login("the wallpaper", &[WALLPAPER]);
            plan.push(Plan { what, file: lua, block, new: None });
        }
    }
    if !by_itself.is_empty() {
        let apps = ("apps", by_itself.join(", ").into());
        println!("  ✓ {}", run.t("nothing_to_add_the_bar_puts", &[apps]));
    }
    let done = carry_out(run, plan)?;
    for note in notes {
        println!("\n{note}");
    }
    if done.contains(&title(run, "qt", "")) && std::env::var_os(QT_READS).is_none() {
        println!("\n{}", run.t("qt_apps_follow_the_theme_after", &[]));
    }
    let is_off = wallpaper && !run.dry && is_in_hyprland() && !succeeds(&["pgrep", "-x", WALLPAPER]);
    if is_off && run.ask(&format!("\n{}", run.t("start_hyprpaper_the_wallpaper_now", &[])), true) {
        run.start_in_hyprland(WALLPAPER);
    }
    browsers(run, &desk, chosen);
    Ok(())
}

/// Returns the line to add to the app's file. If it can't simply go at the end, returns an error with a note
/// that tells the user what to do.
fn with_line(run: &Run, app: &str, name: &str, needs: &Needs) -> Result<Plan, String> {
    let Needs { path, line, .. } = needs;
    let shown = || ("home_path", run.short(path).into());
    let text = folders::read(path).ok().flatten();
    let has = |start: &str| {
        text.iter().flat_map(|text| text.lines()).any(|line| line.replace(' ', "").starts_with(start))
    };
    if BY_HAND.contains(&app) {
        return Err(match app {
            "nvim" => run.t("nvim_at_the_end_of_your", &[("lua", line.as_str().into())]),
            _ => run.t("starship_in_your_shell_s_startup", &[("toml", line.as_str().into())]),
        });
    }
    if app == "cava" && (has("[color]") || has("theme=")) {
        return Err(run.t("cava_in_under_color_set_theme", &[shown()]));
    }
    // swayimg would lose its default settings if it got a file of its own.
    if app == "swayimg" && text.is_none() {
        return Err(run.t("swayimg_with_an_init_lua_of", &[shown(), ("line", line.as_str().into())]));
    }
    if app == LOCK {
        if text.is_some() {
            let colours = run.folders.theming().join("hyprlock.conf");
            let colours = ("home_path", run.short(&colours).into());
            return Err(run.t("the_lock_screen_your_hyprlock_conf", &[colours]));
        }
        return lock_screen(run, path.clone(), Some(line));
    }
    let sign = if path.extension().is_some_and(|e| e == "lua") { "--" } else { "#" };
    let more = if app == "wallpaper" { ": take out a wallpaper block of your own" } else { "" };
    let block = format!("\n{sign} the bar's theme (ostrobar setup){more}\n{line}\n");
    let new = match app {
        "qutebrowser" => Some(format!(
            "# What you set in qutebrowser itself is read first; your own settings go between the two.\nconfig.load_autoconfig()\n{block}"
        )),
        "wallpaper" => Some(format!("{}\nsplash = false\n", block.trim_start())),
        _ => None,
    };
    Ok(Plan { what: name.into(), file: path.clone(), block, new })
}

/// Returns a complete config for hyprlock, for when there is none. If `line` is None, the config doesn't read
/// the theme and has the colours of the example.
fn lock_screen(run: &Run, file: PathBuf, line: Option<&str>) -> Result<Plan, String> {
    let example = run.folders.templates().join("apps/hyprlock/hyprlock.conf");
    let text = folders::read(&example).ok().flatten();
    let text = text.ok_or_else(|| format!("{}: it can't be read", example.display()))?;
    let lines = text.lines().filter_map(|old| if old.starts_with("source =") { line } else { Some(old) });
    let text: String = lines.flat_map(|line| [line, "\n"]).collect();
    Ok(Plan { what: run.t("hyprlock_title", &[]), file, block: text, new: None })
}

/// Writes what the user agrees to, and returns the names of what was written.
fn carry_out(run: &mut Run, plan: Vec<Plan>) -> Result<Vec<String>, String> {
    let mut done = Vec::new();
    if plan.is_empty() {
        return Ok(done);
    }
    println!("\n{}", run.t("these_get_a_line_or_are", &[]));
    for one in &plan {
        let (text, is_new) = one.text();
        let count = ("n", text.lines().count().into());
        let how = if is_new { run.t("new_file", &[]) } else { run.t("lines_at_the_end", &[count]) };
        println!("  {}: {}  {how}", one.what, run.short(&one.file));
    }
    if run.dry {
        plan.iter().for_each(|one| show(run, one));
        println!("{}", run.t("dry_run_not_written", &[]));
        return Ok(done);
    }
    let how = loop {
        match run.line(&run.t("all_of_them_a_one_by", &[])).to_lowercase().chars().next() {
            None => break 'a',
            Some(how) if "aon".contains(how) => break how,
            Some(_) => {}
        }
    };
    let count = plan.len();
    for one in plan {
        if how == 'n' {
            break;
        }
        if how == 'o' {
            show(run, &one);
            if !run.ask(&format!("  {}", run.t("add_it", &[])), true) {
                continue;
            }
        }
        let (text, is_new) = one.text();
        if is_new {
            run.make(&one.what, &one.file, &format!("{text}\n"))?;
        } else {
            run.add(&one.what, &one.file, &one.block)?;
        }
        done.push(one.what);
    }
    if done.len() < count {
        println!("  {}", run.t("the_ones_left_out_docs_reference", &[]));
    }
    Ok(done)
}

fn show(run: &Run, one: &Plan) {
    let (text, _) = one.text();
    println!("\n  {}, {}:", one.what, run.short(&one.file));
    text.lines().take(SHOWN).for_each(|line| run.shown(line));
    let more = text.lines().count().saturating_sub(SHOWN);
    if more > 0 {
        println!("    {}", run.t("more_lines", &[("limit", more.into())]));
    }
}

/// Tells the user what the Firefox family of browsers still needs. They read the theme from a profile, which
/// is made when the browser is first started. They only show a new theme at once with the autoconfig, which
/// root has to install.
fn browsers(run: &Run, desk: &Desk, chosen: &Chosen) {
    let all = reach::every();
    let there: Vec<_> = all.iter().filter(|app| app.is_installed && chosen.contains(app.app)).collect();
    for app in there.iter().filter(|app| !reach::was_started(desk, app.app)) {
        println!("\n{}", run.t("hasn_t_been_started_yet_start", &[("title", app.title.into())]));
    }
    let its: Vec<(&str, &Path)> = there
        .iter()
        .filter_map(|app| {
            let (_, folder) = BROWSERS.iter().find(|(name, _)| *name == app.app)?;
            Some((app.title, Path::new(*folder)))
        })
        .filter(|(_, folder)| folder.join("defaults/pref").is_dir())
        .collect();
    if its.is_empty() {
        return;
    }
    let and = run.t("and", &[]);
    let join = |titles: Vec<&str>| titles.join(&and);
    let names = join(its.iter().map(|(title, _)| *title).collect());
    let named = || [("names", names.as_str().into())];
    let own = run.folders.templates().join("apps/autoconfig");
    let is_same = |(name, copy): &(&str, &str)| {
        std::fs::read(copy).is_ok_and(|copy| std::fs::read(own.join(name)).is_ok_and(|own| own == copy))
    };
    let without: Vec<_> = its
        .iter()
        .filter(|(_, folder)| !IN_A_BROWSER.iter().all(|file| folder.join(file).exists()))
        .map(|(title, _)| *title)
        .collect();
    let is_current = AUTOCONFIG.iter().all(is_same);
    if is_current && without.is_empty() {
        println!("\n  ✓ {}", run.t("live_colours_ostrobar_s_autoconfig_is", &named()));
        return;
    }
    let one = its.len() == 1;
    let by_count = |single: &str, several: &str| run.t(if one { single } else { several }, &named());
    println!(
        "\n{}: {}",
        run.bold_text(&run.t("live", &named())),
        by_count("without_more_takes_a_new_theme", "without_more_take_a_new_theme")
    );
    let folders: Vec<_> = its.iter().map(|(_, folder)| folder.display().to_string()).collect();
    let values = [("names", names.as_str().into()), ("folders", folders.join(", ").into())];
    println!("{}", run.t("ostrobar_s_autoconfig_theming_apps_autoconfig", &values));
    if is_current {
        println!("{}", run.t("it_s_installed_but_not_in", &[("bar", join(without).into())]));
    } else if AUTOCONFIG.iter().any(|(_, copy)| Path::new(copy).exists()) {
        println!("{}", run.t("an_earlier_version_of_it_is", &[]));
    }
    let script = own.join("install.sh").display().to_string();
    if !run.dry && run.ask(&run.t("install_it_now_sudo_asks_for", &[]), false) {
        if run.command(&["sudo", "sh", &script]) {
            println!("  {}", run.t("restart_2", &named()));
        }
    } else {
        println!("  {}", run.t("later", &[("script", format!("sudo sh {script}").into())]));
    }
}
