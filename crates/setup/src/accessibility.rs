//! The accessibility aids: which ones the user wants, and what each of them needs in the bar, in Hyprland and
//! in the desktop's own settings. Nothing is assumed, the user isn't asked about what is already set up, and
//! each change is shown before it is made.

use crate::{
    ask::Item,
    hyprland,
    lua::{self, LineChange},
    packages::{NeededPackages, has_program, run_succeeds},
    run::Run,
    session,
};
use ostrobar_compositor::binds;
use ostrobar_core::{folders, keys::Key, rows::PillNames};
use serde_json::{Value as Json, json};
use std::env;

pub const SCREEN_READER: &str = "screenReader";
const ZOOM: &str = "zoom";
const LARGE_TEXT: &str = "largeText";
const CONTRAST: &str = "highContrast";
const REDUCED_MOTION: &str = "reduceMotion";
const BIG_CURSOR: &str = "bigCursor";
const ON_SCREEN_KEYBOARD: &str = "osk";
/// Every aid with the group it belongs to. The groups are those of GNOME's accessibility settings. Hyprland
/// has no tools for the other aids that GNOME has.
const AIDS: [(&str, &str); 7] = [
    (SCREEN_READER, "seeing"),
    (ZOOM, "seeing"),
    (LARGE_TEXT, "seeing"),
    (CONTRAST, "seeing"),
    (REDUCED_MOTION, "seeing"),
    (BIG_CURSOR, "seeing"),
    (ON_SCREEN_KEYBOARD, "typing"),
];
/// The terminals that a screen reader can read. Terminals that use GTK 4 or draw their text themselves tell a
/// screen reader nothing.
const READABLE_TERMINALS: [(&str, &str); 2] =
    [("gnome-terminal", "GNOME Terminal"), ("xfce4-terminal", "Xfce Terminal")];
const BROWSER: &str = "firefox";
const ORCA: &str = "orca";
const KEYBOARD_PROGRAM: &str = "squeekboard";
/// Reads the text console aloud.
const CONSOLE_READER: &str = "espeakup";
const CONSOLE_READERS: [&str; 2] = [CONSOLE_READER, "brltty"];
const READER_PACKAGES: [&str; 5] = [ORCA, "speech-dispatcher", "espeak-ng", "at-spi2-core", CONSOLE_READER];
/// The size of large text in percent, which is the same as GNOME's. The size of a large cursor below is in
/// pixels.
const LARGE_TEXT_PERCENT: i64 = 125;
const LARGE_CURSOR_SIZE: u32 = 48;
const CURSOR_SIZE_VARIABLES: [&str; 2] = ["XCURSOR_SIZE", "HYPRCURSOR_SIZE"];
/// The name of Hyprland's setting for the zoom.
const ZOOM_SETTING: &str = "zoom_factor";
const ORCA_KEY: &str = "Super+Alt+S";
const ZOOM_KEY: &str = "Super+Alt+8";
/// The variable in Hyprland's example config that holds the terminal its key opens.
const TERMINAL_VARIABLE: &str = "local terminal";
const CONTRAST_SCHEME_PREFIX: &str = "highcontrast/";
const CHROMIUM_FLAG: (&str, &str, &str) =
    ("chromium", "chromium-flags.conf", "--force-renderer-accessibility");
const APPLICATIONS_SCHEMA: &str = "org.gnome.desktop.a11y.applications";
const INTERFACE_SCHEMA: &str = "org.gnome.desktop.interface";

#[derive(Default)]
pub struct AidChoices {
    aids: PillNames,
    /// The aids that were set up before this run.
    earlier_aids: PillNames,
    /// The terminal that the bar is to open. None if the user didn't choose the screen reader.
    terminal: Option<String>,
    wants_browser: bool,
}

impl AidChoices {
    pub fn has_aid(&self, aid: &str) -> bool {
        self.aids.contains(aid)
    }

