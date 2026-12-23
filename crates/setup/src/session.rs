//! Other programs in the session: the clipboard history, an input method, and the program that shows the
//! notifications.

use crate::{
    hyprland, lua,
    packages::{has_program, succeeds},
    run::Run,
};
use ostrobar_core::folders;
use std::{
    env, fs, io,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// The program that keeps the clipboard history. Its package has the same name.
pub const CLIPBOARD: &str = "cliphist";
const KEEPS: &str = "cliphist store";
const WATCHERS: [&str; 2] =
    ["wl-paste --type text --watch cliphist store", "wl-paste --type image --watch cliphist store"];
/// The setting in cliphist's config that says where the history is stored.
const PLACE: &str = "db-path";
/// The name on the session bus that belongs to the program that shows the notifications.
pub const NOTIFICATIONS: &str = "org.freedesktop.Notifications";

pub struct InputMethod {
    program: &'static str,
    pub title: &'static str,
    /// The command that starts it at login.
    command: &'static str,
    /// Its name in the environment variables that Qt and X11 apps read.
    module: &'static str,
}

const METHODS: [InputMethod; 2] = [
    InputMethod { program: "fcitx5", title: "fcitx5", command: "fcitx5 -d", module: "fcitx" },
    InputMethod { program: "ibus-daemon", title: "IBus", command: "ibus-daemon -drx", module: "ibus" },
];

/// Offers to record the clipboard from login on, and to keep the history in memory. By default cliphist
/// stores it for good in a file that isn't encrypted.
pub fn clipboard(run: &mut Run) -> Result<(), String> {
    if !has_program(CLIPBOARD) {
        return Ok(());
    }
    println!("\n{}: {}", run.bold("the_clipboard_history"), run.t("the_launcher_s_clipboard_tab_shows", &[]));
    let file = hyprland::file(run);
    if file.exists() {
        if lua::says(&hyprland::text(run), KEEPS) {
            println!("  ✓ {}", run.t("starts_recording_it_already", &[("name", "hyprland.lua".into())]));
        } else {
            let block = lua::at_login("the clipboard's history", &WATCHERS);
            let is_added = run.offer("the_clipboard_history", &file, &block)?;
            if is_added && !succeeds(&["pgrep", "-f", KEEPS]) {
                WATCHERS.iter().for_each(|one| run.start_in_hyprland(one));
            }
        }
    }
    let Some(runtime) = folder("XDG_RUNTIME_DIR") else { return Ok(()) };
    let (ram, config) = (runtime.join("cliphist/db"), run.config_folder().join("cliphist/config"));
    let text = folders::read(&config).ok().flatten().unwrap_or_default();
    if let Some(place) = place(&text) {
        let group = ("group", place.into());
        if !Path::new(place).starts_with(&runtime) {
            let values = [("home_path", run.short(&config).into()), group];
            println!("  {}", run.t("your_keeps_it_at_left_as", &values));
            return Ok(());
        }
        println!("  ✓ {}", run.t("it_s_kept_in_ram_already", &[group]));
    } else {
        let disk = ("get", run.short(&on_disk(run)).into());
        println!("\n{}", run.t("cliphist_keeps_everything_you_copy_in", &[disk]));
        let line = format!("{PLACE} {}", ram.display());
        run.shown(&line);
        if !run.may(&run.t("keep_it_in_ram", &[]), true) {
            return Ok(());
        }
        let block = format!("\n# in memory, emptied when you log out (ostrobar setup)\n{line}\n");
        run.add(&run.t("the_clipboard_history_in_ram", &[]), &config, &block)?;
    }
    let disk = on_disk(run);
    if run.dry || !disk.exists() {
        return Ok(());
    }
    println!("\n{}", run.t("there_s_a_history_on_disk", &[("home_path", run.short(&disk).into())]));
    // If a history has already been started in memory, it isn't overwritten.
    if !ram.exists() && run.ask(&run.t("move_it_into_ram_and_delete", &[]), false) {
        into_memory(&disk, &ram).map_err(|e| format!("{}: {e}", disk.display()))?;
        println!("  {}", run.t("moved_into_ram_the_copy_on", &[]));
    }
    Ok(())
}

/// Returns where the history is stored, if cliphist's config says so.
fn place(config: &str) -> Option<&str> {
    let mut lines = config.lines().map(str::split_whitespace);
    lines.find_map(|mut words| (words.next() == Some(PLACE)).then(|| words.next())?)
}

fn folder(name: &str) -> Option<PathBuf> {
    env::var_os(name).map(PathBuf::from).filter(|path| path.is_absolute())
}

fn on_disk(run: &Run) -> PathBuf {
    folder("XDG_CACHE_HOME").unwrap_or_else(|| run.home().join(".cache")).join("cliphist/db")
}

/// Moves the history from the disk into memory, where only the user can read it. The file on the disk is
/// deleted only after the copy is complete.
fn into_memory(disk: &Path, ram: &Path) -> io::Result<()> {
    if let Some(folder) = ram.parent() {
        fs::DirBuilder::new().recursive(true).mode(0o700).create(folder)?;
    }
    fs::copy(disk, ram)?;
    fs::set_permissions(ram, fs::Permissions::from_mode(0o600))?;
    let shredded = Command::new("shred").arg("-u").arg(disk).stderr(Stdio::null()).status();
    if !shredded.is_ok_and(|done| done.success()) {
        fs::remove_file(disk)?;
    }
    // This deletes cliphist's folder too, but only if it is empty.
    _ = disk.parent().map(fs::remove_dir);
    Ok(())
}

pub fn installed_method() -> Option<InputMethod> {
    METHODS.into_iter().find(|method| has_program(method.program))
}

/// Sets up the installed input method for every app. Qt apps only use it if environment variables tell them
/// to.
pub fn input_method(run: &mut Run) -> Result<(), String> {
    let file = hyprland::file(run);
    let method = installed_method().filter(|_| file.exists());
    let Some(InputMethod { program, command, module, .. }) = method else { return Ok(()) };
    let installed = run.t("is_installed_for_typing_japanese_chinese", &[("im", program.into())]);
    println!("\n{}: {installed}", run.bold("input_method"));
    let text = hyprland::text(run);
    if lua::says(&text, "QT_IM_MODULE") {
        println!("  ✓ {}", run.t("sets_it_up_already", &[("name", "hyprland.lua".into())]));
        return Ok(());
    }
    let mut block = format!(
        "\n-- the input method for every app (ostrobar setup)\n\
         hl.env(\"QT_IM_MODULES\", \"wayland;{module}\")\nhl.env(\"XMODIFIERS\", \"@im={module}\")\n"
    );
    if !lua::starts(&text, program) {
        block += &lua::at_login("it", &[command]);
    }
    if run.offer("input_method", &file, &block)? {
        println!("  {}", run.t("it_takes_effect_when_you_log", &[]));
    }
    Ok(())
}

/// Offers to stop another program that shows the notifications, because only one program can do that.
pub fn other_notifier(run: &Run) {
    let Some(process) = who_has(NOTIFICATIONS) else { return };
    let name = fs::read_to_string(format!("/proc/{process}/comm")).unwrap_or_default();
    let name = name.trim();
    // A Quickshell shell is left out, because the user is told about it together with the other bars.
    if name.is_empty() || name.starts_with("ostrobar-") || ["qs", "quickshell"].contains(&name) {
        return;
    }
    let off = format!("systemctl --user disable --now {name}");
    let values = [
        ("bold", run.bold_text(name).into()),
        ("pid", process.as_str().into()),
        ("name", name.into()),
        ("command", off.into()),
    ];
    println!("\n{}", run.t("handles_notifications_now_process_ostrobar_does", &values));
    if run.may(&run.t("stop_now", &[("name", name.into())]), false) {
        run.command(&["kill", &process]);
    }
}

/// Returns the id of the process that owns a name on the session bus.
fn who_has(name: &str) -> Option<String> {
    const BUS: [&str; 3] = ["org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus"];
    let mut ask = Command::new("busctl");
    ask.args(["--user", "--timeout=5", "call"]).args(BUS).args(["GetConnectionUnixProcessID", "s", name]);
    let said = ask.stderr(Stdio::null()).output().ok().filter(|out| out.status.success())?;
    let said = String::from_utf8_lossy(&said.stdout).into_owned();
    said.split_whitespace().nth(1).filter(|id| id.bytes().all(|b| b.is_ascii_digit())).map(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn where_the_history_is() {
        assert_eq!(place("# db-path /no\nmax-items 5\n  db-path  /run/user/1/db\n"), Some("/run/user/1/db"));
        assert_eq!(place("db-path-x /no\n"), None);
    }
}
