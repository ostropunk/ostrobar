//! GTK 3 gets a theme of its own, "Ostrobar", which is based on adw-gtk3. GTK 4 gets its colours from
//! gtk.css, which an app only reads when it starts. An app does follow a change between light and dark at
//! once, so the file has the colours of both the last light theme and the last dark one.

use crate::{
    desk::{Desk, Done, read, remove, write},
    order::Order,
};

const INDEX: &str = "[Desktop Entry]\nType=X-GNOME-Metatheme\nName=Ostrobar\nComment=The bar's theme on adw-gtk3\n\n\
                     [X-GNOME-Metatheme]\nGtkTheme=Ostrobar\n";
const SETTINGS: &str = "org.gnome.desktop.interface";
const BOTH: [&str; 2] = ["gtk-4-dark.css", "gtk-4-light.css"];

pub fn files(desk: &Desk, order: Option<&Order>) -> Done {
    let theme = desk.data.join("themes/Ostrobar");
    let (gtk3, gtk4) = (theme.join("gtk-3.0/gtk.css"), desk.config.join("gtk-4.0/gtk.css"));
    let Some(order) = order else {
        let mut gone = desk.unlink(&gtk4, "gtk-4.css")?;
        if desk.unlink(&gtk3, "gtk-3.css")? {
            remove(&theme.join("index.theme"))?;
            // These only succeed if the folders are empty.
            _ = std::fs::remove_dir(theme.join("gtk-3.0"));
            _ = std::fs::remove_dir(&theme);
            gone = true;
        }
        return Ok(gone | desk.unmake(&["gtk-3.css", "gtk-4.css", BOTH[0], BOTH[1]])?);
    };
    let mut changed = desk.make("gtk-3.css", "gtk3.css", order)?;
    changed |= write(&theme.join("index.theme"), INDEX)?;
    changed |= desk.link(&gtk3, "gtk-3.css")?;
    changed |= desk.make(&format!("gtk-4-{}.css", order.scheme()), "gtk4.css", order)?;
    let both = BOTH.iter().map(|name| read(&desk.out.join(name))).collect::<Result<Vec<_>, _>>()?;
    changed |= write(&desk.out.join("gtk-4.css"), &both.join("\n"))?;
    changed |= desk.link(&gtk4, "gtk-4.css")?;
    // The settings may have been changed by another program, or the font may be new. The files don't show
    // that.
    let is_another = |(key, value): &(&str, String)| {
        desk.ask(&["gsettings", "get", SETTINGS, key]).is_some_and(|now| now.trim_matches('\'') != value)
    };
    Ok(changed || settings(order).iter().any(is_another))
}

fn settings(order: &Order) -> [(&'static str, String); 4] {
    let size = order.font_size();
    [
        ("color-scheme", format!("prefer-{}", order.scheme())),
        ("icon-theme", order.icons().into()),
        ("font-name", format!("{} {size}", order.font())),
        ("monospace-font-name", format!("{} {size}", order.mono_font())),
    ]
}

pub fn tell(desk: &Desk, order: Option<&Order>) {
    let light = order.is_some_and(|order| order.light);
    let adw = if light { "adw-gtk3" } else { "adw-gtk3-dark" };
    let name = if order.is_some() { "Ostrobar" } else { adw };
    let set = |key: &str, value: &str| desk.run(&["gsettings", "set", SETTINGS, key, value]);
    match order {
        Some(order) => settings(order).iter().for_each(|(key, value)| set(key, value)),
        None => set("color-scheme", "prefer-dark"),
    }
    // GTK 3 only reads a theme again when the name of the theme changes, so another name is set first.
    set("gtk-theme", adw);
    set("gtk-theme", name);
    let mut values = vec![
        ("gtk-theme-name", name.to_owned()),
        ("gtk-application-prefer-dark-theme", u8::from(!light).to_string()),
    ];
    if let Some(order) = order {
        values.push(("gtk-icon-theme-name", order.icons().into()));
        values.push(("gtk-font-name", format!("{} {}", order.font(), order.font_size())));
    }
    for file in ["gtk-3.0/settings.ini", "gtk-4.0/settings.ini"].map(|file| desk.config.join(file)) {
        let done = read(&file)
            .and_then(|text| write_known(&text, &values).map_or(Ok(false), |new| write(&file, &new)));
        if let Err(e) = done {
            eprintln!("gtk: {e}");
        }
    }
}

/// Returns the file with new values for those of the settings that are already in it, or None if none of them
/// is.
fn write_known(text: &str, values: &[(&str, String)]) -> Option<String> {
    let mut any = false;
    let lines = text.split_inclusive('\n').map(|line| {
        let key = line.split('=').next().unwrap_or_default().trim();
        let Some((key, value)) = values.iter().find(|(name, _)| *name == key) else { return line.to_owned() };
        any = true;
        format!("{key}={value}\n")
    });
    let new: String = lines.collect();
    any.then_some(new)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::{desk::tests::Home, order::tests::order};

    #[test]
    fn the_last_light_and_the_last_dark_theme_are_both_there() {
        let home = Home::new("gtk");
        let css = || read(&home.0.config.join("gtk-4.0/gtk.css")).unwrap();
        files(&home.0, Some(&order("nord/dark", false, "#ff8000"))).unwrap();
        files(&home.0, Some(&order("nord/light", true, "#0080ff"))).unwrap();
        assert!(css().contains("nord/dark") && css().contains("nord/light"));
        files(&home.0, Some(&order("dracula/dark", false, "#ff8000"))).unwrap();
        assert!(!css().contains("nord/dark") && css().contains("nord/light"));
    }

    #[test]
    fn only_the_settings_that_are_there_change() {
        let values = [("gtk-theme-name", "Ostrobar".to_owned()), ("gtk-font-name", "Inter 11".to_owned())];
        let text = "[Settings]\ngtk-theme-name=Adwaita\ngtk-cursor-theme-size=24\n";
        let new = "[Settings]\ngtk-theme-name=Ostrobar\ngtk-cursor-theme-size=24\n";
        assert_eq!(write_known(text, &values).as_deref(), Some(new));
        assert_eq!(write_known("[Settings]\n", &values), None);
    }
}
