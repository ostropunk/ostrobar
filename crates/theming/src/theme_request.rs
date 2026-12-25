//! The theme request, which is what the bar asks for, and filling in templates with it.

use ostrobar_core::theme::Rgb;
use serde::Deserialize;
use serde_json::Value as Json;
use std::collections::BTreeMap;

/// How bright `{{bg:dim}}` is compared to `{{bg}}`, in a dark theme and in a light one.
const DIM_FACTORS: (f64, f64) = (0.78, 0.94);

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ThemeRequest {
    /// The name of the theme, such as "everforest/dark".
    pub theme: String,
    pub light: bool,
    /// The theme's colours by name, as #rrggbb.
    pub colors: BTreeMap<String, String>,
    pub desktop: Desktop,
    pub bar_font: String,
    /// Texts for the lock screen: the word in the password field, and what is needed to write dates in the
    /// bar's language.
    pub password_label: String,
    pub language: String,
    pub locale: String,
    /// The pattern for a long date, such as "dddd d MMMM yyyy".
    pub long_date: String,
    pub cursor: Cursor,
    pub wallpaper: Wallpaper,
    /// The settings of the login screen: its texts, its corners and how transparent it is.
    pub login: BTreeMap<String, String>,
    /// The user's `"themeApps"`. An app that isn't in it follows the theme.
    pub apps: BTreeMap<String, Json>,
}

/// The look of the apps. It is the theme's `"desktop"`, with the fonts that the user has chosen.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Desktop {
    pub font: Font,
    pub icons: Icons,
    pub nvim: Option<String>,
}

