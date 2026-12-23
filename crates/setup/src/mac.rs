//! Apple keyboards: a layout that matches what is printed on the keys, and what the top row does.

use crate::{keyboard::Layout, run::Run};
use ostrobar_core::folders;
use std::{fs, path::Path};

const MAKER: &str = "/sys/class/dmi/id/sys_vendor";
const APPLE: &str = "Apple Inc.";
const DEVICES: &str = "/sys/bus/hid/devices";
/// Apple's vendor number, as it is written in the names of the devices.
const ITS_NUMBER: &str = ":05AC:";
const SYMBOLS: &str = "/usr/share/X11/xkb/symbols";
/// What the keyboard layouts call their Mac variant.
pub const VARIANT: &str = "mac";
/// The kernel's current setting for the top row.
const TOP_ROW: &str = "/sys/module/hid_apple/parameters/fnmode";
const MEDIA_FIRST: &str = "1";
const F_KEYS_FIRST: &str = "2";
/// The file that keeps the setting after a restart. It is a file of its own, so that a file the user has made
/// is left alone. This one is read after it, so its value is used.
const KEPT: &str = "/etc/modprobe.d/ostrobar-hid_apple.conf";

/// Whether there is an Apple keyboard, either because the computer is a Mac or because one is connected.
pub fn is_here() -> bool {
    let is_a_mac = fs::read_to_string(MAKER).is_ok_and(|maker| maker.trim() == APPLE);
    let devices = || fs::read_dir(DEVICES).into_iter().flatten().flatten();
    is_a_mac || devices().any(|device| device.file_name().to_string_lossy().contains(ITS_NUMBER))
}

/// Whether the keyboard should have the Mac variant of its layout. The layout is the system's, which was
/// offered just before, or `layout` from the config if the system has none.
pub fn wants_its_variant(layout: &str, system: Option<&Layout>) -> bool {
    if !is_here() || system.is_some_and(|its| !its.variant.is_empty()) {
        return false;
    }
    let layout = system.map_or(layout, |its| &its.layout);
    // If there are several layouts, the choice is left to the user.
    let symbols = Path::new(SYMBOLS).join(layout);
    !layout.contains([',', '/']) && folders::read(&symbols).ok().flatten().is_some_and(|text| has_one(&text))
}

fn has_one(symbols: &str) -> bool {
    let name = format!("\"{VARIANT}\"");
    symbols.lines().any(|line| {
        let mut words = line.split_whitespace().skip_while(|word| *word != "xkb_symbols");
        words.nth(1).is_some_and(|word| word.trim_end_matches('{') == name)
    })
}

/// Offers to switch what the top row does without Fn: brightness, sound and music, or F1–F12. The usual
/// answer is "no".
pub fn top_row(run: &Run) {
    let now = fs::read_to_string(TOP_ROW).unwrap_or_default();
    let now = now.trim();
    if now.is_empty() || !is_here() {
        return;
    }
    let (says, asks, wanted) = if now == F_KEYS_FIRST {
        ("f1_f12_first_brightness_sound_and", "brightness_sound_and_music_first_instead", MEDIA_FIRST)
    } else {
        ("brightness_sound_and_music_first_as", "f1_f12_first_instead_hyprland_s", F_KEYS_FIRST)
    };
    println!("\n{}: {}", run.bold("the_mac_s_top_row"), run.t(says, &[]));
    let back = format!("sudo rm {KEPT}");
    println!("{}", run.t("it_goes_into_the_system_s", &[("conf", back.into())]));
    if !run.may(&run.t(asks, &[]), false) {
        return;
    }
    let keep = format!("echo 'options hid_apple fnmode={wanted}' > {KEPT} && echo {wanted} > {TOP_ROW}");
    if run.command(&["sudo", "sh", "-c", &keep]) {
        println!("  {}", run.t("done_now_and_after_a_restart", &[]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layout_with_a_mac_variant() {
        assert!(has_one("partial alphanumeric_keys\nxkb_symbols \"mac\" {\n"));
        assert!(has_one("xkb_symbols \"mac\"{"));
        assert!(!has_one("xkb_symbols \"mac_nodeadkeys\" {\n  include \"se(mac)\"\n"));
    }
}
