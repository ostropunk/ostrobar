//! Hyprland and its two sockets. One of them answers questions and takes commands (`.socket.sock`). The other
//! tells about every change (`.socket2.sock`). Commands are written in Lua, which needs Hyprland 0.56 or
//! later. Special workspaces have no id since 0.57, so workspaces are identified by name.

use crate::{
    Area, Bind, Change, Command, Compositor, HidingWay, Keyboard, Lens, LensAction, PRIVATE_LAYER_PREFIX,
    SHARED_SCREEN, Screen, Shortcut, State, Window, Workspace, binds, escape_regex,
};
use serde_json::Value as Json;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{self, BufRead, BufReader, Read, Write},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    process,
    time::Duration,
};

/// How long to wait for Hyprland. It normally answers in well under a millisecond, and the bar mustn't hang
/// if it is stuck.
const ANSWER_TIME_LIMIT: Duration = Duration::from_millis(100);
/// The most bytes that are read of an answer.
const MAX_ANSWER_BYTES: u64 = 4 << 20;
const SPECIAL_PREFIX: &str = "special:";
/// What the plugin for the lens calls itself in requests and events.
const LENS_PLUGIN: &str = "cursorlens";
/// What the plugin for captures calls itself in events.
const CAPTURE_PLUGIN: &str = "ostrobarcapture";
/// The namespace of the layer with the wallpaper, which hyprpaper shows.
const WALLPAPER_LAYER: &str = "hyprpaper";
/// The namespace of the layer that wayscriber draws on. What the user draws on the screen is meant for others to see.
const DRAWING_LAYER: &str = "wayscriber";
/// What a rule needs for the plugin to leave a window out of captures. Otherwise the window is a black box.
const LEFT_OUT_TAG: &str = ", tag = \"+left-out-of-captures\"";
/// The bit for fullscreen in a window's "fullscreen" value. The values are 1 for maximised, 2 for fullscreen
/// and 3 for both.
const FULLSCREEN_BIT: i64 = 2;

pub struct Hyprland(PathBuf);

impl Hyprland {
    pub fn new() -> Option<Self> {
        let [runtime, instance] = ["XDG_RUNTIME_DIR", "HYPRLAND_INSTANCE_SIGNATURE"].map(std::env::var_os);
        let folder = PathBuf::from(runtime?).join("hypr").join(instance?);
        folder.join(".socket.sock").exists().then_some(Self(folder))
    }

    fn request(&self, request_text: &str) -> io::Result<String> {
        let mut stream = UnixStream::connect(self.0.join(".socket.sock"))?;
        stream.set_read_timeout(Some(ANSWER_TIME_LIMIT))?;
        stream.set_write_timeout(Some(ANSWER_TIME_LIMIT))?;
        stream.write_all(request_text.as_bytes())?;
        let mut answer = String::new();
        stream.take(MAX_ANSWER_BYTES).read_to_string(&mut answer)?;
        Ok(answer)
    }

    /// Asks for something to be done. Everything but "ok" is an error.
    fn run_request(&self, request_text: &str) -> io::Result<()> {
        let answer = self.request(request_text)?;
        match answer.trim() {
            "ok" => Ok(()),
            "unknown request" => Err(io::ErrorKind::Unsupported.into()),
            problem => Err(io::Error::other(problem.to_owned())),
        }
    }

    fn request_json(&self, request_text: &str) -> io::Result<Json> {
        Ok(serde_json::from_str(&self.request(&format!("j/{request_text}"))?)?)
    }
}

impl Compositor for Hyprland {
    fn focused_screen(&self) -> Option<String> {
        let screens = self.request_json("monitors").ok()?;
        let focused = real_screens(&screens).find(|screen| screen["focused"] == Json::Bool(true))?;
        Some(focused["name"].as_str()?.into())
    }

    fn state(&self) -> io::Result<State> {
        let (screens, workspaces, windows) =
            (self.request_json("monitors")?, self.request_json("workspaces")?, self.request_json("clients")?);
        let active = self.request_json("activewindow")?;
        Ok(parse_state(&screens, &workspaces, &windows, &active, &self.request("submap")?))
    }

    fn send(&self, command: Command) -> io::Result<()> {
        if command.is_capture_rule() {
            return self.send_rules(&[command]);
        }
        self.run_request(&format!("dispatch {}", command_in_lua(command)))
    }

    fn send_rules(&self, rules: &[Command]) -> io::Result<()> {
        // A rule is a part of Hyprland's config and not an action, so it is sent in another way.
        let rules_in_lua: Vec<_> = rules.iter().map(|rule| command_in_lua(*rule)).collect();
        self.run_request(&format!("eval {}", rules_in_lua.join("; ")))
    }

    fn keyboards(&self) -> io::Result<Vec<Keyboard>> {
        Ok(parse_keyboards(&self.request_json("devices")?))
    }

