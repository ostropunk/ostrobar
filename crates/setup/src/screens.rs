//! Asks for each screen's resolution and scale, and writes them as lines for `hyprland.lua`. Hyprland has to
//! be running, because it knows which screens there are.

use crate::{
    hyprland, lua,
    run::{Run, is_in_hyprland},
};
use ostrobar_compositor::SHARED_SCREEN;
use serde::Deserialize;
use std::{collections::BTreeMap, fs, process::Command};

const CONNECTORS_FOLDER: &str = "/sys/class/drm";
/// The start of the name of a virtual machine's screen. The physical size that such a screen reports is made
/// up.
const VIRTUAL_PREFIX: &str = "Virtual";
const SCALES: [f64; 6] = [2.0, 1.75, 1.6, 1.5, 1.25, 1.0];
/// The scales that the user may type.
const ALLOWED_SCALES: std::ops::RangeInclusive<f64> = 0.5..=4.0;
/// The number of dots per inch at which things have a comfortable size. A 27" screen of 2560 × 1440 has about
/// this many at scale 1.
const COMFORTABLE_DPI: f64 = 105.0;
/// The screen width in pixels, after scaling, that the bar is designed for. It decides the scale if the
/// screen's physical size isn't known.
const COMFORTABLE_WIDTH: f64 = 2560.0;
const CM_PER_INCH: f64 = 2.54;
/// The most resolutions to list. The user can type any other.
const MAX_LISTED_SIZES: usize = 14;
const DEFAULT_RATE: f64 = 60.0;

type Size = (u32, u32);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Screen {
    name: String,
    #[serde(default)]
    description: String,
    width: u32,
    height: u32,
    refresh_rate: f64,
    scale: f64,
    #[serde(default)]
    available_modes: Vec<String>,
}

/// Asks about each screen, and offers the lines for those that the user wants to change. The usual answer is
/// "no" if the config already has a line for a particular screen.
pub fn choose_screens(run: &mut Run) -> Result<(), String> {
    let file = hyprland::config_file(run);
    if !is_in_hyprland() || !file.exists() {
        return Ok(());
    }
    let question = run.t("choose_each_monitor_s_resolution_and", &[]);
    if !run.ask_yes_no(
        &format!("\n{}: {question}", run.t_bold("the_screen")),
        !has_screen_line(&hyprland::config_text(run)),
    ) {
        return Ok(());
    }
    let result = Command::new("hyprctl").args(["monitors", "-j"]).output();
    let screens: Vec<Screen> =
        result.ok().and_then(|output| serde_json::from_slice(&output.stdout).ok()).unwrap_or_default();
    // The bar takes care of the virtual screen that the user shares.
    let real_screens = screens.iter().filter(|screen| screen.name != SHARED_SCREEN);
    let lines: Vec<_> = real_screens.filter_map(|screen| choose_screen(run, screen)).collect();
    if lines.is_empty() {
        println!("  {}", run.t("left_as_it_is", &[]));
        return Ok(());
    }
    let block = format!("\n-- the screens (ostrobar setup)\n{}\n", lines.join("\n"));
    run.offer_addition("the_screen", &file, &block).map(|_| ())
}

/// Whether the config has a line for a particular screen. The line in Hyprland's example is for any screen,
/// so it doesn't count.
fn has_screen_line(lua: &str) -> bool {
    lua::compact_code(lua).split("output=\"").skip(1).any(|rest| !rest.starts_with('"'))
}

/// Asks about one screen. Returns its line for the config, or None if nothing changes.
fn choose_screen(run: &Run, screen: &Screen) -> Option<String> {
    let rates = highest_rates(screen);
    let size = choose_size(run, screen, &rates);
    let scale = choose_scale(run, size, physical_size(&screen.name));
    if size == (screen.width, screen.height) && (scale - screen.scale).abs() < 0.01 {
        return None;
    }
    let rate = rates.get(&size).copied().unwrap_or(DEFAULT_RATE);
    Some(monitor_line(&screen.name, size, rate, scale))
}

