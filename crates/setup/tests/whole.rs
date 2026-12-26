//! Tests that run the whole set-up as a user would, with answers to its questions, in a temporary home
//! folder. pacman and sudo are replaced by scripts that record what they are asked to do, and only such
//! scripts are on the PATH.

#![allow(clippy::unwrap_used, clippy::panic)]

use ostrobar_core::json_text;
use serde_json::{Value as Json, json};
use std::{
    fs,
    io::Write,
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

const HYPRLAND_LUA: &str =
    "-- mine\nhl.on(\"hyprland.start\", function ()\n    hl.exec_cmd(\"waybar\")\nend)\n";

struct TestHome(PathBuf);

impl TestHome {
    fn new(name: &str) -> Self {
        let home = Self(std::env::temp_dir().join(format!("ostrobar-set-up-{name}-{}", std::process::id())));
        _ = fs::remove_dir_all(&home.0);
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
        fs::create_dir_all(home.0.join("shipped/pills")).unwrap();
        for path in [
            "config.default.json",
            "languages",
            "themes",
            "keys",
            "theming",
            "capture",
            "pills/clock",
            "pills/settings",
        ] {
            symlink(repo.join(path), home.0.join("shipped").join(path)).unwrap();
        }
        home.write_file(
            "shipped/pills.json",
            r#"{ "weather": { "package": "ostrobar-weather", "needs": ["cliphist"], "title": { "en": "Weather", "sv": "Väder" }, "description": { "en": "The weather." },
                 "serviceText": { "en": "The weather for the automations." }, "extras": { "weather.now": { "en": "The weather now." } } },
                "mail": { "package": "ostrobar-mail", "needs": ["aerc"], "title": { "en": "Mail" }, "description": { "en": "Mails." }, "extras": {} } }"#,
        );
        // The packages that aren't installed are the bar's own.
        home.add_program(
            "pacman",
            "[ \"$1\" = -T ] || exit 0; shift; for p; do case $p in ostrobar-*) echo $p;; esac; done",
        );
        home.add_program("sudo", &format!("echo \"$@\" >>'{}'", home.0.join("sudo").display()));
        // There is a login screen that isn't SDDM, which the set-up has to leave alone, and a text editor.
        home.add_program("systemctl", "[ \"$1\" = show ] && echo gdm.service");
        home.add_program("nano", "exit 0");
        home.add_program("timeout", "shift; exec \"$@\"");
        home
    }

    fn add_program(&self, name: &str, script: &str) {
        self.write_file(&format!("bin/{name}"), &format!("#!/bin/sh\n{script}\n"));
        fs::set_permissions(self.0.join("bin").join(name), fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn write_file(&self, file: &str, text: &str) {
        let file = self.0.join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    fn read_text(&self, file: &str) -> String {
        fs::read_to_string(self.0.join(file)).unwrap_or_default()
    }

    fn read_config(&self) -> Json {
        json_text::read_json(&self.read_text(".config/ostrobar/config.json")).unwrap()
    }

    /// Runs the set-up with these answers and returns what it printed. The input ends after the last answer.
    fn run(&self, arguments: &[&str], answers: &[&str]) -> String {
        self.run_with_environment(&[], arguments, answers)
    }

    fn run_with_environment(
        &self,
        environment: &[(&str, &str)],
        arguments: &[&str],
        answers: &[&str],
    ) -> String {
        let output = self.run_for_output(environment, arguments, answers);
        assert_eq!(String::from_utf8_lossy(&output.stderr), "");
        String::from_utf8(output.stdout).unwrap()
    }

    /// Runs the set-up as [`TestHome::run`] does, but also returns a run that failed.
    fn run_for_output(&self, environment: &[(&str, &str)], arguments: &[&str], answers: &[&str]) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ostrobar-setup"));
        command.args(arguments).env_clear().env("HOME", &self.0).env("PATH", self.0.join("bin"));
        command.envs(environment.iter().copied());
        command
            .env("OSTROBAR_SHIPPED", self.0.join("shipped"))
            .env("LANG", "sv_SE.UTF-8")
            .env("XDG_RUNTIME_DIR", self.0.join("run"));
        let mut process =
            command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        // A run that stops early doesn't read all the answers, so a failure here doesn't matter.
        _ = process
            .stdin
            .take()
            .unwrap()
            .write_all(answers.iter().map(|answer| format!("{answer}\n")).collect::<String>().as_bytes());
        process.wait_with_output().unwrap()
    }

    /// Returns the number of an item in the list that comes after a heading.
    fn item_number(output: &str, heading: &str, item: &str) -> String {
        let list_text = output.split_once(heading).unwrap_or_else(|| panic!("no {heading}: {output}")).1;
        let line = list_text
            .lines()
            .find(|line| line.contains(item))
            .unwrap_or_else(|| panic!("no {item}: {list_text}"));
        line.split_whitespace().next().unwrap().into()
    }
}

impl Drop for TestHome {
    fn drop(&mut self) {
        _ = fs::remove_dir_all(&self.0);
    }
}

/// Returns every file in a folder and its subfolders, with its text.
fn read_files(folder: &Path) -> Vec<(PathBuf, String)> {
    let mut found_files = Vec::new();
    for path in fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()) {
        if path.is_dir() {
            found_files.extend(read_files(&path));
        } else {
            found_files.push((path.clone(), fs::read_to_string(&path).unwrap()));
        }
    }
    found_files.sort();
    found_files
}

#[test]
fn a_dry_run_changes_nothing() {
    let home = TestHome::new("dry");
    home.write_file(".config/hypr/hyprland.lua", HYPRLAND_LUA);
    let files_before = read_files(&home.0.join(".config"));
    let output = home.run(&["--dry-run"], &[]);
    assert_eq!(read_files(&home.0.join(".config")), files_before);
    assert!(!home.0.join(".local").exists() && !home.0.join("sudo").exists(), "{output}");
    assert!(
        output.contains("Väder") && output.contains("$ sudo pacman -S --needed"),
        "in the system's language: {output}"
    );
    assert!(output.contains("+ ") && output.contains("\"language\": \"sv\""), "{output}");
}

