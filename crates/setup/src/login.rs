//! How the user gets into Hyprland: through a login screen that looks like the bar, or directly after logging
//! in on the first console.

use crate::{
    keyboard,
    packages::has_program,
    run::{Run, is_in_hyprland},
};
use ostrobar_core::folders;
use std::{
    env, fs,
    path::Path,
    process::{Command, Stdio},
};

pub const SDDM: &str = "sddm";
/// The service that starts the login screen at boot. It is an alias of the login screen's own service.
const LOGIN_SCREEN_SERVICE: &str = "display-manager.service";
/// The service that asks for the login on the first console.
const CONSOLE_SERVICE: &str = "getty@tty1.service";
/// The folder where the login screen's install.sh puts the bar's look.
const INSTALLED_LOOK_FOLDER: &str = "/usr/share/sddm/themes/ostrobar";
const LOOK_FILE: &str = "Main.qml";
const HYPRLAND_COMMANDS: [&str; 2] = ["start-hyprland", "Hyprland"];
/// The file that each shell reads at login.
const PROFILES: [(&str, &str); 2] = [("bash", ".bash_profile"), ("zsh", ".zprofile")];

/// Where Hyprland will be started from next time.
#[derive(Clone, Copy, PartialEq, Eq)]
enum HyprlandStart {
    LoginScreen,
    Console,
    Nowhere,
}

/// Offers a login screen, or otherwise a start from the console, and tells the user how to get into Hyprland
/// from here.
pub fn set_up_hyprland_start(run: &mut Run, has_screen_reader: bool) -> Result<(), String> {
    let start = if offer_login_screen(run, has_screen_reader) {
        HyprlandStart::LoginScreen
    } else {
        offer_console_start(run)?
    };
    if !is_in_hyprland() {
        let instructions = match start {
            HyprlandStart::LoginScreen => run.t("restart_the_computer_sudo_reboot_the", &[]),
            HyprlandStart::Console => run.t("log_out_exit_and_in_again", &[]),
            HyprlandStart::Nowhere => {
                run.t("type_on_a_text_console_after", &[("hyprland", HYPRLAND_COMMANDS[0].into())])
            }
        };
        println!("\n{}: {instructions}", run.t_bold("into_hyprland"));
    }
    Ok(())
}

/// Returns the name of the login screen's service, or None if there is no login screen.
fn login_screen_name() -> Option<String> {
    let service = service_property("Id", LOGIN_SCREEN_SERVICE)?;
    // If systemd answers with the alias itself, no service is behind it, so there is no login screen.
    let name = service.strip_suffix(".service").filter(|_| service != LOGIN_SCREEN_SERVICE)?;
    Some(name.into())
}

