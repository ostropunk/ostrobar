//! Tests that run the whole set-up as a user would, with answers to its questions, in a temporary home
//! folder. pacman and sudo are replaced by scripts that record what they are asked to do, and only such
//! scripts are on the PATH.

#![allow(clippy::unwrap_used, clippy::panic)]

use ostrobar_core::text;
use serde_json::{Value as Json, json};
use std::{
    fs,
    io::Write,
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

const LUA: &str = "-- mine\nhl.on(\"hyprland.start\", function ()\n    hl.exec_cmd(\"waybar\")\nend)\n";

struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Self {
        let home = Self(std::env::temp_dir().join(format!("ostrobar-set-up-{name}-{}", std::process::id())));
        _ = fs::remove_dir_all(&home.0);
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
        fs::create_dir_all(home.0.join("shipped/pills")).unwrap();
        for one in [
            "config.default.json",
            "languages",
            "themes",
            "keys",
            "theming",
            "capture",
            "pills/clock",
            "pills/settings",
        ] {
            symlink(repo.join(one), home.0.join("shipped").join(one)).unwrap();
        }
        home.write(
            "shipped/pills.json",
            r#"{ "weather": { "package": "ostrobar-weather", "needs": ["cliphist"], "title": { "en": "Weather", "sv": "Väder" }, "about": { "en": "The weather." },
                 "gives": { "en": "The weather for the automations." }, "extras": { "weather.now": { "en": "The weather now." } } },
                "mail": { "package": "ostrobar-mail", "needs": ["aerc"], "title": { "en": "Mail" }, "about": { "en": "Mails." }, "extras": {} } }"#,
        );
        // The packages that aren't installed are the bar's own.
        home.program(
            "pacman",
            "[ \"$1\" = -T ] || exit 0; shift; for p; do case $p in ostrobar-*) echo $p;; esac; done",
        );
        home.program("sudo", &format!("echo \"$@\" >>'{}'", home.0.join("sudo").display()));
        // There is a login screen that isn't SDDM, which the set-up has to leave alone, and a text editor.
        home.program("systemctl", "[ \"$1\" = show ] && echo gdm.service");
        home.program("nano", "exit 0");
        home.program("timeout", "shift; exec \"$@\"");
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

    /// Runs the set-up with these answers and returns what it printed. The input ends after the last answer.
    fn run(&self, given: &[&str], answers: &[&str]) -> String {
        self.run_with(&[], given, answers)
    }

    fn run_with(&self, env: &[(&str, &str)], given: &[&str], answers: &[&str]) -> String {
        let said = self.output(env, given, answers);
        assert_eq!(String::from_utf8_lossy(&said.stderr), "");
        String::from_utf8(said.stdout).unwrap()
    }

    /// Runs the set-up as [`Home::run`] does, but also returns a run that failed.
    fn output(&self, env: &[(&str, &str)], given: &[&str], answers: &[&str]) -> Output {
        let mut set_up = Command::new(env!("CARGO_BIN_EXE_ostrobar-setup"));
        set_up.args(given).env_clear().env("HOME", &self.0).env("PATH", self.0.join("bin"));
        set_up.envs(env.iter().copied());
        set_up
            .env("OSTROBAR_SHIPPED", self.0.join("shipped"))
            .env("LANG", "sv_SE.UTF-8")
            .env("XDG_RUNTIME_DIR", self.0.join("run"));
        let mut set_up =
            set_up.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        // A run that stops early doesn't read all the answers, so a failure here doesn't matter.
        _ = set_up
            .stdin
            .take()
            .unwrap()
            .write_all(answers.iter().map(|a| format!("{a}\n")).collect::<String>().as_bytes());
        set_up.wait_with_output().unwrap()
    }

    /// Returns the number of an item in the list that comes after a heading.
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