#[test]
fn a_bar_is_made_and_undone() {
    let home = TestHome::new("made");
    home.write_file(".config/hypr/hyprland.lua", HYPRLAND_LUA);
    let dry_run_output = home.run(&["--dry-run"], &[]);
    let english_number = TestHome::item_number(&dry_run_output, "Språket", "English");
    let nord_number = TestHome::item_number(&dry_run_output, "2. ", "nord/dark");
    // The answers are, in order: the language; no accessibility aids; no pills, then the clock and a number
    // that isn't in the list; the weather for its services; no extras, then the first one; the apps as they
    // are; the theme; no cards on hover; the vim keys; write the config; install the packages; comment out
    // waybar; start the bar at login; load its keys.
    let answers = [
        &english_number,
        "",
        "n",
        "1 99",
        "",
        "1",
        "",
        "n",
        "1",
        "",
        "",
        &nord_number,
        "n",
        "y",
        "y",
        "y",
        "y",
        "",
        "",
    ];
    // The answer "?" shows the lines in the file, and then the question comes again.
    let answers = [&answers[..14], &["?"], &answers[14..]].concat();
    let output = home.run(&[], &answers);
    assert!(output.contains("isn't in the list"), "in the language that was chosen: {output}");
    let config_step = output.split_once("\n3. ").unwrap().1.split_once("\n4. ").unwrap().0;
    let (descriptions, changed_lines) =
        config_step.split_once("The lines in the file:").unwrap_or_else(|| panic!("{config_step}"));
    let descriptions: Vec<_> =
        descriptions.lines().filter_map(|line| line.trim().strip_prefix("• ")).collect();
    for expected in [
        "The language: English",
        "The theme: nord/dark",
        "Cards only open when you click",
        "h, j, k and l work as arrows",
    ] {
        assert!(descriptions.contains(&expected), "no {expected}: {config_step}");
    }
    assert!(
        descriptions.iter().any(|description| description.starts_with("Run in the background: ")),
        "{config_step}"
    );
    assert!(
        !descriptions.iter().any(|description| description.starts_with("The setting")),
        "each has words: {config_step}"
    );
    assert!(changed_lines.contains("+ ") && changed_lines.contains("\"nord/dark\""), "{config_step}");
    let config = home.read_config();
    assert_eq!((&config["theme"], &config["hoverPeek"]), (&json!("nord/dark"), &json!(false)), "{output}");
    assert_eq!(
        (&config["keyboardVim"], &config["language"]),
        (&json!(true), &json!("en")),
        "not the system's, so it's said"
    );
    assert_eq!(config["bar"]["center"], json!([{ "clock": ["clock"], "anchor": true }]), "{config}");
    assert_eq!(config["services"], json!(["weather"]));
    assert_eq!(config["extras"].as_object().unwrap().len(), 1, "{}", config["extras"]);
    assert_eq!(home.read_text("sudo"), "pacman -S --needed ostrobar-weather\n");
    let lua = home.read_text(".config/hypr/hyprland.lua");
    assert!(
        lua.contains("\n    -- hl.exec_cmd(\"waybar\")\n")
            && lua.contains("pcall(dofile, os.getenv(\"HOME\")"),
        "{lua}"
    );
    assert_eq!(lua.matches("hl.on(\"hyprland.start\"").count(), 2, "{lua}");

    // A second run, with Enter for every question, changes nothing, because everything is there.
    let (files_before, output) = (read_files(&home.0.join(".config")), home.run(&[], &[]));
    assert_eq!(read_files(&home.0.join(".config")), files_before, "{output}");
    assert!(output.contains("Your settings don't need to change."), "{output}");

    home.write_file(".config/hypr/hyprland.lua", &format!("{lua}-- later\n"));
    let output = home.run(&["--undo"], &[]);
    assert_eq!(home.read_text(".config/hypr/hyprland.lua"), format!("{HYPRLAND_LUA}-- later\n"), "{output}");
    assert!(!home.0.join(".config/ostrobar").exists(), "{output}");
    assert!(home.run(&["--undo"], &[]).lines().count() == 1, "there's nothing left to take back");
}

#[test]
fn settings_that_are_not_asked_about_are_kept() {
    let home = TestHome::new("kept");
    let own_text = "// mine\n{\n    // big\n    \"look\": { \"radius\": 12 },\n    \"theme\": \"nord/dark\",\n    \"bar\": { \"left\": [{ \"clock\": { \"ringSeconds\": 30 } }, \"mine\"] },\n    \"extras\": { \"clock.alarm\": true, \"other.x\": true }\n}\n";
    home.write_file(".config/ostrobar/config.json", own_text);
    home.write_file(".config/ostrobar/pills/mine/pill", "");
    // Enter for the language, which gives Swedish. Then ⚙ is put on the bar, and the rest stays as it is.
    let dry_run_output = home.run(&["--dry-run"], &[]);
    let settings_number = TestHome::item_number(&dry_run_output, "1. ", "Inställningar");
    home.run(&[], &["", "", &settings_number, "", "", "", "", "", "", "", "j"]);
    let new_text = home.read_text(".config/ostrobar/config.json");
    assert!(new_text.contains("// big\n    \"look\": { \"radius\": 12 },"), "{new_text}");
    let config = home.read_config();
    assert_eq!(config["bar"]["left"], json!([{ "clock": { "ringSeconds": 30 } }, "mine"]));
    assert_eq!(config["bar"]["right"], json!([{ "session": ["settings"] }]));
    assert_eq!(
        (&config["language"], &config["extras"]),
        (&json!("sv"), &json!({ "clock.alarm": true, "other.x": true }))
    );
    home.run(&["--undo"], &[]);
    assert_eq!(home.read_text(".config/ostrobar/config.json"), own_text);
}