fn service_property(property: &str, service: &str) -> Option<String> {
    let output = Command::new("systemctl")
        .args(["show", "-P", property, service])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    Some(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// Whether the first console logs this user in without asking.
fn has_automatic_login() -> bool {
    let user = env::var("USER").unwrap_or_default();
    service_property("ExecStart", CONSOLE_SERVICE)
        .is_some_and(|command_line| autologin_user(&command_line).is_some_and(|name| name == user))
}

/// Returns the user that agetty logs in by itself, according to its command line.
fn autologin_user(command_line: &str) -> Option<&str> {
    let mut words = command_line.split_whitespace();
    while let Some(word) = words.next() {
        if matches!(word, "--autologin" | "-a") {
            return words.next();
        }
        if let Some(name) = word.strip_prefix("--autologin=").or_else(|| word.strip_prefix("-a")) {
            return Some(name);
        }
    }
    None
}

/// Whether there is no login screen and none is needed, because the console logs the user in by itself.
pub fn needs_no_login_screen() -> bool {
    login_screen_name().is_none() && has_automatic_login()
}

/// Offers SDDM with the bar's look, if SDDM is the login screen or there is none. Returns whether it will be
/// the login screen from the next start. It isn't offered to a user with a screen reader, which can't read
/// SDDM, only the login on the console.
fn offer_login_screen(run: &Run, has_screen_reader: bool) -> bool {
    let current_screen = login_screen_name();
    if !run.is_app_themed(SDDM) || current_screen.as_ref().is_some_and(|name| name != SDDM) {
        return false;
    }
    let is_sddm = current_screen.is_some();
    if needs_no_login_screen() {
        return false;
    }
    if has_screen_reader {
        let text_key = if is_sddm { "sddm_can_t_be_read_by" } else { "none_as_sddm_can_t_be" };
        println!("\n{}: {}", run.t_bold("the_login_screen"), run.t(text_key, &[]));
        return false;
    }
    let own_look_folder = run.folders.theme_templates_folder().join("apps/sddm");
    let is_current = fs::read(Path::new(INSTALLED_LOOK_FOLDER).join(LOOK_FILE)).is_ok_and(|installed_look| {
        fs::read(own_look_folder.join("ostrobar").join(LOOK_FILE))
            .is_ok_and(|own_look| own_look == installed_look)
    });
    if is_sddm && is_current {
        println!("\n  ✓ {}", run.t("the_login_screen_sddm_in_the", &[]));
        keyboard::set_login_screen_layout(run);
        return true;
    }
    let text_key = if is_sddm { "sddm_in_the_bar_s_look" } else { "there_s_none_you_log_in" };
    println!("\n{}: {}", run.t_bold("the_login_screen"), run.t(text_key, &[]));
    let script = own_look_folder.join("install.sh").display().to_string();
    let values = [("sh", script.as_str().into()), ("remove", "install.sh --remove".into())];
    println!("{}", run.t("script_changes_system_files", &values));
    if !run.is_dry_run && !run.ask_yes_no(&run.t("use_it", &[]), true) {
        return false;
    }
    let is_installed = (has_program(SDDM) || run.run_command(&["sudo", "pacman", "-S", "--needed", SDDM]))
        && run.run_command(&["sudo", "sh", &script])
        && (is_sddm || run.run_command(&["sudo", "systemctl", "enable", "sddm.service"]));
    if is_installed {
        keyboard::set_login_screen_layout(run);
    }
    is_installed
}

/// Offers a line in the file that the shell reads at login, which starts Hyprland. This is for a computer
/// without a login screen.
fn offer_console_start(run: &mut Run) -> Result<HyprlandStart, String> {
    let Some(start_command) = HYPRLAND_COMMANDS.into_iter().find(|start_command| has_program(start_command))
    else {
        return Ok(HyprlandStart::Nowhere);
    };
    if login_screen_name().is_some() {
        return Ok(HyprlandStart::Nowhere);
    }
    let shell = env::var("SHELL").unwrap_or_default();
    let shell = shell.rsplit('/').next().filter(|name| !name.is_empty()).unwrap_or(PROFILES[0].0);
    let Some((_, profile)) = PROFILES.into_iter().find(|(name, _)| *name == shell) else {
        println!("\n{}", run.t("no_login_screen_here_type_after", &[("start", start_command.into())]));
        return Ok(HyprlandStart::Nowhere);
    };
    let profile = run.home().join(profile);
    let text = folders::read_file(&profile).ok().flatten().unwrap_or_default();
    if starts_hyprland(&text) {
        if has_automatic_login() {
            println!("\n  ✓ {}", run.t("no_login_screen_the_computer", &[]));
        }
        return Ok(HyprlandStart::Console);
    }
    let path = ("home_path", run.short_path(&profile).into());
    let intro_key = if has_automatic_login() { "the_computer_logs_in_by" } else { "you_log_in_on_a_text" };
    println!("\n{}: {}", run.t_bold("no_login_screen"), run.t(intro_key, &[path]));
    let is_added = run.offer_addition("hyprland_at_login", &profile, &start_block(start_command))?;
    Ok(if is_added { HyprlandStart::Console } else { HyprlandStart::Nowhere })
}

fn starts_hyprland(profile: &str) -> bool {
    profile.lines().any(|line| {
        !line.trim_start().starts_with('#')
            && HYPRLAND_COMMANDS
                .iter()
                .any(|start_command| line.split([' ', ';']).any(|word| word == *start_command))
    })
}

fn start_block(start_command: &str) -> String {
    format!(
        "\n# Hyprland right after logging in on the first console (ostrobar setup)\n\
         if [ -z \"$WAYLAND_DISPLAY\" ] && [ \"$(tty)\" = /dev/tty1 ]; then exec {start_command}; fi\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automatic_login_is_recognized() {
        let agetty_command =
            |options: &str| format!("{{ argv[]=/usr/bin/agetty {options} tty1 $TERM ; pid=0 }}");
        for options in ["--autologin me --noclear", "--autologin=me", "-a me", "-ame"] {
            assert_eq!(autologin_user(&agetty_command(options)), Some("me"), "{options}");
        }
        assert_eq!(autologin_user(&agetty_command("-o '-- \\\\u' --noreset --noclear -")), None);
    }

    #[test]
    fn a_profile_that_starts_hyprland_is_recognized() {
        assert!(HYPRLAND_COMMANDS.iter().all(|start_command| starts_hyprland(&start_block(start_command))));
        assert!(starts_hyprland("[ \"$(tty)\" = /dev/tty1 ] && exec Hyprland\n"));
        assert!(!starts_hyprland("# exec start-hyprland\nexport A=~/Hyprland-notes\n"));
    }
}