/// The look of the mouse cursor. A colour is the name of one of the theme's colours, or #rrggbb. If it is
/// empty, the usual colour of the cursor is used. `theme` is the name of an installed cursor theme to use
/// as it is instead.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Cursor {
    pub color: String,
    pub outline: String,
    pub theme: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Wallpaper {
    /// The user's pictures. Each is a file or a folder, and the key is a theme, a scheme, "light", "dark" or
    /// "default".
    pub pictures: BTreeMap<String, Json>,
    /// The theme's wallpaper. It is a web address, or an object with the address as "url" and more about the
    /// picture.
    pub theme: Json,
    /// The wallpaper of an automation, while the automation is active.
    pub from_automation: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Font {
    pub family: Option<String>,
    pub monospace: Option<String>,
    pub size: Option<f64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Icons {
    pub light: Option<String>,
    pub dark: Option<String>,
}

impl ThemeRequest {
    pub fn is_app_themed(&self, app: &str) -> bool {
        self.apps.get(app) != Some(&Json::Bool(false))
    }

    pub fn font(&self) -> &str {
        self.desktop.font.family.as_deref().unwrap_or("Sans")
    }

    pub fn mono_font(&self) -> &str {
        self.desktop.font.monospace.as_deref().unwrap_or(self.font())
    }

    pub fn font_size(&self) -> f64 {
        self.desktop.font.size.unwrap_or(11.0)
    }

    pub fn icons(&self) -> &str {
        let icons = &self.desktop.icons;
        if self.light { &icons.light } else { &icons.dark }.as_deref().unwrap_or("hicolor")
    }

    pub fn light_or_dark(&self) -> &'static str {
        if self.light { "light" } else { "dark" }
    }

    /// Fills in a template. `{{accent}}` becomes #rrggbb, `{{accent:hex}}` is the same without the #,
    /// `{{accent:rgb}}` becomes r,g,b, and `{{accent:dim}}` is a darker colour.
    pub fn fill_template(&self, template: &str) -> Result<String, String> {
        self.fill_template_with(template, &[])
    }

    /// Fills in a template that also uses names of the app's own, which are given in `extra_values`.
    pub fn fill_template_with(
        &self,
        template: &str,
        extra_values: &[(&str, &str)],
    ) -> Result<String, String> {
        let (mut filled, mut rest) = (String::with_capacity(template.len()), template);
        while let Some((before, after)) = rest.split_once("{{") {
            let (name, after) = after.split_once("}}").ok_or("a {{ without its }}")?;
            filled.push_str(before);
            match extra_values.iter().find(|(key, _)| *key == name.trim()) {
                Some((_, value)) => filled.push_str(value),
                None => filled.push_str(&self.value(name.trim())?),
            }
            rest = after;
        }
        filled.push_str(rest);
        Ok(filled)
    }

    fn value(&self, name: &str) -> Result<String, String> {
        Ok(match name {
            "theme" => self.theme.clone(),
            "scheme" => self.light_or_dark().into(),
            "font" => self.font().into(),
            "monoFont" => self.mono_font().into(),
            "fontSize" => self.font_size().to_string(),
            "barFont" if self.bar_font.is_empty() => self.font().into(),
            "barFont" => self.bar_font.clone(),
            "icons" => self.icons().into(),
            "adw" if self.light => "adw-gtk3".into(),
            "adw" => "adw-gtk3-dark".into(),
            "nvim" => self.desktop.nvim.clone().unwrap_or_else(|| "default".into()),
            _ => return self.color(name),
        })
    }

    /// Returns one of the theme's colours.
    pub fn rgb(&self, name: &str) -> Result<[u8; 3], String> {
        let hex = self.colors.get(name).ok_or_else(|| format!("no colour \"{name}\""))?;
        let Rgb(r, g, b) = Rgb::parse(hex).ok_or_else(|| format!("{name}: \"{hex}\" isn't a colour"))?;
        Ok([r, g, b])
    }

    fn color(&self, name: &str) -> Result<String, String> {
        let (name, form) = name.split_once(':').unwrap_or((name, ""));
        let [r, g, b] = self.rgb(name)?;
        let hex = format!("{r:02x}{g:02x}{b:02x}");
        Ok(match form {
            "" => format!("#{hex}"),
            "hex" => hex,
            "rgb" => format!("{r},{g},{b}"),
            "dim" => {
                let factor = if self.light { DIM_FACTORS.1 } else { DIM_FACTORS.0 };
                let [r, g, b] = [r, g, b].map(|channel| (f64::from(channel) * factor).round() as u8);
                format!("#{r:02x}{g:02x}{b:02x}")
            }
            _ => return Err(format!("{name}: no form \"{form}\"")),
        })
    }
}

#[cfg(test)]
pub mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use serde_json::json;

    /// Returns a request with every colour that the templates can use. All of them are `color`, except the
    /// background.
    pub fn sample_theme_request(theme: &str, light: bool, color: &str) -> ThemeRequest {
        let names = "text textDim textSoft textFaint accent highlight success warning error border bgRaised bgHigh bgSelect \
                     textOnAccent red orange yellow green aqua blue purple";
        let mut colors: BTreeMap<_, _> = names.split(' ').map(|name| (name.into(), color.into())).collect();
        colors.insert("bg".into(), "#2D353B".into());
        let desktop = json!({ "font": { "family": "Inter", "monospace": "Mono", "size": 11 }, "nvim": "nord",
                              "icons": { "dark": "Papirus-Dark", "light": "Papirus-Light" } });
        let desktop = serde_json::from_value(desktop).unwrap();
        ThemeRequest { theme: theme.into(), light, colors, desktop, ..ThemeRequest::default() }
    }

    #[test]
    fn a_template_is_filled() {
        let dark_order = sample_theme_request("nord/dark", false, "#ff8000");
        let filled = dark_order.fill_template("{{theme}} {{ accent }} {{accent:hex}} {{accent:rgb}} {{bg:dim}} {{barFont}} {{fontSize}} {{icons}}");
        assert_eq!(filled.unwrap(), "nord/dark #ff8000 ff8000 255,128,0 #23292e Inter 11 Papirus-Dark");
        assert_eq!(dark_order.fill_template("{ {x} } }}").unwrap(), "{ {x} } }}");
        for bad_template in ["{{nope}}", "{{bg:nope}}", "{{bg"] {
            assert!(dark_order.fill_template(bad_template).is_err(), "{bad_template}");
        }
    }

    #[test]
    fn only_false_leaves_an_app_out() {
        let apps = serde_json::from_value(json!({ "kitty": false, "gtk": true })).unwrap();
        let theme_request = ThemeRequest { apps, ..ThemeRequest::default() };
        assert_eq!(["kitty", "gtk", "qt"].map(|app| theme_request.is_app_themed(app)), [false, true, true]);
    }
}