#[test]
fn a_broken_config_is_left_or_repaired() {
    let home = TestHome::new("broken");
    let broken_text = "{\n    \"theme\": \"nord/dark\"\n    \"language\": \"en\"\n}\n";
    home.write_file(".config/ostrobar/config.json", broken_text);
    let output = home.run(&[], &[]);
    assert_eq!(home.read_text(".config/ostrobar/config.json"), broken_text, "{output}");
    assert!(output.contains('2') && !output.contains("1. "), "where, and no further: {output}");
    home.write_file(".local/state/ostrobar/config.last-good.json", "{ \"theme\": \"nord/dark\" }\n");
    home.run(&[], &["1", "j", "", "", "", "", "", "", "", "", "n"]);
    assert_eq!(home.read_text(".config/ostrobar/config.json"), "{ \"theme\": \"nord/dark\" }\n");
}

#[test]
fn apps_get_their_theme_line() {
    let home = TestHome::new("apps");
    for program in ["kitty", "hyprctl", "hyprpaper", "hyprlock", "cava", "nvim", "qutebrowser", "swayimg"] {
        home.add_program(program, "exit 0");
    }
    let pacman_script =
        "[ \"$1\" = -T ] || exit 0; shift; for p; do case $p in firefox|qt5ct) echo $p;; esac; done";
    home.add_program("pacman", pacman_script);
    home.write_file(".config/hypr/hyprland.lua", HYPRLAND_LUA);
    home.write_file(".config/kitty/kitty.conf", "font_size 12");
    home.write_file(".config/cava/config", "[color]\nforeground = red\n");
    let files_before = read_files(&home.0.join(".config"));
    let dry_run_output = home.run(&["--dry-run"], &[]);
    assert_eq!(read_files(&home.0.join(".config")), files_before, "{dry_run_output}");
    assert!(dry_run_output.contains("theme = 'ostrobar'"), "cava's is said: {dry_run_output}");
    let app_number = |title: &str| TestHome::item_number(&dry_run_output, "\n2. ", title);
    let is_checked = |title: &str| {
        let list_text = dry_run_output.split_once("\n2. ").unwrap().1;
        list_text.lines().find(|line| line.contains(title)).unwrap().contains("[x]")
    };
    assert!(is_checked("kitty") && is_checked("uspekaren") && !is_checked("Firefox"), "{dry_run_output}");

    // The answers are, in order: the language, the aids, the pills and the extras as they are; Firefox added
    // and Hyprland's borders removed; the theme, the hover and the vim keys as they are; yes to the config
    // and the packages; no to waybar, the bar and its keys; the lines for all the apps.
    let changed_numbers = format!("{} {}", app_number("Firefox"), app_number("Hyprlands"));
    let answers = ["", "", "", "", &changed_numbers, "", "", "", "", "j", "j", "n", "n", "n", "a"];
    let output = home.run(&[], &answers);
    let config = home.read_config();
    assert_eq!(
        config["themeApps"],
        json!({ "cursor": true, "hyprland": false }),
        "only what's other: {output}"
    );
    let sudo_log = home.read_text("sudo");
    assert!(sudo_log.contains(" firefox") && !sudo_log.contains("hyprpaper"), "{sudo_log}");
    let kitty_config = home.read_text(".config/kitty/kitty.conf");
    assert!(
        kitty_config.starts_with("font_size 12\n") && kitty_config.contains("theme/kitty.conf\n"),
        "{kitty_config}"
    );
    let lua = home.read_text(".config/hypr/hyprland.lua");
    assert!(lua.contains("ostrobar-cursor") && lua.contains("hl.exec_cmd(\"hyprpaper\")"), "{lua}");
    assert!(!lua.contains("theme/hyprland.lua") && !lua.contains("ostrobar\")"), "{lua}");
    let lock_config = home.read_text(".config/hypr/hyprlock.conf");
    assert!(
        lock_config.contains("theme/hyprlock.conf\n")
            && lock_config.matches("theme/hyprlock.conf").count() == 1,
        "{lock_config}"
    );
    assert!(home.read_text(".config/hypr/hyprpaper.conf").contains("splash = false"));
    let qutebrowser_config = home.read_text(".config/qutebrowser/config.py");
    assert!(
        qutebrowser_config.contains("config.load_autoconfig()")
            && qutebrowser_config.contains("if os.path.exists(_theme):"),
        "{qutebrowser_config}"
    );
    assert_eq!(
        home.read_text(".config/cava/config"),
        "[color]\nforeground = red\n",
        "the user's own colours"
    );
    assert!(!home.0.join(".config/swayimg").exists() && !home.0.join(".config/nvim").exists());

    // A second run adds nothing more.
    let files_before = read_files(&home.0.join(".config"));
    let output = home.run(&[], &["", "", "", "", "", "", "", "", "n", "n", "n", "a"]);
    assert_eq!(read_files(&home.0.join(".config")), files_before, "{output}");
    home.run(&["--undo"], &[]);
    assert_eq!(home.read_text(".config/kitty/kitty.conf"), "font_size 12");
    assert_eq!(home.read_text(".config/hypr/hyprland.lua"), HYPRLAND_LUA);
    assert!(
        !home.0.join(".config/qutebrowser").exists() && !home.0.join(".config/hypr/hyprlock.conf").exists()
    );
}