    /// Returns the bar's settings that the chosen aids need, without the large text if the bar is that large
    /// already.
    pub fn bar_settings(&self, run: &Run) -> Vec<(&'static str, Json)> {
        let mut settings = Vec::new();
        if self.has_aid(LARGE_TEXT) && text_scale(run) < LARGE_TEXT_PERCENT {
            let mut look_settings = run.own_object("look");
            look_settings.insert("scale".into(), json!(LARGE_TEXT_PERCENT));
            settings.push(("look", Json::Object(look_settings)));
        }
        if self.has_aid(REDUCED_MOTION) {
            settings.push(("reduceMotion", json!(true)));
        }
        if self.has_aid(SCREEN_READER) {
            // With the keyboard on the bar, the screen reader reads out the pill that has the focus. A card
            // that opens by itself would be in the way.
            settings.push(("keyboardPeek", json!(false)));
        }
        settings
    }

    /// Returns the theme to suggest when `current_theme` is the current theme. With high contrast chosen, that is a
    /// high-contrast theme, light or dark like the current one.
    pub fn suggested_theme(&self, current_theme: &str) -> String {
        if !self.has_aid(CONTRAST) || current_theme.starts_with(CONTRAST_SCHEME_PREFIX) {
            return current_theme.into();
        }
        format!(
            "{CONTRAST_SCHEME_PREFIX}{}",
            if current_theme.ends_with("/light") { "light" } else { "dark" }
        )
    }

    pub fn add_needed_packages(&self, run: &Run, needed: &mut NeededPackages) {
        let mut packages = Vec::new();
        if self.has_aid(SCREEN_READER) {
            packages.extend(READER_PACKAGES);
            packages.extend(self.terminal.as_deref());
            packages.extend(self.wants_browser.then_some(BROWSER));
        }
        if self.has_aid(ON_SCREEN_KEYBOARD) {
            packages.push(KEYBOARD_PROGRAM);
        }
        for package in packages {
            needed.entry(package.into()).or_default().push(run.t("accessibility", &[]));
        }
    }
}

fn text_scale(run: &Run) -> i64 {
    run.own_object("look").get("scale").and_then(Json::as_i64).unwrap_or(100)
}

/// Asks which aids the user needs. A single question comes first, with "no" as the usual answer. It is "yes"
/// if some aids are set up already, or if a screen reader is reading the console.
pub fn ask_for_aids(run: &Run) -> AidChoices {
    let earlier_aids = aids_in_use(run, &hyprland::config_text(run));
    println!("\n{}: {}", run.t_bold("accessibility"), run.t("a_screen_reader_zoom_large_text", &[]));
    let console_reader =
        CONSOLE_READERS.into_iter().find(|service| run_succeeds(&["systemctl", "is-active", service]));
    if let Some(console_reader) = console_reader {
        println!("  {}", run.t("is_reading_the_console_a_screen", &[("reader", console_reader.into())]));
    }
    let uses_aids = !earlier_aids.is_empty() || console_reader.is_some();
    if !run.ask_yes_no(&run.t("do_you_use_accessibility_aids", &[]), uses_aids) {
        return AidChoices { earlier_aids, ..AidChoices::default() };
    }
    println!("{}\n", run.t("what_do_you_need_nothing_is", &[]));
    let group_name = |key: &str| run.t(&format!("a11y_group.{key}"), &[]);
    let items: Vec<_> = AIDS
        .iter()
        .map(|(aid, group_key)| Item::new(aid, &aid_name(run, aid), &group_name(group_key)))
        .collect();
    let mut preselected = earlier_aids.clone();
    preselected.extend(console_reader.map(|_| SCREEN_READER.to_owned()));
    let chosen_aids = run.choose_many(&run.t("what_do_you_need", &[]), &items, preselected);
    println!("  {}", run.t("hearing_visual_alerts_sticky_or_slow", &[]));
    let mut aid_choices = AidChoices { aids: chosen_aids, earlier_aids, ..AidChoices::default() };
    if aid_choices.has_aid(SCREEN_READER) {
        aid_choices.terminal = Some(choose_terminal(run));
        if has_program(BROWSER) {
            println!("  ✓ {}", run.t("firefox_is_installed_of_the_browsers", &[]));
        } else {
            aid_choices.wants_browser =
                run.ask_yes_no(&format!("  {}", run.t("firefox_is_the_browser_orca_reads", &[])), true);
        }
    }
    aid_choices
}