/// Returns every file in a folder and its subfolders, with its text.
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
    // The answers are, in order: the language; no accessibility aids; no pills, then the clock and a number
    // that isn't in the list; the weather for its services; no extras, then the first one; the apps as they
    // are; the theme; no cards on hover; the vim keys; write the config; install the packages; comment out
    // waybar; start the bar at login; load its keys.
    let answers =
        [&english, "", "n", "1 99", "", "1", "", "n", "1", "", "", &nord, "n", "y", "y", "y", "y", "", ""];
    // The answer "?" shows the lines in the file, and then the question comes again.
    let answers = [&answers[..14], &["?"], &answers[14..]].concat();
    let said = home.run(&[], &answers);
    assert!(said.contains("isn't in the list"), "in the language that was chosen: {said}");
    let step = said.split_once("\n3. ").unwrap().1.split_once("\n4. ").unwrap().0;
    let (words, lines) = step.split_once("The lines in the file:").unwrap_or_else(|| panic!("{step}"));
    let words: Vec<_> = words.lines().filter_map(|line| line.trim().strip_prefix("• ")).collect();
    for one in [
        "The language: English",
        "The theme: nord/dark",
        "Cards only open when you click",
        "h, j, k and l work as arrows",
    ] {
        assert!(words.contains(&one), "no {one}: {step}");
    }
    assert!(words.iter().any(|one| one.starts_with("Run in the background: ")), "{step}");
    assert!(!words.iter().any(|one| one.starts_with("The setting")), "each has words: {step}");
    assert!(lines.contains("+ ") && lines.contains("\"nord/dark\""), "{step}");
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
    assert_eq!(home.text("sudo"), "pacman -S --needed ostrobar-weather\n");
    let lua = home.text(".config/hypr/hyprland.lua");
    assert!(
        lua.contains("\n    -- hl.exec_cmd(\"waybar\")\n")
            && lua.contains("pcall(dofile, os.getenv(\"HOME\")"),
        "{lua}"
    );
    assert_eq!(lua.matches("hl.on(\"hyprland.start\"").count(), 2, "{lua}");

    // A second run, with Enter for every question, changes nothing, because everything is there.
    let (before, said) = (files(&home.0.join(".config")), home.run(&[], &[]));
    assert_eq!(files(&home.0.join(".config")), before, "{said}");
    assert!(said.contains("Your settings don't need to change."), "{said}");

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
    // Enter for the language, which gives Swedish. Then ⚙ is put on the bar, and the rest stays as it is.
    let seen = home.run(&["--dry-run"], &[]);
    let gear = Home::number(&seen, "1. ", "Inställningar");
    home.run(&[], &["", "", &gear, "", "", "", "", "", "", "", "j"]);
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
    home.write(".local/state/ostrobar/config.last-good.json", "{ \"theme\": \"nord/dark\" }\n");
    home.run(&[], &["1", "j", "", "", "", "", "", "", "", "", "n"]);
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

    // The answers are, in order: the language, the aids, the pills and the extras as they are; Firefox added
    // and Hyprland's borders removed; the theme, the hover and the vim keys as they are; yes to the config
    // and the packages; no to waybar, the bar and its keys; the lines for all the apps.
    let switched = format!("{} {}", number("Firefox"), number("Hyprlands"));
    let answers = ["", "", "", "", &switched, "", "", "", "", "j", "j", "n", "n", "n", "a"];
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
    assert!(!lua.contains("theme/hyprland.lua") && !lua.contains("ostrobar\")"), "{lua}");
    let lock = home.text(".config/hypr/hyprlock.conf");
    assert!(
        lock.contains("theme/hyprlock.conf\n") && lock.matches("theme/hyprlock.conf").count() == 1,
        "{lock}"
    );
    assert!(home.text(".config/hypr/hyprpaper.conf").contains("splash = false"));
    let qute = home.text(".config/qutebrowser/config.py");
    assert!(
        qute.contains("config.load_autoconfig()") && qute.contains("if os.path.exists(_theme):"),
        "{qute}"
    );
    assert_eq!(home.text(".config/cava/config"), "[color]\nforeground = red\n", "the user's own colours");
    assert!(!home.0.join(".config/swayimg").exists() && !home.0.join(".config/nvim").exists());

    // A second run adds nothing more.
    let before = files(&home.0.join(".config"));
    let said = home.run(&[], &["", "", "", "", "", "", "", "", "n", "n", "n", "a"]);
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
        hl.bind(mod .. \" + B\", hl.dsp.exec_cmd(\"ostrobar bar nav\"))\n\
        hl.bind(\"SUPER + Q\", hl.dsp.exec_cmd(\"kitty\"))\n\
        pcall(dofile, os.getenv(\"HOME\") .. \"/.local/state/ostrobar/keys/hyprland.lua\")\n";
    home.write(".config/hypr/hyprland.lua", binds);
    // Enter for the language, the aids, the pills, the extras, the apps, the theme, the hover, the vim keys,
    // the config, the packages and the bar. Then no to the line that loads its keys.
    let start = [""; 11];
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
    assert!(lines[2].starts_with("hl.bind(") && lines[3].starts_with("pcall("), "{lua}");
    home.run(&["--undo"], &[]);
    assert_eq!(home.text(".config/hypr/hyprland.lua"), binds);

    // A key that does something else belongs to the user, and is only changed if they agree.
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
    // The program that shows the notifications is this test's own process.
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

    // A second run adds nothing. In the run after it, the history is moved and the other program is stopped.
    let said = home.run(&[], &[]);
    assert_eq!(home.text(".config/hypr/hyprland.lua"), new, "{said}");
    // The answer is "yes" to everything after the questions about the pills, the extras, the apps and the
    // theme.
    let said = home.run(&[], &[&[""; 8][..], &["j"; 12]].concat());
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

    // Another login screen is left alone.
    let said = home.run(&["--dry-run"], &[]);
    assert!(
        !said.contains(question) && !said.contains("install.sh") && !said.contains("/dev/tty1"),
        "{said}"
    );

    // Without a login screen, SDDM is offered, and it gets the console's keyboard layout.
    home.program("systemctl", "[ \"$1\" = show ] && echo display-manager.service");
    let said = home.run(&[], &[]);
    assert!(said.contains(question) && said.contains("sudo reboot"), "{said}");
    let told = home.text("sudo");
    let at = |what: &str| told.find(what).unwrap_or_else(|| panic!("no {what}: {told}"));
    assert!(at("pacman -S --needed sddm") < at("apps/sddm/install.sh"), "{told}");
    assert!(at("apps/sddm/install.sh") < at("systemctl enable sddm.service"), "{told}");
    assert!(at("localectl set-x11-keymap se pc105") > 0, "{told}");
    assert!(!home.0.join(".bash_profile").exists(), "{said}");

    // A computer that logs in by itself continues to do so, and Hyprland can start after the login.
    let by_itself = "[ \"$1\" = show ] || exit 1; case $3 in ExecStart) echo '{ argv[]=/usr/bin/agetty --autologin me tty1 ; }';; *) echo display-manager.service;; esac";
    home.program("systemctl", by_itself);
    let run_as = |user: &str| home.run_with(&[("USER", user)], &["--dry-run"], &[]);
    let said = run_as("me");
    assert!(!said.contains(question) && said.contains("loggar in av sig själv. Hyprland kan"), "{said}");
    assert!(!said.contains("sddm"), "its package isn't asked for: {said}");
    let said = run_as("another");
    assert!(said.contains("install.sh"), "only for who is logged in: {said}");
    home.write(".bash_profile", "exec start-hyprland\n");
    assert!(run_as("me").contains("✓ Datorn loggar in av sig själv"));
    fs::remove_file(home.0.join(".bash_profile")).unwrap();
    home.program("systemctl", "[ \"$1\" = show ] && echo display-manager.service");

    // If SDDM isn't to follow the theme, Hyprland starts from the first console, and the line for that is
    // only added once.
    home.write(".config/ostrobar/config.json", "{ \"themeApps\": { \"sddm\": false } }\n");
    home.write(".bash_profile", "# mine\n");
    let said = home.run(&[], &[]);
    assert!(!said.contains(question), "{said}");
    let profile = home.text(".bash_profile");
    assert!(profile.starts_with("# mine\n") && profile.contains("exec start-hyprland"), "{profile}");
    assert!(said.contains("med exit") && !said.contains("sudo reboot"), "{said}");
    home.run(&[], &[]);
    assert_eq!(home.text(".bash_profile"), profile);
}

