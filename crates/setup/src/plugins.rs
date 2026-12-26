//! The bar's two plugins for Hyprland. With the capture plugin, the parts of the bar that are left out of
//! captures don't show at all, while Hyprland alone paints them black. The lens is a magnifying glass that
//! follows the cursor.

use crate::{
    hyprland, lua,
    packages::{self, has_program},
    run::Run,
};
use ostrobar_compositor::binds;
use ostrobar_core::captures::CaptureSettings;
use serde_json::{Value as Json, json};
use std::process::Command;

/// The programs needed to build the plugin, and the packages they are in.
const BUILD_TOOLS: [(&str, &str); 4] =
    [("git", "git"), ("make", "make"), ("c++", "gcc"), ("pkg-config", "pkgconf")];

/// One of the plugins.
struct Plugin {
    /// Its name in the bar's script and in the bar's folder.
    name: &'static str,
    library_name: &'static str,
    /// The keys of its title and of the text about it.
    title_key: &'static str,
    about_key: &'static str,
    /// What the block in `hyprland.lua` says that it is for.
    purpose: &'static str,
}

const CAPTURE_PLUGIN: Plugin = Plugin {
    name: "capture",
    library_name: "ostrobar-capture.so",
    title_key: "captures_without_the_bar",
    about_key: "screenshots_recordings_and_screen_sharing_can",
    purpose: "what the bar leaves out of captures",
};
const LENS_PLUGIN: Plugin = Plugin {
    name: "lens",
    library_name: "ostrobar-cursor-lens.so",
    title_key: "a_magnifying_glass",
    about_key: "a_magnifying_glass_can_follow_the_cursor",
    purpose: "the magnifying glass around the cursor",
};

/// Returns whether Hyprland has loaded each of the plugins, by their names. The values are null if there is no
/// Hyprland to ask.
pub fn loaded_plugins() -> [(&'static str, Json); 2] {
    let result = Command::new("hyprctl").args(["plugin", "list"]).output().ok();
    let output = result.filter(|output| output.status.success());
    let output = output.map(|list_text| String::from_utf8_lossy(&list_text.stdout).into_owned());
    [CAPTURE_PLUGIN, LENS_PLUGIN].map(|plugin| {
        let is_loaded =
            output.as_ref().map(|list_text| list_text.contains(plugin.library_name.trim_end_matches(".so")));
        (plugin.name, json!(is_loaded))
    })
}

/// Offers the capture plugin. The usual answer is "yes" if the user's config already leaves something out of
/// captures, or if the run is only about the plugin.
pub fn offer_capture(run: &mut Run, is_only_this: bool) -> Result<(), String> {
    let own_settings = [("captures".to_owned(), run.own_object("captures").into())].into_iter().collect();
    let is_wanted = CaptureSettings::new(&own_settings).leaves_something_out();
    offer_plugin(run, &CAPTURE_PLUGIN, is_only_this, is_only_this || is_wanted)
}

/// Offers the lens. The usual answer is "yes" if the user's config says how it should look, or if the run is
/// only about the lens.
pub fn offer_lens(run: &mut Run, is_only_this: bool) -> Result<(), String> {
    let is_wanted = is_only_this || !run.own_object("lens").is_empty();
    offer_plugin(run, &LENS_PLUGIN, is_only_this, is_wanted)
}

/// Offers to build a plugin and to load it from `hyprland.lua`. One that is there already is built again only if the run is only about it,
/// because that is how the user gets a newer version.
fn offer_plugin(run: &mut Run, plugin: &Plugin, is_only_this: bool, is_wanted: bool) -> Result<(), String> {
    let file = hyprland::config_file(run);
    if !file.exists() {
        return Ok(());
    }
    let library_file = run.folders.data.join("ostrobar").join(plugin.name).join(plugin.library_name);
    let has_load_line = lua::has_code(&hyprland::config_text(run), plugin.library_name);
    let name_value = || ("name", "hyprland.lua".into());
    let accessibility = run.t("accessibility", &[]);
    let values = [("captures", "\"captures\"".into()), ("access", accessibility.into()), name_value()];
    println!("\n{}: {}", run.t_bold(plugin.title_key), run.t(plugin.about_key, &values));
    if has_load_line && library_file.exists() {
        println!("  ✓ {}", run.t("loads_it_already", &[name_value()]));
        if !is_only_this {
            return Ok(());
        }
    }
    if !run.confirm_change(&run.t("build_and_load_it", &[]), is_wanted) {
        return Ok(());
    }
    if !install_missing_tools(run) {
        return Ok(());
    }
    println!("  {}", run.t("building_it", &[]));
    if let Err(problem) = build(run, plugin) {
        println!("  {}", run.t("the_build_failed", &[("splitlines", problem.into())]));
        return Ok(());
    }
    let folder = library_file.parent().map(|folder| run.short_path(folder)).unwrap_or_default();
    println!("  {}", run.t("built_in", &[("home_path", folder.into())]));
    if has_load_line {
        return Ok(());
    }
    let path = binds::path_in_lua(&library_file, &run.home());
    let block = format!(
        "\n-- {} (ostrobar setup): the bar builds it again after a Hyprland update\n\
         pcall(hl.plugin.load, {path})\n",
        plugin.purpose
    );
    run.offer_addition(plugin.title_key, &file, &block).map(|_| ())
}

/// Installs the missing build tools. Returns whether all of them are there afterwards.
fn install_missing_tools(run: &Run) -> bool {
    let absent_packages: Vec<_> =
        BUILD_TOOLS.iter().filter(|(tool, _)| !has_program(tool)).map(|(_, package)| *package).collect();
    if absent_packages.is_empty() {
        return true;
    }
    println!("  {}", run.t("to_build_it", &[("packages", absent_packages.join(", ").into())]));
    packages::install_agreed(run, &absent_packages) && packages::are_installed(&absent_packages)
}

/// Builds a plugin. The error is the last line that the build printed.
fn build(run: &Run, plugin: &Plugin) -> Result<(), String> {
    let result = Command::new("sh").arg(run.folders.plugin_script()).args(["build", plugin.name]).output();
    let output = result.map_err(|e| e.to_string())?;
    if output.status.success() {
        return Ok(());
    }
    let error_text = String::from_utf8_lossy(&output.stderr);
    Err(error_text.trim().lines().last().unwrap_or("?").into())
}
