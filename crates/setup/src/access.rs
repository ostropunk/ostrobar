//! Accessibility aids: which the user wants, and what each takes in the bar, in Hyprland and in the desktop's own settings.
//! Nothing is assumed, what's there already isn't asked about, and each change is shown first.

use crate::{
    ask::Item,
    hyprland,
    lua::{self, Pair},
    packages::{Needed, has_program, succeeds},
    run::Run,
    session,
};
use ostrobar_compositor::binds;
use ostrobar_core::{folders, keys::Key, rows::Names};
use serde_json::{Value as Json, json};
use std::env;

pub const READER: &str = "screenReader";
const ZOOM: &str = "zoom";
const LARGE_TEXT: &str = "largeText";
const CONTRAST: &str = "highContrast";
const STILL: &str = "reduceMotion";
const CURSOR: &str = "bigCursor";
const KEYBOARD: &str = "osk";
/// Each with its group, as GNOME's settings have them. Hyprland has no tool for the others.
const NEEDS: [(&str, &str); 7] = [
    (READER, "seeing"),
    (ZOOM, "seeing"),
    (LARGE_TEXT, "seeing"),
    (CONTRAST, "seeing"),
    (STILL, "seeing"),
    (CURSOR, "seeing"),
    (KEYBOARD, "typing"),
];
/// The terminals a screen reader can read. (Those drawn by GTK 4 or by themselves tell it nothing.)
const TERMINALS: [(&str, &str); 2] =
    [("gnome-terminal", "GNOME Terminal"), ("xfce4-terminal", "Xfce Terminal")];
const BROWSER: &str = "firefox";
const ORCA: &str = "orca";
const ON_SCREEN: &str = "squeekboard";
/// Speech on the text console.
const CONSOLE: &str = "espeakup";
const CONSOLE_READERS: [&str; 2] = [CONSOLE, "brltty"];
const READER_PACKAGES: [&str; 5] = [ORCA, "speech-dispatcher", "espeak-ng", "at-spi2-core", CONSOLE];
/// Large text, in %, as GNOME's; a large cursor, in pixels.
const SCALE: i64 = 125;
const CURSOR_SIZE: u32 = 48;
const CURSOR_SIZES: [&str; 2] = ["XCURSOR_SIZE", "HYPRCURSOR_SIZE"];
/// Hyprland's setting for it.
const ZOOMS: &str = "zoom_factor";
const ORCA_KEY: &str = "Super+Alt+S";
const ZOOM_KEY: &str = "Super+Alt+8";
/// The config's own name for the terminal its key opens.
const TERMINAL_NAME: &str = "local terminal";
const CONTRAST_THEME: &str = "highcontrast/";
const CHROMIUM: (&str, &str, &str) = ("chromium", "chromium-flags.conf", "--force-renderer-accessibility");
const APPLICATIONS: &str = "org.gnome.desktop.a11y.applications";
const INTERFACE: &str = "org.gnome.desktop.interface";

#[derive(Default)]
pub struct Access {
    needs: Names,
    /// Set up before this run.
    before: Names,
    /// One for the bar to open.
    terminal: Option<String>,
    wants_browser: bool,
}

impl Access {
    pub fn has(&self, need: &str) -> bool {
        self.needs.contains(need)
    }

    /// The bar's own settings for them, where they aren't so already.
    pub fn settings(&self, run: &Run) -> Vec<(&'static str, Json)> {
        let mut all = Vec::new();
        if self.has(LARGE_TEXT) && scale(run) < SCALE {
            let mut look = run.own("look");
            look.insert("scale".into(), json!(SCALE));
            all.push(("look", Json::Object(look)));
        }
        if self.has(STILL) {
            all.push(("reduceMotion", json!(true)));
        }
        if self.has(READER) {
            // (the keyboard on the bar: what it's on is read out, without a card that pops up)
            all.push(("keyboardPeek", json!(false)));
        }
        all
    }

    /// The theme that's offered, where this one is chosen now.
    pub fn theme(&self, now: &str) -> String {
        if !self.has(CONTRAST) || now.starts_with(CONTRAST_THEME) {
            return now.into();
        }
        format!("{CONTRAST_THEME}{}", if now.ends_with("/light") { "light" } else { "dark" })
    }

