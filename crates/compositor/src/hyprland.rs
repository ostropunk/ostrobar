//! Hyprland and its two sockets. One of them answers questions and takes commands (`.socket.sock`). The other
//! tells about every change (`.socket2.sock`). Commands are written in Lua, which needs Hyprland 0.56 or
//! later. Special workspaces have no id since 0.57, so workspaces are identified by name.

use crate::{
    Area, Bind, Change, Command, Compositor, Keyboard, Lens, LensDoes, Screen, Shortcut, State, Window,
    Workspace, binds,
};
use serde_json::Value as Json;
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    process,
    time::Duration,
};

/// How long to wait for Hyprland. It normally answers in well under a millisecond, and the bar mustn't hang
/// if it is stuck.
const PATIENCE: Duration = Duration::from_millis(100);
/// The most bytes that are read of an answer.
const MOST: u64 = 4 << 20;
const SPECIAL: &str = "special:";
/// What the plugin for the lens calls itself in requests and events.
const LENS: &str = "cursorlens";
/// The bit for fullscreen in a window's "fullscreen" value. The values are 1 for maximised, 2 for fullscreen
/// and 3 for both.
const FULLSCREEN: i64 = 2;

pub struct Hyprland(PathBuf);

impl Hyprland {
    pub fn new() -> Option<Self> {
        let [runtime, instance] = ["XDG_RUNTIME_DIR", "HYPRLAND_INSTANCE_SIGNATURE"].map(std::env::var_os);
        let folder = PathBuf::from(runtime?).join("hypr").join(instance?);
        folder.join(".socket.sock").exists().then_some(Self(folder))
    }

    fn ask(&self, what: &str) -> io::Result<String> {
        let mut stream = UnixStream::connect(self.0.join(".socket.sock"))?;
        stream.set_read_timeout(Some(PATIENCE))?;
        stream.set_write_timeout(Some(PATIENCE))?;
        stream.write_all(what.as_bytes())?;
        let mut answer = String::new();
        stream.take(MOST).read_to_string(&mut answer)?;
        Ok(answer)
    }

    /// Asks for something to be done. Everything but "ok" is an error.
    fn tell(&self, what: &str) -> io::Result<()> {
        let answer = self.ask(what)?;
        match answer.trim() {
            "ok" => Ok(()),
            "unknown request" => Err(io::ErrorKind::Unsupported.into()),
            wrong => Err(io::Error::other(wrong.to_owned())),
        }
    }

    fn json(&self, what: &str) -> io::Result<Json> {
        Ok(serde_json::from_str(&self.ask(&format!("j/{what}"))?)?)
    }
}

impl Compositor for Hyprland {
    fn focused_screen(&self) -> Option<String> {
        let screens = self.json("monitors").ok()?;
        let focused = screens.as_array()?.iter().find(|m| m["focused"] == Json::Bool(true))?;
        Some(focused["name"].as_str()?.into())
    }

    fn state(&self) -> io::Result<State> {
        let (screens, workspaces, windows) =
            (self.json("monitors")?, self.json("workspaces")?, self.json("clients")?);
        let active = self.json("activewindow")?;
        Ok(read(&screens, &workspaces, &windows, &active, &self.ask("submap")?))
    }

    fn send(&self, command: Command) -> io::Result<()> {
        // A rule is a part of Hyprland's config and not an action, so it is sent in another way.
        let how = if matches!(command, Command::Captured(..)) { "eval" } else { "dispatch" };
        self.tell(&format!("{how} {}", lua(command)))
    }

    fn keyboards(&self) -> io::Result<Vec<Keyboard>> {
        Ok(keyboards(&self.json("devices")?))
    }

    fn key_options(&self) -> io::Result<Vec<String>> {
        let option = self.json("getoption input:kb_options")?;
        let all = option["str"].as_str().unwrap_or_default();
        Ok(all.split(',').map(str::trim).filter(|one| !one.is_empty()).map(Into::into).collect())
    }

    fn binds(&self) -> io::Result<Vec<Bind>> {
        Ok(binds::read(&self.json("binds")?, &config()))
    }