    fn keyboard_options(&self) -> io::Result<Vec<String>> {
        let option = self.request_json("getoption input:kb_options")?;
        let option_names = option["str"].as_str().unwrap_or_default();
        Ok(option_names
            .split(',')
            .map(str::trim)
            .filter(|option_name| !option_name.is_empty())
            .map(Into::into)
            .collect())
    }

    fn binds(&self) -> io::Result<Vec<Bind>> {
        Ok(binds::read_binds(&self.request_json("binds")?, &config_text()))
    }

    fn shortcuts_file_text(&self, program: &Path, shortcuts: &[Shortcut], rules_file: &Path) -> String {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        let load_line = binds::load_line(rules_file, &home);
        binds::shortcuts_file_text(program, shortcuts, &load_line)
    }

    fn rules_file_text(&self, commands: &[Command]) -> String {
        rules_file_text(commands)
    }

    fn missing_config_line(&self, file: &Path) -> Option<(PathBuf, String)> {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        binds::missing_load_line(&config_text(), file, &home).map(|line| (config_path(), line))
    }

    /// The plugins are built again when Hyprland has been updated.
    fn load_plugins(&self, script: &Path) -> io::Result<()> {
        let output = process::Command::new("sh").arg(script).arg("ensure").output()?;
        if output.status.success() {
            return Ok(());
        }
        Err(io::Error::other(String::from_utf8_lossy(&output.stderr).trim().to_owned()))
    }

    fn has_capture_plugin(&self) -> io::Result<bool> {
        let answer = self.request("j/getoption plugin:ostrobar_capture:draw_always")?;
        Ok(is_option(&answer))
    }

    fn own_layer_areas(&self, layer: &str) -> io::Result<Vec<Area>> {
        Ok(layer_areas(&self.request_json("layers")?, layer, std::process::id()))
    }

    fn visible_window_areas(&self) -> io::Result<Vec<Area>> {
        Ok(visible_areas(&self.request_json("monitors")?, &self.request_json("clients")?))
    }

    fn lens(&self) -> io::Result<Option<Lens>> {
        // Without the plugin, Hyprland answers that it doesn't know the request.
        Ok(serde_json::from_str(&self.request(LENS_PLUGIN)?).ok())
    }

    fn control_lens(&self, action: LensAction) -> io::Result<()> {
        self.run_request(&format!("{LENS_PLUGIN} {}", action.plugin_word()))
    }

    fn configure_lens(&self, settings: &[(&str, Json)]) -> io::Result<()> {
        self.run_request(&format!("eval {}", lens_config_in_lua(settings)))
    }

    fn can_share_screen(&self) -> io::Result<bool> {
        let answer = self.request("j/getoption plugin:ostrobar_capture:shared_screen")?;
        Ok(is_option(&answer))
    }

    fn screen_modes(&self) -> io::Result<BTreeMap<String, String>> {
        Ok(parse_screen_modes(&self.request_json("monitors")?))
    }

    fn create_shared_screen(&self) -> io::Result<()> {
        self.run_request(&format!("output create headless {SHARED_SCREEN}"))
    }

    fn remove_shared_screen(&self) -> io::Result<()> {
        self.run_request(&format!("output remove {SHARED_SCREEN}"))
    }

    fn has_private_layer(&self) -> io::Result<bool> {
        Ok(contains_private_layer(&self.request_json("layers")?))
    }

    fn reload(&self) -> io::Result<()> {
        self.run_request("reload")
    }

    fn changes(&self) -> io::Result<Box<dyn Iterator<Item = Change> + Send>> {
        let stream = UnixStream::connect(self.0.join(".socket2.sock"))?;
        let lines = BufReader::new(stream).lines().map_while(Result::ok);
        Ok(Box::new(lines.filter_map(|line| parse_event(&line))))
    }
}

fn config_path() -> PathBuf {
    let folder = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|folder| folder.is_absolute());
    let default_folder = || PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config");
    folder.unwrap_or_else(default_folder).join("hypr/hyprland.lua")
}

/// Returns the text of the user's Hyprland config, or an empty text if it can't be read.
fn config_text() -> String {
    std::fs::read(config_path()).map(|text| String::from_utf8_lossy(&text).into_owned()).unwrap_or_default()
}

/// Whether this is an answer about an option that there is. Without the plugin, or with one that is too old, Hyprland answers in words.
fn is_option(answer: &str) -> bool {
    serde_json::from_str::<Json>(answer).is_ok_and(|option| option.is_object())
}

/// Returns the screens that the user can see: all but [`SHARED_SCREEN`].
fn real_screens(screens: &Json) -> impl Iterator<Item = &Json> {
    screens.as_array().into_iter().flatten().filter(|screen| screen["name"] != SHARED_SCREEN)
}