#[test]
fn conflicting_keys_are_given_to_the_bar() {
    let home = TestHome::new("keys");
    let binds = "local mod = \"SUPER\"\n\
        hl.bind(mod .. \" + B\", hl.dsp.exec_cmd(\"ostrobar bar toggleKeyboard\"))\n\
        hl.bind(\"SUPER + Q\", hl.dsp.exec_cmd(\"kitty\"))\n\
        pcall(dofile, os.getenv(\"HOME\") .. \"/.local/state/ostrobar/keys/hyprland.lua\")\n";
    home.write_file(".config/hypr/hyprland.lua", binds);
    // Enter for the language, the aids, the pills, the extras, the apps, the theme, the hover, the vim keys,
    // the config, the packages and the bar. Then no to the line that loads its keys.
    let first_answers = [""; 11];
    home.run(&[], &[&first_answers[..], &["n"]].concat());
    let lua = home.read_text(".config/hypr/hyprland.lua");
    assert!(lua.starts_with(binds), "without the bar's own, the keys stay: {lua}");
    home.run(&["--undo"], &[]);
    assert_eq!(home.read_text(".config/hypr/hyprland.lua"), binds);

    let output = home.run(&[], &[]);
    let lua = home.read_text(".config/hypr/hyprland.lua");
    let lines: Vec<_> = lua.lines().collect();
    assert!(
        lines[1].starts_with("-- hl.bind(mod") && lines[1].ends_with("(the bar's now: bar.toggleKeyboard)"),
        "{output}"
    );
    assert!(lines[2].starts_with("hl.bind(") && lines[3].starts_with("pcall("), "{lua}");
    home.run(&["--undo"], &[]);
    assert_eq!(home.read_text(".config/hypr/hyprland.lua"), binds);

    // A key that does something else belongs to the user, and is only changed if they agree.
    let user_bind = "hl.bind(\"SUPER + B\", hl.dsp.exec_cmd(\"firefox\"))\n";
    home.write_file(".config/hypr/hyprland.lua", user_bind);
    let output = home.run(&[], &[]);
    assert!(
        output.contains("firefox") && home.read_text(".config/hypr/hyprland.lua").starts_with(user_bind),
        "{output}"
    );
}

#[test]
fn clipboard_input_method_and_notifications_are_set_up() {
    let home = TestHome::new("session");
    for program in ["cliphist", "fcitx5"] {
        home.add_program(program, "exit 0");
    }
    // The program that shows the notifications is this test's own process.
    home.add_program("busctl", &format!("echo u {}", std::process::id()));
    home.add_program("kill", &format!("echo \"$@\" >>'{}'", home.0.join("killed").display()));
    home.write_file(".config/ostrobar/pills/bell/pill", "");
    home.write_file(
        ".config/ostrobar/pills/bell/BellConfig.json",
        "{ \"takes\": [\"org.freedesktop.Notifications\"] }",
    );
    home.write_file(".config/ostrobar/config.json", "{ \"bar\": { \"left\": [\"weather\", \"bell\"] } }\n");
    let lua = "-- hl.env(\"QT_IM_MODULES\", \"x\")\n";
    home.write_file(".config/hypr/hyprland.lua", lua);
    home.write_file(".cache/cliphist/db", "what was copied");
    let output = home.run(&[], &[]);
    let new_lua = home.read_text(".config/hypr/hyprland.lua");
    assert_eq!(new_lua.matches("--watch cliphist store").count(), 2, "{output}");
    assert!(
        new_lua.contains("\"wayland;fcitx\"") && new_lua.contains("hl.exec_cmd(\"fcitx5 -d\")"),
        "{new_lua}"
    );
    let memory_file = home.0.join("run/cliphist/db");
    let place_line = format!("db-path {}\n", memory_file.display());
    assert!(home.read_text(".config/cliphist/config").ends_with(&place_line), "{output}");
    assert_eq!(home.read_text(".cache/cliphist/db"), "what was copied", "Enter deletes nothing");
    assert!(
        output.contains(&format!("process {}", std::process::id())) && !home.0.join("killed").exists(),
        "{output}"
    );

    // A second run adds nothing. In the run after it, the history is moved and the other program is stopped.
    let output = home.run(&[], &[]);
    assert_eq!(home.read_text(".config/hypr/hyprland.lua"), new_lua, "{output}");
    // The answer is "yes" to everything after the questions about the pills, the extras, the apps and the
    // theme.
    let output = home.run(&[], &[&[""; 8][..], &["j"; 12]].concat());
    assert_eq!(home.read_text("run/cliphist/db"), "what was copied", "{output}");
    assert_eq!(fs::metadata(&memory_file).unwrap().permissions().mode() & 0o777, 0o600);
    assert!(!home.0.join(".cache/cliphist").exists(), "{output}");
    assert_eq!(home.read_text("killed"), format!("{}\n", std::process::id()));
}

#[test]
fn the_login_screen_is_installed_with_the_systems_own_package_manager() {
    let home = TestHome::new("fedora");
    fs::remove_file(home.0.join("bin/pacman")).unwrap();
    home.add_program("dnf", "exit 0");
    home.add_program("rpm", "exit 0");
    home.add_program("start-hyprland", "exit 0");
    home.add_program("systemctl", "[ \"$1\" = show ] && echo display-manager.service");
    let output = home.run(&[], &[]);
    let sudo_log = home.read_text("sudo");
    assert!(sudo_log.contains("dnf install sddm") && !sudo_log.contains("pacman"), "{sudo_log}{output}");
}