    fn shortcuts(&self, program: &Path, all: &[Shortcut]) -> String {
        binds::file(program, all)
    }

    fn needs_for(&self, file: &Path) -> Option<(PathBuf, String)> {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        binds::line(&config(), file, &home).map(|line| (config_path(), line))
    }

    /// The plugins are built again when Hyprland has been updated.
    fn ready_plugins(&self, script: &Path) -> io::Result<()> {
        let done = process::Command::new("sh").arg(script).arg("ensure").output()?;
        if done.status.success() {
            return Ok(());
        }
        Err(io::Error::other(String::from_utf8_lossy(&done.stderr).trim().to_owned()))
    }

    fn seen_windows(&self) -> io::Result<Vec<Area>> {
        Ok(seen_windows(&self.json("monitors")?, &self.json("clients")?))
    }

    fn lens(&self) -> io::Result<Option<Lens>> {
        // Without the plugin, Hyprland answers that it doesn't know the request.
        Ok(serde_json::from_str(&self.ask(LENS)?).ok())
    }

    fn tell_lens(&self, what: LensDoes) -> io::Result<()> {
        self.tell(&format!("{LENS} {}", what.name()))
    }

    fn set_lens(&self, settings: &[(&str, Json)]) -> io::Result<()> {
        self.tell(&format!("eval {}", lens(settings)))
    }

    fn reload(&self) -> io::Result<()> {
        self.tell("reload")
    }

    fn changes(&self) -> io::Result<Box<dyn Iterator<Item = Change> + Send>> {
        let stream = UnixStream::connect(self.0.join(".socket2.sock"))?;
        let lines = BufReader::new(stream).lines().map_while(Result::ok);
        Ok(Box::new(lines.filter_map(|line| change(&line))))
    }
}

fn config_path() -> PathBuf {
    let folder = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|folder| folder.is_absolute());
    let home = || PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config");
    folder.unwrap_or_else(home).join("hypr/hyprland.lua")
}

/// Returns the text of the user's Hyprland config, or an empty text if it can't be read.
fn config() -> String {
    std::fs::read(config_path()).map(|text| String::from_utf8_lossy(&text).into_owned()).unwrap_or_default()
}

fn read(screens: &Json, workspaces: &Json, windows: &Json, active: &Json, submap: &str) -> State {
    let all = |list: &Json| list.as_array().cloned().unwrap_or_default();
    let text = |value: &Json| value.as_str().unwrap_or_default().to_owned();
    let screens = all(screens).into_iter().map(|one| Screen {
        name: text(&one["name"]),
        focused: one["focused"] == Json::Bool(true),
        shown: text(&one["activeWorkspace"]["name"]),
        special: Some(text(&one["specialWorkspace"]["name"])).filter(|name| !name.is_empty()),
    });
    let workspaces = all(workspaces).into_iter().map(|one| {
        let id = text(&one["name"]);
        let special = id.starts_with(SPECIAL);
        Workspace {
            name: id.strip_prefix(SPECIAL).unwrap_or(&id).into(),
            screen: text(&one["monitor"]),
            number: one["id"].as_i64().filter(|n| *n > 0),
            special,
            id,
        }
    });
    let windows =
        all(windows).into_iter().filter(|one| one["mapped"] != Json::Bool(false)).map(|one| Window {
            id: address(&text(&one["address"])),
            title: text(&one["title"]),
            app: text(&one["class"]),
            workspace: text(&one["workspace"]["name"]),
            identifier: text(&one["stableId"]),
            fullscreen: one["fullscreen"].as_i64().is_some_and(|how| how & FULLSCREEN != 0),
            urgent: false,
            process: one["pid"].as_u64().and_then(|pid| pid.try_into().ok()).unwrap_or_default(),
        });
    let active = Some(address(&text(&active["address"]))).filter(|id| !id.is_empty());
    let mode = Some(submap.trim()).filter(|mode| *mode != "default").unwrap_or_default().into();
    State {
        screens: screens.collect(),
        workspaces: workspaces.collect(),
        windows: windows.collect(),
        active,
        mode,
    }
}

