//! GTK 3 gets a theme of its own, "Ostrobar", which is based on adw-gtk3. GTK 4 gets its colours from
//! gtk.css, which an app only reads when it starts. An app does follow a change between light and dark at
//! once, so the file has the colours of both the last light theme and the last dark one.

use crate::{
    desk::{ChangeResult, Desk, read_or_empty, remove_file, write_if_changed},
    result_with_problems,
    theme_request::ThemeRequest,
};

const INDEX_FILE: &str = "[Desktop Entry]\nType=X-GNOME-Metatheme\nName=Ostrobar\nComment=The bar's theme on adw-gtk3\n\n\
                     [X-GNOME-Metatheme]\nGtkTheme=Ostrobar\n";
const SETTINGS_SCHEMA: &str = "org.gnome.desktop.interface";
const GTK4_SCHEME_FILES: [&str; 2] = ["gtk-4-dark.css", "gtk-4-light.css"];

pub fn update_files(desk: &Desk, theme_request: Option<&ThemeRequest>) -> ChangeResult {
    let theme_folder = desk.data.join("themes/Ostrobar");
    let (gtk3_link, gtk4_link) = (theme_folder.join("gtk-3.0/gtk.css"), desk.config.join("gtk-4.0/gtk.css"));
    let Some(theme_request) = theme_request else {
        let mut is_removed = desk.unlink(&gtk4_link, "gtk-4.css")?;
        if desk.unlink(&gtk3_link, "gtk-3.css")? {
            remove_file(&theme_folder.join("index.theme"))?;
            // These only succeed if the folders are empty.
            _ = std::fs::remove_dir(theme_folder.join("gtk-3.0"));
            _ = std::fs::remove_dir(&theme_folder);
            is_removed = true;
        }
        return Ok(is_removed
            | desk.remove_files(&["gtk-3.css", "gtk-4.css", GTK4_SCHEME_FILES[0], GTK4_SCHEME_FILES[1]])?);
    };
    let mut changed = desk.make_file("gtk-3.css", "gtk3.css", theme_request)?;
    changed |= write_if_changed(&theme_folder.join("index.theme"), INDEX_FILE)?;
    changed |= desk.link(&gtk3_link, "gtk-3.css")?;
    changed |=
        desk.make_file(&format!("gtk-4-{}.css", theme_request.light_or_dark()), "gtk4.css", theme_request)?;
    let scheme_texts = GTK4_SCHEME_FILES
        .iter()
        .map(|name| read_or_empty(&desk.output.join(name)))
        .collect::<Result<Vec<_>, _>>()?;
    changed |= write_if_changed(&desk.output.join("gtk-4.css"), &scheme_texts.join("\n"))?;
    // If the user has a file of their own for GTK 4, the other apps still get the theme.
    let mut problems = Vec::new();
    match desk.link(&gtk4_link, "gtk-4.css") {
        Ok(is_new) => changed |= is_new,
        Err(problem) => problems.push(problem),
    }
    // The settings may have been changed by another program, or the font may be new. The files don't show
    // that.
    let is_different = |(key, value): &(&str, String)| {
        desk.command_output(&["gsettings", "get", SETTINGS_SCHEMA, key])
            .is_some_and(|current| current.trim_matches('\'') != value)
    };
    changed |= desktop_settings(theme_request).iter().any(is_different);
    result_with_problems(changed, &problems, || reload(desk, Some(theme_request)))
}

