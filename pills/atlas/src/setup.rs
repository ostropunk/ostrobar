//! Connects the map to the rest of the computer, so that geo: links open in it and geoclue tells it where the
//! computer is.

use crate::locate::WHO;
use ostrobar_pill::{
    file,
    setup::{SetUp, Terminal},
};
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub const SET_UP: SetUp = SetUp { status, choose, undo: Some(undo) };

const DESKTOP: &str = "ostrobar-atlas.desktop";
const LINKS: &str = "x-scheme-handler/geo";
const GEOCLUE: &str = "/usr/lib/geoclue";
const ALLOWED: &str = "/etc/geoclue/geoclue.conf";

/// What `undo` needs to know about how it was before.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Before {
    handler: String,
    /// Whether the entry in geoclue's settings was added here. Only then does `undo` remove it.
    geoclue: bool,
}

fn desktop_file(terminal: &Terminal) -> PathBuf {
    terminal.folders.data.join("applications").join(DESKTOP)
}

fn kept(terminal: &Terminal) -> PathBuf {
    terminal.folders.state.join("atlas-setup.json")
}

/// Returns the desktop file of the program that opens geo: links now. It is empty if there is none.
fn handler() -> String {
    let asked = Command::new("xdg-mime").args(["query", "default", LINKS]).stderr(Stdio::null()).output();
    asked.map(|said| String::from_utf8_lossy(&said.stdout).trim().into()).unwrap_or_default()
}

fn geoclues_entry() -> String {
    format!("[{WHO}]\nallowed=true\nsystem=false\nusers=\n")
}

fn is_allowed() -> bool {
    fs::read_to_string(ALLOWED).is_ok_and(|text| text.contains(&format!("[{WHO}]")))
}

/// Whether the computer has Wi-Fi. geoclue finds the place from the Wi-Fi networks nearby.
fn has_wifi() -> bool {
    let mut all = fs::read_dir("/sys/class/net").into_iter().flatten().flatten();
    all.any(|one| one.path().join("wireless").exists() || one.path().join("phy80211").exists())
}

fn status(terminal: &Terminal) -> Option<String> {
    (handler() == DESKTOP).then(|| terminal.t("geo_links_open_in_the_map_2", &[]))
}

fn choose(terminal: &mut Terminal) -> Result<(), String> {
    terminal.say("the_map_geo_links_and_where");
    links(terminal)?;
    where_am_i(terminal);
    Ok(())
}

fn links(terminal: &Terminal) -> Result<(), String> {
    let now = handler();
    if now == DESKTOP {
        println!("  ✓ {}", terminal.t("geo_links_open_in_the_map", &[]));
        return Ok(());
    }
    let opens = if now.is_empty() { terminal.t("nothing", &[]) } else { now.clone() };
    println!("\n{}", terminal.t("geo_links_a_place_now_they", &[("now", opens.into())]));
    terminal.say("the_map_can_take_them_a");
    if !terminal.ask(&terminal.t("make_the_map_open_geo_links", &[])) {
        return Ok(());
    }
    let bar = env::current_exe().unwrap_or_default().with_file_name("ostrobar");
    let text = format!(
        "[Desktop Entry]\nType=Application\nName=ostrobar map\nNoDisplay=true\nExec=\"{}\" atlas open %u\nMimeType={LINKS};\n",
        bar.display()
    );
    let path = desktop_file(terminal);
    println!("  {}:", path.display());
    text.lines().for_each(|line| println!("    {line}"));
    if !terminal.dry {
        let put =
            fs::create_dir_all(path.parent().unwrap_or(Path::new("/"))).and_then(|()| fs::write(&path, text));
        put.map_err(|e| format!("{}: {e}", path.display()))?;
        file::keep(&kept(terminal), &Before { handler: now, ..file::read(&kept(terminal)) });
    }
    terminal.run(&["xdg-mime", "default", DESKTOP, LINKS]);
    Ok(())
}

fn where_am_i(terminal: &Terminal) {
    let cant = if !Path::new(GEOCLUE).exists() {
        Some("where_am_i_geoclue_isn_t")
    } else if !has_wifi() {
        Some("where_am_i_this_computer_has")
    } else {
        None
    };
    if cant.is_none() && is_allowed() {
        println!("  ✓ {}", terminal.t("geoclue_answers_the_bar", &[]));
        return;
    }
    let says = cant.unwrap_or("where_am_i_geoclue_answers_only");
    println!("\n{}", terminal.t(says, &[("geoclue", ALLOWED.into())]));
    if cant.is_some() {
        return;
    }
    let entry = geoclues_entry();
    entry.lines().for_each(|line| println!("    {line}"));
    let add = format!("printf '\\n%s' \"$1\" >>{ALLOWED}");
    if terminal.ask(&terminal.t("add_it", &[]))
        && terminal.run(&["sudo", "sh", "-c", &add, "sh", &entry])
        && !terminal.dry
    {
        file::keep(&kept(terminal), &Before { geoclue: true, ..file::read(&kept(terminal)) });
    }
}

fn undo(terminal: &Terminal) {
    let before: Before = file::read(&kept(terminal));
    if handler() == DESKTOP {
        if !before.handler.is_empty() {
            terminal.run(&["xdg-mime", "default", &before.handler, LINKS]);
        }
        let back = if before.handler.is_empty() { terminal.t("none", &[]) } else { before.handler };
        println!("  {}", terminal.t("geo_links_back_to", &[("before", back.into())]));
    }
    _ = fs::remove_file(desktop_file(terminal));
    if before.geoclue && is_allowed() {
        // Removes only the lines that were added here, and leaves everything else in the file.
        let out = format!("/^\\[{WHO}\\]$/,/^users=$/d");
        terminal.run(&["sudo", "sed", "-i", &out, ALLOWED]);
    }
    _ = fs::remove_file(kept(terminal));
}
