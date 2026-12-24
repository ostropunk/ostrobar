//! The keyboard layout that is set in the system.

use crate::run::Run;
use std::process::Command;

/// A table from the console's layouts to the desktop's. Its columns are the console's name for the layout,
/// then the desktop's layout, model, variant and options.
const LAYOUT_TABLE_FILE: &str = "/usr/share/systemd/kbd-model-map";
const DEFAULT_LAYOUT: &str = "us";

/// A keyboard layout for the desktop. A part that isn't set is empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub layout: String,
    pub model: String,
    pub variant: String,
    pub options: String,
}

/// Returns the desktop's layout if one is set. On a new system only the console's layout is set, so that one
/// is translated.
pub fn system_layout() -> Option<Layout> {
    let status_text = localectl_status();
    desktop_layout(&status_text).or_else(|| console_layout(&status_text, &read_layout_table()))
}

/// Sets the desktop's layout to match the console's, if a new system has none. The login screen uses the
/// desktop's layout, and without it a password with letters that aren't on a US keyboard couldn't be typed.
pub fn set_login_screen_layout(run: &Run) {
    let status_text = localectl_status();
    let Some(layout) = console_layout(&status_text, &read_layout_table())
        .filter(|layout| desktop_layout(&status_text).is_none() && layout.layout != DEFAULT_LAYOUT)
    else {
        return;
    };
    let layout_value = ("kb_layout", layout.layout.as_str().into());
    println!("{}", run.t("the_login_screen_s_keyboard_as", &[layout_value]));
    run.run_command(&[
        "sudo",
        "localectl",
        "set-x11-keymap",
        &layout.layout,
        &layout.model,
        &layout.variant,
        &layout.options,
    ]);
}

fn localectl_status() -> String {
    let result = Command::new("localectl").arg("status").env("LC_ALL", "C").output();
    result.map(|output| String::from_utf8_lossy(&output.stdout).into_owned()).unwrap_or_default()
}

fn read_layout_table() -> String {
    std::fs::read_to_string(LAYOUT_TABLE_FILE).unwrap_or_default()
}

fn status_value<'a>(status_text: &'a str, label: &str) -> Option<&'a str> {
    let line = status_text.lines().find_map(|line| line.trim_start().strip_prefix(label)?.strip_prefix(':'));
    line.map(str::trim).filter(|value| !value.is_empty() && *value != "(unset)")
}

pub fn desktop_layout(status_text: &str) -> Option<Layout> {
    let value_or_empty = |label: &str| status_value(status_text, label).unwrap_or_default().to_owned();
    status_value(status_text, "X11 Layout")?;
    let [layout, model, variant, options] =
        ["X11 Layout", "X11 Model", "X11 Variant", "X11 Options"].map(value_or_empty);
    Some(Layout { layout, model, variant, options })
}

pub fn console_layout(status_text: &str, table: &str) -> Option<Layout> {
    let keymap = status_value(status_text, "VC Keymap")?;
    let mut rows = table.lines().map(|line| line.split_whitespace().collect::<Vec<_>>());
    let row = rows.find(|row| row.first() == Some(&keymap) && row.len() >= 5)?;
    let column = |index: usize| if row[index] == "-" { String::new() } else { row[index].to_owned() };
    Some(Layout { layout: column(1), model: column(2), variant: column(3), options: column(4) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_layouts_are_read() {
        let table = "# a comment\nsv-latin1\tse\tpc105\t-\tterminate:ctrl_alt_bksp\t-\n";
        let new_system = "    VC Keymap: sv-latin1\n   X11 Layout: (unset)\n";
        assert_eq!(desktop_layout(new_system), None);
        let layout = console_layout(new_system, table).unwrap_or_else(|| unreachable!("it's in the table"));
        assert_eq!(
            (layout.layout.as_str(), layout.model.as_str(), layout.variant.as_str()),
            ("se", "pc105", "")
        );
        let desktop_layout = desktop_layout("VC Keymap: us\nX11 Layout: de\nX11 Variant: neo\n");
        assert_eq!(
            desktop_layout.map(|desktop_layout| (desktop_layout.layout, desktop_layout.variant)),
            Some(("de".into(), "neo".into()))
        );
        assert_eq!(console_layout("VC Keymap: none-such", table), None);
    }
}