#[test]
fn what_a_pill_needs_of_the_system_is_asked_for() {
    let home = Home::new("system");
    let makes = home.0.join("rule");
    home.write(
        "shipped/pills/keys/KeysConfig.json",
        &json!({ "api": 1, "system": { "makes": makes } }).to_string(),
    );
    let words = r#"{ "text": { "pill_name": "Keys", "system.name": "The keys", "system.about": "they're pressed.",
        "system.ask": "Press them?", "system.done": "From now on.", "system.there": "They can be pressed." } }"#;
    home.write("shipped/pills/keys/languages/en.json", words);
    home.write("shipped/pills/keys/install.sh", "");
    home.write(
        ".config/ostrobar/config.json",
        "{ \"language\": \"en\", \"bar\": { \"left\": [\"keys\"] } }\n",
    );
    let said = home.run(&[], &[]);
    assert!(said.contains("The keys: they're pressed.") && said.contains("Press them?"), "{said}");
    assert_eq!(home.text("sudo"), "", "Enter is no: {said}");
    let up_to_it = [""; 8];
    let said = home.run(&[], &[&up_to_it[..], &["y"]].concat());
    assert!(said.contains("From now on."), "are there as many questions before it? {said}");
    assert!(home.text("sudo").contains("pills/keys/install.sh"), "{said}");
    home.write("rule", "");
    let said = home.run(&[], &[]);
    assert!(said.contains("✓ They can be pressed.") && !said.contains("Press them?"), "{said}");
}

