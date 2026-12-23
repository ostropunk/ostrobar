//! The bar's two plugins for Hyprland. With the capture plugin, the parts of the bar that are left out of
//! captures don't show at all, while Hyprland alone paints them black. The lens is a magnifying glass that
//! follows the cursor.

use crate::{
    hyprland, lua,
    packages::{has_program, missing},
    run::Run,
};
use ostrobar_compositor::binds;
use serde_json::{Value as Json, json};
use std::process::Command;

/// The programs needed to build the plugin, and the packages they are in.
const TOOLS: [(&str, &str); 4] =
    [("git", "git"), ("make", "make"), ("c++", "gcc"), ("pkg-config", "pkgconf")];
const LEAVES_OUT: [&str; 2] = ["noBar", "noNotifications"];

/// One of the plugins.
struct Plugin {
    /// Its name in the bar's script and in the bar's folder.
    name: &'static str,
    built: &'static str,
    /// The keys of its title and of the text about it.
    title: &'static str,
    about: &'static str,
    /// What the block in `hyprland.lua` says that it is for.
    is_for: &'static str,
}

const CAPTURE: Plugin = Plugin {
    name: "capture",
    built: "ostrobar-capture.so",
    title: "captures_without_the_bar",
    about: "screenshots_recordings_and_screen_sharing_can",
    is_for: "what the bar leaves out of captures",
};
const LENS: Plugin = Plugin {
    name: "lens",
    built: "ostrobar-cursor-lens.so",
    title: "a_magnifying_glass",
    about: "a_magnifying_glass_can_follow_the_cursor",
    is_for: "the magnifying glass around the cursor",
};

/// Returns whether Hyprland has loaded each of the plugins, by their names. The values are null if there is no
/// Hyprland to ask.
pub fn loaded() -> [(&'static str, Json); 2] {
    let said = Command::new("hyprctl").args(["plugin", "list"]).output().ok();
    let said = said.filter(|said| said.status.success());
    let said = said.map(|said| String::from_utf8_lossy(&said.stdout).into_owned());
    [CAPTURE, LENS].map(|plugin| {
        let is_loaded = said.as_ref().map(|said| said.contains(plugin.built.trim_end_matches(".so")));
        (plugin.name, json!(is_loaded))
    })
}

/// Offers the capture plugin. The usual answer is "yes" if the user's config already leaves something out of
/// captures, or if the run is only about the plugin.
pub fn capture(run: &mut Run, alone: bool) -> Result<(), String> {
    let captures = run.own("captures");
    let is_wanted = LEAVES_OUT.iter().any(|key| captures.get(*key).is_some_and(|on| on == true));
    plugin(run, &CAPTURE, alone || is_wanted)
}

/// Offers the lens. The usual answer is "yes" if the user's config says how it should look, or if the run is
/// only about the lens.
pub fn lens(run: &mut Run, alone: bool) -> Result<(), String> {
    let is_wanted = alone || !run.own("lens").is_empty();
    plugin(run, &LENS, is_wanted)
}

/// Offers to build a plugin and to load it from `hyprland.lua`.
fn plugin(run: &mut Run, plugin: &Plugin, is_wanted: bool) -> Result<(), String> {
    let file = hyprland::file(run);
    if !file.exists() {
        return Ok(());
    }
    let built = run.folders.data.join("ostrobar").join(plugin.name).join(plugin.built);
    let is_loaded = lua::says(&hyprland::text(run), plugin.built);
    let name = || ("name", "hyprland.lua".into());
    let access = run.t("accessibility", &[]);
    let words = [("captures", "\"captures\"".into()), ("access", access.into()), name()];
    println!("\n{}: {}", run.bold(plugin.title), run.t(plugin.about, &words));
    if is_loaded && built.exists() {
        println!("  ✓ {}", run.t("loads_it_already", &[name()]));
        return Ok(());
    }
    if !run.may(&run.t("build_and_load_it", &[]), is_wanted) {
        return Ok(());
    }
    if !has_tools(run) {
        return Ok(());
    }
    println!("  {}", run.t("building_it", &[]));
    if let Err(why) = build(run, plugin) {
        println!("  {}", run.t("the_build_failed", &[("splitlines", why.into())]));
        return Ok(());
    }
    let folder = built.parent().map(|folder| run.short(folder)).unwrap_or_default();
    println!("  {}", run.t("built_in", &[("home_path", folder.into())]));
    if is_loaded {
        return Ok(());
    }
    let path = binds::path_in_lua(&built, &run.home());
    let block = format!(
        "\n-- {} (ostrobar setup): the bar builds it again after a Hyprland update\n\
         pcall(hl.plugin.load, {path})\n",
        plugin.is_for
    );
    run.offer(plugin.title, &file, &block).map(|_| ())
}

/// Installs the missing build tools. Returns whether all of them are there afterwards.
fn has_tools(run: &Run) -> bool {
    let absent: Vec<_> =
        TOOLS.iter().filter(|(tool, _)| !has_program(tool)).map(|(_, package)| *package).collect();
    if absent.is_empty() {
        return true;
    }
    println!("  {}", run.t("to_build_it", &[("packages", absent.join(", ").into())]));
    run.command(&[&["sudo", "pacman", "-S", "--needed"], &absent[..]].concat());
    missing(absent.into_iter()).is_empty()
}

/// Builds a plugin. The error is the last line that the build printed.
fn build(run: &Run, plugin: &Plugin) -> Result<(), String> {
    let done = Command::new("sh").arg(run.folders.plugin_script()).args(["build", plugin.name]).output();
    let done = done.map_err(|e| e.to_string())?;
    if done.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&done.stderr);
    Err(said.trim().lines().last().unwrap_or("?").into())
}
