//! The magnifying glass that follows the cursor. It is a plugin for the compositor that also works without the
//! bar. The bar loads it, turns it on and off, and passes on what `"lens"` in config.json says. What isn't
//! there stays as it is in the compositor's own config, which is why the defaults aren't passed on.

use ostrobar_compositor::Compositor;
use ostrobar_core::{setup::Setup, theme::Rgb};
use serde_json::{Value as Json, json};
use std::{
    cell::OnceCell,
    io,
    path::PathBuf,
    sync::mpsc::{self, Sender},
    time::Duration,
};

/// Loads the bar's plugins for the compositor, in a thread because it can take a minute.
pub fn ready_plugins(script: PathBuf) {
    std::thread::spawn(move || {
        if let Some(Err(e)) = ostrobar_compositor::current().map(|one| one.ready_plugins(&script)) {
            log::warn!("the compositor's plugins: {e}");
        }
    });
}

type Settings = Vec<(&'static str, Json)>;

/// How often, and how many times, a compositor that is too busy to answer is asked again.
const AGAIN: (Duration, usize) = (Duration::from_millis(300), 10);

/// Tells the compositor how the lens should look. This is done on a thread of its own, because the compositor
/// may have to read its config again, and the bar mustn't wait for that.
#[derive(Default)]
pub struct Lens(OnceCell<Sender<(Settings, bool)>>);

impl Lens {
    /// Starts the thread. `changed` is called on it each time the lens has got other settings.
    pub fn start(&self, changed: impl Fn() + Send + 'static) {
        let (wanted, all) = mpsc::channel();
        _ = self.0.set(wanted);
        std::thread::spawn(move || {
            let Some(compositor) = ostrobar_compositor::current() else { return };
            // Settings that were removed from the bar's config while it wasn't running aren't known here. They
            // hold until the compositor reads its own config again.
            let mut told = Settings::new();
            for (now, anew) in all {
                if anew {
                    told.clear();
                }
                match tell(compositor.as_ref(), &mut told, now) {
                    Ok(true) => changed(),
                    Ok(false) => {}
                    Err(e) => log::warn!("the lens can't be changed: {e}"),
                }
            }
        });
    }

    /// Sets how the lens should look. `anew` means that the compositor has forgotten what it was told.
    pub fn set(&self, setup: &Setup, anew: bool) {
        let color = |name: &str| setup.theme.hexes().get(name).cloned();
        let now = settings(setup.config.own().get("lens"), color);
        self.0.get().map(|thread| thread.send((now, anew)));
    }
}

/// Returns whether anything was changed. Without a lens there is nothing to change.
fn tell(compositor: &dyn Compositor, told: &mut Settings, now: Settings) -> io::Result<bool> {
    if *told == now || patiently(|| compositor.lens())?.is_none() {
        return Ok(false);
    }
    // What the compositor's own config says about a setting is only known to the compositor. If one is no
    // longer in the bar's config, the compositor therefore has to read its own again. The bar is then told so,
    // and sends the rest.
    let is_gone = told.iter().any(|(name, _)| !now.iter().any(|(its, _)| its == name));
    if is_gone {
        // Reading it can take longer than the compositor has to answer, and it is done anyway.
        compositor.reload().or_else(|e| if is_busy(&e) { Ok(()) } else { Err(e) })?;
    } else {
        patiently(|| compositor.set_lens(&now))?;
    }
    *told = now;
    Ok(true)
}

fn is_busy(e: &io::Error) -> bool {
    matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut)
}

fn patiently<T>(ask: impl Fn() -> io::Result<T>) -> io::Result<T> {
    for _ in 1..AGAIN.1 {
        match ask() {
            Err(e) if is_busy(&e) => std::thread::sleep(AGAIN.0),
            said => return said,
        }
    }
    ask()
}

/// Returns the lens's settings from the bar's config, with the names and values that the plugin uses. `color`
/// returns one of the theme's colours, as #rrggbb. The numbers are kept within the plugin's limits.
fn settings(config: Option<&Json>, color: impl Fn(&str) -> Option<String>) -> Settings {
    let its = |key: &str| config.and_then(|config| config.get(key));
    let whole = |key: &str, least: f64, most: f64| {
        its(key).and_then(Json::as_f64).map(|n| json!(n.clamp(least, most).round() as i64))
    };
    let border = its("color").and_then(Json::as_str).filter(|name| !name.is_empty());
    let border = border.map(|name| color(name).unwrap_or_else(|| name.to_owned()));
    let border = border.filter(|hex| Rgb::parse(hex).is_some());
    let all = [
        ("zoom", its("zoom").and_then(Json::as_f64).map(|zoom| json!(zoom.clamp(1.25, 10.0)))),
        ("size", whole("size", 50.0, 2000.0)),
        ("border_size", whole("border", 0.0, 50.0)),
        ("border_color", border.map(|hex| json!(format!("rgba({}ff)", hex.trim_start_matches('#'))))),
        ("in_captures", its("inCaptures").and_then(Json::as_bool).map(|on| json!(on))),
    ];
    all.into_iter().filter_map(|(name, value)| Some((name, value?))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_the_config_says_is_passed_on() {
        let color = |name: &str| (name == "accent").then(|| "#83c092".to_owned());
        let of = |config: Json| settings(Some(&config), color);
        assert!(settings(None, color).is_empty() && of(json!({})).is_empty());
        let all = json!({ "zoom": 2.5, "size": 400.0, "border": 4, "color": "accent", "inCaptures": false });
        let wanted = [
            ("zoom", json!(2.5)),
            ("size", json!(400)),
            ("border_size", json!(4)),
            ("border_color", json!("rgba(83c092ff)")),
            ("in_captures", json!(false)),
        ];
        assert_eq!(of(all), wanted);
        assert_eq!(of(json!({ "color": "#ffb000" })), [("border_color", json!("rgba(ffb000ff)"))]);
        assert_eq!(of(json!({ "size": 5000 })), [("size", json!(2000))]);
        assert!(of(json!({ "color": "\" })" })).is_empty(), "only a colour gets into Hyprland's Lua");
    }
}