#[test]
fn hyprland_starts_from_the_login_screen_or_the_console() {
    let home = TestHome::new("login");
    home.add_program("start-hyprland", "exit 0");
    home.add_program("localectl", "echo '    VC Keymap: sv-latin1'; echo '   X11 Layout: (unset)'");
    let question = "Använda den?";

    // Another login screen is left alone.
    let output = home.run(&["--dry-run"], &[]);
    assert!(
        !output.contains(question) && !output.contains("install.sh") && !output.contains("/dev/tty1"),
        "{output}"
    );

    // Without a login screen, SDDM is offered, and it gets the console's keyboard layout.
    home.add_program("systemctl", "[ \"$1\" = show ] && echo display-manager.service");
    let output = home.run(&[], &[]);
    assert!(output.contains(question) && output.contains("sudo reboot"), "{output}");
    let sudo_log = home.read_text("sudo");
    let position_of =
        |command: &str| sudo_log.find(command).unwrap_or_else(|| panic!("no {command}: {sudo_log}"));
    assert!(position_of("pacman -S --needed sddm") < position_of("apps/sddm/install.sh"), "{sudo_log}");
    assert!(position_of("apps/sddm/install.sh") < position_of("systemctl enable sddm.service"), "{sudo_log}");
    assert!(position_of("localectl set-x11-keymap se pc105") > 0, "{sudo_log}");
    assert!(!home.0.join(".bash_profile").exists(), "{output}");

    // A computer that logs in by itself continues to do so, and Hyprland can start after the login.
    let autologin_script = "[ \"$1\" = show ] || exit 1; case $3 in ExecStart) echo '{ argv[]=/usr/bin/agetty --autologin me tty1 ; }';; *) echo display-manager.service;; esac";
    home.add_program("systemctl", autologin_script);
    let run_as = |user: &str| home.run_with_environment(&[("USER", user)], &["--dry-run"], &[]);
    let output = run_as("me");
    assert!(
        !output.contains(question) && output.contains("loggar in av sig själv. Hyprland kan"),
        "{output}"
    );
    assert!(!output.contains("sddm"), "its package isn't asked for: {output}");
    let output = run_as("another");
    assert!(output.contains("install.sh"), "only for who is logged in: {output}");
    home.write_file(".bash_profile", "exec start-hyprland\n");
    assert!(run_as("me").contains("✓ Datorn loggar in av sig själv"));
    fs::remove_file(home.0.join(".bash_profile")).unwrap();
    home.add_program("systemctl", "[ \"$1\" = show ] && echo display-manager.service");

    // If SDDM isn't to follow the theme, Hyprland starts from the first console, and the line for that is
    // only added once.
    home.write_file(".config/ostrobar/config.json", "{ \"themeApps\": { \"sddm\": false } }\n");
    home.write_file(".bash_profile", "# mine\n");
    let output = home.run(&[], &[]);
    assert!(!output.contains(question), "{output}");
    let profile = home.read_text(".bash_profile");
    assert!(profile.starts_with("# mine\n") && profile.contains("exec start-hyprland"), "{profile}");
    assert!(output.contains("med exit") && !output.contains("sudo reboot"), "{output}");
    home.run(&[], &[]);
    assert_eq!(home.read_text(".bash_profile"), profile);
}

#[test]
fn system_changes_for_a_pill_are_offered() {
    let home = TestHome::new("system");
    let made_file = home.0.join("rule");
    home.write_file(
        "shipped/pills/keys/KeysConfig.json",
        &json!({ "api": 1, "system": { "makes": made_file } }).to_string(),
    );
    let language_json = r#"{ "text": { "pill_name": "Keys", "system.name": "The keys", "system.about": "they're pressed.",
        "system.ask": "Press them?", "system.done": "From now on.", "system.there": "They can be pressed." } }"#;
    home.write_file("shipped/pills/keys/languages/en.json", language_json);
    home.write_file("shipped/pills/keys/install.sh", "");
    home.write_file(
        ".config/ostrobar/config.json",
        "{ \"language\": \"en\", \"bar\": { \"left\": [\"keys\"] } }\n",
    );
    let output = home.run(&[], &[]);
    assert!(output.contains("The keys: they're pressed.") && output.contains("Press them?"), "{output}");
    assert_eq!(home.read_text("sudo"), "", "Enter is no: {output}");
    let earlier_answers = [""; 8];
    let output = home.run(&[], &[&earlier_answers[..], &["y"]].concat());
    assert!(output.contains("From now on."), "are there as many questions before it? {output}");
    assert!(home.read_text("sudo").contains("pills/keys/install.sh"), "{output}");
    home.write_file("rule", "");
    let output = home.run(&[], &[]);
    assert!(output.contains("✓ They can be pressed.") && !output.contains("Press them?"), "{output}");
}

#[test]
fn accessibility_is_set_up_and_undone() {
    let home = TestHome::new("access");
    // In this stand-in for gsettings, each setting is a file with the setting's name. The files start with
    // GNOME's default values.
    let settings_folder = home.0.join("gsettings");
    let gsettings_script = format!(
        "file='{}'/$3; case $1 in get) [ -f \"$file\" ] && read -r value <\"$file\" && echo \"$value\";; set) echo \"$4\" >\"$file\";; esac",
        settings_folder.display()
    );
    home.add_program("gsettings", &gsettings_script);
    home.add_program("systemctl", "exit 1");
    home.add_program("chromium", "exit 0");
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
        home.write_file(&format!("gsettings/{key}"), &format!("{value}\n"));
    }
    let lua = "local terminal = \"kitty\"\nlocal mainMod = \"SUPER\"\nhl.env(\"XCURSOR_SIZE\", \"24\")\n\
               hl.bind(mainMod .. \" + Q\", hl.dsp.exec_cmd(terminal))\n";
    home.write_file(".config/hypr/hyprland.lua", lua);
    let own_text = "{ \"language\": \"en\", \"theme\": \"nord/light\", \"look\": { \"radius\": 12 } }\n";
    home.write_file(".config/ostrobar/config.json", own_text);

    let output = home.run(&[], &["", "y", "a"]);
    let config = home.read_config();
    assert_eq!(config["look"], json!({ "radius": 12, "scale": 125 }), "{output}");
    assert_eq!(
        (&config["theme"], &config["reduceMotion"], &config["keyboardPeek"]),
        (&json!("highcontrast/light"), &json!(true), &json!(false))
    );
    let new_lua = home.read_text(".config/hypr/hyprland.lua");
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
        assert!(new_lua.lines().any(|lua_line| lua_line == line), "no {line}: {new_lua}\n{output}");
    }
    assert!(new_lua.contains("hl.bind(mainMod .. \" + ALT + 8\", function ()"), "{new_lua}");
    let setting_value = |key: &str| home.read_text(&format!("gsettings/{key}")).trim().to_owned();
    assert_eq!(
        (setting_value("text-scaling-factor"), setting_value("cursor-size")),
        ("1.25".into(), "48".into())
    );
    assert_eq!(home.read_text(".config/chromium-flags.conf"), "--force-renderer-accessibility\n");
    assert!(home.read_text("sudo").contains("systemctl enable --now espeakup"), "{}", home.read_text("sudo"));
    assert!(
        output.contains("can't read the login screen SDDM") && !home.read_text("sudo").contains("sddm"),
        "{output}"
    );
    assert!(output.contains("Super+Q opens a terminal."), "{output}");

    // A second run, with Enter for every question, changes nothing, because everything is there.
    let files_before = read_files(&home.0.join(".config"));
    let output = home.run(&[], &[]);
    assert_eq!(read_files(&home.0.join(".config")), files_before, "{output}");
    assert!(
        output.contains("settings for your apps are already right") && output.contains("Orca already"),
        "{output}"
    );

    // A setting that has been changed since the run stays as it is.
    home.write_file("gsettings/cursor-size", "96\n");
    let output = home.run(&["--undo"], &[]);
    assert_eq!(home.read_text(".config/hypr/hyprland.lua"), lua, "{output}");
    assert_eq!(home.read_text(".config/ostrobar/config.json"), own_text);
    assert!(!home.0.join(".config/chromium-flags.conf").exists());
    for (key, value) in defaults {
        assert_eq!(setting_value(key), if key == "cursor-size" { "96" } else { value }, "{key}: {output}");
    }
}