    pub fn packages(&self, run: &Run, needed: &mut Needed) {
        let mut all = Vec::new();
        if self.has(READER) {
            all.extend(READER_PACKAGES);
            all.extend(self.terminal.as_deref());
            all.extend(self.wants_browser.then_some(BROWSER));
        }
        if self.has(KEYBOARD) {
            all.push(ON_SCREEN);
        }
        for package in all {
            needed.entry(package.into()).or_default().push(run.t("accessibility_3", &[]));
        }
    }
}

fn scale(run: &Run) -> i64 {
    run.own("look").get("scale").and_then(Json::as_i64).unwrap_or(100)
}

/// Asked once, no by default; yes where some are set up, or a screen reader reads the console.
pub fn ask(run: &Run) -> Access {
    let before = set_up_already(run, &hyprland::text(run));
    println!("\n{}: {}", run.bold("accessibility_3"), run.t("a_screen_reader_zoom_large_text", &[]));
    let reader = CONSOLE_READERS.into_iter().find(|service| succeeds(&["systemctl", "is-active", service]));
    if let Some(reader) = reader {
        println!("  {}", run.t("is_reading_the_console_a_screen", &[("reader", reader.into())]));
    }
    let uses = !before.is_empty() || reader.is_some();
    if !run.ask(&run.t("do_you_use_accessibility_aids", &[]), uses) {
        return Access { before, ..Access::default() };
    }
    println!("{}\n", run.t("what_do_you_need_nothing_is", &[]));
    let group = |key: &str| run.t(&format!("a11y_group.{key}"), &[]);
    let items: Vec<_> =
        NEEDS.iter().map(|(need, its)| Item::new(need, &name(run, need), &group(its))).collect();
    let mut on = before.clone();
    on.extend(reader.map(|_| READER.to_owned()));
    let needs = run.many(&run.t("what_do_you_need", &[]), &items, on);
    println!("  {}", run.t("hearing_visual_alerts_sticky_or_slow", &[]));
    let mut access = Access { needs, before, ..Access::default() };
    if access.has(READER) {
        access.terminal = Some(terminal(run));
        if has_program(BROWSER) {
            println!("  ✓ {}", run.t("firefox_is_installed_of_the_browsers", &[]));
        } else {
            access.wants_browser =
                run.ask(&format!("  {}", run.t("firefox_is_the_browser_orca_reads", &[])), true);
        }
    }
    access
}

fn name(run: &Run, need: &str) -> String {
    run.t(&format!("a11y.{need}"), &[])
}

/// Each of them, in order, and whether it's set up.
pub fn status(run: &Run) -> Vec<(&'static str, bool)> {
    let on = set_up_already(run, &hyprland::text(run));
    NEEDS.iter().map(|(need, _)| (*need, on.contains(*need))).collect()
}

fn set_up_already(run: &Run, lua: &str) -> Names {
    let cursor = lua::variable(lua, CURSOR_SIZES[0]);
    let is_on = [
        (READER, lua::starts(lua, ORCA)),
        (ZOOM, lua::says(lua, ZOOMS)),
        (LARGE_TEXT, scale(run) >= SCALE),
        (CONTRAST, run.text_of("theme").starts_with(CONTRAST_THEME)),
        (STILL, run.is_on("reduceMotion")),
        (CURSOR, cursor.is_some_and(|(_, size)| is_large(size))),
        (KEYBOARD, lua::starts(lua, ON_SCREEN)),
    ];
    is_on.into_iter().filter(|(_, on)| *on).map(|(need, _)| need.into()).collect()
}

fn is_large(size: &str) -> bool {
    size.parse::<u32>().is_ok_and(|size| size >= CURSOR_SIZE)
}

fn program(command: &str) -> &str {
    command.split_whitespace().next().unwrap_or_default()
}

fn is_readable(command: &str) -> bool {
    TERMINALS.iter().any(|(name, _)| *name == program(command))
}

/// One a screen reader can read: the one that's set, else one that's installed, else chosen now.
fn terminal(run: &Run) -> String {
    let set = lua::variable(&hyprland::text(run), "TERMINAL").map(|(_, value)| value.to_owned());
    let set = set.or_else(|| env::var("TERMINAL").ok()).unwrap_or_default();
    if is_readable(&set) {
        let name = program(&set).to_owned();
        println!("  ✓ {}", run.t("the_terminal_works_with_a_screen", &[("current", set.into())]));
        return name;
    }
    if let Some((command, name)) = TERMINALS.into_iter().find(|(command, _)| has_program(command)) {
        println!("  ✓ {}", run.t("is_installed_and_works_with_a", &[("readable", name.into())]));
        return command.into();
    }
    println!("\n{}", run.t("a_terminal_that_works_with_a", &[]));
    let all = TERMINALS.map(|(command, name)| Item::new(command, name, ""));
    run.one(&run.t("which_terminal", &[]), &all, TERMINALS[0].0)
}

