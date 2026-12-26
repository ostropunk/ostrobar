//! Other programs in the session: the clipboard history, an input method, and the program that shows the
//! notifications.

use crate::{
    hyprland, lua,
    packages::{has_program, run_succeeds},
    run::Run,
};
use ostrobar_core::{files, folders, pills};
use std::{
    env, fs, io,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// The program that keeps the clipboard history. Its package has the same name.
pub const CLIPBOARD: &str = "cliphist";
const RECORD_COMMAND: &str = "cliphist store";
const RECORDERS: [&str; 2] =
    ["wl-paste --type text --watch cliphist store", "wl-paste --type image --watch cliphist store"];
/// The setting in cliphist's config that says where the history is stored.
const PLACE_SETTING: &str = "db-path";

pub struct InputMethod {
    program: &'static str,
    pub title: &'static str,
    /// The command that starts it at login.
    command: &'static str,
    /// Its name in the environment variables that Qt and X11 apps read.
    module_name: &'static str,
}

const INPUT_METHODS: [InputMethod; 2] = [
    InputMethod { program: "fcitx5", title: "fcitx5", command: "fcitx5 -d", module_name: "fcitx" },
    InputMethod { program: "ibus-daemon", title: "IBus", command: "ibus-daemon -drx", module_name: "ibus" },
];

/// Offers to record the clipboard from login on, and to keep the history in memory. By default cliphist
/// stores it for good in a file that isn't encrypted.
pub fn set_up_clipboard(run: &mut Run) -> Result<(), String> {
    if !has_program(CLIPBOARD) {
        return Ok(());
    }
    println!(
        "\n{}: {}",
        run.t_bold("the_clipboard_history"),
        run.t("the_launcher_s_clipboard_tab_shows", &[])
    );
    let file = hyprland::config_file(run);
    if file.exists() {
        if lua::has_code(&hyprland::config_text(run), RECORD_COMMAND) {
            println!("  ✓ {}", run.t("starts_recording_it_already", &[("name", "hyprland.lua".into())]));
        } else {
            let block = lua::login_block("the clipboard's history", &RECORDERS);
            let is_added = run.offer_addition("the_clipboard_history", &file, &block)?;
            if is_added && !run_succeeds(&["pgrep", "-f", RECORD_COMMAND]) {
                RECORDERS.iter().for_each(|command| run.start_in_hyprland(command));
            }
        }
    }
    let Some(runtime_folder) = folder_from_environment("XDG_RUNTIME_DIR") else { return Ok(()) };
    let (memory_file, config_file) =
        (runtime_folder.join("cliphist/db"), run.config_folder().join("cliphist/config"));
    let text = folders::read_file(&config_file).ok().flatten().unwrap_or_default();
    if let Some(place) = history_place(&text) {
        let place_value = ("group", place.into());
        if !Path::new(place).starts_with(&runtime_folder) {
            let values = [("home_path", run.short_path(&config_file).into()), place_value];
            println!("  {}", run.t("your_keeps_it_at_left_as", &values));
            return Ok(());
        }
        println!("  ✓ {}", run.t("it_s_kept_in_ram_already", &[place_value]));
    } else {
        let disk_value = ("disk_file", run.short_path(&history_on_disk(run)).into());
        println!("\n{}", run.t("cliphist_keeps_everything_you_copy_in", &[disk_value]));
        let line = format!("{PLACE_SETTING} {}", memory_file.display());
        run.show_added_line(&line);
        if !run.confirm_change(&run.t("keep_it_in_ram", &[]), true) {
            return Ok(());
        }
        let block = format!("\n# in memory, emptied when you log out (ostrobar setup)\n{line}\n");
        run.add_to_file(&run.t("the_clipboard_history_in_ram", &[]), &config_file, &block)?;
    }
    let disk_file = history_on_disk(run);
    if run.is_dry_run || !disk_file.exists() {
        return Ok(());
    }
    println!("\n{}", run.t("there_s_a_history_on_disk", &[("home_path", run.short_path(&disk_file).into())]));
    // If a history has already been started in memory, it isn't overwritten.
    if !memory_file.exists() && run.ask_yes_no(&run.t("move_it_into_ram_and_delete", &[]), false) {
        move_into_memory(&disk_file, &memory_file).map_err(|e| format!("{}: {e}", disk_file.display()))?;
        println!("  {}", run.t("moved_into_ram_the_copy_on", &[]));
    }
    Ok(())
}

/// Returns where the history is stored, if cliphist's config says so.
fn history_place(config: &str) -> Option<&str> {
    let mut lines = config.lines().map(str::split_whitespace);
    lines.find_map(|mut words| (words.next() == Some(PLACE_SETTING)).then(|| words.next())?)
}

fn folder_from_environment(name: &str) -> Option<PathBuf> {
    env::var_os(name).map(PathBuf::from).filter(|path| path.is_absolute())
}

fn history_on_disk(run: &Run) -> PathBuf {
    folder_from_environment("XDG_CACHE_HOME").unwrap_or_else(|| run.home().join(".cache")).join("cliphist/db")
}

/// Moves the history from the disk into memory, where only the user can read it. The file on the disk is
/// deleted only after the copy is complete.
fn move_into_memory(disk_file: &Path, memory_file: &Path) -> io::Result<()> {
    if let Some(folder) = memory_file.parent() {
        fs::DirBuilder::new().recursive(true).mode(0o700).create(folder)?;
    }
    // Nothing is left there if the memory is full. A part of the history would look like one that has been started in
    // memory, and then it would never be moved.
    files::save(memory_file, fs::read(disk_file)?)?;
    fs::set_permissions(memory_file, fs::Permissions::from_mode(0o600))?;
    let result = Command::new("shred").arg("-u").arg(disk_file).stderr(Stdio::null()).status();
    if !result.is_ok_and(|status| status.success()) {
        fs::remove_file(disk_file)?;
    }
    // This deletes cliphist's folder too, but only if it is empty.
    _ = disk_file.parent().map(fs::remove_dir);
    Ok(())
}

pub fn installed_input_method() -> Option<InputMethod> {
    INPUT_METHODS.into_iter().find(|method| has_program(method.program))
}

/// Sets up the installed input method for every app. Qt apps only use it if environment variables tell them
/// to.
pub fn set_up_input_method(run: &mut Run) -> Result<(), String> {
    let file = hyprland::config_file(run);
    let method = installed_input_method().filter(|_| file.exists());
    let Some(InputMethod { program, command, module_name: module, .. }) = method else { return Ok(()) };
    let installed_text = run.t("is_installed_for_typing_japanese_chinese", &[("im", program.into())]);
    println!("\n{}: {installed_text}", run.t_bold("input_method"));
    let text = hyprland::config_text(run);
    if lua::has_code(&text, "QT_IM_MODULE") {
        println!("  ✓ {}", run.t("sets_it_up_already", &[("name", "hyprland.lua".into())]));
        return Ok(());
    }
    let mut block = format!(
        "\n-- the input method for every app (ostrobar setup)\n\
         hl.env(\"QT_IM_MODULES\", \"wayland;{module}\")\nhl.env(\"XMODIFIERS\", \"@im={module}\")\n"
    );
    if !lua::starts_program(&text, program) {
        block += &lua::login_block("it", &[command]);
    }
    if run.offer_addition("input_method", &file, &block)? {
        println!("  {}", run.t("it_takes_effect_when_you_log", &[]));
    }
    Ok(())
}

/// Offers to stop another program that shows the notifications, because only one program can do that.
pub fn offer_to_stop_other_notifier(run: &Run) {
    let Some(process) = bus_name_owner(pills::NOTIFICATIONS_BUS_NAME) else { return };
    let name = fs::read_to_string(format!("/proc/{process}/comm")).unwrap_or_default();
    let name = name.trim();
    // A Quickshell shell is left out, because the user is told about it together with the other bars.
    if name.is_empty() || name.starts_with("ostrobar-") || ["qs", "quickshell"].contains(&name) {
        return;
    }
    let disable_command = format!("systemctl --user disable --now {name}");
    let values = [
        ("bold", run.bold_text(name).into()),
        ("pid", process.as_str().into()),
        ("name", name.into()),
        ("command", disable_command.into()),
    ];
    println!("\n{}", run.t("handles_notifications_now_process_ostrobar_does", &values));
    if run.confirm_change(&run.t("stop_now", &[("name", name.into())]), false) {
        run.run_command(&["kill", &process]);
    }
}

/// Returns the id of the process that owns a name on the session bus.
fn bus_name_owner(name: &str) -> Option<String> {
    const BUS: [&str; 3] = ["org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus"];
    let mut command = Command::new("busctl");
    command.args(["--user", "--timeout=5", "call"]).args(BUS).args(["GetConnectionUnixProcessID", "s", name]);
    let answer = command.stderr(Stdio::null()).output().ok().filter(|output| output.status.success())?;
    let answer_text = String::from_utf8_lossy(&answer.stdout).into_owned();
    answer_text
        .split_whitespace()
        .nth(1)
        .filter(|id| id.bytes().all(|byte| byte.is_ascii_digit()))
        .map(Into::into)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn the_history_place_is_read() {
        assert_eq!(
            history_place("# db-path /no\nmax-items 5\n  db-path  /run/user/1/db\n"),
            Some("/run/user/1/db")
        );
        assert_eq!(history_place("db-path-x /no\n"), None);
    }

    #[test]
    fn a_history_that_cant_be_moved_can_be_moved_later() {
        let folder = env::temp_dir().join(format!("ostrobar-setup-history-{}", std::process::id()));
        let (disk_file, memory_file) = (folder.join("disk/db"), folder.join("memory/db"));
        fs::create_dir_all(folder.join("disk")).unwrap();
        // This file can be opened, but not read from its start, so the copying fails when it has begun.
        assert!(move_into_memory(Path::new("/proc/self/mem"), &memory_file).is_err());
        assert_eq!(fs::read_dir(folder.join("memory")).unwrap().count(), 0, "nothing is left behind");
        fs::write(&disk_file, "copied").unwrap();
        move_into_memory(&disk_file, &memory_file).unwrap();
        assert_eq!(fs::read_to_string(&memory_file).unwrap(), "copied");
        assert_eq!(fs::metadata(&memory_file).unwrap().permissions().mode() & 0o777, 0o600);
        assert!(!disk_file.exists());
        fs::remove_dir_all(folder).unwrap();
    }
}