#[test]
fn accessibility_is_set_up_and_taken_back() {
    let home = Home::new("access");
    // In this stand-in for gsettings, each setting is a file with the setting's name. The files start with
    // GNOME's default values.
    let its = home.0.join("gsettings");
    let does = format!(
        "file='{}'/$3; case $1 in get) [ -f \"$file\" ] && read -r value <\"$file\" && echo \"$value\";; set) echo \"$4\" >\"$file\";; esac",
        its.display()
    );
    home.program("gsettings", &does);
    home.program("systemctl", "exit 1");
    home.program("chromium", "exit 0");
    let defaults = [
        ("screen-reader-enabled", "false"),
        ("toolkit-accessibility", "false"),
        ("screen-keyboard-enabled", "false"),
        ("text-scaling-factor", "1.0"),
        ("high-contrast", "false"),
        ("enable-animations", "true"),
        ("cursor-size", "24"),
    ];
    for (key, value) in defaults {
        home.write(&format!("gsettings/{key}"), &format!("{value}\n"));
    }
    let lua = "local terminal = \"kitty\"\nlocal mainMod = \"SUPER\"\nhl.env(\"XCURSOR_SIZE\", \"24\")\n\
               hl.bind(mainMod .. \" + Q\", hl.dsp.exec_cmd(terminal))\n";
    home.write(".config/hypr/hyprland.lua", lua);
    let own = "{ \"language\": \"en\", \"theme\": \"nord/light\", \"look\": { \"radius\": 12 } }\n";
    home.write(".config/ostrobar/config.json", own);

    let said = home.run(&[], &["", "y", "a"]);
    let config = home.config();
    assert_eq!(config["look"], json!({ "radius": 12, "scale": 125 }), "{said}");
    assert_eq!(
        (&config["theme"], &config["reduceMotion"], &config["keyboardPeek"]),
        (&json!("highcontrast/light"), &json!(true), &json!(false))
    );
    let new = home.text(".config/hypr/hyprland.lua");
    for line in [
        "local terminal = \"gnome-terminal\" -- (ostrobar setup)",
        "hl.env(\"XCURSOR_SIZE\", \"48\")",
        "hl.env(\"HYPRCURSOR_SIZE\", \"48\")",
        "hl.env(\"TERMINAL\", \"gnome-terminal\")",
        "    hl.exec_cmd(\"orca\")",
        "    hl.exec_cmd(\"squeekboard\")",
        "hl.bind(mainMod .. \" + ALT + S\", hl.dsp.exec_cmd(\"pkill -x orca || orca\"))",
        "hl.config({ animations = { enabled = false } })",
    ] {
        assert!(new.lines().any(|one| one == line), "no {line}: {new}\n{said}");
    }
    assert!(new.contains("hl.bind(mainMod .. \" + ALT + 8\", function ()"), "{new}");
    let settings = |key: &str| home.text(&format!("gsettings/{key}")).trim().to_owned();
    assert_eq!((settings("text-scaling-factor"), settings("cursor-size")), ("1.25".into(), "48".into()));
    assert_eq!(home.text(".config/chromium-flags.conf"), "--force-renderer-accessibility\n");
    assert!(home.text("sudo").contains("systemctl enable --now espeakup"), "{}", home.text("sudo"));
    assert!(
        said.contains("can't read the login screen SDDM") && !home.text("sudo").contains("sddm"),
        "{said}"
    );
    assert!(said.contains("Super+Q opens a terminal."), "{said}");

    // A second run, with Enter for every question, changes nothing, because everything is there.
    let before = files(&home.0.join(".config"));
    let said = home.run(&[], &[]);
    assert_eq!(files(&home.0.join(".config")), before, "{said}");
    assert!(
        said.contains("settings for your apps are already right") && said.contains("Orca already"),
        "{said}"
    );

    // A setting that has been changed since the run stays as it is.
    home.write("gsettings/cursor-size", "96\n");
    let said = home.run(&["--undo"], &[]);
    assert_eq!(home.text(".config/hypr/hyprland.lua"), lua, "{said}");
    assert_eq!(home.text(".config/ostrobar/config.json"), own);
    assert!(!home.0.join(".config/chromium-flags.conf").exists());
    for (key, value) in defaults {
        assert_eq!(settings(key), if key == "cursor-size" { "96" } else { value }, "{key}: {said}");
    }
}