/// What they take outside the bar.
pub fn set_up(run: &mut Run, access: &Access) -> Result<(), String> {
    if !access.needs.is_empty() {
        println!("\n{}:", run.bold("accessibility_3"));
        in_hyprland(run, access)?;
        if access.has(READER) {
            on_the_console(run);
        }
        in_the_desktop(run, access);
        if access.has(READER) {
            in_chromium(run)?;
        }
        println!("  {}", run.t("it_takes_effect_when_you_log", &[]));
    }
    let left: Vec<_> = access.before.difference(&access.needs).map(|need| name(run, need)).collect();
    if !left.is_empty() {
        println!("\n{}", run.t("unticked_but_left_as_they_are", &[("needs", left.join("; ").into())]));
    }
    Ok(())
}

fn in_hyprland(run: &mut Run, access: &Access) -> Result<(), String> {
    let file = hyprland::file(run);
    let Some(lua) = folders::read(&file).ok().flatten() else { return Ok(()) };
    let mut edits = Edits { run, lua: &lua, added: Vec::new(), changed: Vec::new() };
    if let Some(terminal) = &access.terminal {
        edits.terminal(terminal);
        edits.screen_reader();
    }
    if access.has(ZOOM) {
        edits.zoom();
    }
    if access.has(CURSOR) {
        edits.cursor();
    }
    if access.has(STILL) {
        edits.still();
    }
    if access.has(KEYBOARD) {
        edits.on_screen_keyboard();
    }
    let Edits { added, changed, .. } = edits;
    if !added.is_empty() {
        let block = format!("\n-- accessibility (ostrobar-rs setup)\n{}\n", added.join("\n"));
        run.offer("accessibility_3", &file, &block)?;
    }
    run.offer_lines("accessibility_3", &file, changed, ("do_it", true))
}

/// What becomes of `hyprland.lua`, one aid after the other. What's there already is said.
struct Edits<'a> {
    run: &'a Run,
    lua: &'a str,
    /// For its end.
    added: Vec<String>,
    changed: Vec<Pair>,
}

impl Edits<'_> {
    fn is_there(&self, key: &str) {
        println!("  ✓ {}", self.run.t(key, &[("name", "hyprland.lua".into())]));
    }

    /// That value, unless the one it has will do.
    fn variable(&mut self, name: &str, wanted: &str, will_do: impl Fn(&str) -> bool) {
        match lua::variable(self.lua, name) {
            None => self.added.push(format!("hl.env(\"{name}\", \"{wanted}\")")),
            Some((_, now)) if will_do(now) => {}
            Some((line, now)) => self.changed.push(lua::other_value(line, now, wanted)),
        }
    }

    /// With the config's own name for Super, if it has one. A key that's taken is said, and left as it is.
    fn bind(&mut self, key: &str, action: &str) {
        if what_runs(self.lua, key).is_some() {
            let values = [("key", key.into()), ("name", "hyprland.lua".into())];
            println!("  {}", self.run.t("key_is_taken_in", &values));
            return;
        }
        let keys = binds::in_lua(key);
        let has_name = lua::code(self.lua).any(|line| line.trim_start().starts_with("local mainMod"));
        let keys = match keys.strip_prefix("SUPER").filter(|_| has_name) {
            Some(others) => format!("mainMod .. \"{others}\""),
            None => format!("\"{keys}\""),
        };
        self.added.push(format!("hl.bind({keys}, {action})"));
    }

    /// The one that programs open, and the one its key opens.
    fn terminal(&mut self, wanted: &str) {
        match lua::variable(self.lua, "TERMINAL") {
            Some((_, now)) if program(now) == wanted => {
                let values = [("name", "hyprland.lua".into()), ("cur", now.into())];
                println!("  ✓ {}", self.run.t("sets_the_terminal_already", &values));
            }
            _ => self.variable("TERMINAL", wanted, |_| false),
        }
        if lua::setting(self.lua, TERMINAL_NAME).is_some_and(|(_, _, opened)| !is_readable(opened)) {
            self.changed.extend(lua::with(self.lua, TERMINAL_NAME, &format!("\"{wanted}\"")));
        }
    }

    fn screen_reader(&mut self) {
        if lua::starts(self.lua, ORCA) {
            return self.is_there("starts_orca_already");
        }
        self.added.push(lua::at_login("the screen reader", &[ORCA]).trim().into());
        self.bind(ORCA_KEY, &format!("hl.dsp.exec_cmd(\"pkill -x {ORCA} || {ORCA}\")"));
    }

    fn zoom(&mut self) {
        if lua::says(self.lua, ZOOMS) {
            return self.is_there("has_zoom_keys_already");
        }
        self.added.push(format!(
            "local function zoom(f) hl.config({{ cursor = {{ {ZOOMS} = math.max(1, math.min(10, f)) }} }}) end"
        ));
        // GNOME's keys for it. (On many layouts = takes Shift: + does too.)
        let now = format!("hl.get_config(\"cursor.{ZOOMS}\")");
        self.bind(ZOOM_KEY, &format!("function () zoom({now} > 1 and 1 or 2) end"));
        for (key, sign) in [("Super+Alt+=", '+'), ("Super+Alt++", '+'), ("Super+Alt+-", '-')] {
            self.bind(key, &format!("function () zoom({now} {sign} 0.5) end, {{ repeating = true }}"));
        }
    }

    fn cursor(&mut self) {
        for size in CURSOR_SIZES {
            self.variable(size, &CURSOR_SIZE.to_string(), is_large);
        }
    }

    fn still(&mut self) {
        if is_still(self.lua) {
            return self.is_there("has_the_animations_off_already");
        }
        self.added.push("hl.config({ animations = { enabled = false } })".into());
    }

    fn on_screen_keyboard(&mut self) {
        if lua::starts(self.lua, ON_SCREEN) {
            return self.is_there("starts_the_on_screen_keyboard_already");
        }
        self.added.push(lua::at_login("the on-screen keyboard", &[ON_SCREEN]).trim().into());
        if let Some(method) = session::installed_method() {
            println!(
                "  {}",
                self.run.t("is_installed_too_hyprland_lets_one", &[("im", method.title.into())])
            );
        }
    }
}