/// Lets the user pick a resolution from a list or type one. Enter keeps the current one.
fn choose_size(run: &Run, screen: &Screen, rates: &BTreeMap<Size, f64>) -> Size {
    let current_size = (screen.width, screen.height);
    let mut sizes: Vec<Size> = rates.keys().copied().collect();
    sizes.sort_by_key(|&(width, height)| std::cmp::Reverse((u64::from(width) * u64::from(height), width)));
    sizes.truncate(MAX_LISTED_SIZES);
    if !sizes.contains(&current_size) {
        sizes.push(current_size);
    }
    let values = [("cur_h", size_text(current_size).into()), ("g", screen.scale.to_string().into())];
    let description = screen.description.trim();
    println!("\n  {} ({description}): {}", run.bold_text(&screen.name), run.t("now_scale", &values));
    for (index, size) in sizes.iter().enumerate() {
        let mark = if *size == current_size { "→" } else { " " };
        println!("  {:3} {mark} {}  {:.0} Hz", index + 1, size_text(*size), rates[size]);
    }
    let question = run.t("a_number_or_widthxheight_enter_keep", &[("cur_h", size_text(current_size).into())]);
    chosen_size(&run.ask_for_text(&format!("  {question}")), &sizes).unwrap_or(current_size)
}

/// Suggests a scale and says why. Enter accepts it, and the user can type another.
fn choose_scale(run: &Run, size: Size, physical_size: Option<(u8, u8)>) -> f64 {
    let suggested_scale = suggested_scale(size, physical_size);
    let scaled_length = |length: u32| (f64::from(length) / suggested_scale).round() as u32;
    let reason = match physical_size {
        Some((width_cm, height_cm)) => {
            let dpi_values = [
                ("f", format!("{:.0}", dots_per_inch(size.0, width_cm)).into()),
                ("count", format!("{width_cm}x{height_cm}").into()),
            ];
            run.t("dpi_on_a_cm_screen", &dpi_values)
        }
        None => run.t("no_screen_size_known_as_close", &[]),
    };
    let suggestion_values = [
        ("g", suggested_scale.to_string().into()),
        ("f", size_text((scaled_length(size.0), scaled_length(size.1))).into()),
        ("why", reason.into()),
    ];
    println!("  {}", run.t("scale_would_show_it_as", &suggestion_values));
    let answer = run.ask_for_text(&format!(
        "  {}",
        run.t("scale_e_g_1_1_25", &[("g", suggested_scale.to_string().into())])
    ));
    let typed_scale = answer.replace(',', ".").parse().ok().filter(|scale| ALLOWED_SCALES.contains(scale));
    typed_scale.unwrap_or(suggested_scale)
}

fn monitor_line(name: &str, size: Size, rate: f64, scale: f64) -> String {
    let rate = (rate * 100.0).round() / 100.0;
    let mode = format!("{}@{rate}", size_text(size));
    format!("hl.monitor({{ output = \"{name}\", mode = \"{mode}\", position = \"auto\", scale = {scale} }})")
}

fn size_text((width, height): Size) -> String {
    format!("{width}x{height}")
}

/// Returns each resolution with its highest refresh rate.
fn highest_rates(screen: &Screen) -> BTreeMap<Size, f64> {
    let mut highest = BTreeMap::new();
    for mode in &screen.available_modes {
        let Some((size, rate)) = mode.split_once('@') else { continue };
        let (Some(size), Ok(rate)) = (parse_size(size), rate.trim_end_matches("Hz").parse::<f64>()) else {
            continue;
        };
        let highest_rate = highest.entry(size).or_insert(rate);
        *highest_rate = highest_rate.max(rate);
    }
    highest.entry((screen.width, screen.height)).or_insert(screen.refresh_rate);
    highest
}

fn parse_size(text: &str) -> Option<Size> {
    let (width, height) = text.split_once('x')?;
    Some((width.parse().ok().filter(|width| *width > 0)?, height.parse().ok().filter(|height| *height > 0)?))
}

/// Reads the user's answer, which is a number in the list or a resolution such as 1280x720.
fn chosen_size(answer: &str, sizes: &[Size]) -> Option<Size> {
    match answer.parse::<usize>() {
        Ok(number) => sizes.get(number.checked_sub(1)?).copied(),
        Err(_) => parse_size(answer),
    }
}

