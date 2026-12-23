//! Asks for each screen's resolution and scale, and writes them as lines for `hyprland.lua`. Hyprland has to
//! be running, because it knows which screens there are.

use crate::{
    hyprland, lua,
    run::{Run, is_in_hyprland},
};
use serde::Deserialize;
use std::{collections::BTreeMap, fs, process::Command};

const CONNECTORS: &str = "/sys/class/drm";
/// The start of the name of a virtual machine's screen. The physical size that such a screen reports is made
/// up.
const VIRTUAL: &str = "Virtual";
const SCALES: [f64; 6] = [2.0, 1.75, 1.6, 1.5, 1.25, 1.0];
/// The scales that the user may type.
const ALLOWED: std::ops::RangeInclusive<f64> = 0.5..=4.0;
/// The number of dots per inch at which things have a comfortable size. A 27" screen of 2560 × 1440 has about
/// this many at scale 1.
const COMFORTABLE_DPI: f64 = 105.0;
/// The screen width in pixels, after scaling, that the bar is designed for. It decides the scale if the
/// screen's physical size isn't known.
const ROOM: f64 = 2560.0;
const CM_PER_INCH: f64 = 2.54;
/// The most resolutions to list. The user can type any other.
const MOST: usize = 14;
const USUAL_RATE: f64 = 60.0;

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
pub fn choose(run: &mut Run) -> Result<(), String> {
    let file = hyprland::file(run);
    if !is_in_hyprland() || !file.exists() {
        return Ok(());
    }
    let question = run.t("choose_each_monitor_s_resolution_and", &[]);
    if !run.ask(&format!("\n{}: {question}", run.bold("the_screen")), !names_a_screen(&hyprland::text(run))) {
        return Ok(());
    }
    let said = Command::new("hyprctl").args(["monitors", "-j"]).output();
    let screens: Vec<Screen> =
        said.ok().and_then(|said| serde_json::from_slice(&said.stdout).ok()).unwrap_or_default();
    let lines: Vec<_> = screens.iter().filter_map(|screen| one(run, screen)).collect();
    if lines.is_empty() {
        println!("  {}", run.t("left_as_it_is", &[]));
        return Ok(());
    }
    let block = format!("\n-- the screens (ostrobar setup)\n{}\n", lines.join("\n"));
    run.offer("the_screen", &file, &block).map(|_| ())
}

/// Whether the config has a line for a particular screen. The line in Hyprland's example is for any screen,
/// so it doesn't count.
fn names_a_screen(lua: &str) -> bool {
    lua::bare(lua).split("output=\"").skip(1).any(|rest| !rest.starts_with('"'))
}

/// Asks about one screen. Returns its line for the config, or None if nothing changes.
fn one(run: &Run, screen: &Screen) -> Option<String> {
    let rates = rates(screen);
    let size = choose_size(run, screen, &rates);
    let scale = choose_scale(run, size, measured(&screen.name));
    if size == (screen.width, screen.height) && (scale - screen.scale).abs() < 0.01 {
        return None;
    }
    let rate = rates.get(&size).copied().unwrap_or(USUAL_RATE);
    Some(line(&screen.name, size, rate, scale))
}

/// Lets the user pick a resolution from a list or type one. Enter keeps the current one.
fn choose_size(run: &Run, screen: &Screen, rates: &BTreeMap<Size, f64>) -> Size {
    let now = (screen.width, screen.height);
    let mut sizes: Vec<Size> = rates.keys().copied().collect();
    sizes.sort_by_key(|&(w, h)| std::cmp::Reverse((u64::from(w) * u64::from(h), w)));
    sizes.truncate(MOST);
    if !sizes.contains(&now) {
        sizes.push(now);
    }
    let values = [("cur_h", written(now).into()), ("g", screen.scale.to_string().into())];
    let about = screen.description.trim();
    println!("\n  {} ({about}): {}", run.bold_text(&screen.name), run.t("now_scale", &values));
    for (n, size) in sizes.iter().enumerate() {
        let mark = if *size == now { "→" } else { " " };
        println!("  {:3} {mark} {}  {:.0} Hz", n + 1, written(*size), rates[size]);
    }
    let keep = run.t("a_number_or_widthxheight_enter_keep", &[("cur_h", written(now).into())]);
    picked(&run.line(&format!("  {keep}")), &sizes).unwrap_or(now)
}

/// Suggests a scale and says why. Enter accepts it, and the user can type another.
fn choose_scale(run: &Run, size: Size, measured: Option<(u8, u8)>) -> f64 {
    let suggested = suggested(size, measured);
    let shown = |length: u32| (f64::from(length) / suggested).round() as u32;
    let why = match measured {
        Some((w, h)) => {
            let values =
                [("f", format!("{:.0}", dpi(size.0, w)).into()), ("count", format!("{w}x{h}").into())];
            run.t("dpi_on_a_cm_screen", &values)
        }
        None => run.t("no_screen_size_known_as_close", &[]),
    };
    let values = [
        ("g", suggested.to_string().into()),
        ("f", written((shown(size.0), shown(size.1))).into()),
        ("why", why.into()),
    ];
    println!("  {}", run.t("scale_would_show_it_as", &values));
    let typed = run.line(&format!("  {}", run.t("scale_e_g_1_1_25", &[("g", suggested.to_string().into())])));
    let typed = typed.replace(',', ".").parse().ok().filter(|scale| ALLOWED.contains(scale));
    typed.unwrap_or(suggested)
}