fn aid_name(run: &Run, aid: &str) -> String {
    run.t(&format!("a11y.{aid}"), &[])
}

/// Returns every aid, in order, and whether it is set up.
pub fn aid_states(run: &Run) -> Vec<(&'static str, bool)> {
    let aids_in_use = aids_in_use(run, &hyprland::config_text(run));
    AIDS.iter().map(|(aid, _)| (*aid, aids_in_use.contains(*aid))).collect()
}

fn aids_in_use(run: &Run, lua: &str) -> PillNames {
    let cursor_size = lua::environment_variable(lua, CURSOR_SIZE_VARIABLES[0]);
    let states = [
        (SCREEN_READER, lua::starts_program(lua, ORCA)),
        (ZOOM, lua::has_code(lua, ZOOM_SETTING)),
        (LARGE_TEXT, text_scale(run) >= LARGE_TEXT_PERCENT),
        (CONTRAST, run.text_setting("theme").starts_with(CONTRAST_SCHEME_PREFIX)),
        (REDUCED_MOTION, run.is_on("reduceMotion")),
        (BIG_CURSOR, cursor_size.is_some_and(|(_, size)| is_large(size))),
        (ON_SCREEN_KEYBOARD, lua::starts_program(lua, KEYBOARD_PROGRAM)),
    ];
    states.into_iter().filter(|(_, is_on)| *is_on).map(|(aid, _)| aid.into()).collect()
}

fn is_large(size: &str) -> bool {
    size.parse::<u32>().is_ok_and(|size| size >= LARGE_CURSOR_SIZE)
}

/// Returns the name of the program that a command starts, without its folder.
fn started_program(command: &str) -> &str {
    lua::program_name(command.split_whitespace().next().unwrap_or_default())
}

fn is_readable_terminal(command: &str) -> bool {
    READABLE_TERMINALS.iter().any(|(name, _)| *name == started_program(command))
}

/// Returns a terminal that a screen reader can read: the one that is set as the user's terminal, otherwise
/// one that is installed, otherwise one that the user chooses now.
fn choose_terminal(run: &Run) -> String {
    let configured =
        lua::environment_variable(&hyprland::config_text(run), "TERMINAL").map(|(_, value)| value.to_owned());
    let configured = configured.or_else(|| env::var("TERMINAL").ok()).unwrap_or_default();
    if is_readable_terminal(&configured) {
        let program = started_program(&configured).to_owned();
        println!("  ✓ {}", run.t("the_terminal_works_with_a_screen", &[("current", configured.into())]));
        return program;
    }
    if let Some((command, title)) = READABLE_TERMINALS.into_iter().find(|(command, _)| has_program(command)) {
        println!("  ✓ {}", run.t("is_installed_and_works_with_a", &[("readable", title.into())]));
        return command.into();
    }
    println!("\n{}", run.t("a_terminal_that_works_with_a", &[]));
    let items = READABLE_TERMINALS.map(|(command, title)| Item::new(command, title, ""));
    run.choose_one(&run.t("which_terminal", &[]), &items, READABLE_TERMINALS[0].0)
}