/// Returns the screen's width and height in cm, which the screen itself reports in its EDID.
fn physical_size(connector: &str) -> Option<(u8, u8)> {
    if connector.starts_with(VIRTUAL_PREFIX) {
        return None;
    }
    let name_ending = format!("-{connector}");
    let folders = fs::read_dir(CONNECTORS_FOLDER).ok()?.flatten();
    let mut matching_folders =
        folders.filter(|folder| folder.file_name().to_string_lossy().ends_with(&name_ending));
    matching_folders.find_map(|folder| {
        let edid = fs::read(folder.path().join("edid")).ok()?;
        let (width_cm, height_cm) = (*edid.get(21)?, *edid.get(22)?);
        (width_cm > 0 && height_cm > 0).then_some((width_cm, height_cm))
    })
}

fn dots_per_inch(width: u32, cm: u8) -> f64 {
    f64::from(width) / (f64::from(cm) / CM_PER_INCH)
}

/// Returns the largest scale that suits the screen. Only a scale that divides the resolution evenly is
/// suggested, because Hyprland needs whole pixels.
fn suggested_scale((width, height): Size, physical_size: Option<(u8, u8)>) -> f64 {
    let divides_evenly = |length: u32, scale: f64| (f64::from(length) / scale).fract() == 0.0;
    let is_comfortable = |scale: f64| match physical_size {
        Some((width_cm, _)) => scale <= dots_per_inch(width, width_cm) / COMFORTABLE_DPI,
        None => f64::from(width) / scale >= COMFORTABLE_WIDTH,
    };
    SCALES
        .into_iter()
        .find(|&scale| divides_evenly(width, scale) && divides_evenly(height, scale) && is_comfortable(scale))
        .unwrap_or(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_suggested_scale_suits_the_screen() {
        assert_eq!(suggested_scale((2560, 1440), Some((60, 34))), 1.0, "27 inches");
        assert_eq!(suggested_scale((3840, 2160), Some((60, 34))), 1.5);
        assert_eq!(suggested_scale((3840, 2160), Some((34, 19))), 2.0, "a laptop's");
        assert_eq!(suggested_scale((3840, 2160), None), 1.5);
        assert_eq!(suggested_scale((1920, 1080), None), 1.0);
    }

    #[test]
    fn named_screens_are_recognized() {
        assert!(has_screen_line("hl.monitor({\n    output   = \"DP-1\",\n})"));
        assert!(has_screen_line("hl.monitor({ output = \"desc:UGD\", scale = 1 })"));
        assert!(!has_screen_line("hl.monitor({\n    output   = \"\",\n})"));
        assert!(!has_screen_line("-- hl.monitor({ output = \"DP-1\" })"));
    }

    #[test]
    fn answers_are_parsed_and_written() {
        let screen = Screen {
            name: "DP-1".into(),
            description: String::new(),
            width: 2560,
            height: 1440,
            refresh_rate: 59.951,
            scale: 1.0,
            available_modes: vec!["2560x1440@59.95Hz".into(), "2560x1440@143.97Hz".into(), "odd".into()],
        };
        let rates = highest_rates(&screen);
        assert_eq!(rates.into_iter().collect::<Vec<_>>(), [((2560, 1440), 143.97)]);
        let sizes = [(2560, 1440), (1920, 1080)];
        assert_eq!(chosen_size("2", &sizes), Some((1920, 1080)));
        assert_eq!(chosen_size("1280x720", &sizes), Some((1280, 720)));
        assert_eq!(
            (
                chosen_size("", &sizes),
                chosen_size("0", &sizes),
                chosen_size("9", &sizes),
                chosen_size("0x5", &sizes)
            ),
            (None, None, None, None)
        );
        assert_eq!(
            monitor_line("DP-1", (2560, 1440), 143.97, 1.25),
            "hl.monitor({ output = \"DP-1\", mode = \"2560x1440@143.97\", position = \"auto\", scale = 1.25 })"
        );
        assert!(monitor_line("DP-1", (1920, 1080), 60.0, 1.0).contains("1920x1080@60\""));
    }
}
