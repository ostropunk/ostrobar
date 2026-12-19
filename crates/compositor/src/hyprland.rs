//! Hyprland: its sockets. One answers questions and takes commands (`.socket.sock`), the other tells each change
//! (`.socket2.sock`). Commands are Lua (0.56 and on). A special workspace has no id (0.57): workspaces are known by
//! name.

use crate::{Bind, Change, Command, Compositor, Keyboard, Screen, Shortcut, State, Window, Workspace, binds};
use serde_json::Value as Json;
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    process,
    time::Duration,
};

/// It answers in well under a millisecond; a stuck one shan't hold anyone up.
const PATIENCE: Duration = Duration::from_millis(100);
/// More of an answer isn't read.
const MOST: u64 = 4 << 20;
const SPECIAL: &str = "special:";
/// In a window's "fullscreen": 1 is maximised, 2 fullscreen, 3 both.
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
        // (a rule isn't something that's done, but a part of its config)
        let how = if matches!(command, Command::Captured(..)) { "eval" } else { "dispatch" };
        let answer = self.ask(&format!("{how} {}", lua(command)))?;
        if answer.trim() == "ok" { Ok(()) } else { Err(io::Error::other(answer.trim().to_owned())) }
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

    /// The capture plugin, if the user has it: built again for a new Hyprland, and loaded.
    fn ready_captures(&self, script: &Path) -> io::Result<()> {
        let done = process::Command::new("sh").arg(script).arg("ensure").output()?;
        if done.status.success() {
            return Ok(());
        }
        Err(io::Error::other(String::from_utf8_lossy(&done.stderr).trim().to_owned()))
    }

    fn reload(&self) -> io::Result<()> {
        let answer = self.ask("reload")?;
        if answer.trim() == "ok" { Ok(()) } else { Err(io::Error::other(answer.trim().to_owned())) }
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

/// The user's config, or nothing.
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

/// A window's address as the events have it: without "0x".
fn address(said: &str) -> String {
    said.trim().trim_start_matches("0x").into()
}

/// `name>>data`, one a line.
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
        _ => return None,
    })
}

/// A command as Hyprland's Lua has it; texts quoted as JSON, which Lua reads alike.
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
        // (by its name: the same rule again is changed, not another)
        Command::Captured(layer, shown) => {
            let (name, layer) = (quoted(&format!("captured-{layer}")), quoted(&format!("^{layer}$")));
            format!(
                "hl.layer_rule({{ name = {name}, match = {{ namespace = {layer} }}, no_screen_share = {} }})",
                !shown
            )
        }
    }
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
}