/// Returns the areas of the windows on the workspaces that are shown, without what is outside all screens.
fn seen_windows(screens: &Json, windows: &Json) -> Vec<Area> {
    let screens = screens.as_array().map(Vec::as_slice).unwrap_or_default();
    let shown: Vec<_> = screens
        .iter()
        .flat_map(|screen| {
            ["activeWorkspace", "specialWorkspace"].map(|which| screen[which]["name"].as_str())
        })
        .collect();
    // A window can lie across two screens, so it is only cut at the edge of them all.
    let Some(whole) = screens.iter().map(screen_area).reduce(Area::around) else { return Vec::new() };
    let is_seen = |window: &&Json| {
        let on = window["workspace"]["name"].as_str().filter(|name| !name.is_empty());
        let is_there = on.is_some() && shown.contains(&on) && window["mapped"] != Json::Bool(false);
        // The windows behind the first one in a group are hidden.
        is_there && window["hidden"] != Json::Bool(true)
    };
    let area = |window: &Json| {
        let of = |key: &str, which: usize| window[key][which].as_i64();
        let area = Area { x: of("at", 0)?, y: of("at", 1)?, width: of("size", 0)?, height: of("size", 1)? };
        area.within(whole)
    };
    windows.as_array().into_iter().flatten().filter(is_seen).filter_map(area).collect()
}

/// Returns the part of the desktop that a screen shows. Hyprland gives the size of the panel, before it is
/// turned and scaled.
fn screen_area(screen: &Json) -> Area {
    let number = |key: &str| screen[key].as_f64().unwrap_or_default();
    let scale = if number("scale") > 0.0 { number("scale") } else { 1.0 };
    let [width, height] = ["width", "height"].map(|key| (number(key) / scale).round() as i64);
    let is_turned = screen["transform"].as_i64().is_some_and(|turned| turned % 2 != 0);
    let (width, height) = if is_turned { (height, width) } else { (width, height) };
    Area { x: number("x") as i64, y: number("y") as i64, width, height }
}

fn keyboards(devices: &Json) -> Vec<Keyboard> {
    let all = devices["keyboards"].as_array().cloned().unwrap_or_default();
    let on = |one: &Json, key: &str| one[key] == Json::Bool(true);
    all.iter()
        .filter(|one| one.get("capsLock").is_some())
        .map(|one| Keyboard {
            name: one["name"].as_str().unwrap_or_default().into(),
            caps: on(one, "capsLock"),
            num: on(one, "numLock"),
            main: on(one, "main"),
        })
        .collect()
}

/// Returns a window's address without "0x", in the same form as in the events.
fn address(said: &str) -> String {
    said.trim().trim_start_matches("0x").into()
}

/// Reads an event, which is a line in the form `name>>data`.
fn change(line: &str) -> Option<Change> {
    let (name, data) = line.split_once(">>")?;
    Some(match name {
        "windowtitlev2" => {
            let (window, title) = data.split_once(',')?;
            Change::Title { window: address(window), title: title.into() }
        }
        "activewindowv2" => Change::Active(Some(address(data)).filter(|id| !id.is_empty() && id != ",")),
        "openwindow" => Change::Opened(address(data.split(',').next()?)),
        "submap" => Change::Mode(data.into()),
        "urgent" => Change::Urgent(address(data)),
        "fullscreen" => Change::Some,
        "workspacev2" | "focusedmonv2" | "createworkspacev2" | "destroyworkspacev2" | "moveworkspacev2"
        | "renameworkspace" | "activespecialv2" | "closewindow" | "movewindowv2" | "monitoraddedv2"
        | "monitorremovedv2" => Change::Some,
        "configreloaded" => Change::Reloaded,
        LENS => Change::Lens,
        _ => return None,
    })
}

