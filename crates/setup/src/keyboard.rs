//! The keyboard layout, as the system has it.

use crate::run::Run;
use std::process::Command;

/// The console's layouts as a desktop's: its name, the desktop's layout, model, variant and options.
const LAYOUTS: &str = "/usr/share/systemd/kbd-model-map";
const USUAL: &str = "us";

/// A desktop's layout, with "" for what isn't there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub layout: String,
    pub model: String,
    pub variant: String,
    pub options: String,
}

/// The desktop's, as it's set; on a new system only the console's is.
pub fn of_the_system() -> Option<Layout> {
    let said = status();
    desktop(&said).or_else(|| console(&said, &table()))
}

/// The login screen types with the desktop's, which a new system hasn't: a password with letters beside the usual ones couldn't
/// be typed.
pub fn for_the_login_screen(run: &Run) {
    let said = status();
    let Some(its) = console(&said, &table()).filter(|its| desktop(&said).is_none() && its.layout != USUAL)
    else {
        return;
    };
    let layout = ("kb_layout", its.layout.as_str().into());
    println!("{}", run.t("the_login_screen_s_keyboard_as", &[layout]));
    run.command(&[
        "sudo",
        "localectl",
        "set-x11-keymap",
        &its.layout,
        &its.model,
        &its.variant,
        &its.options,
    ]);
}

fn status() -> String {
    let said = Command::new("localectl").arg("status").env("LC_ALL", "C").output();
    said.map(|out| String::from_utf8_lossy(&out.stdout).into_owned()).unwrap_or_default()
}

fn table() -> String {
    std::fs::read_to_string(LAYOUTS).unwrap_or_default()
}

fn value<'a>(said: &'a str, label: &str) -> Option<&'a str> {
    let line = said.lines().find_map(|line| line.trim_start().strip_prefix(label)?.strip_prefix(':'));
    line.map(str::trim).filter(|value| !value.is_empty() && *value != "(unset)")
}

pub fn desktop(said: &str) -> Option<Layout> {
    let of = |label: &str| value(said, label).unwrap_or_default().to_owned();
    value(said, "X11 Layout")?;
    let [layout, model, variant, options] = ["X11 Layout", "X11 Model", "X11 Variant", "X11 Options"].map(of);
    Some(Layout { layout, model, variant, options })
}

pub fn console(said: &str, table: &str) -> Option<Layout> {
    let keymap = value(said, "VC Keymap")?;
    let mut rows = table.lines().map(|line| line.split_whitespace().collect::<Vec<_>>());
    let row = rows.find(|row| row.first() == Some(&keymap) && row.len() >= 5)?;
    let of = |n: usize| if row[n] == "-" { String::new() } else { row[n].to_owned() };
    Some(Layout { layout: of(1), model: of(2), variant: of(3), options: of(4) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_the_system_says() {
        let table = "# a comment\nsv-latin1\tse\tpc105\t-\tterminate:ctrl_alt_bksp\t-\n";
        let new = "    VC Keymap: sv-latin1\n   X11 Layout: (unset)\n";
        assert_eq!(desktop(new), None);
        let its = console(new, table).unwrap_or_else(|| unreachable!("it's in the table"));
        assert_eq!((its.layout.as_str(), its.model.as_str(), its.variant.as_str()), ("se", "pc105", ""));
        let own = desktop("VC Keymap: us\nX11 Layout: de\nX11 Variant: neo\n");
        assert_eq!(own.map(|own| (own.layout, own.variant)), Some(("de".into(), "neo".into())));
        assert_eq!(console("VC Keymap: none-such", table), None);
    }
}
