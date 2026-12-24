//! Connects the map to the rest of the computer, so that geo: links open in it and geoclue tells it where the
//! computer is.

use crate::locate::DESKTOP_ID;
use ostrobar_pill::{
    file, output_of,
    setup::{SetupSteps, Terminal},
};
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

pub const SET_UP: SetupSteps = SetupSteps { status, run: choose, undo: Some(undo) };

const DESKTOP_FILE: &str = "ostrobar-atlas.desktop";
const GEO_LINK_TYPE: &str = "x-scheme-handler/geo";
const GEOCLUE_PROGRAM: &str = "/usr/lib/geoclue";
const GEOCLUE_CONFIG: &str = "/etc/geoclue/geoclue.conf";

/// What `undo` needs to know about how it was before.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct StateBeforeSetup {
    handler: String,
    /// Whether the entry in geoclue's settings was added here. Only then does `undo` remove it.
    geoclue: bool,
}

fn desktop_file_path(terminal: &Terminal) -> PathBuf {
    terminal.folders.data.join("applications").join(DESKTOP_FILE)
}

fn saved_state_path(terminal: &Terminal) -> PathBuf {
    terminal.folders.state.join("atlas-setup.json")
}

/// Returns the desktop file of the program that opens geo: links now. It is empty if there is none.
fn geo_link_handler() -> String {
    output_of(&["xdg-mime", "query", "default", GEO_LINK_TYPE]).unwrap_or_default()
}

fn geoclue_config_entry() -> String {
    format!("[{DESKTOP_ID}]\nallowed=true\nsystem=false\nusers=\n")
}

fn is_allowed_by_geoclue() -> bool {
    fs::read_to_string(GEOCLUE_CONFIG).is_ok_and(|text| text.contains(&format!("[{DESKTOP_ID}]")))
}

/// Whether the computer has Wi-Fi. geoclue finds the place from the Wi-Fi networks nearby.
fn has_wifi() -> bool {
    let mut interfaces = fs::read_dir("/sys/class/net").into_iter().flatten().flatten();
    interfaces.any(|interface| {
        interface.path().join("wireless").exists() || interface.path().join("phy80211").exists()
    })
}

fn status(terminal: &Terminal) -> Option<String> {
    (geo_link_handler() == DESKTOP_FILE).then(|| terminal.t("geo_links_open_in_the_map_2", &[]))
}

fn choose(terminal: &mut Terminal) -> Result<(), String> {
    terminal.print_text("the_map_geo_links_and_where");
    set_up_geo_links(terminal)?;
    set_up_geoclue(terminal);
    Ok(())
}

fn set_up_geo_links(terminal: &Terminal) -> Result<(), String> {
    let current_handler = geo_link_handler();
    if current_handler == DESKTOP_FILE {
        println!("  ✓ {}", terminal.t("geo_links_open_in_the_map", &[]));
        return Ok(());
    }
    let handler_name =
        if current_handler.is_empty() { terminal.t("nothing", &[]) } else { current_handler.clone() };
    println!("\n{}", terminal.t("geo_links_a_place_now_they", &[("now", handler_name.into())]));
    terminal.print_text("the_map_can_take_them_a");
    if !terminal.ask_yes_no(&terminal.t("make_the_map_open_geo_links", &[])) {
        return Ok(());
    }
    let bar_program = env::current_exe().unwrap_or_default().with_file_name("ostrobar");
    let text = format!(
        "[Desktop Entry]\nType=Application\nName=ostrobar map\nNoDisplay=true\nExec=\"{}\" atlas open %u\nMimeType={GEO_LINK_TYPE};\n",
        bar_program.display()
    );
    let path = desktop_file_path(terminal);
    println!("  {}:", path.display());
    text.lines().for_each(|line| println!("    {line}"));
    if !terminal.is_dry_run {
        let result =
            fs::create_dir_all(path.parent().unwrap_or(Path::new("/"))).and_then(|()| fs::write(&path, text));
        result.map_err(|e| format!("{}: {e}", path.display()))?;
        file::save(
            &saved_state_path(terminal),
            &StateBeforeSetup { handler: current_handler, ..file::read(&saved_state_path(terminal)) },
        );
    }
    terminal.run(&["xdg-mime", "default", DESKTOP_FILE, GEO_LINK_TYPE]);
    Ok(())
}

fn set_up_geoclue(terminal: &Terminal) {
    let problem_key = if !Path::new(GEOCLUE_PROGRAM).exists() {
        Some("where_am_i_geoclue_isn_t")
    } else if !has_wifi() {
        Some("where_am_i_this_computer_has")
    } else {
        None
    };
    if problem_key.is_none() && is_allowed_by_geoclue() {
        println!("  ✓ {}", terminal.t("geoclue_answers_the_bar", &[]));
        return;
    }
    let text_key = problem_key.unwrap_or("where_am_i_geoclue_answers_only");
    println!("\n{}", terminal.t(text_key, &[("geoclue", GEOCLUE_CONFIG.into())]));
    if problem_key.is_some() {
        return;
    }
    let entry = geoclue_config_entry();
    entry.lines().for_each(|line| println!("    {line}"));
    let script = format!("printf '\\n%s' \"$1\" >>{GEOCLUE_CONFIG}");
    if terminal.ask_yes_no(&terminal.t("add_it", &[]))
        && terminal.run(&["sudo", "sh", "-c", &script, "sh", &entry])
        && !terminal.is_dry_run
    {
        file::save(
            &saved_state_path(terminal),
            &StateBeforeSetup { geoclue: true, ..file::read(&saved_state_path(terminal)) },
        );
    }
}

fn undo(terminal: &Terminal) {
    let saved_state: StateBeforeSetup = file::read(&saved_state_path(terminal));
    if geo_link_handler() == DESKTOP_FILE {
        if !saved_state.handler.is_empty() {
            terminal.run(&["xdg-mime", "default", &saved_state.handler, GEO_LINK_TYPE]);
        }
        let handler_name =
            if saved_state.handler.is_empty() { terminal.t("none", &[]) } else { saved_state.handler };
        println!("  {}", terminal.t("geo_links_back_to", &[("before", handler_name.into())]));
    }
    _ = fs::remove_file(desktop_file_path(terminal));
    if saved_state.geoclue && is_allowed_by_geoclue() {
        // Removes only the lines that were added here, and leaves everything else in the file.
        let sed_script = format!("/^\\[{DESKTOP_ID}\\]$/,/^users=$/d");
        terminal.run(&["sudo", "sed", "-i", &sed_script, GEOCLUE_CONFIG]);
    }
    _ = fs::remove_file(saved_state_path(terminal));
}