fn desktop_settings(theme_request: &ThemeRequest) -> [(&'static str, String); 4] {
    let size = theme_request.font_size();
    [
        ("color-scheme", format!("prefer-{}", theme_request.light_or_dark())),
        ("icon-theme", theme_request.icons().into()),
        ("font-name", format!("{} {size}", theme_request.font())),
        ("monospace-font-name", format!("{} {size}", theme_request.mono_font())),
    ]
}

pub fn reload(desk: &Desk, theme_request: Option<&ThemeRequest>) {
    let is_light = theme_request.is_some_and(|theme_request| theme_request.light);
    let adw_theme = if is_light { "adw-gtk3" } else { "adw-gtk3-dark" };
    let theme_name = if theme_request.is_some() { "Ostrobar" } else { adw_theme };
    let set_setting =
        |key: &str, value: &str| desk.run_command(&["gsettings", "set", SETTINGS_SCHEMA, key, value]);
    match theme_request {
        Some(theme_request) => {
            desktop_settings(theme_request).iter().for_each(|(key, value)| set_setting(key, value))
        }
        None => set_setting("color-scheme", "prefer-dark"),
    }
    // GTK 3 only reads a theme again when the name of the theme changes, so another name is set first.
    set_setting("gtk-theme", adw_theme);
    set_setting("gtk-theme", theme_name);
    let mut ini_values = vec![
        ("gtk-theme-name", theme_name.to_owned()),
        ("gtk-application-prefer-dark-theme", u8::from(!is_light).to_string()),
    ];
    if let Some(theme_request) = theme_request {
        ini_values.push(("gtk-icon-theme-name", theme_request.icons().into()));
        ini_values.push(("gtk-font-name", format!("{} {}", theme_request.font(), theme_request.font_size())));
    }
    for file in ["gtk-3.0/settings.ini", "gtk-4.0/settings.ini"].map(|file| desk.config.join(file)) {
        let result = read_or_empty(&file).and_then(|text| {
            update_known_settings(&text, &ini_values)
                .map_or(Ok(false), |new_text| write_if_changed(&file, &new_text))
        });
        if let Err(e) = result {
            eprintln!("gtk: {e}");
        }
    }
}

/// Returns the file with new values for those of the settings that are already in it, or None if none of them
/// is.
fn update_known_settings(text: &str, values: &[(&str, String)]) -> Option<String> {
    let mut has_known = false;
    let lines = text.split_inclusive('\n').map(|line| {
        let key = line.split('=').next().unwrap_or_default().trim();
        let Some((key, value)) = values.iter().find(|(name, _)| *name == key) else { return line.to_owned() };
        has_known = true;
        format!("{key}={value}\n")
    });
    let new_text: String = lines.collect();
    has_known.then_some(new_text)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::{desk::tests::TestHome, theme_request::tests::sample_theme_request};

    #[test]
    fn the_last_light_and_dark_themes_are_kept() {
        let home = TestHome::new("gtk");
        let css = || read_or_empty(&home.desk.config.join("gtk-4.0/gtk.css")).unwrap();
        update_files(&home.desk, Some(&sample_theme_request("nord/dark", false, "#ff8000"))).unwrap();
        update_files(&home.desk, Some(&sample_theme_request("nord/light", true, "#0080ff"))).unwrap();
        assert!(css().contains("nord/dark") && css().contains("nord/light"));
        update_files(&home.desk, Some(&sample_theme_request("dracula/dark", false, "#ff8000"))).unwrap();
        assert!(!css().contains("nord/dark") && css().contains("nord/light"));
    }

    #[test]
    fn a_file_of_the_users_own_for_gtk_4_does_not_stop_the_rest() {
        let home = TestHome::new("gtk-own");
        write_if_changed(&home.desk.config.join("gtk-4.0/gtk.css"), "mine").unwrap();
        let commands_for = |color| {
            let theme_request = sample_theme_request("nord/dark", false, color);
            assert!(update_files(&home.desk, Some(&theme_request)).unwrap_err().contains("your own file"));
            let commands = home.desk.commands.take();
            commands.into_iter().filter(|command| command.starts_with("gsettings set")).count()
        };
        assert!(commands_for("#ff8000") > 0, "the other apps are told");
        assert_eq!(commands_for("#ff8000"), 0, "the same again");
    }

    #[test]
    fn only_existing_settings_are_changed() {
        let values = [("gtk-theme-name", "Ostrobar".to_owned()), ("gtk-font-name", "Inter 11".to_owned())];
        let text = "[Settings]\ngtk-theme-name=Adwaita\ngtk-cursor-theme-size=24\n";
        let expected = "[Settings]\ngtk-theme-name=Ostrobar\ngtk-cursor-theme-size=24\n";
        assert_eq!(update_known_settings(text, &values).as_deref(), Some(expected));
        assert_eq!(update_known_settings("[Settings]\n", &values), None);
    }
}
