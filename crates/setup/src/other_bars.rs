//! Finds other bars that would be in this bar's place: those that are running, and the services that start
//! them at login.

use crate::{hyprland::OTHER_BARS, packages::has_program, run::Run};
use std::{collections::BTreeMap, fs, process::Command};

/// Returns every running process: its id and the words of its command line.
fn running_processes() -> Vec<(String, Vec<String>)> {
    let entries = fs::read_dir("/proc").into_iter().flatten().flatten();
    let to_process = |process: fs::DirEntry| {
        let id = process
            .file_name()
            .into_string()
            .ok()
            .filter(|id| id.bytes().all(|byte| byte.is_ascii_digit()))?;
        let words = fs::read(process.path().join("cmdline")).ok()?;
        let words = words.split(|byte| *byte == 0).filter(|word| !word.is_empty());
        Some((id, words.map(|word| String::from_utf8_lossy(word).into_owned()).collect()))
    };
    entries.filter_map(to_process).collect()
}

/// Returns which of the other bars a command line runs, if any. The bar can be the program itself, or the
/// script that the program runs.
fn find_other_bar(arguments: &[String]) -> Option<&'static str> {
    let mut names = arguments.iter().take(2).map(|word| word.rsplit('/').next().unwrap_or(word));
    names.find_map(|name| OTHER_BARS.into_iter().find(|bar| bar.eq_ignore_ascii_case(name)))
}

/// Returns the folder that Quickshell runs its shell from, if the command line is Quickshell's.
fn quickshell_folder(arguments: &[String]) -> Option<&str> {
    let program = arguments.first()?.rsplit('/').next()?;
    let is_folder_option = |word: &&String| ["-p", "--path", "-c", "--config"].contains(&word.as_str());
    let option_index = arguments
        .iter()
        .position(|word| is_folder_option(&word))
        .filter(|_| ["qs", "quickshell"].contains(&program))?;
    (!arguments.iter().any(|word| word == "ipc" || word == "log"))
        .then(|| arguments.get(option_index + 1).map(String::as_str))?
}

/// Tells the user about other bars and offers to stop them. Returns whether one is still running.
pub fn offer_to_stop_other_bars(run: &Run) -> bool {
    let (mut found_bars, mut shells) = (BTreeMap::new(), Vec::new());
    for (process, arguments) in running_processes() {
        if let Some(bar) = find_other_bar(&arguments) {
            found_bars.entry(bar).or_insert(process);
        } else if let Some(folder) = quickshell_folder(&arguments) {
            shells.push(folder.to_owned());
        }
    }
    let mut is_any_left = !shells.is_empty();
    for (bar, process) in found_bars {
        println!(
            "\n{}",
            run.t("is_running_process_a_bar_of", &[("bold", bar.into()), ("pid", process.as_str().into())])
        );
        let is_stopped = run.confirm_change(&run.t("stop_now", &[("name", bar.into())]), false)
            && run.run_command(&["kill", &process]);
        is_any_left |= !is_stopped;
    }
    for folder in shells {
        println!("\n{}", run.t("another_quickshell_shell_is_running_if", &[("path", folder.into())]));
    }
    if has_program("systemctl") {
        for bar in OTHER_BARS {
            let unit = format!("{bar}.service");
            let enabled_state = Command::new("systemctl").args(["--user", "is-enabled", &unit]).output();
            if enabled_state.is_ok_and(|output| output.stdout.trim_ascii() == b"enabled") {
                println!(
                    "\n{}",
                    run.t(
                        "is_started_at_login_as_a",
                        &[("bold", bar.into()), ("unit", unit.as_str().into())]
                    )
                );
                let disable_command = ["systemctl", "--user", "disable", "--now", &unit];
                if run.confirm_change(
                    &run.t("switch_that_off", &[("unit", disable_command.join(" ").into())]),
                    false,
                ) {
                    run.run_command(&disable_command);
                }
            }
        }
    }
    is_any_left
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_bars_are_recognized() {
        let split_words =
            |command_line: &str| command_line.split(' ').map(Into::into).collect::<Vec<String>>();
        assert_eq!(find_other_bar(&split_words("/usr/bin/waybar -c x")), Some("waybar"));
        assert_eq!(find_other_bar(&split_words("gjs /usr/bin/hyprpanel")), Some("hyprpanel"));
        assert_eq!(find_other_bar(&split_words("vim notes about waybar")), None);
        assert_eq!(quickshell_folder(&split_words("qs -p /x/ostrobar")), Some("/x/ostrobar"));
        assert_eq!(quickshell_folder(&split_words("qs -p /x/ostrobar ipc call theme dark")), None);
        assert_eq!(quickshell_folder(&split_words("mkdir -p /x")), None);
    }
}