/// Returns a command in Hyprland's Lua. Texts are quoted as in JSON, because Lua reads them in the same way.
fn lua(command: Command) -> String {
    let quoted = |text: &str| Json::from(text).to_string();
    match command {
        Command::ShowWorkspace(one) if one.special => {
            format!("hl.dsp.workspace.toggle_special({})", quoted(&one.name))
        }
        Command::ShowWorkspace(one) => {
            let named = one.number.map_or_else(|| format!("name:{}", one.id), |n| n.to_string());
            format!("hl.dsp.focus({{ workspace = {} }})", quoted(&named))
        }
        Command::FocusWindow(id) => {
            format!("hl.dsp.focus({{ window = {} }})", quoted(&format!("address:0x{id}")))
        }
        Command::StartOnSpecial(name, program) => {
            let on = quoted(&format!("{SPECIAL}{name}"));
            format!("hl.dsp.exec_cmd({}, {{ workspace = {on} }})", quoted(program))
        }
        Command::Press(id, held, key) => {
            let (held, key, window) = (quoted(held), quoted(key), quoted(&format!("address:0x{id}")));
            format!("hl.dsp.send_shortcut({{ mods = {held}, key = {key}, window = {window} }})")
        }
        // The rule has a name, so sending it again changes the existing rule and doesn't add another.
        Command::Captured(layer, shown) => {
            let (name, layer) = (quoted(&format!("captured-{layer}")), quoted(&format!("^{layer}$")));
            format!(
                "hl.layer_rule({{ name = {name}, match = {{ namespace = {layer} }}, no_screen_share = {} }})",
                !shown
            )
        }
    }
}