#[test]
fn accessibility_by_itself() {
    let home = Home::new("access-alone");
    home.program("systemctl", "exit 1");
    home.program("gsettings", "exit 1");
    home.program("hyprctl", "echo 'Plugin ostrobar-capture by somebody'");
    home.write(".config/hypr/hyprland.lua", "local mainMod = \"SUPER\"\n");
    let own = "{ \"language\": \"en\", \"theme\": \"nord/dark\" } // mine\n";
    home.write(".config/ostrobar/config.json", own);
    let status = || -> Json { serde_json::from_str(&home.run(&["--status"], &[])).expect("JSON") };
    let on = |all: &Json| {
        let all = all["access"].as_array().cloned().unwrap_or_default();
        all.iter().filter(|one| one[1] == true).map(|one| one[0].as_str().unwrap_or("").into()).collect()
    };
    let before: Vec<String> = on(&status());
    assert!(before.is_empty() && status()["capture"] == true, "{}", status());
    assert_eq!(status()["lens"], false);

    let files_before = files(&home.0.join(".config"));
    home.run(&["--access", "--dry-run"], &["y", "a"]);
    assert_eq!(files(&home.0.join(".config")), files_before);

    let said = home.run(&["--access"], &["y", "a"]);
    let config = home.config();
    // Only the aids are set up, so the config gets no pills.
    assert_eq!((&config["theme"], &config["bar"]), (&json!("highcontrast/dark"), &Json::Null), "{said}");
    assert!(home.text(".config/ostrobar/config.json").contains("// mine"));
    let now: Vec<String> = on(&status());
    assert_eq!(now.len(), 7, "{now:?} {said}");
    home.run(&["--undo"], &[]);
    assert_eq!(home.text(".config/ostrobar/config.json"), own);
}

/// Returns a home where pacman "installs" the weather pill: afterwards the pill's folder is there.
fn shop(name: &str) -> Home {
    let home = Home::new(name);
    let (there, log) = (home.0.join("shipped/pills/weather"), home.0.join("sudo"));
    let about = "{ \\\"service\\\": \\\"The weather.\\\" }";
    home.program(
        "sudo",
        &format!(
            "echo \"$@\" >>'{}'; case \"$*\" in *-S*weather*) /bin/mkdir -p '{there}'; echo \"{about}\" >'{there}/WeatherConfig.json';; *-Rs*weather*) /bin/rm -r '{there}';; esac",
            log.display(),
            there = there.display(),
        ),
    );
    home.program(
        "pacman",
        &format!(
            "[ \"$1\" = -T ] || exit 0; shift; for p; do case $p in ostrobar-weather) [ -d '{}' ] || echo $p;; ostrobar-*) echo $p;; esac; done",
            there.display()
        ),
    );
    home
}