#[test]
fn accessibility_has_a_run_of_its_own() {
    let home = TestHome::new("access-alone");
    home.add_program("systemctl", "exit 1");
    home.add_program("gsettings", "exit 1");
    home.add_program("hyprctl", "echo 'Plugin ostrobar-capture by somebody'");
    home.write_file(".config/hypr/hyprland.lua", "local mainMod = \"SUPER\"\n");
    let own_text = "{ \"language\": \"en\", \"theme\": \"nord/dark\" } // mine\n";
    home.write_file(".config/ostrobar/config.json", own_text);
    let status = || -> Json { serde_json::from_str(&home.run(&["--status"], &[])).expect("JSON") };
    let active_aids = |status_json: &Json| {
        let aids = status_json["accessibility"].as_array().cloned().unwrap_or_default();
        aids.iter().filter(|aid| aid[1] == true).map(|aid| aid[0].as_str().unwrap_or("").into()).collect()
    };
    let aids_before: Vec<String> = active_aids(&status());
    assert!(aids_before.is_empty() && status()["capture"] == true, "{}", status());
    assert_eq!(status()["lens"], false);

    let files_before = read_files(&home.0.join(".config"));
    home.run(&["--accessibility", "--dry-run"], &["y", "a"]);
    assert_eq!(read_files(&home.0.join(".config")), files_before);

    let output = home.run(&["--accessibility"], &["y", "a"]);
    let config = home.read_config();
    // Only the aids are set up, so the config gets no pills.
    assert_eq!((&config["theme"], &config["bar"]), (&json!("highcontrast/dark"), &Json::Null), "{output}");
    assert!(home.read_text(".config/ostrobar/config.json").contains("// mine"));
    let aids_after: Vec<String> = active_aids(&status());
    assert_eq!(aids_after.len(), 7, "{aids_after:?} {output}");
    home.run(&["--undo"], &[]);
    assert_eq!(home.read_text(".config/ostrobar/config.json"), own_text);
}

/// Returns a home where pacman "installs" the weather pill: afterwards the pill's folder is there.
fn home_with_package_manager(name: &str) -> TestHome {
    let home = TestHome::new(name);
    let (pill_folder, sudo_log) = (home.0.join("shipped/pills/weather"), home.0.join("sudo"));
    let pill_json = "{ \\\"serviceText\\\": \\\"The weather.\\\" }";
    home.add_program(
        "sudo",
        &format!(
            "echo \"$@\" >>'{}'; case \"$*\" in *-S*weather*) /bin/mkdir -p '{there}'; echo \"{pill_json}\" >'{there}/WeatherConfig.json';; *-Rs*weather*) /bin/rm -r '{there}';; esac",
            sudo_log.display(),
            there = pill_folder.display(),
        ),
    );
    home.add_program(
        "pacman",
        &format!(
            "[ \"$1\" = -T ] || exit 0; shift; for p; do case $p in ostrobar-weather) [ -d '{}' ] || echo $p;; ostrobar-*) echo $p;; esac; done",
            pill_folder.display()
        ),
    );
    home
}

#[test]
fn one_pill_is_added_and_removed() {
    let home = home_with_package_manager("one-pill");
    let own_text = "{\n    // my row\n    \"bar\": { \"left\": [\"clock\"], \"right\": [\"settings\"] },\n    \"language\": \"en\"\n}\n";
    home.write_file(".config/ostrobar/config.json", own_text);
    let config_text = || home.read_text(".config/ostrobar/config.json");

    home.run(&["--add", "weather", "bar/left", "--dry-run"], &[]);
    assert_eq!((config_text().as_str(), home.read_text("sudo").as_str()), (own_text, ""));
    // If the package is declined, the pill isn't put on the bar, because it isn't there.
    home.run(&["--add", "weather", "bar/left"], &["n"]);
    assert_eq!(config_text(), own_text);

    let output = home.run(&["--add", "weather", "bar/left"], &["y", "y"]);
    assert_eq!(home.read_text("sudo"), "pacman -S --needed ostrobar-weather\n", "{output}");
    assert_eq!(config_text(), own_text.replace("[\"clock\"]", "[\"clock\", \"weather\"]"), "{output}");
    let output = home.run(&["--add", "weather", "bar/left"], &["y", "y"]);
    assert!(output.contains("already") && config_text().matches("weather").count() == 1, "{output}");

    let output = home.run(&["--remove", "weather"], &["y", "y"]);
    assert_eq!(home.read_config()["bar"], json!({ "left": ["clock"], "right": ["settings"] }), "{output}");
    assert!(home.read_text("sudo").ends_with("pacman -Rs ostrobar-weather\n"), "{output}");
}