fn parse_screen_modes(screens: &Json) -> BTreeMap<String, String> {
    let name_and_mode = |screen: &Json| {
        let (width, height) = (screen["width"].as_i64()?, screen["height"].as_i64()?);
        let (width, height) = if is_turned(screen) { (height, width) } else { (width, height) };
        let refresh_rate = screen["refreshRate"].as_f64()?;
        Some((screen["name"].as_str()?.to_owned(), format!("{width}x{height}@{refresh_rate:.2}")))
    };
    screens.as_array().into_iter().flatten().filter_map(name_and_mode).collect()
}

fn parse_state(screens: &Json, workspaces: &Json, windows: &Json, active: &Json, submap: &str) -> State {
    let to_list = |list: &Json| list.as_array().cloned().unwrap_or_default();
    let to_text = |value: &Json| value.as_str().unwrap_or_default().to_owned();
    let screens = real_screens(screens).map(|entry| Screen {
        name: to_text(&entry["name"]),
        is_focused: entry["focused"] == Json::Bool(true),
        shown_workspace: to_text(&entry["activeWorkspace"]["name"]),
        special_workspace: Some(to_text(&entry["specialWorkspace"]["name"])).filter(|name| !name.is_empty()),
    });
    let workspaces = to_list(workspaces).into_iter().filter(|entry| entry["monitor"] != SHARED_SCREEN);
    let workspaces = workspaces.map(|entry| {
        let id = to_text(&entry["name"]);
        let special = id.starts_with(SPECIAL_PREFIX);
        Workspace {
            name: id.strip_prefix(SPECIAL_PREFIX).unwrap_or(&id).into(),
            screen: to_text(&entry["monitor"]),
            number: entry["id"].as_i64().filter(|id_number| *id_number > 0),
            is_special: special,
            id,
        }
    });
    let windows =
        to_list(windows).into_iter().filter(|entry| entry["mapped"] != Json::Bool(false)).map(|entry| {
            Window {
                id: address_without_prefix(&to_text(&entry["address"])),
                title: to_text(&entry["title"]),
                app_id: to_text(&entry["class"]),
                workspace_id: to_text(&entry["workspace"]["name"]),
                toplevel_identifier: to_text(&entry["stableId"]),
                is_fullscreen: entry["fullscreen"]
                    .as_i64()
                    .is_some_and(|fullscreen_bits| fullscreen_bits & FULLSCREEN_BIT != 0),
                is_urgent: false,
                process_id: entry["pid"]
                    .as_u64()
                    .and_then(|process_id| process_id.try_into().ok())
                    .unwrap_or_default(),
            }
        });
    let active = Some(address_without_prefix(&to_text(&active["address"]))).filter(|id| !id.is_empty());
    let mode = Some(submap.trim()).filter(|mode| *mode != "default").unwrap_or_default().into();
    State {
        screens: screens.collect(),
        workspaces: workspaces.collect(),
        windows: windows.collect(),
        active_window_id: active,
        key_mode: mode,
    }
}

/// Returns the areas of the windows on the workspaces that are shown, without what is outside all screens.
fn visible_areas(screens: &Json, windows: &Json) -> Vec<Area> {
    let screens: Vec<_> = real_screens(screens).collect();
    let shown_workspaces: Vec<_> = screens
        .iter()
        .flat_map(|screen| {
            ["activeWorkspace", "specialWorkspace"]
                .map(|workspace_key| screen[workspace_key]["name"].as_str())
        })
        .collect();
    // A window can lie across two screens, so it is only cut at the edge of them all.
    let Some(desktop_area) = screens.iter().map(|screen| screen_area(screen)).reduce(Area::union) else {
        return Vec::new();
    };
    let is_visible = |window: &&Json| {
        let workspace = window["workspace"]["name"].as_str().filter(|name| !name.is_empty());
        let is_shown = workspace.is_some()
            && shown_workspaces.contains(&workspace)
            && window["mapped"] != Json::Bool(false);
        // The windows behind the first one in a group are hidden.
        is_shown && window["hidden"] != Json::Bool(true)
    };
    let visible_area = |window: &Json| {
        let number = |key: &str, axis: usize| window[key][axis].as_i64();
        let window_area = Area {
            x: number("at", 0)?,
            y: number("at", 1)?,
            width: number("size", 0)?,
            height: number("size", 1)?,
        };
        window_area.intersection(desktop_area)
    };
    windows.as_array().into_iter().flatten().filter(is_visible).filter_map(visible_area).collect()
}

/// `layers` is what `hyprctl layers -j` answers: for each screen its levels, and for each level its layers.
fn each_layer(layers: &Json) -> impl Iterator<Item = &Json> {
    let screens = layers.as_object().into_iter().flat_map(|screens| screens.values());
    let levels = screens.filter_map(|screen| screen["levels"].as_object()).flat_map(|levels| levels.values());
    levels.filter_map(Json::as_array).flatten()
}