/// Sets up what the chosen aids need outside the bar.
pub fn set_up_aids(run: &mut Run, aid_choices: &AidChoices) -> Result<(), String> {
    if !aid_choices.aids.is_empty() {
        println!("\n{}:", run.t_bold("accessibility"));
        set_up_hyprland(run, aid_choices)?;
        if aid_choices.has_aid(SCREEN_READER) {
            offer_console_speech(run);
        }
        set_up_desktop_settings(run, aid_choices);
        if aid_choices.has_aid(SCREEN_READER) {
            set_up_chromium(run)?;
        }
        println!("  {}", run.t("it_takes_effect_when_you_log", &[]));
    }
    let unticked_aids: Vec<_> =
        aid_choices.earlier_aids.difference(&aid_choices.aids).map(|aid| aid_name(run, aid)).collect();
    if !unticked_aids.is_empty() {
        println!(
            "\n{}",
            run.t("unticked_but_left_as_they_are", &[("needs", unticked_aids.join("; ").into())])
        );
    }
    Ok(())
}

fn set_up_hyprland(run: &mut Run, aid_choices: &AidChoices) -> Result<(), String> {
    let file = hyprland::config_file(run);
    let Some(lua) = folders::read_file(&file).ok().flatten() else { return Ok(()) };
    let mut edits = LuaEdits { run, lua: &lua, added_lines: Vec::new(), changed_lines: Vec::new() };
    if let Some(terminal) = &aid_choices.terminal {
        edits.set_terminal(terminal);
        edits.start_screen_reader();
    }
    if aid_choices.has_aid(ZOOM) {
        edits.add_zoom_keys();
    }
    if aid_choices.has_aid(BIG_CURSOR) {
        edits.enlarge_cursor();
    }
    if aid_choices.has_aid(REDUCED_MOTION) {
        edits.turn_off_animations();
    }
    if aid_choices.has_aid(ON_SCREEN_KEYBOARD) {
        edits.start_on_screen_keyboard();
    }
    let LuaEdits { added_lines, changed_lines, .. } = edits;
    if !added_lines.is_empty() {
        let block = format!("\n-- accessibility (ostrobar setup)\n{}\n", added_lines.join("\n"));
        run.offer_addition("accessibility", &file, &block)?;
    }
    run.offer_replacements("accessibility", &file, changed_lines, ("do_it", true))
}

/// The changes to `hyprland.lua`, collected one aid at a time. If something is there already, the user is
/// told so.
struct LuaEdits<'a> {
    run: &'a Run,
    lua: &'a str,
    /// The lines to add at the end of the file.
    added_lines: Vec<String>,
    changed_lines: Vec<LineChange>,
}

