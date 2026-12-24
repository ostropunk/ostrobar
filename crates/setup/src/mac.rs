//! Apple keyboards: a layout that matches what is printed on the keys, and what the top row does.

use crate::{keyboard::Layout, run::Run};
use ostrobar_core::folders;
use std::{fs, path::Path};

const VENDOR_FILE: &str = "/sys/class/dmi/id/sys_vendor";
const APPLE_VENDOR: &str = "Apple Inc.";
const DEVICES_FOLDER: &str = "/sys/bus/hid/devices";
/// Apple's vendor number, as it is written in the names of the devices.
const APPLE_VENDOR_NUMBER: &str = ":05AC:";
const SYMBOLS_FOLDER: &str = "/usr/share/X11/xkb/symbols";
/// What the keyboard layouts call their Mac variant.
pub const MAC_VARIANT: &str = "mac";
/// The kernel's current setting for the top row.
const TOP_ROW_FILE: &str = "/sys/module/hid_apple/parameters/fnmode";
const MEDIA_FIRST: &str = "1";
const F_KEYS_FIRST: &str = "2";
/// The file that keeps the setting after a restart. It is a file of its own, so that a file the user has made
/// is left alone. This one is read after it, so its value is used.
const SAVED_SETTING_FILE: &str = "/etc/modprobe.d/ostrobar-hid_apple.conf";

/// Whether there is an Apple keyboard, either because the computer is a Mac or because one is connected.
pub fn has_apple_keyboard() -> bool {
    let is_a_mac = fs::read_to_string(VENDOR_FILE).is_ok_and(|maker| maker.trim() == APPLE_VENDOR);
    let devices = || fs::read_dir(DEVICES_FOLDER).into_iter().flatten().flatten();
    is_a_mac || devices().any(|device| device.file_name().to_string_lossy().contains(APPLE_VENDOR_NUMBER))
}

/// Whether the keyboard should have the Mac variant of its layout. The layout is the system's, which was
/// offered just before, or `layout` from the config if the system has none.
pub fn wants_mac_variant(layout: &str, system: Option<&Layout>) -> bool {
    if !has_apple_keyboard() || system.is_some_and(|system_layout| !system_layout.variant.is_empty()) {
        return false;
    }
    let layout = system.map_or(layout, |system_layout| &system_layout.layout);
    // If there are several layouts, the choice is left to the user.
    let symbols_file = Path::new(SYMBOLS_FOLDER).join(layout);
    !layout.contains([',', '/'])
        && folders::read_file(&symbols_file).ok().flatten().is_some_and(|text| has_mac_variant(&text))
}

fn has_mac_variant(symbols: &str) -> bool {
    let quoted_variant = format!("\"{MAC_VARIANT}\"");
    symbols.lines().any(|line| {
        let mut words = line.split_whitespace().skip_while(|word| *word != "xkb_symbols");
        words.nth(1).is_some_and(|word| word.trim_end_matches('{') == quoted_variant)
    })
}

/// Offers to switch what the top row does without Fn: brightness, sound and music, or F1–F12. The usual
/// answer is "no".
pub fn offer_top_row_change(run: &Run) {
    let current = fs::read_to_string(TOP_ROW_FILE).unwrap_or_default();
    let current = current.trim();
    if current.is_empty() || !has_apple_keyboard() {
        return;
    }
    let (intro_key, question_key, new_value) = if current == F_KEYS_FIRST {
        ("f1_f12_first_brightness_sound_and", "brightness_sound_and_music_first_instead", MEDIA_FIRST)
    } else {
        ("brightness_sound_and_music_first_as", "f1_f12_first_instead_hyprland_s", F_KEYS_FIRST)
    };
    println!("\n{}: {}", run.t_bold("the_mac_s_top_row"), run.t(intro_key, &[]));
    let undo_command = format!("sudo rm {SAVED_SETTING_FILE}");
    println!("{}", run.t("it_goes_into_the_system_s", &[("conf", undo_command.into())]));
    if !run.confirm_change(&run.t(question_key, &[]), false) {
        return;
    }
    let save_command = format!(
        "echo 'options hid_apple fnmode={new_value}' > {SAVED_SETTING_FILE} && echo {new_value} > {TOP_ROW_FILE}"
    );
    if run.run_command(&["sudo", "sh", "-c", &save_command]) {
        println!("  {}", run.t("done_now_and_after_a_restart", &[]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layout_with_a_mac_variant() {
        assert!(has_mac_variant("partial alphanumeric_keys\nxkb_symbols \"mac\" {\n"));
        assert!(has_mac_variant("xkb_symbols \"mac\"{"));
        assert!(!has_mac_variant("xkb_symbols \"mac_nodeadkeys\" {\n  include \"se(mac)\"\n"));
    }
}