fn contains_private_layer(layers: &Json) -> bool {
    let mut names = each_layer(layers).filter_map(|layer| layer["namespace"].as_str());
    names.any(|name| name.starts_with(PRIVATE_LAYER_PREFIX))
}

/// Returns the areas of the layers with this namespace that belong to this program.
fn layer_areas(layers: &Json, namespace: &str, program_id: u32) -> Vec<Area> {
    let own_layers =
        each_layer(layers).filter(|layer| layer["namespace"] == namespace && layer["pid"] == program_id);
    let area_of = |layer: &Json| {
        let number = |key: &str| layer[key].as_i64();
        Some(Area { x: number("x")?, y: number("y")?, width: number("w")?, height: number("h")? })
    };
    own_layers.filter_map(area_of).collect()
}

/// Returns the part of the desktop that a screen shows. Hyprland gives the size of the panel, before it is
/// turned and scaled.
fn screen_area(screen: &Json) -> Area {
    let number = |key: &str| screen[key].as_f64().unwrap_or_default();
    let scale = if number("scale") > 0.0 { number("scale") } else { 1.0 };
    let [width, height] = ["width", "height"].map(|key| (number(key) / scale).round() as i64);
    let (width, height) = if is_turned(screen) { (height, width) } else { (width, height) };
    Area { x: number("x") as i64, y: number("y") as i64, width, height }
}

/// Whether the screen is turned by a quarter, so that its width is what the user sees as its height.
fn is_turned(screen: &Json) -> bool {
    screen["transform"].as_i64().is_some_and(|transform| transform % 2 != 0)
}

fn parse_keyboards(devices: &Json) -> Vec<Keyboard> {
    let entries = devices["keyboards"].as_array().cloned().unwrap_or_default();
    let is_on = |entry: &Json, key: &str| entry[key] == Json::Bool(true);
    entries
        .iter()
        .filter(|entry| entry.get("capsLock").is_some())
        .map(|entry| Keyboard {
            name: entry["name"].as_str().unwrap_or_default().into(),
            is_caps_on: is_on(entry, "capsLock"),
            is_num_on: is_on(entry, "numLock"),
            is_main: is_on(entry, "main"),
        })
        .collect()
}

/// Returns a window's address without "0x", in the same form as in the events.
fn address_without_prefix(event_address: &str) -> String {
    event_address.trim().trim_start_matches("0x").into()
}

/// Reads an event, which is a line in the form `name>>data`.
fn parse_event(line: &str) -> Option<Change> {
    let (event, data) = line.split_once(">>")?;
    Some(match event {
        "windowtitlev2" => {
            let (window, title) = data.split_once(',')?;
            Change::Title { window: address_without_prefix(window), title: title.into() }
        }
        "activewindowv2" => {
            Change::ActiveWindow(Some(address_without_prefix(data)).filter(|id| !id.is_empty() && id != ","))
        }
        "openwindow" => Change::WindowOpened(address_without_prefix(data.split(',').next()?)),
        "submap" => Change::Mode(data.into()),
        "urgent" => Change::UrgentWindow(address_without_prefix(data)),
        "fullscreen" => Change::Unknown,
        "focusedmonv2" if data.split(',').next() == Some(SHARED_SCREEN) => Change::SharedScreenFocused,
        "workspacev2" | "focusedmonv2" | "createworkspacev2" | "destroyworkspacev2" | "moveworkspacev2"
        | "renameworkspace" | "activespecialv2" | "closewindow" | "movewindowv2" | "monitoraddedv2"
        | "monitorremovedv2" => Change::Unknown,
        "configreloaded" => Change::Reloaded,
        LENS_PLUGIN => Change::Lens,
        CAPTURE_PLUGIN => Change::CapturePlugin,
        "openlayer" | "closelayer" => Change::Layers,
        _ => return None,
    })
}

fn rules_file_text(commands: &[Command]) -> String {
    let rules: String = commands.iter().map(|command| command_in_lua(*command) + "\n").collect();
    format!(
        "-- What captures hide, written by the bar from \"captures\" in config.json: change it there or in ⚙, not here.\n{rules}"
    )
}