#[test]
fn one_pill_is_added_and_taken_away() {
    let home = shop("one-pill");
    let own = "{\n    // my row\n    \"bar\": { \"left\": [\"clock\"], \"right\": [\"settings\"] },\n    \"language\": \"en\"\n}\n";
    home.write(".config/ostrobar/config.json", own);
    let config = || home.text(".config/ostrobar/config.json");

    home.run(&["--add", "weather", "bar/left", "--dry-run"], &[]);
    assert_eq!((config().as_str(), home.text("sudo").as_str()), (own, ""));
    // If the package is declined, the pill isn't put on the bar, because it isn't there.
    home.run(&["--add", "weather", "bar/left"], &["n"]);
    assert_eq!(config(), own);

    let said = home.run(&["--add", "weather", "bar/left"], &["y", "y"]);
    assert_eq!(home.text("sudo"), "pacman -S --needed ostrobar-weather\n", "{said}");
    assert_eq!(config(), own.replace("[\"clock\"]", "[\"clock\", \"weather\"]"), "{said}");
    let said = home.run(&["--add", "weather", "bar/left"], &["y", "y"]);
    assert!(said.contains("already") && config().matches("weather").count() == 1, "{said}");

    let said = home.run(&["--remove", "weather"], &["y", "y"]);
    assert_eq!(home.config()["bar"], json!({ "left": ["clock"], "right": ["settings"] }), "{said}");
    assert!(home.text("sudo").ends_with("pacman -Rs ostrobar-weather\n"), "{said}");
}

#[test]
fn a_pills_own_set_up() {
    let home = Home::new("own-set-up");
    home.write(
        ".config/ostrobar/config.json",
        "{ \"bar\": { \"left\": [\"clock\", { \"mine\": { \"a\": 1 } }] }, \"language\": \"en\" }\n",
    );
    home.write(
        "shipped/pills/mine/MineConfig.json",
        "{ \"setup\": true, \"settings\": { \"a\": 0, \"b\": 2 } }",
    );
    // This pill counts as set up once its set-up has been run. It writes the settings it wants to change to a
    // separate file.
    let log = home.0.join("told").display().to_string();
    home.write(
        "shipped/pills/mine/pill",
        &format!(
            "#!/bin/sh\ncase \"$2\" in --status) [ -e done ] && echo all of it;; --undo) /bin/rm done;; *) echo \"$OSTROBAR_LANG $OSTROBAR_SETTINGS\" >>'{log}'; : >done; echo '{{ \"b\": 5 }}' >\"$OSTROBAR_CHANGES\";; esac"
        ),
    );
    fs::set_permissions(home.0.join("shipped/pills/mine/pill"), fs::Permissions::from_mode(0o755)).unwrap();
    let said = home.run(&["--pill", "mine"], &["y"]);
    assert_eq!(home.text("told"), "en {\"a\":1,\"b\":2}\n", "{said}");
    assert_eq!(home.config()["bar"]["left"][1], json!({ "mine": { "a": 1, "b": 5 } }), "{said}");
    // The set-up has been done, so it doesn't run again unless the user asks for it.
    let said = home.run(&["--add", "mine", "bar/side/left/top"], &["y"]);
    assert!(said.contains("mine is set up: all of it."), "{said}");
    assert_eq!(home.text("told").lines().count(), 1, "{said}");
    let refused = home.output(&[], &["--pill", "mine", "--undo", "--dry-run"], &[]);
    assert!(!refused.status.success(), "undoing has no dry run");
    assert!(home.0.join("shipped/pills/mine/done").exists());
    home.run(&["--pill", "mine", "--undo"], &[]);
    assert!(!home.0.join("shipped/pills/mine/done").exists());
    let said = home.run(&["--pill", "clock"], &[]);
    assert!(said.contains("Nothing to change."), "{said}");
}