fn line(name: &str, size: Size, rate: f64, scale: f64) -> String {
    let rate = (rate * 100.0).round() / 100.0;
    let mode = format!("{}@{rate}", written(size));
    format!("hl.monitor({{ output = \"{name}\", mode = \"{mode}\", position = \"auto\", scale = {scale} }})")
}

fn written((w, h): Size) -> String {
    format!("{w}x{h}")
}

/// Returns each resolution with its highest refresh rate.
fn rates(screen: &Screen) -> BTreeMap<Size, f64> {
    let mut all = BTreeMap::new();
    for mode in &screen.available_modes {
        let Some((size, rate)) = mode.split_once('@') else { continue };
        let (Some(size), Ok(rate)) = (size_of(size), rate.trim_end_matches("Hz").parse::<f64>()) else {
            continue;
        };
        let best = all.entry(size).or_insert(rate);
        *best = best.max(rate);
    }
    all.entry((screen.width, screen.height)).or_insert(screen.refresh_rate);
    all
}

fn size_of(text: &str) -> Option<Size> {
    let (w, h) = text.split_once('x')?;
    Some((w.parse().ok().filter(|w| *w > 0)?, h.parse().ok().filter(|h| *h > 0)?))
}

/// Reads the user's answer, which is a number in the list or a resolution such as 1280x720.
fn picked(said: &str, sizes: &[Size]) -> Option<Size> {
    match said.parse::<usize>() {
        Ok(number) => sizes.get(number.checked_sub(1)?).copied(),
        Err(_) => size_of(said),
    }
}

/// Returns the screen's width and height in cm, which the screen itself reports in its EDID.
fn measured(name: &str) -> Option<(u8, u8)> {
    if name.starts_with(VIRTUAL) {
        return None;
    }
    let end = format!("-{name}");
    let its = fs::read_dir(CONNECTORS).ok()?.flatten();
    let mut its = its.filter(|folder| folder.file_name().to_string_lossy().ends_with(&end));
    its.find_map(|folder| {
        let edid = fs::read(folder.path().join("edid")).ok()?;
        let (w, h) = (*edid.get(21)?, *edid.get(22)?);
        (w > 0 && h > 0).then_some((w, h))
    })
}

fn dpi(width: u32, cm: u8) -> f64 {
    f64::from(width) / (f64::from(cm) / CM_PER_INCH)
}

/// Returns the largest scale that suits the screen. Only a scale that divides the resolution evenly is
/// suggested, because Hyprland needs whole pixels.
fn suggested((w, h): Size, measured: Option<(u8, u8)>) -> f64 {
    let is_whole = |length: u32, scale: f64| (f64::from(length) / scale).fract() == 0.0;
    let fits = |scale: f64| match measured {
        Some((cm, _)) => scale <= dpi(w, cm) / COMFORTABLE_DPI,
        None => f64::from(w) / scale >= ROOM,
    };
    SCALES.into_iter().find(|&s| is_whole(w, s) && is_whole(h, s) && fits(s)).unwrap_or(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scale_that_suits_the_screen() {
        assert_eq!(suggested((2560, 1440), Some((60, 34))), 1.0, "27 inches");
        assert_eq!(suggested((3840, 2160), Some((60, 34))), 1.5);
        assert_eq!(suggested((3840, 2160), Some((34, 19))), 2.0, "a laptop's");
        assert_eq!(suggested((3840, 2160), None), 1.5);
        assert_eq!(suggested((1920, 1080), None), 1.0);
    }

    #[test]
    fn a_config_that_names_a_screen() {
        assert!(names_a_screen("hl.monitor({\n    output   = \"DP-1\",\n})"));
        assert!(names_a_screen("hl.monitor({ output = \"desc:UGD\", scale = 1 })"));
        assert!(!names_a_screen("hl.monitor({\n    output   = \"\",\n})"));
        assert!(!names_a_screen("-- hl.monitor({ output = \"DP-1\" })"));
    }

    #[test]
    fn what_is_picked_and_its_line() {
        let screen = Screen {
            name: "DP-1".into(),
            description: String::new(),
            width: 2560,
            height: 1440,
            refresh_rate: 59.951,
            scale: 1.0,
            available_modes: vec!["2560x1440@59.95Hz".into(), "2560x1440@143.97Hz".into(), "odd".into()],
        };
        let rates = rates(&screen);
        assert_eq!(rates.into_iter().collect::<Vec<_>>(), [((2560, 1440), 143.97)]);
        let sizes = [(2560, 1440), (1920, 1080)];
        assert_eq!(picked("2", &sizes), Some((1920, 1080)));
        assert_eq!(picked("1280x720", &sizes), Some((1280, 720)));
        assert_eq!(
            (picked("", &sizes), picked("0", &sizes), picked("9", &sizes), picked("0x5", &sizes)),
            (None, None, None, None)
        );
        assert_eq!(
            line("DP-1", (2560, 1440), 143.97, 1.25),
            "hl.monitor({ output = \"DP-1\", mode = \"2560x1440@143.97\", position = \"auto\", scale = 1.25 })"
        );
        assert!(line("DP-1", (1920, 1080), 60.0, 1.0).contains("1920x1080@60\""));
    }
}