/// Returns a command in Hyprland's Lua. Texts are quoted as in JSON, because Lua reads them in the same way.
fn command_in_lua(command: Command) -> String {
    let quoted = |text: &str| Json::from(text).to_string();
    match command {
        Command::ShowWorkspace(workspace) if workspace.is_special => {
            format!("hl.dsp.workspace.toggle_special({})", quoted(&workspace.name))
        }
        Command::ShowWorkspace(workspace) => {
            let target = workspace
                .number
                .map_or_else(|| format!("name:{}", workspace.id), |number| number.to_string());
            format!("hl.dsp.focus({{ workspace = {} }})", quoted(&target))
        }
        Command::FocusWindow(id) => {
            format!("hl.dsp.focus({{ window = {} }})", quoted(&format!("address:0x{id}")))
        }
        Command::StartOnSpecial { workspace, program } => {
            let workspace_text = quoted(&format!("{SPECIAL_PREFIX}{workspace}"));
            format!("hl.dsp.exec_cmd({}, {{ workspace = {workspace_text} }})", quoted(program))
        }
        Command::PressKey { window, modifiers, key } => {
            let (modifiers, key, window) =
                (quoted(modifiers), quoted(key), quoted(&format!("address:0x{window}")));
            format!("hl.dsp.send_shortcut({{ mods = {modifiers}, key = {key}, window = {window} }})")
        }
        // The rule has a name, so sending it again changes the existing rule and doesn't add another.
        Command::SetLayerCaptured(layer, is_captured) => {
            let (name, layer) = (quoted(&format!("captured-{layer}")), quoted(&format!("^{layer}$")));
            // Hyprland shows a hidden layer or window while it fades out, so it gets no animation.
            let is_hidden = !is_captured;
            format!(
                "hl.layer_rule({{ name = {name}, match = {{ namespace = {layer} }}, no_screen_share = {is_hidden}, no_anim = {is_hidden} }})"
            )
        }
        // Of the layers at a level, Hyprland draws the one with the highest order first.
        Command::PutLayerUnderOthers(layer) => {
            let (name, layer) = (quoted(&format!("under-{layer}")), quoted(&format!("^{layer}$")));
            format!(
                "hl.layer_rule({{ name = {name}, match = {{ namespace = {layer} }}, order = 1, no_anim = true }})"
            )
        }
        // One rule for all apps of each kind, so that a rule from a bar that ran before this one never stays.
        Command::HideApps { way, window_classes } => {
            let (name, tag) = match way {
                HidingWay::LeftOut => ("apps-left-out", LEFT_OUT_TAG),
                HidingWay::BlackBox => ("apps-black-box", ""),
            };
            hiding_window_rule(name, !window_classes.is_empty(), &class_pattern(window_classes), tag)
        }
        // The rules fit everything but what is shown, so it doesn't matter which rule comes last.
        Command::ShowOnlyApps(window_classes) => {
            let is_used = window_classes.is_some();
            // Without any names, the pattern would show the windows that have no class.
            let pattern = window_classes
                .filter(|classes| !classes.is_empty())
                .map_or_else(|| ".*".to_owned(), |classes| format!("negative:{}", class_pattern(classes)));
            let window_rule = hiding_window_rule("only-chosen-apps", is_used, &pattern, LEFT_OUT_TAG);
            format!(
                "{window_rule}; hl.layer_rule({{ name = \"only-chosen-layers\", enabled = {is_used}, match = {{ namespace = \"negative:^({WALLPAPER_LAYER}|{DRAWING_LAYER})$\" }}, no_screen_share = true, no_anim = true }})"
            )
        }
        Command::HideWhatHasNoRule(is_hidden) => {
            format!("hl.config({{ plugin = {{ ostrobar_capture = {{ draw_always = {is_hidden} }} }} }})")
        }
        // To the left of the others, it doesn't push away those that Hyprland places by itself.
        Command::PlaceSharedScreen { mode } => {
            let mode = quoted(mode);
            format!(
                "hl.monitor({{ output = \"{SHARED_SCREEN}\", mode = {mode}, position = \"-20000x0\", scale = 1 }}); hl.workspace_rule({{ workspace = \"name:{SHARED_SCREEN}\", monitor = \"{SHARED_SCREEN}\", default = true }})"
            )
        }
        Command::ShowOnSharedScreen(screen) => {
            let shared_screen = if screen.is_empty() { "" } else { SHARED_SCREEN };
            let screen = quoted(screen);
            format!(
                "hl.config({{ plugin = {{ ostrobar_capture = {{ shared_screen = \"{shared_screen}\", shared_screen_shows = {screen} }} }} }})"
            )
        }
        Command::FocusScreen(screen) => format!("hl.dsp.focus({{ monitor = {} }})", quoted(screen)),
    }
}

/// Returns a pattern that fits windows of these classes. Upper and lower case are the same.
fn class_pattern(window_classes: &BTreeSet<&str>) -> String {
    let patterns: Vec<_> = window_classes.iter().map(|class| escape_regex(class)).collect();
    format!("(?i)({})", patterns.join("|"))
}

/// Returns a rule, in Hyprland's Lua, that hides windows in captures. `tag` is [`LEFT_OUT_TAG`] or empty.
fn hiding_window_rule(name: &str, is_used: bool, pattern: &str, tag: &str) -> String {
    let pattern = Json::from(pattern).to_string();
    format!(
        "hl.window_rule({{ name = \"{name}\", enabled = {is_used}, match = {{ class = {pattern} }}, no_screen_share = true, no_anim = true{tag} }})"
    )
}