#[test]
fn a_pill_runs_its_own_set_up() {
    let home = TestHome::new("own-set-up");
    home.write_file(
        ".config/ostrobar/config.json",
        "{ \"bar\": { \"left\": [\"clock\", { \"mine\": { \"a\": 1 } }] }, \"language\": \"en\" }\n",
    );
    home.write_file(
        "shipped/pills/mine/MineConfig.json",
        "{ \"setup\": true, \"settings\": { \"a\": 0, \"b\": 2 } }",
    );
    // This pill counts as set up once its set-up has been run. It writes the settings it wants to change to a
    // separate file.
    let log_file = home.0.join("told").display().to_string();
    home.write_file(
        "shipped/pills/mine/pill",
        &format!(
            "#!/bin/sh\ncase \"$2\" in --status) [ -e done ] && echo all of it;; --undo) /bin/rm done;; *) echo \"$OSTROBAR_LANG $OSTROBAR_SETTINGS\" >>'{log_file}'; : >done; echo '{{ \"b\": 5 }}' >\"$OSTROBAR_CHANGES\";; esac"
        ),
    );
    fs::set_permissions(home.0.join("shipped/pills/mine/pill"), fs::Permissions::from_mode(0o755)).unwrap();
    let output = home.run(&["--pill", "mine"], &["y"]);
    assert_eq!(home.read_text("told"), "en {\"a\":1,\"b\":2}\n", "{output}");
    assert_eq!(home.read_config()["bar"]["left"][1], json!({ "mine": { "a": 1, "b": 5 } }), "{output}");
    // The set-up has been done, so it doesn't run again unless the user asks for it.
    let output = home.run(&["--add", "mine", "bar/side/left/top"], &["y"]);
    assert!(output.contains("mine is set up: all of it."), "{output}");
    assert_eq!(home.read_text("told").lines().count(), 1, "{output}");
    let refused_run = home.run_for_output(&[], &["--pill", "mine", "--undo", "--dry-run"], &[]);
    assert!(!refused_run.status.success(), "undoing has no dry run");
    assert!(home.0.join("shipped/pills/mine/done").exists());
    home.run(&["--pill", "mine", "--undo"], &[]);
    assert!(!home.0.join("shipped/pills/mine/done").exists());
    let output = home.run(&["--pill", "clock"], &[]);
    assert!(output.contains("Nothing to change."), "{output}");
}

#[test]
fn a_pill_is_added_only_for_its_services() {
    let home = home_with_package_manager("one-service");
    home.write_file(".config/ostrobar/config.json", "{ \"bar\": { \"left\": [\"clock\"] } }\n");
    let output = home.run(&["--add-services", "weather"], &["y", "y"]);
    assert_eq!(
        home.read_config(),
        json!({ "bar": { "left": ["clock"] }, "services": ["weather"], "extras": { "weather.now": true } }),
        "{output}"
    );
    let output = home.run(&["--remove", "weather"], &["y", "y"]);
    assert_eq!(home.read_config()["bar"], json!({ "left": ["clock"] }), "{output}");
    assert_eq!(home.read_config().get("services"), None, "{output}");

    // "weather" is also the name of an app in this mode, and that one has to stay.
    let modes =
        json!({ "film": { "when": { "apps": ["weather"] }, "bar": { "left": ["weather", "clock"] } } });
    home.write_file("shipped/pills/weather/WeatherConfig.json", "{}");
    home.write_file(".config/ostrobar/config.json", &json!({ "bar": {}, "modes": modes }).to_string());
    let output = home.run(&["--remove", "weather"], &["y", "y"]);
    let film_mode = &home.read_config()["modes"]["film"];
    assert_eq!(
        *film_mode,
        json!({ "when": { "apps": ["weather"] }, "bar": { "left": ["clock"] } }),
        "{output}"
    );
}

#[test]
fn a_key_in_use_is_left_alone() {
    let home = TestHome::new("taken");
    home.write_file(".config/ostrobar/config.json", "{ \"language\": \"en\" }\n");
    let lua = "hl.bind(\"SUPER+ALT+s\", hl.dsp.exec_cmd(\"slurp\"))\nhl.bind(\"SUPER + ALT + equal\", hl.dsp.exec_cmd(\"bc\"))\n";
    home.write_file(".config/hypr/hyprland.lua", lua);
    let output = home.run(&[], &["", "y", "a"]);
    let new_lua = home.read_text(".config/hypr/hyprland.lua");
    for key in ["Super+Alt+S", "Super+Alt+="] {
        assert!(
            output.contains(&format!("{key} is already used in hyprland.lua, so it isn't added.")),
            "{key}: {output}"
        );
    }
    assert!(!new_lua.contains("ALT + S\"") && new_lua.matches("ALT + equal").count() == 1, "{new_lua}");
    assert!(
        ["8", "plus", "minus"].iter().all(|key| new_lua.contains(&format!("ALT + {key}\", function"))),
        "{new_lua}"
    );
    assert!(!output.contains("Orca off and on") && output.contains("zoom on and off"), "{output}");
}

#[test]
fn screens_are_asked_about_with_any_config() {
    let home = TestHome::new("screens");
    home.write_file(".config/ostrobar/config.json", "{ \"language\": \"en\" }\n");
    home.write_file(".config/hypr/hyprland.lua", "-- mine\n");
    let screens_json = json!([{ "name": "TEST-9", "width": 3840, "height": 2160, "refreshRate": 60.0, "scale": 1.0,
        "availableModes": ["3840x2160@60.00Hz"] },
        { "name": "ostrobar-shared", "width": 3840, "height": 2160, "refreshRate": 60.0, "scale": 1.0 }]);
    home.add_program("hyprctl", &format!("[ \"$1\" != monitors ] || echo '{screens_json}'"));
    let run = || home.run_with_environment(&[("HYPRLAND_INSTANCE_SIGNATURE", "test")], &[], &[]);
    let output = run();
    let monitor_line =
        "hl.monitor({ output = \"TEST-9\", mode = \"3840x2160@60\", position = \"auto\", scale = 1.5 })";
    let lua = home.read_text(".config/hypr/hyprland.lua");
    assert!(lua.contains(monitor_line) && !lua.contains("ostrobar-shared"), "{output}");
    // The config has a line for the screen now, so Enter means "no".
    let output = run();
    assert!(output.contains("scale of each screen? [y/N]"), "{output}");
    assert_eq!(home.read_text(".config/hypr/hyprland.lua").matches("hl.monitor").count(), 1);
}