/// Whether the animations are off, on one line or in a block of their own.
fn is_still(lua: &str) -> bool {
    let bare = lua::bare(lua);
    let mut blocks = bare.split("animations={").skip(1);
    blocks.any(|block| block.split('}').next().is_some_and(|block| block.contains("enabled=false")))
}

/// Where the user logs in, and this may run before there's a desktop.
fn on_the_console(run: &Run) {
    if !has_program("systemctl") {
        return;
    }
    if succeeds(&["systemctl", "is-enabled", CONSOLE]) {
        println!("  ✓ {}", run.t("espeakup_reads_the_text_console_the", &[]));
    } else if run.dry {
        println!("  {}", run.t("the_text_console_espeakup_started_at", &[]));
    } else if run.ask(&format!("\n  {}", run.t("speech_on_the_text_console_too", &[])), true)
        && run.command(&["sudo", "systemctl", "enable", "--now", CONSOLE])
    {
        println!("  {}", run.t("off_again_sudo_systemctl_disable_now", &[]));
    }
}

/// GNOME's settings, which GTK, Qt, Orca and squeekboard read.
fn in_the_desktop(run: &mut Run, access: &Access) {
    if !has_program("gsettings") {
        return;
    }
    let size = CURSOR_SIZE.to_string();
    let all = [
        (READER, APPLICATIONS, "screen-reader-enabled", "true"),
        (READER, INTERFACE, "toolkit-accessibility", "true"),
        (KEYBOARD, APPLICATIONS, "screen-keyboard-enabled", "true"),
        (LARGE_TEXT, INTERFACE, "text-scaling-factor", "1.25"),
        (CONTRAST, "org.gnome.desktop.a11y.interface", "high-contrast", "true"),
        (STILL, INTERFACE, "enable-animations", "false"),
        (CURSOR, INTERFACE, "cursor-size", size.as_str()),
    ];
    let wanted = all.into_iter().filter(|(need, ..)| access.has(need));
    let others: Vec<_> = wanted
        .filter_map(|(_, schema, key, value)| {
            let now = crate::changes::setting(schema, key)?;
            (now != value).then_some((schema, key, now, value))
        })
        .collect();
    if others.is_empty() {
        println!("  ✓ {}", run.t("the_gnome_accessibility_settings_are_set", &[]));
        return;
    }
    println!("\n  {}", run.t("the_settings_gtk_and_qt_apps", &[]));
    for (schema, key, now, value) in &others {
        println!("    {schema} {key}: {now} → {}", run.bold_text(value));
    }
    if run.may(&format!("  {}", run.t("set_them", &[])), true) {
        for (schema, key, _, value) in others {
            run.set("accessibility_3", schema, key, value);
        }
        println!("  {}", run.t("set", &[]));
    }
}