/// Returns the lens's settings in Hyprland's Lua. A JSON value is written in the same way in Lua.
fn lens_config_in_lua(settings: &[(&str, Json)]) -> String {
    let assignments: Vec<_> = settings.iter().map(|(name, value)| format!("{name} = {value}")).collect();
    format!("hl.config({{ plugin = {{ cursor_lens = {{ {} }} }} }})", assignments.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn hidden_apps_are_rules_that_can_be_changed() {
        let hide = |way, classes: &[&str]| {
            command_in_lua(Command::HideApps { way, window_classes: &classes.iter().copied().collect() })
        };
        assert_eq!(
            hide(HidingWay::LeftOut, &["org.example.App", "my_app"]),
            r#"hl.window_rule({ name = "apps-left-out", enabled = true, match = { class = "(?i)(my_app|org\\.example\\.App)" }, no_screen_share = true, no_anim = true, tag = "+left-out-of-captures" })"#
        );
        let layer_rule = |is_captured| command_in_lua(Command::SetLayerCaptured("ostrobar", is_captured));
        assert!(layer_rule(false).ends_with("no_screen_share = true, no_anim = true })"));
        assert!(layer_rule(true).ends_with("no_screen_share = false, no_anim = false })"));
        // A name can't end the text or the pattern.
        let hostile_rule = hide(HidingWay::BlackBox, &["a\")|.*(\\"]);
        assert!(hostile_rule.contains(r#"class = "(?i)(a\\\"\\)\\|\\.\\*\\(\\\\)" }"#), "{hostile_rule}");
        assert!(hide(HidingWay::BlackBox, &[]).contains("enabled = false"), "nothing is hidden any more");
    }

    #[test]
    fn only_chosen_apps_are_rules_that_fit_all_others() {
        let show_only = |classes: Option<&[&str]>| {
            let classes = classes.map(|classes| classes.iter().copied().collect());
            command_in_lua(Command::ShowOnlyApps(classes.as_ref()))
        };
        assert_eq!(
            show_only(Some(&["org.example.App", "my_app"])),
            r#"hl.window_rule({ name = "only-chosen-apps", enabled = true, match = { class = "negative:(?i)(my_app|org\\.example\\.App)" }, no_screen_share = true, no_anim = true, tag = "+left-out-of-captures" }); hl.layer_rule({ name = "only-chosen-layers", enabled = true, match = { namespace = "negative:^(hyprpaper|wayscriber)$" }, no_screen_share = true, no_anim = true })"#
        );
        // A window without a class is hidden too.
        assert!(show_only(Some(&[])).contains(r#"enabled = true, match = { class = ".*" }"#));
        assert_eq!(show_only(None).matches("enabled = false").count(), 2);
    }

    #[test]
    fn a_private_layer_is_found_on_any_screen() {
        let layers = |name: &str| {
            json!({ "DP-1": { "levels": { "0": [], "2": [{ "namespace": "ostrobar" }] } },
                "DP-2": { "levels": { "3": [{ "namespace": "example" }, { "namespace": name }] } } })
        };
        assert!(contains_private_layer(&layers("ostrobar-private-prompter")));
        assert!(!contains_private_layer(&layers("ostrobar-popups")) && !contains_private_layer(&json!(null)));
    }

    #[test]
    fn only_this_programs_layers_have_an_area() {
        let layer = |namespace: &str, pid: u32| json!({ "x": 0, "y": 30, "w": 60, "h": 770, "namespace": namespace, "pid": pid });
        let layers = json!({ "DP-1": { "levels": { "2": [layer("ostrobar", 7), layer("ostrobar", 8), layer("other", 7)] } } });
        let expected = Area { x: 0, y: 30, width: 60, height: 770 };
        assert_eq!(layer_areas(&layers, "ostrobar", 7), [expected]);
    }

    #[test]
    fn the_rules_file_has_what_is_sent() {
        let classes = ["my_app"].into();
        let commands = [
            Command::SetLayerCaptured("ostrobar", false),
            Command::HideApps { way: HidingWay::BlackBox, window_classes: &classes },
        ];
        let file_text = rules_file_text(&commands);
        let lines: Vec<_> = file_text.lines().skip(1).map(ToOwned::to_owned).collect();
        assert_eq!(lines, commands.map(command_in_lua));
    }

    #[test]
    fn the_lens_plugin_has_words_of_its_own() {
        let plugin_word = |name| LensAction::from_name(name).map(LensAction::plugin_word);
        assert_eq!((plugin_word("zoomIn"), plugin_word("zoomOut")), (Some("in"), Some("out")));
        assert_eq!((plugin_word("toggle"), plugin_word("in")), (Some("toggle"), None));
    }

    #[test]
    fn state_is_parsed() {
        let screens = json!([{ "name": "DP-2", "focused": true, "activeWorkspace": { "name": "1" },
            "specialWorkspace": { "name": "special:music" } }]);
        let workspaces = json!([{ "id": 1, "name": "1", "monitor": "DP-2" }, { "name": "special:music", "monitor": "DP-2" },
            { "id": -1337, "name": "steam", "monitor": "DP-2" }]);
        let windows = json!([{ "address": "0xabc", "title": "~", "class": "kitty", "stableId": "1800000d", "workspace": { "name": "1" } },
            { "address": "0xdef", "mapped": false, "workspace": { "name": "1" } }]);
        let state = parse_state(&screens, &workspaces, &windows, &json!({ "address": "0xabc" }), "default\n");
        assert_eq!(state.screens[0].special_workspace.as_deref(), Some("special:music"));
        let workspace_summaries: Vec<_> = state
            .workspaces
            .iter()
            .map(|workspace| (workspace.name.as_str(), workspace.number, workspace.is_special))
            .collect();
        assert_eq!(
            workspace_summaries,
            [("1", Some(1), false), ("music", None, true), ("steam", None, false)]
        );
        assert_eq!(state.windows[0].toplevel_identifier, "1800000d");
        assert_eq!(state.windows.len(), 1, "one that isn't mapped isn't there");
        assert_eq!(state.active_window().map(|window| window.app_id.as_str()), Some("kitty"));
        assert_eq!(state.key_mode, "");
        assert!(parse_state(&json!([]), &json!([]), &json!([]), &json!({}), "").active_window_id.is_none());
    }

    #[test]
    fn the_shared_screen_is_left_out() {
        let screens = json!([
            { "name": SHARED_SCREEN, "focused": true, "activeWorkspace": { "name": SHARED_SCREEN },
                "x": -20000, "y": 0, "width": 1920, "height": 1080, "scale": 1.0 },
            { "name": "DP-2", "activeWorkspace": { "name": "1" }, "x": 0, "y": 0, "width": 1920, "height": 1080, "scale": 1.0 }]);
        let workspaces = json!([{ "id": 1, "name": "1", "monitor": "DP-2" },
            { "id": -1337, "name": SHARED_SCREEN, "monitor": SHARED_SCREEN }]);
        let state = parse_state(&screens, &workspaces, &json!([]), &json!({}), "");
        assert_eq!(state.screens.iter().map(|screen| &screen.name).collect::<Vec<_>>(), ["DP-2"]);
        assert_eq!(state.workspaces.iter().map(|workspace| &workspace.id).collect::<Vec<_>>(), ["1"]);
        let window = |workspace: &str, x: i64| json!({ "at": [x, 0], "size": [100, 100], "workspace": { "name": workspace } });
        let windows = json!([window(SHARED_SCREEN, -20000), window("1", -50)]);
        assert_eq!(visible_areas(&screens, &windows), [Area { x: 0, y: 0, width: 50, height: 100 }]);
        let came_to = |screen: &str| parse_event(&format!("focusedmonv2>>{screen},1"));
        assert_eq!(came_to(SHARED_SCREEN), Some(Change::SharedScreenFocused));
        assert_eq!(came_to("DP-2"), Some(Change::Unknown));
    }

    #[test]
    fn the_shared_screen_gets_the_size_of_the_real_one() {
        let screens = json!([{ "name": "DP-2", "width": 2560, "height": 1440, "refreshRate": 59.95099, "scale": 1.5 },
            { "name": "DP-3", "width": 1920, "height": 1080, "refreshRate": 60.0, "transform": 1 }]);
        let modes = parse_screen_modes(&screens);
        assert_eq!((modes["DP-2"].as_str(), modes["DP-3"].as_str()), ("2560x1440@59.95", "1080x1920@60.00"));
        let rule = command_in_lua(Command::PlaceSharedScreen { mode: &modes["DP-2"] });
        assert!(rule.contains(r#"output = "ostrobar-shared", mode = "2560x1440@59.95""#), "{rule}");
        let shown = |screen| command_in_lua(Command::ShowOnSharedScreen(screen));
        assert!(shown("DP-2").contains(r#"shared_screen = "ostrobar-shared", shared_screen_shows = "DP-2""#));
        assert!(!shown("").contains(SHARED_SCREEN), "nothing is shared");
    }

    #[test]
    fn keyboards_with_their_locks() {
        let devices = json!({ "keyboards": [{ "name": "a-kbd", "capsLock": true, "numLock": false, "main": true },
            { "name": "power-button" }] });
        let keyboards = parse_keyboards(&devices);
        assert_eq!(
            keyboards,
            [Keyboard { name: "a-kbd".into(), is_caps_on: true, is_num_on: false, is_main: true }]
        );
    }

    #[test]
    fn events_are_parsed() {
        let title = parse_event("windowtitlev2>>abc,a, b");
        assert_eq!(title, Some(Change::Title { window: "abc".into(), title: "a, b".into() }));
        assert_eq!(parse_event("activewindowv2>>"), Some(Change::ActiveWindow(None)));
        assert_eq!(parse_event("cursorlens>>on"), Some(Change::Lens));
        assert_eq!(parse_event("ostrobarcapture>>gone"), Some(Change::CapturePlugin));
        let lens_config =
            lens_config_in_lua(&[("zoom", json!(2.5)), ("border_color", json!("rgba(83c092ff)"))]);
        let expected =
            r#"hl.config({ plugin = { cursor_lens = { zoom = 2.5, border_color = "rgba(83c092ff)" } } })"#;
        assert_eq!(lens_config, expected);
        assert_eq!(parse_event("submap>>resize"), Some(Change::Mode("resize".into())));
        assert_eq!(parse_event("workspacev2>>2,2"), Some(Change::Unknown));
        assert_eq!(parse_event("openwindow>>abc,3,kitty,a, b"), Some(Change::WindowOpened("abc".into())));
        assert_eq!(parse_event("openlayer>>waybar"), Some(Change::Layers));
        assert_eq!(parse_event("bell>>x"), None);
    }

    #[test]
    fn commands() {
        let workspace = |id: &str, number, special| Workspace {
            id: id.into(),
            name: id.trim_start_matches(SPECIAL_PREFIX).into(),
            number,
            is_special: special,
            ..Workspace::default()
        };
        assert_eq!(
            command_in_lua(Command::ShowWorkspace(&workspace("3", Some(3), false))),
            r#"hl.dsp.focus({ workspace = "3" })"#
        );
        assert_eq!(
            command_in_lua(Command::ShowWorkspace(&workspace("steam", None, false))),
            r#"hl.dsp.focus({ workspace = "name:steam" })"#
        );
        let music_command = command_in_lua(Command::ShowWorkspace(&workspace("special:music", None, true)));
        assert_eq!(music_command, r#"hl.dsp.workspace.toggle_special("music")"#);
        let start_command = command_in_lua(Command::StartOnSpecial {
            workspace: "music",
            program: r#"kitty --title "My music""#,
        });
        assert_eq!(
            start_command,
            r#"hl.dsp.exec_cmd("kitty --title \"My music\"", { workspace = "special:music" })"#
        );
        assert_eq!(
            command_in_lua(Command::FocusWindow("abc")),
            r#"hl.dsp.focus({ window = "address:0xabc" })"#
        );
    }

    #[test]
    fn urgent_until_seen() {
        let windows = json!([{ "address": "0xa", "workspace": { "name": "2" } }]);
        let screens = json!([{ "name": "DP-1", "focused": true, "activeWorkspace": { "name": "1" } }]);
        let mut state = parse_state(&screens, &json!([]), &windows, &json!({}), "");
        assert!(state.apply_change(Change::UrgentWindow("a".into())));
        state.replace_with(parse_state(&screens, &json!([]), &windows, &json!({}), ""));
        assert!(state.windows[0].is_urgent, "kept when read again");
        let screens_after_switch =
            json!([{ "name": "DP-1", "focused": true, "activeWorkspace": { "name": "2" } }]);
        state.replace_with(parse_state(&screens_after_switch, &json!([]), &windows, &json!({}), ""));
        assert!(!state.windows[0].is_urgent, "its workspace is shown");
    }

    #[test]
    fn a_title_change_updates_the_state() {
        let mut state = parse_state(
            &json!([]),
            &json!([]),
            &json!([{ "address": "0xabc", "title": "a" }]),
            &json!({}),
            "",
        );
        assert!(state.apply_change(Change::Title { window: "abc".into(), title: "b".into() }));
        assert_eq!(state.windows[0].title, "b");
        assert!(
            !state.apply_change(Change::Title { window: "zzz".into(), title: "b".into() }),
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
        let window = |workspace: &str, position: [i64; 2], size: [i64; 2], hidden: bool| json!({ "workspace": { "name": workspace }, "at": position, "size": size, "mapped": true, "hidden": hidden });
        let windows = json!([
            window("1", [2500, 10], [200, 100], false),
            window("2", [-1080, 1800], [1080, 300], false),
            window("special:music", [-100, 0], [500, 500], false),
            window("1", [0, 0], [100, 100], true),
            window("3", [0, 0], [100, 100], false),
        ]);
        let area = |x, y, width, height| Area { x, y, width, height };
        let expected = [area(2500, 10, 60, 100), area(-1080, 1800, 1080, 120), area(-100, 0, 500, 500)];
        assert_eq!(visible_areas(&screens, &windows), expected);
    }
}