/// Returns the lens's settings in Hyprland's Lua. A JSON value is written in the same way in Lua.
fn lens(settings: &[(&str, Json)]) -> String {
    let all: Vec<_> = settings.iter().map(|(name, value)| format!("{name} = {value}")).collect();
    format!("hl.config({{ plugin = {{ cursor_lens = {{ {} }} }} }})", all.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn as_it_says_it() {
        let screens = json!([{ "name": "DP-2", "focused": true, "activeWorkspace": { "name": "1" },
            "specialWorkspace": { "name": "special:music" } }]);
        let workspaces = json!([{ "id": 1, "name": "1", "monitor": "DP-2" }, { "name": "special:music", "monitor": "DP-2" },
            { "id": -1337, "name": "steam", "monitor": "DP-2" }]);
        let windows = json!([{ "address": "0xabc", "title": "~", "class": "kitty", "stableId": "1800000d", "workspace": { "name": "1" } },
            { "address": "0xdef", "mapped": false, "workspace": { "name": "1" } }]);
        let state = read(&screens, &workspaces, &windows, &json!({ "address": "0xabc" }), "default\n");
        assert_eq!(state.screens[0].special.as_deref(), Some("special:music"));
        let named: Vec<_> = state.workspaces.iter().map(|w| (w.name.as_str(), w.number, w.special)).collect();
        assert_eq!(named, [("1", Some(1), false), ("music", None, true), ("steam", None, false)]);
        assert_eq!(state.windows[0].identifier, "1800000d");
        assert_eq!(state.windows.len(), 1, "one that isn't mapped isn't there");
        assert_eq!(state.active_window().map(|w| w.app.as_str()), Some("kitty"));
        assert_eq!(state.mode, "");
        assert!(read(&json!([]), &json!([]), &json!([]), &json!({}), "").active.is_none());
    }

    #[test]
    fn keyboards_with_their_locks() {
        let devices = json!({ "keyboards": [{ "name": "a-kbd", "capsLock": true, "numLock": false, "main": true },
            { "name": "power-button" }] });
        let all = keyboards(&devices);
        assert_eq!(all, [Keyboard { name: "a-kbd".into(), caps: true, num: false, main: true }]);
    }

    #[test]
    fn what_it_tells() {
        let title = change("windowtitlev2>>abc,a, b");
        assert_eq!(title, Some(Change::Title { window: "abc".into(), title: "a, b".into() }));
        assert_eq!(change("activewindowv2>>"), Some(Change::Active(None)));
        assert_eq!(change("cursorlens>>on"), Some(Change::Lens));
        let looks = lens(&[("zoom", json!(2.5)), ("border_color", json!("rgba(83c092ff)"))]);
        let said =
            r#"hl.config({ plugin = { cursor_lens = { zoom = 2.5, border_color = "rgba(83c092ff)" } } })"#;
        assert_eq!(looks, said);
        assert_eq!(change("submap>>resize"), Some(Change::Mode("resize".into())));
        assert_eq!(change("workspacev2>>2,2"), Some(Change::Some));
        assert_eq!(change("openwindow>>abc,3,kitty,a, b"), Some(Change::Opened("abc".into())));
        assert_eq!(change("bell>>x"), None);
    }

    #[test]
    fn commands() {
        let one = |id: &str, number, special| Workspace {
            id: id.into(),
            name: id.trim_start_matches(SPECIAL).into(),
            number,
            special,
            ..Workspace::default()
        };
        assert_eq!(
            lua(Command::ShowWorkspace(&one("3", Some(3), false))),
            r#"hl.dsp.focus({ workspace = "3" })"#
        );
        assert_eq!(
            lua(Command::ShowWorkspace(&one("steam", None, false))),
            r#"hl.dsp.focus({ workspace = "name:steam" })"#
        );
        let music = lua(Command::ShowWorkspace(&one("special:music", None, true)));
        assert_eq!(music, r#"hl.dsp.workspace.toggle_special("music")"#);
        let start = lua(Command::StartOnSpecial("music", r#"kitty --title "My music""#));
        assert_eq!(
            start,
            r#"hl.dsp.exec_cmd("kitty --title \"My music\"", { workspace = "special:music" })"#
        );
        assert_eq!(lua(Command::FocusWindow("abc")), r#"hl.dsp.focus({ window = "address:0xabc" })"#);
    }

    #[test]
    fn urgent_until_looked_at() {
        let windows = json!([{ "address": "0xa", "workspace": { "name": "2" } }]);
        let screens = json!([{ "name": "DP-1", "focused": true, "activeWorkspace": { "name": "1" } }]);
        let mut state = read(&screens, &json!([]), &windows, &json!({}), "");
        assert!(state.take(Change::Urgent("a".into())));
        state.read_again(read(&screens, &json!([]), &windows, &json!({}), ""));
        assert!(state.windows[0].urgent, "kept when read again");
        let there = json!([{ "name": "DP-1", "focused": true, "activeWorkspace": { "name": "2" } }]);
        state.read_again(read(&there, &json!([]), &windows, &json!({}), ""));
        assert!(!state.windows[0].urgent, "its workspace is shown");
    }

    #[test]
    fn a_title_is_taken_as_it_comes() {
        let mut state =
            read(&json!([]), &json!([]), &json!([{ "address": "0xabc", "title": "a" }]), &json!({}), "");
        assert!(state.take(Change::Title { window: "abc".into(), title: "b".into() }));
        assert_eq!(state.windows[0].title, "b");
        assert!(
            !state.take(Change::Title { window: "zzz".into(), title: "b".into() }),
            "one it doesn't know: read again"
        );
    }

    #[test]
    fn windows_are_cut_at_the_edge_of_all_screens() {
        let screens = json!([
            { "x": 0, "y": 0, "width": 3840, "height": 2160, "scale": 1.5, "transform": 0,
              "activeWorkspace": { "name": "1" }, "specialWorkspace": { "name": "" } },
            { "x": -1080, "y": 0, "width": 1920, "height": 1080, "scale": 1.0, "transform": 1,
              "activeWorkspace": { "name": "2" }, "specialWorkspace": { "name": "special:music" } },
        ]);
        let window = |on: &str, at: [i64; 2], size: [i64; 2], hidden: bool| json!({ "workspace": { "name": on }, "at": at, "size": size, "mapped": true, "hidden": hidden });
        let windows = json!([
            window("1", [2500, 10], [200, 100], false),
            window("2", [-1080, 1800], [1080, 300], false),
            window("special:music", [-100, 0], [500, 500], false),
            window("1", [0, 0], [100, 100], true),
            window("3", [0, 0], [100, 100], false),
        ]);
        let area = |x, y, width, height| Area { x, y, width, height };
        let seen = [area(2500, 10, 60, 100), area(-1080, 1800, 1080, 120), area(-100, 0, 500, 500)];
        assert_eq!(seen_windows(&screens, &windows), seen);
    }
}
