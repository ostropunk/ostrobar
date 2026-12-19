//! The set-up as it's used: its questions answered, in a home folder that's made up. pacman and sudo are stand-ins that write
//! down what they're told, and nothing else is on the PATH.

#![allow(clippy::unwrap_used, clippy::panic)]

use ostrobar_core::text;
use serde_json::{Value as Json, json};
use std::{
    fs,
    io::Write,
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const LUA: &str = "-- mine\nhl.on(\"hyprland.start\", function ()\n    hl.exec_cmd(\"waybar\")\nend)\n";

struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Self {
        let home = Self(std::env::temp_dir().join(format!("ostrobar-set-up-{name}-{}", std::process::id())));
        _ = fs::remove_dir_all(&home.0);
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
        fs::create_dir_all(home.0.join("shipped/pills")).unwrap();
        for one in
            ["config.default.json", "languages", "themes", "keys", "theming", "pills/clock", "pills/settings"]
        {
            symlink(repo.join(one), home.0.join("shipped").join(one)).unwrap();
        }
        home.write(
            "shipped/pills.json",
            r#"{ "weather": { "package": "ostrobar-rs-weather", "needs": ["cliphist"], "title": { "en": "Weather", "sv": "Väder" }, "about": { "en": "The weather." },
                 "gives": { "en": "The weather for the automations." }, "extras": { "weather.now": { "en": "The weather now." } } },
                "mail": { "package": "ostrobar-rs-mail", "needs": ["aerc"], "title": { "en": "Mail" }, "about": { "en": "Mails." }, "extras": {} } }"#,
        );
        // (those that aren't installed: the packages of the bar's)
        home.program(
            "pacman",
            "[ \"$1\" = -T ] || exit 0; shift; for p; do case $p in ostrobar-rs-*) echo $p;; esac; done",
        );
        home.program("sudo", &format!("echo \"$@\" >>'{}'", home.0.join("sudo").display()));
        // (with a login screen that isn't ours to change, and an editor)
        home.program("systemctl", "echo gdm.service");
        home.program("nano", "exit 0");
        home
    }

    fn program(&self, name: &str, does: &str) {
        self.write(&format!("bin/{name}"), &format!("#!/bin/sh\n{does}\n"));
        fs::set_permissions(self.0.join("bin").join(name), fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn write(&self, file: &str, text: &str) {
        let file = self.0.join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    fn text(&self, file: &str) -> String {
        fs::read_to_string(self.0.join(file)).unwrap_or_default()
    }

    fn config(&self) -> Json {
        text::read(&self.text(".config/ostrobar/config.json")).unwrap()
    }

    /// What it says, with these answers; after the last, the input ends.
    fn run(&self, given: &[&str], answers: &[&str]) -> String {
        let mut set_up = Command::new(env!("CARGO_BIN_EXE_ostrobar-setup"));
        set_up.args(given).env_clear().env("HOME", &self.0).env("PATH", self.0.join("bin"));
        set_up
            .env("OSTROBAR_SHIPPED", self.0.join("shipped"))
            .env("LANG", "sv_SE.UTF-8")
            .env("XDG_RUNTIME_DIR", self.0.join("run"));
        let mut set_up =
            set_up.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        // (one that stops early doesn't read them all)
        _ = set_up
            .stdin
            .take()
            .unwrap()
            .write_all(answers.iter().map(|a| format!("{a}\n")).collect::<String>().as_bytes());
        let said = set_up.wait_with_output().unwrap();
        assert_eq!(String::from_utf8_lossy(&said.stderr), "");
        String::from_utf8(said.stdout).unwrap()
    }

    /// The number a thing has in the list after that heading.
    fn number(said: &str, after: &str, what: &str) -> String {
        let list = said.split_once(after).unwrap_or_else(|| panic!("no {after}: {said}")).1;
        let line =
            list.lines().find(|line| line.contains(what)).unwrap_or_else(|| panic!("no {what}: {list}"));
        line.split_whitespace().next().unwrap().into()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        _ = fs::remove_dir_all(&self.0);
    }
}

/// Every file below, with what's in it.
fn files(folder: &Path) -> Vec<(PathBuf, String)> {
    let mut all = Vec::new();
    for one in fs::read_dir(folder).into_iter().flatten().flatten().map(|f| f.path()) {
        if one.is_dir() {
            all.extend(files(&one));
        } else {
            all.push((one.clone(), fs::read_to_string(&one).unwrap()));
        }
    }
    all.sort();
    all
}

#[test]
fn tried_it_changes_nothing() {
    let home = Home::new("dry");
    home.write(".config/hypr/hyprland.lua", LUA);
    let before = files(&home.0.join(".config"));
    let said = home.run(&["--dry-run"], &[]);
    assert_eq!(files(&home.0.join(".config")), before);
    assert!(!home.0.join(".local").exists() && !home.0.join("sudo").exists(), "{said}");
    assert!(
        said.contains("Väder") && said.contains("$ sudo pacman -S --needed"),
        "in the system's language: {said}"
    );
    assert!(said.contains("+ ") && said.contains("\"language\": \"sv\""), "{said}");
}

#[test]
fn a_bar_is_made_and_taken_back() {
    let home = Home::new("made");
    home.write(".config/hypr/hyprland.lua", LUA);
    let seen = home.run(&["--dry-run"], &[]);
    let english = Home::number(&seen, "Språket", "English");
    let nord = Home::number(&seen, "2. ", "nord/dark");
    // the language; no pill, then the clock and one that isn't there; the weather for what it gives; no extras but the
    // first; the theme; cards on hover; vim's keys; the config; the packages; waybar out; the bar; its keys
    let answers =
        [&english, "n", "1 99", "", "1", "", "n", "1", "", "", &nord, "n", "y", "y", "y", "y", "", ""];
    let said = home.run(&[], &answers);
    assert!(said.contains("not a number in the list"), "in the language that was chosen: {said}");
    let config = home.config();
    assert_eq!((&config["theme"], &config["hoverPeek"]), (&json!("nord/dark"), &json!(false)), "{said}");
    assert_eq!(
        (&config["keyboardVim"], &config["language"]),
        (&json!(true), &json!("en")),
        "not the system's, so it's said"
    );
    assert_eq!(config["bar"]["center"], json!([{ "clock": ["clock"], "anchor": true }]), "{config}");
    assert_eq!(config["services"], json!(["weather"]));
    assert_eq!(config["extras"].as_object().unwrap().len(), 1, "{}", config["extras"]);
    assert_eq!(home.text("sudo"), "pacman -S --needed ostrobar-rs-weather\n");
    let lua = home.text(".config/hypr/hyprland.lua");
    assert!(
        lua.contains("\n    -- hl.exec_cmd(\"waybar\")\n")
            && lua.contains("pcall(dofile, os.getenv(\"HOME\")"),
        "{lua}"
    );
    assert_eq!(lua.matches("hl.on(\"hyprland.start\"").count(), 2, "{lua}");

    // once more, Enter all the way: it's all there
    let (before, said) = (files(&home.0.join(".config")), home.run(&[], &[]));
    assert_eq!(files(&home.0.join(".config")), before, "{said}");
    assert!(said.contains("Your config: nothing to change."), "{said}");

    home.write(".config/hypr/hyprland.lua", &format!("{lua}-- later\n"));
    let said = home.run(&["--undo"], &[]);
    assert_eq!(home.text(".config/hypr/hyprland.lua"), format!("{LUA}-- later\n"), "{said}");
    assert!(!home.0.join(".config/ostrobar").exists(), "{said}");
    assert!(home.run(&["--undo"], &[]).lines().count() == 1, "there's nothing left to take back");
}

#[test]
fn the_users_config_keeps_what_isnt_asked_about() {
    let home = Home::new("kept");
    let own = "// mine\n{\n    // big\n    \"look\": { \"radius\": 12 },\n    \"theme\": \"nord/dark\",\n    \"bar\": { \"left\": [{ \"clock\": { \"ringFor\": 30 } }, \"mine\"] },\n    \"extras\": { \"clock.alarm\": true, \"other.x\": true }\n}\n";
    home.write(".config/ostrobar/config.json", own);
    home.write(".config/ostrobar/pills/mine/pill", "");
    // (Enter for the language: Swedish; ⚙ put on the bar; the rest as it is)
    let seen = home.run(&["--dry-run"], &[]);
    let gear = Home::number(&seen, "1. ", "Inställningar");
    home.run(&[], &["", &gear, "", "", "", "", "", "", "", "j"]);
    let new = home.text(".config/ostrobar/config.json");
    assert!(new.contains("// big\n    \"look\": { \"radius\": 12 },"), "{new}");
    let config = home.config();
    assert_eq!(config["bar"]["left"], json!([{ "clock": { "ringFor": 30 } }, "mine"]));
    assert_eq!(config["bar"]["right"], json!([{ "session": ["settings"] }]));
    assert_eq!(
        (&config["language"], &config["extras"]),
        (&json!("sv"), &json!({ "clock.alarm": true, "other.x": true }))
    );
    home.run(&["--undo"], &[]);
    assert_eq!(home.text(".config/ostrobar/config.json"), own);
}

#[test]
fn a_broken_config_is_left_or_put_right() {
    let home = Home::new("broken");
    let broken = "{\n    \"theme\": \"nord/dark\"\n    \"language\": \"en\"\n}\n";
    home.write(".config/ostrobar/config.json", broken);
    let said = home.run(&[], &[]);
    assert_eq!(home.text(".config/ostrobar/config.json"), broken, "{said}");
    assert!(said.contains('2') && !said.contains("1. "), "where, and no further: {said}");
    home.write(".local/state/ostrobar-rs/config.last-good.json", "{ \"theme\": \"nord/dark\" }\n");
    home.run(&[], &["1", "j", "", "", "", "", "", "", "", "n"]);
    assert_eq!(home.text(".config/ostrobar/config.json"), "{ \"theme\": \"nord/dark\" }\n");
}

#[test]
fn the_apps_get_their_line() {
    let home = Home::new("apps");
    for program in ["kitty", "hyprctl", "hyprpaper", "hyprlock", "cava", "nvim", "qutebrowser", "swayimg"] {
        home.program(program, "exit 0");
    }
    let absent = "[ \"$1\" = -T ] || exit 0; shift; for p; do case $p in firefox|qt5ct) echo $p;; esac; done";
    home.program("pacman", absent);
    home.write(".config/hypr/hyprland.lua", LUA);
    home.write(".config/kitty/kitty.conf", "font_size 12");
    home.write(".config/cava/config", "[color]\nforeground = red\n");
    let before = files(&home.0.join(".config"));
    let seen = home.run(&["--dry-run"], &[]);
    assert_eq!(files(&home.0.join(".config")), before, "{seen}");
    assert!(seen.contains("theme = 'ostrobar'"), "cava's is said: {seen}");
    let number = |what: &str| Home::number(&seen, "\n2. ", what);
    let is_on = |what: &str| {
        let list = seen.split_once("\n2. ").unwrap().1;
        list.lines().find(|line| line.contains(what)).unwrap().contains("[x]")
    };
    assert!(is_on("kitty") && is_on("uspekaren") && !is_on("Firefox"), "{seen}");

    // the language, the pills, extras; Firefox too, and not Hyprland's borders; the theme, hover, vim; the config and the
    // packages; not waybar, the bar or its keys; all of the apps' lines
    let switched = format!("{} {}", number("Firefox"), number("Hyprlands"));
    let answers = ["", "", "", &switched, "", "", "", "", "j", "j", "n", "n", "n", "a"];
    let said = home.run(&[], &answers);
    let config = home.config();
    assert_eq!(
        config["themeApps"],
        json!({ "cursor": true, "hyprland": false }),
        "only what's other: {said}"
    );
    let asked = home.text("sudo");
    assert!(asked.contains(" firefox") && !asked.contains("hyprpaper"), "{asked}");
    let text = home.text(".config/kitty/kitty.conf");
    assert!(text.starts_with("font_size 12\n") && text.contains("theme/kitty.conf\n"), "{text}");
    let lua = home.text(".config/hypr/hyprland.lua");
    assert!(lua.contains("ostrobar-cursor") && lua.contains("hl.exec_cmd(\"hyprpaper\")"), "{lua}");
    assert!(!lua.contains("theme/hyprland.lua") && !lua.contains("ostrobar-rs\")"), "{lua}");
    let lock = home.text(".config/hypr/hyprlock.conf");
    assert!(lock.contains("theme/hyprlock.conf\n") && !lock.contains("state/ostrobar/"), "{lock}");
    assert!(home.text(".config/hypr/hyprpaper.conf").contains("splash = false"));
    let qute = home.text(".config/qutebrowser/config.py");
    assert!(
        qute.contains("config.load_autoconfig()") && qute.contains("if os.path.exists(_theme):"),
        "{qute}"
    );
    assert_eq!(home.text(".config/cava/config"), "[color]\nforeground = red\n", "the user's own colours");
    assert!(!home.0.join(".config/swayimg").exists() && !home.0.join(".config/nvim").exists());

    // again: nothing more is added
    let before = files(&home.0.join(".config"));
    let said = home.run(&[], &["", "", "", "", "", "", "", "n", "n", "n", "a"]);
    assert_eq!(files(&home.0.join(".config")), before, "{said}");
    home.run(&["--undo"], &[]);
    assert_eq!(home.text(".config/kitty/kitty.conf"), "font_size 12");
    assert_eq!(home.text(".config/hypr/hyprland.lua"), LUA);
    assert!(
        !home.0.join(".config/qutebrowser").exists() && !home.0.join(".config/hypr/hyprlock.conf").exists()
    );
}

#[test]
fn keys_that_are_in_the_way_are_the_bars() {
    let home = Home::new("keys");
    let binds = "local mod = \"SUPER\"\n\
        hl.bind(mod .. \" + B\", hl.dsp.exec_cmd(\"qs -p ~/.config/quickshell/ostrobar ipc call bar nav\"))\n\
        hl.bind(\"SUPER + Q\", hl.dsp.exec_cmd(\"kitty\"))\n\
        pcall(dofile, os.getenv(\"HOME\") .. \"/.local/state/ostrobar/keys/hyprland.lua\")\n";
    home.write(".config/hypr/hyprland.lua", binds);
    // the language, the pills, extras, apps, theme, hover, vim, config, packages, the bar; then no line for its keys
    let start = ["", "", "", "", "", "", "", "", "", ""];
    home.run(&[], &[&start[..], &["n"]].concat());
    let lua = home.text(".config/hypr/hyprland.lua");
    assert!(lua.starts_with(binds), "without the bar's own, the keys stay: {lua}");
    home.run(&["--undo"], &[]);
    assert_eq!(home.text(".config/hypr/hyprland.lua"), binds);

    let said = home.run(&[], &[]);
    let lua = home.text(".config/hypr/hyprland.lua");
    let lines: Vec<_> = lua.lines().collect();
    assert!(
        lines[1].starts_with("-- hl.bind(mod") && lines[1].ends_with("(the bar's now: bar.nav)"),
        "{said}"
    );
    assert!(lines[2].starts_with("hl.bind(") && lines[3].starts_with("-- pcall("), "{lua}");
    home.run(&["--undo"], &[]);
    assert_eq!(home.text(".config/hypr/hyprland.lua"), binds);

    // one that does something else is the user's, unless they say so
    let other = "hl.bind(\"SUPER + B\", hl.dsp.exec_cmd(\"firefox\"))\n";
    home.write(".config/hypr/hyprland.lua", other);
    let said = home.run(&[], &[]);
    assert!(said.contains("firefox") && home.text(".config/hypr/hyprland.lua").starts_with(other), "{said}");
}

#[test]
fn the_clipboard_the_input_method_and_the_notifications() {
    let home = Home::new("session");
    for program in ["cliphist", "fcitx5"] {
        home.program(program, "exit 0");
    }
    // another program has the notifications: this test
    home.program("busctl", &format!("echo u {}", std::process::id()));
    home.program("kill", &format!("echo \"$@\" >>'{}'", home.0.join("killed").display()));
    home.write(".config/ostrobar/pills/bell/pill", "");
    home.write(
        ".config/ostrobar/pills/bell/BellConfig.json",
        "{ \"takes\": [\"org.freedesktop.Notifications\"] }",
    );
    home.write(".config/ostrobar/config.json", "{ \"bar\": { \"left\": [\"weather\", \"bell\"] } }\n");
    let lua = "-- hl.env(\"QT_IM_MODULES\", \"x\")\n";
    home.write(".config/hypr/hyprland.lua", lua);
    home.write(".cache/cliphist/db", "what was copied");
    let said = home.run(&[], &[]);
    let new = home.text(".config/hypr/hyprland.lua");
    assert_eq!(new.matches("--watch cliphist store").count(), 2, "{said}");
    assert!(new.contains("\"wayland;fcitx\"") && new.contains("hl.exec_cmd(\"fcitx5 -d\")"), "{new}");
    let ram = home.0.join("run/cliphist/db");
    let place = format!("db-path {}\n", ram.display());
    assert!(home.text(".config/cliphist/config").ends_with(&place), "{said}");
    assert_eq!(home.text(".cache/cliphist/db"), "what was copied", "Enter deletes nothing");
    assert!(
        said.contains(&format!("process {}", std::process::id())) && !home.0.join("killed").exists(),
        "{said}"
    );

    // again: nothing's added; now the history is moved, and the other program stopped
    let said = home.run(&[], &[]);
    assert_eq!(home.text(".config/hypr/hyprland.lua"), new, "{said}");
    // (a "yes" to everything that's asked after the pills, the extras, the apps and the theme)
    let said = home.run(&[], &[&[""; 7][..], &["j"; 12]].concat());
    assert_eq!(home.text("run/cliphist/db"), "what was copied", "{said}");
    assert_eq!(fs::metadata(&ram).unwrap().permissions().mode() & 0o777, 0o600);
    assert!(!home.0.join(".cache/cliphist").exists(), "{said}");
    assert_eq!(home.text("killed"), format!("{}\n", std::process::id()));
}

#[test]
fn how_hyprland_starts() {
    let home = Home::new("login");
    home.program("start-hyprland", "exit 0");
    home.program("localectl", "echo '    VC Keymap: sv-latin1'; echo '   X11 Layout: (unset)'");
    let question = "Använda den?";

    // another login screen is left alone
    let said = home.run(&["--dry-run"], &[]);
    assert!(
        !said.contains(question) && !said.contains("install.sh") && !said.contains("/dev/tty1"),
        "{said}"
    );

    // none: SDDM, with the keyboard of the console
    home.program("systemctl", "echo display-manager.service");
    let said = home.run(&[], &[]);
    assert!(said.contains(question) && said.contains("sudo reboot"), "{said}");
    let told = home.text("sudo");
    let at = |what: &str| told.find(what).unwrap_or_else(|| panic!("no {what}: {told}"));
    assert!(at("pacman -S --needed sddm") < at("apps/sddm/install.sh"), "{told}");
    assert!(at("apps/sddm/install.sh") < at("systemctl enable sddm.service"), "{told}");
    assert!(at("localectl set-x11-keymap se pc105") > 0, "{told}");
    assert!(!home.0.join(".bash_profile").exists(), "{said}");

    // not wanted in the theme: the first console, once
    home.write(".config/ostrobar/config.json", "{ \"themeApps\": { \"sddm\": false } }\n");
    home.write(".bash_profile", "# mine\n");
    let said = home.run(&[], &[]);
    assert!(!said.contains(question), "{said}");
    let profile = home.text(".bash_profile");
    assert!(profile.starts_with("# mine\n") && profile.contains("exec start-hyprland"), "{profile}");
    assert!(said.contains("(exit)") && !said.contains("sudo reboot"), "{said}");
    home.run(&[], &[]);
    assert_eq!(home.text(".bash_profile"), profile);
}