impl LuaEdits<'_> {
    fn report_existing(&self, key: &str) {
        println!("  ✓ {}", self.run.t(key, &[("name", "hyprland.lua".into())]));
    }

    /// Sets an environment variable to `new_value`, unless `is_acceptable` accepts the value it has.
    fn set_variable(&mut self, name: &str, new_value: &str, is_acceptable: impl Fn(&str) -> bool) {
        match lua::environment_variable(self.lua, name) {
            None => self.added_lines.push(format!("hl.env(\"{name}\", \"{new_value}\")")),
            Some((_, current)) if is_acceptable(current) => {}
            Some((line, current)) => {
                self.changed_lines.push(lua::change_quoted_value(line, current, new_value))
            }
        }
    }

    /// Binds a key, using the config's own variable for the Super key if there is one. If the key is taken,
    /// the user is told and the key is left as it is.
    fn bind_key(&mut self, key: &str, action: &str) {
        if key_action(self.lua, key).is_some() {
            let values = [("key", key.into()), ("name", "hyprland.lua".into())];
            println!("  {}", self.run.t("key_is_taken_in", &values));
            return;
        }
        let lua_keys = binds::key_in_lua(key);
        let has_super_variable =
            lua::code_lines(self.lua).any(|line| line.trim_start().starts_with("local mainMod"));
        let lua_keys = match lua_keys.strip_prefix("SUPER").filter(|_| has_super_variable) {
            Some(rest) => format!("mainMod .. \"{rest}\""),
            None => format!("\"{lua_keys}\""),
        };
        self.added_lines.push(format!("hl.bind({lua_keys}, {action})"));
    }

    /// Sets the terminal that programs open, and the terminal that the config's own key opens.
    fn set_terminal(&mut self, new_terminal: &str) {
        match lua::environment_variable(self.lua, "TERMINAL") {
            Some((_, current)) if started_program(current) == new_terminal => {
                let values = [("name", "hyprland.lua".into()), ("cur", current.into())];
                println!("  ✓ {}", self.run.t("sets_the_terminal_already", &values));
            }
            _ => self.set_variable("TERMINAL", new_terminal, |_| false),
        }
        if lua::find_setting(self.lua, TERMINAL_VARIABLE)
            .is_some_and(|(_, _, command)| !is_readable_terminal(command))
        {
            self.changed_lines.extend(lua::change_setting(
                self.lua,
                TERMINAL_VARIABLE,
                &format!("\"{new_terminal}\""),
            ));
        }
    }

    fn start_screen_reader(&mut self) {
        if lua::starts_program(self.lua, ORCA) {
            return self.report_existing("starts_orca_already");
        }
        self.added_lines.push(lua::login_block("the screen reader", &[ORCA]).trim().into());
        self.bind_key(ORCA_KEY, &format!("hl.dsp.exec_cmd(\"pkill -x {ORCA} || {ORCA}\")"));
    }

    fn add_zoom_keys(&mut self) {
        if lua::has_code(self.lua, ZOOM_SETTING) {
            return self.report_existing("has_zoom_keys_already");
        }
        self.added_lines.push(format!(
            "local function zoom(f) hl.config({{ cursor = {{ {ZOOM_SETTING} = math.max(1, math.min(10, f)) }} }}) end"
        ));
        // These are GNOME's keys for the zoom. On many keyboard layouts = needs Shift, so + is bound as well.
        let current_zoom = format!("hl.get_config(\"cursor.{ZOOM_SETTING}\")");
        self.bind_key(ZOOM_KEY, &format!("function () zoom({current_zoom} > 1 and 1 or 2) end"));
        for (key, sign) in [("Super+Alt+=", '+'), ("Super+Alt++", '+'), ("Super+Alt+-", '-')] {
            self.bind_key(
                key,
                &format!("function () zoom({current_zoom} {sign} 0.5) end, {{ repeating = true }}"),
            );
        }
    }

    fn enlarge_cursor(&mut self) {
        for variable in CURSOR_SIZE_VARIABLES {
            self.set_variable(variable, &LARGE_CURSOR_SIZE.to_string(), is_large);
        }
    }

    fn turn_off_animations(&mut self) {
        if has_animations_off(self.lua) {
            return self.report_existing("has_the_animations_off_already");
        }
        self.added_lines.push("hl.config({ animations = { enabled = false } })".into());
    }

    fn start_on_screen_keyboard(&mut self) {
        if lua::starts_program(self.lua, KEYBOARD_PROGRAM) {
            return self.report_existing("starts_the_on_screen_keyboard_already");
        }
        self.added_lines.push(lua::login_block("the on-screen keyboard", &[KEYBOARD_PROGRAM]).trim().into());
        if let Some(method) = session::installed_input_method() {
            println!(
                "  {}",
                self.run.t("is_installed_too_hyprland_lets_one", &[("im", method.title.into())])
            );
        }
    }
}

/// Whether the config turns the animations off, either on one line or in a block over several lines.
fn has_animations_off(lua: &str) -> bool {
    let compact_code = lua::compact_code(lua);
    let mut blocks = compact_code.split("animations={").skip(1);
    blocks.any(|block| block.split('}').next().is_some_and(|block| block.contains("enabled=false")))
}