#[test]
fn one_pill_for_its_services_alone() {
    let home = shop("one-service");
    home.write(".config/ostrobar/config.json", "{ \"bar\": { \"left\": [\"clock\"] } }\n");
    let said = home.run(&["--add-services", "weather"], &["y", "y"]);
    assert_eq!(
        home.config(),
        json!({ "bar": { "left": ["clock"] }, "services": ["weather"], "extras": { "weather.now": true } }),
        "{said}"
    );
    let said = home.run(&["--remove", "weather"], &["y", "y"]);
    assert_eq!(home.config()["bar"], json!({ "left": ["clock"] }), "{said}");
    assert_eq!(home.config().get("services"), None, "{said}");

    // "weather" is also the name of an app in this mode, and that one has to stay.
    let modes =
        json!({ "film": { "when": { "apps": ["weather"] }, "bar": { "left": ["weather", "clock"] } } });
    home.write("shipped/pills/weather/WeatherConfig.json", "{}");
    home.write(".config/ostrobar/config.json", &json!({ "bar": {}, "modes": modes }).to_string());
    let said = home.run(&["--remove", "weather"], &["y", "y"]);
    let film = &home.config()["modes"]["film"];
    assert_eq!(*film, json!({ "when": { "apps": ["weather"] }, "bar": { "left": ["clock"] } }), "{said}");
}

#[test]
fn a_key_that_is_taken_is_left_alone() {
    let home = Home::new("taken");
    home.write(".config/ostrobar/config.json", "{ \"language\": \"en\" }\n");
    let lua = "hl.bind(\"SUPER+ALT+s\", hl.dsp.exec_cmd(\"slurp\"))\nhl.bind(\"SUPER + ALT + equal\", hl.dsp.exec_cmd(\"bc\"))\n";
    home.write(".config/hypr/hyprland.lua", lua);
    let said = home.run(&[], &["", "y", "a"]);
    let new = home.text(".config/hypr/hyprland.lua");
    for key in ["Super+Alt+S", "Super+Alt+="] {
        assert!(
            said.contains(&format!("{key} is already used in hyprland.lua, so it isn't added.")),
            "{key}: {said}"
        );
    }
    assert!(!new.contains("ALT + S\"") && new.matches("ALT + equal").count() == 1, "{new}");
    assert!(
        ["8", "plus", "minus"].iter().all(|key| new.contains(&format!("ALT + {key}\", function"))),
        "{new}"
    );
    assert!(!said.contains("Orca off and on") && said.contains("zoom on and off"), "{said}");
}

#[test]
fn the_screens_are_asked_about_whatever_the_config_is() {
    let home = Home::new("screens");
    home.write(".config/ostrobar/config.json", "{ \"language\": \"en\" }\n");
    home.write(".config/hypr/hyprland.lua", "-- mine\n");
    let screen = json!([{ "name": "TEST-9", "width": 3840, "height": 2160, "refreshRate": 60.0, "scale": 1.0,
        "availableModes": ["3840x2160@60.00Hz"] }]);
    home.program("hyprctl", &format!("[ \"$1\" != monitors ] || echo '{screen}'"));
    let run = || home.run_with(&[("HYPRLAND_INSTANCE_SIGNATURE", "test")], &[], &[]);
    let said = run();
    let line =
        "hl.monitor({ output = \"TEST-9\", mode = \"3840x2160@60\", position = \"auto\", scale = 1.5 })";
    assert!(home.text(".config/hypr/hyprland.lua").contains(line), "{said}");
    // The config has a line for the screen now, so Enter means "no".
    let said = run();
    assert!(said.contains("scale of each screen? [y/N]"), "{said}");
    assert_eq!(home.text(".config/hypr/hyprland.lua").matches("hl.monitor").count(), 1);
}

