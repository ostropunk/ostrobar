//! What the bar asks of the compositor, one adapter for each. With none that's known it does without.

use serde_json::Value as Json;
use std::{
    io::{Read, Write},
    os::unix::net::UnixStream,
    path::PathBuf,
    time::Duration,
};

pub trait Compositor {
    /// The screen the user is on, by its name.
    fn focused_screen(&self) -> Option<String>;
}

pub fn current() -> Box<dyn Compositor> {
    match Hyprland::new() {
        Some(hyprland) => Box::new(hyprland),
        None => Box::new(Unknown),
    }
}

struct Unknown;

impl Compositor for Unknown {
    fn focused_screen(&self) -> Option<String> {
        None
    }
}

struct Hyprland(PathBuf);

/// It answers in well under a millisecond; a stuck one shan't hold the bar up.
const PATIENCE: Duration = Duration::from_millis(100);

impl Hyprland {
    fn new() -> Option<Self> {
        let [runtime, instance] = ["XDG_RUNTIME_DIR", "HYPRLAND_INSTANCE_SIGNATURE"].map(std::env::var_os);
        let socket = PathBuf::from(runtime?).join("hypr").join(instance?).join(".socket.sock");
        socket.exists().then_some(Self(socket))
    }

    fn ask(&self, what: &str) -> std::io::Result<Json> {
        let mut stream = UnixStream::connect(&self.0)?;
        stream.set_read_timeout(Some(PATIENCE))?;
        stream.set_write_timeout(Some(PATIENCE))?;
        stream.write_all(what.as_bytes())?;
        let mut answer = String::new();
        stream.take(1 << 20).read_to_string(&mut answer)?;
        Ok(serde_json::from_str(&answer)?)
    }
}

impl Compositor for Hyprland {
    fn focused_screen(&self) -> Option<String> {
        let screens =
            self.ask("j/monitors").map_err(|e| log::warn!("Hyprland doesn't say its screens: {e}")).ok()?;
        let focused = screens.as_array()?.iter().find(|m| m.get("focused") == Some(&Json::Bool(true)))?;
        Some(focused.get("name")?.as_str()?.into())
    }
}
