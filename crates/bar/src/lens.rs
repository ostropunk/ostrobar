//! The magnifying glass that follows the cursor. It is a plugin for the compositor that also works without the
//! bar. The bar loads it, turns it on and off, and passes on what `"lens"` in config.json says. What isn't
//! there stays as it is in the compositor's own config, which is why the defaults aren't passed on.

use ostrobar_compositor::Compositor;
use ostrobar_core::{loaded_settings::LoadedSettings, theme::Rgb};
use serde_json::{Value as Json, json};
use std::{
    cell::OnceCell,
    io,
    path::PathBuf,
    sync::mpsc::{self, Sender},
    time::Duration,
};

/// Loads the bar's plugins for the compositor, in a thread because it can take a minute. `on_done` is called on it afterwards,
/// also if a plugin couldn't be loaded.
pub fn load_plugins(script: PathBuf, on_done: impl FnOnce() + Send + 'static) {
    std::thread::spawn(move || {
        if let Some(Err(e)) =
            ostrobar_compositor::current().map(|compositor| compositor.load_plugins(&script))
        {
            log::warn!("the compositor's plugins: {e}");
        }
        on_done();
    });
}

type LensSettings = Vec<(&'static str, Json)>;

/// How often, and how many times, a compositor that is too busy to answer is asked again.
const BUSY_RETRIES: (Duration, usize) = (Duration::from_millis(300), 10);

/// Tells the compositor how the lens should look. This is done on a thread of its own, because the compositor
/// may have to read its config again, and the bar mustn't wait for that.
#[derive(Default)]
pub struct Lens(OnceCell<Sender<(LensSettings, bool)>>);

impl Lens {
    /// Starts the thread. `on_changed` is called on it each time the lens has got other settings.
    pub fn start(&self, on_changed: impl Fn() + Send + 'static) {
        let (settings_sender, settings_receiver) = mpsc::channel();
        _ = self.0.set(settings_sender);
        std::thread::spawn(move || {
            let Some(compositor) = ostrobar_compositor::current() else { return };
            // Settings that were removed from the bar's config while it wasn't running aren't known here. They
            // hold until the compositor reads its own config again.
            let mut sent_settings = LensSettings::new();
            for (new_settings, is_forgotten) in settings_receiver {
                if is_forgotten {
                    sent_settings.clear();
                }
                match apply_settings(compositor.as_ref(), &mut sent_settings, new_settings) {
                    Ok(true) => on_changed(),
                    Ok(false) => {}
                    Err(e) => log::warn!("the lens can't be changed: {e}"),
                }
            }
        });
    }

    /// Sets how the lens should look. `is_forgotten` means that the compositor has forgotten what it was told.
    pub fn send_from_config(&self, loaded_settings: &LoadedSettings, is_forgotten: bool) {
        let color = |name: &str| loaded_settings.theme.colors_as_hex().get(name).cloned();
        let new_settings = read_settings(loaded_settings.config.user_settings().get("lens"), color);
        self.0.get().map(|sender| sender.send((new_settings, is_forgotten)));
    }
}

/// Returns whether anything was changed. Without a lens there is nothing to change.
fn apply_settings(
    compositor: &dyn Compositor,
    sent_settings: &mut LensSettings,
    new_settings: LensSettings,
) -> io::Result<bool> {
    if *sent_settings == new_settings || retry_while_busy(|| compositor.lens())?.is_none() {
        return Ok(false);
    }
    // What the compositor's own config says about a setting is only known to the compositor. If one is no
    // longer in the bar's config, the compositor therefore has to read its own again. The bar is then told so,
    // and sends the rest.
    let is_one_removed =
        sent_settings.iter().any(|(name, _)| !new_settings.iter().any(|(new_name, _)| new_name == name));
    if is_one_removed {
        // Reading it can take longer than the compositor has to answer, and it is done anyway.
        compositor.reload().or_else(|e| if is_busy(&e) { Ok(()) } else { Err(e) })?;
    } else {
        retry_while_busy(|| compositor.configure_lens(&new_settings))?;
    }
    *sent_settings = new_settings;
    Ok(true)
}

fn is_busy(e: &io::Error) -> bool {
    matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut)
}

fn retry_while_busy<T>(request: impl Fn() -> io::Result<T>) -> io::Result<T> {
    for _ in 1..BUSY_RETRIES.1 {
        match request() {
            Err(e) if is_busy(&e) => std::thread::sleep(BUSY_RETRIES.0),
            answer => return answer,
        }
    }
    request()
}

/// Returns the lens's settings from the bar's config, with the names and values that the plugin uses. `color`
/// returns one of the theme's colours, as #rrggbb. The numbers are kept within the plugin's limits.
fn read_settings(config: Option<&Json>, color: impl Fn(&str) -> Option<String>) -> LensSettings {
    let setting = |key: &str| config.and_then(|config| config.get(key));
    let whole_number = |key: &str, min: f64, max: f64| {
        setting(key).and_then(Json::as_f64).map(|n| json!(n.clamp(min, max).round() as i64))
    };
    let border_color = setting("color").and_then(Json::as_str).filter(|name| !name.is_empty());
    let border_color = border_color.map(|name| color(name).unwrap_or_else(|| name.to_owned()));
    let border_color = border_color.filter(|hex| Rgb::parse(hex).is_some());
    let plugin_settings = [
        ("zoom", setting("zoom").and_then(Json::as_f64).map(|zoom| json!(zoom.clamp(1.25, 10.0)))),
        ("size", whole_number("size", 50.0, 2000.0)),
        ("border_size", whole_number("borderWidth", 0.0, 50.0)),
        ("border_color", border_color.map(|hex| json!(format!("rgba({}ff)", hex.trim_start_matches('#'))))),
        ("in_captures", setting("inCaptures").and_then(Json::as_bool).map(|is_on| json!(is_on))),
    ];
    plugin_settings.into_iter().filter_map(|(name, value)| Some((name, value?))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_the_config_says_is_passed_on() {
        let color = |name: &str| (name == "accent").then(|| "#83c092".to_owned());
        let settings_of = |config: Json| read_settings(Some(&config), color);
        assert!(read_settings(None, color).is_empty() && settings_of(json!({})).is_empty());
        let config =
            json!({ "zoom": 2.5, "size": 400.0, "borderWidth": 4, "color": "accent", "inCaptures": false });
        let expected = [
            ("zoom", json!(2.5)),
            ("size", json!(400)),
            ("border_size", json!(4)),
            ("border_color", json!("rgba(83c092ff)")),
            ("in_captures", json!(false)),
        ];
        assert_eq!(settings_of(config), expected);
        assert_eq!(settings_of(json!({ "color": "#ffb000" })), [("border_color", json!("rgba(ffb000ff)"))]);
        assert_eq!(settings_of(json!({ "size": 5000 })), [("size", json!(2000))]);
        assert!(
            settings_of(json!({ "color": "\" })" })).is_empty(),
            "only a colour gets into Hyprland's Lua"
        );
    }
}