/// Offers speech on the text console. The user logs in there, and this program may run there before a desktop
/// is installed.
fn offer_console_speech(run: &Run) {
    if !has_program("systemctl") {
        return;
    }
    if run_succeeds(&["systemctl", "is-enabled", CONSOLE_READER]) {
        println!("  ✓ {}", run.t("espeakup_reads_the_text_console_the", &[]));
    } else if run.is_dry_run {
        println!("  {}", run.t("the_text_console_espeakup_started_at", &[]));
    } else if run.ask_yes_no(&format!("\n  {}", run.t("speech_on_the_text_console_too", &[])), true)
        && run.run_command(&["sudo", "systemctl", "enable", "--now", CONSOLE_READER])
    {
        println!("  {}", run.t("off_again_sudo_systemctl_disable_now", &[]));
    }
}

/// Changes GNOME's settings, which GTK, Qt, Orca and squeekboard read.
fn set_up_desktop_settings(run: &mut Run, aid_choices: &AidChoices) {
    if !has_program("gsettings") {
        return;
    }
    let cursor_size = LARGE_CURSOR_SIZE.to_string();
    let all_settings = [
        (SCREEN_READER, APPLICATIONS_SCHEMA, "screen-reader-enabled", "true"),
        (SCREEN_READER, INTERFACE_SCHEMA, "toolkit-accessibility", "true"),
        (ON_SCREEN_KEYBOARD, APPLICATIONS_SCHEMA, "screen-keyboard-enabled", "true"),
        (LARGE_TEXT, INTERFACE_SCHEMA, "text-scaling-factor", "1.25"),
        (CONTRAST, "org.gnome.desktop.a11y.interface", "high-contrast", "true"),
        (REDUCED_MOTION, INTERFACE_SCHEMA, "enable-animations", "false"),
        (BIG_CURSOR, INTERFACE_SCHEMA, "cursor-size", cursor_size.as_str()),
    ];
    let chosen_settings = all_settings.into_iter().filter(|(aid, ..)| aid_choices.has_aid(aid));
    let changed_settings: Vec<_> = chosen_settings
        .filter_map(|(_, schema, key, value)| {
            let current = crate::changes::desktop_setting(schema, key)?;
            (current != value).then_some((schema, key, current, value))
        })
        .collect();
    if changed_settings.is_empty() {
        println!("  ✓ {}", run.t("the_gnome_accessibility_settings_are_set", &[]));
        return;
    }
    println!("\n  {}", run.t("the_settings_gtk_and_qt_apps", &[]));
    for (schema, key, current, value) in &changed_settings {
        println!("    {schema} {key}: {current} → {}", run.bold_text(value));
    }
    if run.confirm_change(&format!("  {}", run.t("set_them", &[])), true) {
        for (schema, key, _, value) in changed_settings {
            run.set_desktop_setting("accessibility", schema, key, value);
        }
        println!("  {}", run.t("set", &[]));
    }
}

/// Adds the flag that Chromium needs to show its pages to a screen reader.
fn set_up_chromium(run: &mut Run) -> Result<(), String> {
    let (program, flags_file, flag) = CHROMIUM_FLAG;
    if !has_program(program) {
        return Ok(());
    }
    let flags_path = run.config_folder().join(flags_file);
    if folders::read_file(&flags_path).ok().flatten().is_some_and(|text| text.contains(flag)) {
        println!("  ✓ {}", run.t("chromium_shows_its_pages_to_the", &[]));
        return Ok(());
    }
    let path = [("home_path", run.short_path(&flags_path).into())];
    if run.is_dry_run {
        println!("  {}", run.t("chromium_force_renderer_accessibility_in_dry", &path));
    } else if run.ask_yes_no(&format!("\n  {}", run.t("chromium_shows_its_pages_to_a", &path)), true) {
        run.add_to_file("Chromium", &flags_path, &format!("{flag}\n"))?;
    }
    Ok(())
}

