//! How the user comes into Hyprland: a login screen in the bar's look, or right after logging in on the first console.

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
/// What starts at boot: another name for the login screen's own service.
const SCREEN: &str = "display-manager.service";
/// The first console: what asks for the login there.
const CONSOLE: &str = "getty@tty1.service";
/// The look, as its install.sh puts it there.
const INSTALLED: &str = "/usr/share/sddm/themes/ostrobar";
const LOOK: &str = "Main.qml";
const STARTS: [&str; 2] = ["start-hyprland", "Hyprland"];
/// What each shell reads at login.
const PROFILES: [(&str, &str); 2] = [("bash", ".bash_profile"), ("zsh", ".zprofile")];

/// Where Hyprland starts from, the next time.
#[derive(Clone, Copy, PartialEq, Eq)]
enum From {
    Screen,
    Console,
    Nowhere,
}

/// Offers one of them, and says how to come into Hyprland from here.
pub fn into_hyprland(run: &mut Run, has_screen_reader: bool) -> Result<(), String> {
    let from = if screen(run, has_screen_reader) { From::Screen } else { console(run)? };
    if !is_in_hyprland() {
        let how = match from {
            From::Screen => run.t("restart_the_computer_sudo_reboot_the", &[]),
            From::Console => run.t("log_out_exit_and_in_again", &[]),
            From::Nowhere => run.t("type_on_a_text_console_after", &[("hyprland", STARTS[0].into())]),
        };
        println!("\n{}: {how}", run.bold("into_hyprland"));
    }
    Ok(())
}

/// The login screen there is: its service's name.
fn now() -> Option<String> {
    let said = shown("Id", SCREEN)?;
    // (its own name is all there is: none)
    let name = said.strip_suffix(".service").filter(|_| said != SCREEN)?;
    Some(name.into())
}

fn shown(what: &str, service: &str) -> Option<String> {
    let said =
        Command::new("systemctl").args(["show", "-P", what, service]).stderr(Stdio::null()).output().ok()?;
    Some(String::from_utf8_lossy(&said.stdout).trim().to_owned())
}

/// Whether the first console logs this user in without asking.
fn logs_in_by_itself() -> bool {
    let user = env::var("USER").unwrap_or_default();
    shown("ExecStart", CONSOLE).is_some_and(|start| logged_in(&start).is_some_and(|name| name == user))
}

/// Who agetty logs in, by how it's started.
fn logged_in(start: &str) -> Option<&str> {
    let mut words = start.split_whitespace();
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

/// Whether there's no login screen, and none is wanted: the console logs in by itself.
pub fn needs_no_screen() -> bool {
    now().is_none() && logs_in_by_itself()
}

/// SDDM in the bar's look, where that is the login screen or there's none. Whether it is, from the next start.
/// Not with a screen reader: it can't read SDDM, only the login on the console.
fn screen(run: &Run, has_screen_reader: bool) -> bool {
    let now = now();
    if !run.follows(SDDM) || now.as_ref().is_some_and(|name| name != SDDM) {
        return false;
    }
    let is_sddm = now.is_some();
    if needs_no_screen() {
        return false;
    }
    if has_screen_reader {
        let what = if is_sddm { "sddm_can_t_be_read_by" } else { "none_as_sddm_can_t_be" };
        println!("\n{}: {}", run.bold("the_login_screen"), run.t(what, &[]));
        return false;
    }
    let own = run.folders.templates().join("apps/sddm");
    let is_current = fs::read(Path::new(INSTALLED).join(LOOK))
        .is_ok_and(|there| fs::read(own.join("ostrobar").join(LOOK)).is_ok_and(|own| own == there));
    if is_sddm && is_current {
        println!("\n  ✓ {}", run.t("the_login_screen_sddm_in_the", &[]));
        keyboard::for_the_login_screen(run);
        return true;
    }
    let what = if is_sddm { "sddm_in_the_bar_s_look" } else { "there_s_none_you_log_in" };
    println!("\n{}: {}", run.bold("the_login_screen"), run.t(what, &[]));
    let script = own.join("install.sh").display().to_string();
    let values = [("sh", script.as_str().into()), ("remove", "install.sh --remove".into())];
    println!("{}", run.t("it_goes_into_the_system_s_2", &values));
    if !run.dry && !run.ask(&run.t("use_it", &[]), true) {
        return false;
    }
    let is_there = (has_program(SDDM) || run.command(&["sudo", "pacman", "-S", "--needed", SDDM]))
        && run.command(&["sudo", "sh", &script])
        && (is_sddm || run.command(&["sudo", "systemctl", "enable", "sddm.service"]));
    if is_there {
        keyboard::for_the_login_screen(run);
    }
    is_there
}

/// Without a login screen: a line in what the shell reads at login.
fn console(run: &mut Run) -> Result<From, String> {
    let Some(start) = STARTS.into_iter().find(|start| has_program(start)) else { return Ok(From::Nowhere) };
    if now().is_some() {
        return Ok(From::Nowhere);
    }
    let shell = env::var("SHELL").unwrap_or_default();
    let shell = shell.rsplit('/').next().filter(|name| !name.is_empty()).unwrap_or(PROFILES[0].0);
    let Some((_, profile)) = PROFILES.into_iter().find(|(name, _)| *name == shell) else {
        println!("\n{}", run.t("no_login_screen_here_type_after", &[("start", start.into())]));
        return Ok(From::Nowhere);
    };
    let profile = run.home().join(profile);
    let text = folders::read(&profile).ok().flatten().unwrap_or_default();
    if starts_it(&text) {
        if logs_in_by_itself() {
            println!("\n  ✓ {}", run.t("no_login_screen_the_computer", &[]));
        }
        return Ok(From::Console);
    }
    let path = ("home_path", run.short(&profile).into());
    let how = if logs_in_by_itself() { "the_computer_logs_in_by" } else { "you_log_in_on_a_text" };
    println!("\n{}: {}", run.bold("no_login_screen"), run.t(how, &[path]));
    let is_added = run.offer("hyprland_at_login", &profile, &block(start))?;
    Ok(if is_added { From::Console } else { From::Nowhere })
}

fn starts_it(profile: &str) -> bool {
    profile.lines().any(|line| {
        !line.trim_start().starts_with('#')
            && STARTS.iter().any(|start| line.split([' ', ';']).any(|word| word == *start))
    })
}

fn block(start: &str) -> String {
    format!(
        "\n# Hyprland right after logging in on the first console (ostrobar setup)\n\
         if [ -z \"$WAYLAND_DISPLAY\" ] && [ \"$(tty)\" = /dev/tty1 ]; then exec {start}; fi\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_console_that_logs_in_by_itself() {
        let start = |given: &str| format!("{{ argv[]=/usr/bin/agetty {given} tty1 $TERM ; pid=0 }}");
        for given in ["--autologin me --noclear", "--autologin=me", "-a me", "-ame"] {
            assert_eq!(logged_in(&start(given)), Some("me"), "{given}");
        }
        assert_eq!(logged_in(&start("-o '-- \\\\u' --noreset --noclear -")), None);
    }

    #[test]
    fn a_profile_that_starts_it() {
        assert!(STARTS.iter().all(|start| starts_it(&block(start))));
        assert!(starts_it("[ \"$(tty)\" = /dev/tty1 ] && exec Hyprland\n"));
        assert!(!starts_it("# exec start-hyprland\nexport A=~/Hyprland-notes\n"));
    }
}