#[test]
fn the_capture_plugin_is_built_and_loaded() {
    let home = Home::new("capture");
    for program in ["c++", "pkg-config"] {
        home.program(program, "exit 0");
    }
    for tool in ["sh", "mkdir", "rm", "grep", "tail", "cat"] {
        symlink(Path::new("/usr/bin").join(tool), home.0.join("bin").join(tool)).unwrap();
    }
    home.program("git", "for to; do :; done; [ \"$1\" != clone ] || mkdir -p \"$to/.git\"");
    home.program("make", "echo 'no headers' >&2; exit 1");
    home.program("Hyprland", "echo '\"commit\": \"one\"'");
    home.write(".config/hypr/hyprland.lua", "-- mine\n");
    let built = ".local/share/ostrobar/capture/ostrobar-capture.so";
    let own = "{ \"language\": \"en\" }\n";
    home.write(".config/ostrobar/config.json", own);
    let said = home.run(&[], &[]);
    assert!(
        said.contains("Build and load it? [y/N]") && !home.0.join(".local/share/ostrobar").exists(),
        "{said}"
    );

    // If something is left out of captures, the usual answer is "yes". A plugin that can't be built isn't
    // loaded.
    home.write(
        ".config/ostrobar/config.json",
        "{ \"language\": \"en\", \"captures\": { \"noBar\": true } }\n",
    );
    let said = home.run(&[], &[]);
    assert!(said.contains("It couldn't be built (no headers)") && said.contains("Building."), "{said}");
    assert!(!home.text(".config/hypr/hyprland.lua").contains("plugin"));
    home.program("make", "echo built >\"$3/ostrobar-capture.so\"");
    let said = home.run(&[], &[]);
    let line = format!("pcall(hl.plugin.load, os.getenv(\"HOME\") .. \"/{built}\")");
    assert_eq!(home.text(".config/hypr/hyprland.lua").matches(&line).count(), 1, "{said}");
    assert_eq!(home.text(built), "built\n");
    let said = home.run(&[], &[]);
    assert!(said.contains("already loaded from"), "{said}");
}

#[test]
fn the_lens_has_a_run_of_its_own() {
    let home = Home::new("lens");
    for program in ["c++", "pkg-config"] {
        home.program(program, "exit 0");
    }
    for tool in ["sh", "mkdir", "rm", "grep", "tail", "cat"] {
        symlink(Path::new("/usr/bin").join(tool), home.0.join("bin").join(tool)).unwrap();
    }
    home.program("git", "for to; do :; done; [ \"$1\" != clone ] || mkdir -p \"$to/.git\"");
    home.program("make", "echo built >\"$3/ostrobar-cursor-lens.so\"");
    home.program("Hyprland", "echo '\"commit\": \"one\"'");
    home.write(".config/hypr/hyprland.lua", "-- mine\n");
    home.write(".config/ostrobar/config.json", "{ \"language\": \"en\" }\n");
    let said = home.run(&["--lens"], &[]);
    assert!(said.contains("Magnifying glass around the cursor") && !said.contains('{'), "{said}");
    let line = "pcall(hl.plugin.load, os.getenv(\"HOME\") .. \"/.local/share/ostrobar/lens/ostrobar-cursor-lens.so\")";
    let lua = home.text(".config/hypr/hyprland.lua");
    assert_eq!(lua.matches(line).count(), 1, "{said}");
    assert!(!lua.contains("ostrobar-capture"), "{lua}");
    assert!(home.run(&["--lens"], &[]).contains("already loaded from"));
}

#[test]
fn nothing_that_changes_is_left_unsaid() {
    let home = shop("said");
    let config = |text: &str| home.write(".config/ostrobar/config.json", text);
    // The weather is on the bar of a particular screen and in a mode.
    config(
        r#"{ "language": "en", "bar": { "left": ["clock"] }, "monitors": { "DP-1": { "left": ["weather"] } },
            "modes": { "game": { "bar": { "right": ["weather"] } } } }"#,
    );
    let said = home.run(&["--remove", "weather"], &["y", "y"]);
    assert!(said.contains("• No longer on the bar: Weather"), "{said}");
    assert!(!said.contains("The lines in the file:"), "{said}");

    // Here the pill is added only in a mode.
    config(
        r#"{ "language": "en", "bar": { "left": ["clock"] }, "modes": { "game": { "bar": { "left": ["clock"] } } } }"#,
    );
    let said = home.run(&["--add", "weather", "modes/game/bar/right"], &["y", "y"]);
    assert!(said.to_lowercase().contains("• new on the bar: weather"), "{said}");

    // With a mistake in the config, the changes can't be described in words, so the changed lines are shown.
    config("{ \"language\": \"en\"\n \"theme\": 1 }");
    let said = home.run(&[], &["1"]);
    let repair = said.split_once("Spara ändringarna?").unwrap().0;
    assert!(repair.contains("Raderna i filen:") && !repair.contains('•'), "{said}");
}