#[test]
fn the_capture_plugin_is_built_and_loaded() {
    let home = TestHome::new("capture");
    for program in ["c++", "pkg-config"] {
        home.add_program(program, "exit 0");
    }
    for tool in ["sh", "mkdir", "rm", "grep", "tail", "cat"] {
        symlink(Path::new("/usr/bin").join(tool), home.0.join("bin").join(tool)).unwrap();
    }
    home.add_program("git", "for to; do :; done; [ \"$1\" != clone ] || mkdir -p \"$to/.git\"");
    home.add_program("make", "echo 'no headers' >&2; exit 1");
    home.add_program("Hyprland", "echo '\"commit\": \"one\"'");
    home.write_file(".config/hypr/hyprland.lua", "-- mine\n");
    let library_file = ".local/share/ostrobar/capture/ostrobar-capture.so";
    let own_text = "{ \"language\": \"en\" }\n";
    home.write_file(".config/ostrobar/config.json", own_text);
    let output = home.run(&[], &[]);
    assert!(
        output.contains("Build and load it? [y/N]") && !home.0.join(".local/share/ostrobar").exists(),
        "{output}"
    );

    // If something is left out of captures, the usual answer is "yes". A plugin that can't be built isn't
    // loaded.
    home.write_file(
        ".config/ostrobar/config.json",
        "{ \"language\": \"en\", \"captures\": { \"pills\": { \"mail\": \"leftOut\" } } }\n",
    );
    let output = home.run(&[], &[]);
    assert!(output.contains("It couldn't be built (no headers)") && output.contains("Building."), "{output}");
    assert!(!home.read_text(".config/hypr/hyprland.lua").contains("plugin"));
    home.add_program("make", "echo built >\"$3/ostrobar-capture.so\"");
    let output = home.run(&[], &[]);
    let load_line = format!("pcall(hl.plugin.load, os.getenv(\"HOME\") .. \"/{library_file}\")");
    assert_eq!(home.read_text(".config/hypr/hyprland.lua").matches(&load_line).count(), 1, "{output}");
    assert_eq!(home.read_text(library_file), "built\n");
    let output = home.run(&[], &[]);
    assert!(output.contains("already loaded from") && !output.contains("Building."), "{output}");
    // This is how the user gets a newer version.
    home.add_program("make", "echo newer >\"$3/ostrobar-capture.so\"");
    let output = home.run(&["--capture"], &[]);
    assert_eq!(home.read_text(library_file), "newer\n", "{output}");
    assert_eq!(home.read_text(".config/hypr/hyprland.lua").matches(&load_line).count(), 1, "{output}");
}

#[test]
fn the_lens_has_a_run_of_its_own() {
    let home = TestHome::new("lens");
    for program in ["c++", "pkg-config"] {
        home.add_program(program, "exit 0");
    }
    for tool in ["sh", "mkdir", "rm", "grep", "tail", "cat"] {
        symlink(Path::new("/usr/bin").join(tool), home.0.join("bin").join(tool)).unwrap();
    }
    home.add_program("git", "for to; do :; done; [ \"$1\" != clone ] || mkdir -p \"$to/.git\"");
    home.add_program("make", "echo built >\"$3/ostrobar-cursor-lens.so\"");
    home.add_program("Hyprland", "echo '\"commit\": \"one\"'");
    home.write_file(".config/hypr/hyprland.lua", "-- mine\n");
    home.write_file(".config/ostrobar/config.json", "{ \"language\": \"en\" }\n");
    let output = home.run(&["--lens"], &[]);
    assert!(output.contains("Magnifying glass around the cursor") && !output.contains('{'), "{output}");
    let load_line = "pcall(hl.plugin.load, os.getenv(\"HOME\") .. \"/.local/share/ostrobar/lens/ostrobar-cursor-lens.so\")";
    let lua = home.read_text(".config/hypr/hyprland.lua");
    assert_eq!(lua.matches(load_line).count(), 1, "{output}");
    assert!(!lua.contains("ostrobar-capture"), "{lua}");
    assert!(home.run(&["--lens"], &[]).contains("already loaded from"));
}

#[test]
fn every_change_is_described() {
    let home = home_with_package_manager("said");
    let write_config = |text: &str| home.write_file(".config/ostrobar/config.json", text);
    // The weather is on the bar of a particular screen and in a mode.
    write_config(
        r#"{ "language": "en", "bar": { "left": ["clock"] }, "monitors": { "DP-1": { "left": ["weather"] } },
            "modes": { "game": { "bar": { "right": ["weather"] } } } }"#,
    );
    let output = home.run(&["--remove", "weather"], &["y", "y"]);
    assert!(output.contains("• No longer on the bar: Weather"), "{output}");
    assert!(!output.contains("The lines in the file:"), "{output}");

    // Here the pill is added only in a mode.
    write_config(
        r#"{ "language": "en", "bar": { "left": ["clock"] }, "modes": { "game": { "bar": { "left": ["clock"] } } } }"#,
    );
    let output = home.run(&["--add", "weather", "modes/game/bar/right"], &["y", "y"]);
    assert!(output.to_lowercase().contains("• new on the bar: weather"), "{output}");

    // With a mistake in the config, the changes can't be described in words, so the changed lines are shown.
    write_config("{ \"language\": \"en\"\n \"theme\": 1 }");
    let output = home.run(&[], &["1"]);
    let repair_output = output.split_once("Spara ändringarna?").unwrap().0;
    assert!(repair_output.contains("Raderna i filen:") && !repair_output.contains('•'), "{output}");
}