/// It shows its pages to a screen reader only with a flag.
fn in_chromium(run: &mut Run) -> Result<(), String> {
    let (program, file, flag) = CHROMIUM;
    if !has_program(program) {
        return Ok(());
    }
    let file = run.config_folder().join(file);
    if folders::read(&file).ok().flatten().is_some_and(|text| text.contains(flag)) {
        println!("  ✓ {}", run.t("chromium_shows_its_pages_to_the", &[]));
        return Ok(());
    }
    let path = [("home_path", run.short(&file).into())];
    if run.dry {
        println!("  {}", run.t("chromium_force_renderer_accessibility_in_dry", &path));
    } else if run.ask(&format!("\n  {}", run.t("chromium_shows_its_pages_to_a", &path)), true) {
        run.add("Chromium", &file, &format!("{flag}\n"))?;
    }
    Ok(())
}

/// The keys to begin with, said last: a console reader reads them before the desktop comes.
pub fn keys_to_begin_with(run: &Run, access: &Access) {
    if !access.has(READER) {
        return;
    }
    println!("\n{}: {}", run.bold("with_the_screen_reader"), run.t("in_hyprland_orca_starts_by_itself", &[]));
    println!("  {}", run.t("super_b_the_bar_between_the", &[]));
    let lua = hyprland::text(run);
    // (one that was taken does something else)
    let is_its =
        |key: &str, what: &str| run.dry || what_runs(&lua, key).is_some_and(|does| does.contains(what));
    if let Some(key) = terminal_key(&lua) {
        println!("  {}", run.t("a_terminal", &[("term", key.into())]));
    }
    if is_its(ORCA_KEY, ORCA) {
        println!("  {}", run.t("super_alt_s_orca_off_and", &[]));
    }
    if access.has(ZOOM) && is_its(ZOOM_KEY, "zoom") {
        println!("  {}", run.t("super_alt_8_zoom_on_and", &[]));
    }
}

/// What that key does in the config, if it's taken.
fn what_runs(lua: &str, key: &str) -> Option<String> {
    let key = Key::written(key)?;
    let is_it = |bind: &binds::InFile| Key::written(&bind.key).as_ref() == Some(&key);
    binds::in_file(lua).into_iter().find(is_it).map(|bind| bind.does)
}

/// "Super+Q": the key that opens the config's terminal.
fn terminal_key(lua: &str) -> Option<String> {
    let (_, _, terminal) = lua::setting(lua, TERMINAL_NAME)?;
    binds::in_file(lua).into_iter().find(|bind| bind.does == terminal).map(|bind| bind.shown)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_config_says() {
        assert!(!is_large("24") && is_large("64") && !is_large("big"));
        assert!(is_readable("gnome-terminal --wait") && !is_readable("kitty") && !is_readable(""));
        assert!(is_still("hl.config({\n  animations = {\n    enabled = false,\n  },\n})"));
        assert!(!is_still("animations = { enabled = true }, blur = { enabled = false }"));
        assert!(!is_still("-- animations = { enabled = false }"));
    }

    #[test]
    fn the_key_that_opens_the_terminal() {
        let its = |bind: &str| {
            terminal_key(&format!("local mainMod = \"SUPER\"\nlocal terminal = \"kitty\"\n{bind}\n"))
        };
        assert_eq!(
            its("hl.bind(mainMod .. \" + Q\", hl.dsp.exec_cmd(terminal))").as_deref(),
            Some("Super+Q")
        );
        assert_eq!(
            its("hl.bind(\"SUPER + SHIFT + return\", hl.dsp.exec_cmd(terminal))").as_deref(),
            Some("Super+Shift+Enter")
        );
        assert_eq!(its("-- hl.bind(mainMod .. \" + Q\", hl.dsp.exec_cmd(terminal))"), None);
    }

    #[test]
    fn the_theme_with_high_contrast() {
        let access = Access { needs: [CONTRAST.to_owned()].into(), ..Access::default() };
        assert_eq!(access.theme("nord/light"), "highcontrast/light");
        assert_eq!(access.theme("nord/dark"), "highcontrast/dark");
        assert_eq!(access.theme("highcontrast/light"), "highcontrast/light");
        assert_eq!(Access::default().theme("nord/light"), "nord/light");
    }
}
