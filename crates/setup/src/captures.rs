//! The capture plugin: what the bar leaves out of captures isn't there, where Hyprland alone paints it black.

use crate::{
    hyprland, lua,
    packages::{has_program, missing},
    run::Run,
};
use ostrobar_compositor::binds;
use std::process::Command;

const BUILT: &str = "ostrobar-capture.so";
/// What builds it, and their packages.
const TOOLS: [(&str, &str); 4] =
    [("git", "git"), ("make", "make"), ("c++", "gcc"), ("pkg-config", "pkgconf")];
const LEAVES_OUT: [&str; 2] = ["noBar", "noNotifications"];

/// None where there's no Hyprland to ask.
pub fn is_loaded() -> Option<bool> {
    let said = Command::new("hyprctl").args(["plugin", "list"]).output().ok();
    let said = said.filter(|said| said.status.success())?;
    Some(String::from_utf8_lossy(&said.stdout).contains(BUILT.trim_end_matches(".so")))
}

/// No by default; yes when something's left out already.
pub fn plugin(run: &mut Run) -> Result<(), String> {
    let file = hyprland::file(run);
    if !file.exists() {
        return Ok(());
    }
    let built = run.folders.data.join("ostrobar/capture").join(BUILT);
    let is_loaded = lua::says(&hyprland::text(run), BUILT);
    let name = || ("name", "hyprland.lua".into());
    let about = run
        .t("screenshots_recordings_and_screen_sharing_can", &[("captures", "\"captures\"".into()), name()]);
    println!("\n{}: {about}", run.bold("captures_without_the_bar"));
    if is_loaded && built.exists() {
        println!("  ✓ {}", run.t("loads_it_already", &[name()]));
        return Ok(());
    }
    let captures = run.own("captures");
    let is_wanted = LEAVES_OUT.iter().any(|key| captures.get(*key).is_some_and(|on| on == true));
    if !run.may(&run.t("build_and_load_it", &[]), is_wanted) {
        return Ok(());
    }
    if !has_tools(run) {
        return Ok(());
    }
    println!("  {}", run.t("building_it", &[]));
    if let Err(why) = build(run) {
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
        "\n-- what the bar leaves out of captures (ostrobar-rs setup): the bar builds it again after a Hyprland update\n\
         pcall(hl.plugin.load, {path})\n"
    );
    run.offer("captures_without_the_bar", &file, &block).map(|_| ())
}

/// Installs what's missing. Whether all of it is there.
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

/// Why it couldn't be built: the last that was said.
fn build(run: &Run) -> Result<(), String> {
    let done = Command::new("sh").arg(run.folders.capture_plugin()).arg("build").output();
    let done = done.map_err(|e| e.to_string())?;
    if done.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&done.stderr);
    Err(said.trim().lines().last().unwrap_or("?").into())
}