/// Tells the user which keys to begin with. This comes last because a screen reader on the console reads it
/// just before the user enters the desktop.
pub fn show_first_keys(run: &Run, aid_choices: &AidChoices) {
    if !aid_choices.has_aid(SCREEN_READER) {
        return;
    }
    println!(
        "\n{}: {}",
        run.t_bold("with_the_screen_reader"),
        run.t("in_hyprland_orca_starts_by_itself", &[])
    );
    println!("  {}", run.t("super_b_the_bar_between_the", &[]));
    let lua = hyprland::config_text(run);
    // A key that was taken does something else, so it isn't mentioned.
    let does_key_run = |key: &str, action_part: &str| {
        run.is_dry_run || key_action(&lua, key).is_some_and(|action| action.contains(action_part))
    };
    if let Some(key) = terminal_key(&lua) {
        println!("  {}", run.t("a_terminal", &[("term", key.into())]));
    }
    if does_key_run(ORCA_KEY, ORCA) {
        println!("  {}", run.t("super_alt_s_orca_off_and", &[]));
    }
    if aid_choices.has_aid(ZOOM) && does_key_run(ZOOM_KEY, "zoom") {
        println!("  {}", run.t("super_alt_8_zoom_on_and", &[]));
    }
}

/// Returns what a key does in the config, or None if the key is free.
fn key_action(lua: &str, key: &str) -> Option<String> {
    let key = Key::from_text(key)?;
    let is_same_key = |bind: &binds::FileBind| Key::from_text(&bind.key).as_ref() == Some(&key);
    binds::file_binds(lua).into_iter().find(is_same_key).map(|bind| bind.action)
}

/// Returns the key that opens the config's terminal, such as "Super+Q".
fn terminal_key(lua: &str) -> Option<String> {
    let (_, _, terminal) = lua::find_setting(lua, TERMINAL_VARIABLE)?;
    binds::file_binds(lua).into_iter().find(|bind| bind.action == terminal).map(|bind| bind.key_label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_values_are_recognized() {
        assert!(!is_large("24") && is_large("64") && !is_large("big"));
        assert!(
            is_readable_terminal("gnome-terminal --wait")
                && is_readable_terminal("/usr/bin/gnome-terminal")
                && !is_readable_terminal("kitty")
                && !is_readable_terminal("")
        );
        assert!(has_animations_off("hl.config({\n  animations = {\n    enabled = false,\n  },\n})"));
        assert!(!has_animations_off("animations = { enabled = true }, blur = { enabled = false }"));
        assert!(!has_animations_off("-- animations = { enabled = false }"));
    }

    #[test]
    fn the_terminal_key_is_found() {
        let key_with_bind = |bind: &str| {
            terminal_key(&format!("local mainMod = \"SUPER\"\nlocal terminal = \"kitty\"\n{bind}\n"))
        };
        assert_eq!(
            key_with_bind("hl.bind(mainMod .. \" + Q\", hl.dsp.exec_cmd(terminal))").as_deref(),
            Some("Super+Q")
        );
        assert_eq!(
            key_with_bind("hl.bind(\"SUPER + SHIFT + return\", hl.dsp.exec_cmd(terminal))").as_deref(),
            Some("Super+Shift+Enter")
        );
        assert_eq!(key_with_bind("-- hl.bind(mainMod .. \" + Q\", hl.dsp.exec_cmd(terminal))"), None);
    }

    #[test]
    fn high_contrast_keeps_light_or_dark() {
        let aid_choices = AidChoices { aids: [CONTRAST.to_owned()].into(), ..AidChoices::default() };
        assert_eq!(aid_choices.suggested_theme("nord/light"), "highcontrast/light");
        assert_eq!(aid_choices.suggested_theme("nord/dark"), "highcontrast/dark");
        assert_eq!(aid_choices.suggested_theme("highcontrast/light"), "highcontrast/light");
        assert_eq!(AidChoices::default().suggested_theme("nord/light"), "nord/light");
    }
}
