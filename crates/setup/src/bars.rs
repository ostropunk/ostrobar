//! Other bars, where this one goes: those that run now, and the services that start them at login.

use crate::{hyprland::OTHER_BARS, packages::has_program, run::Run};
use std::{collections::BTreeMap, fs, process::Command};

/// What runs, by its program, or the script that a program runs: its process, and its words.
fn running() -> Vec<(String, Vec<String>)> {
    let all = fs::read_dir("/proc").into_iter().flatten().flatten();
    let one = |process: fs::DirEntry| {
        let id =
            process.file_name().into_string().ok().filter(|id| id.bytes().all(|b| b.is_ascii_digit()))?;
        let words = fs::read(process.path().join("cmdline")).ok()?;
        let words = words.split(|b| *b == 0).filter(|w| !w.is_empty());
        Some((id, words.map(|w| String::from_utf8_lossy(w).into_owned()).collect()))
    };
    all.filter_map(one).collect()
}

/// The bar it is, if it's one of those.
fn which(words: &[String]) -> Option<&'static str> {
    let mut names = words.iter().take(2).map(|word| word.rsplit('/').next().unwrap_or(word));
    names.find_map(|name| OTHER_BARS.into_iter().find(|bar| bar.eq_ignore_ascii_case(name)))
}

/// The folder Quickshell runs, if it's that.
fn shell(words: &[String]) -> Option<&str> {
    let program = words.first()?.rsplit('/').next()?;
    let is_path = |word: &&String| ["-p", "--path", "-c", "--config"].contains(&word.as_str());
    let at =
        words.iter().position(|word| is_path(&word)).filter(|_| ["qs", "quickshell"].contains(&program))?;
    (!words.iter().any(|word| word == "ipc" || word == "log"))
        .then(|| words.get(at + 1).map(String::as_str))?
}

/// Points them out, and offers to stop them. Whether one's left.
pub fn look_for_others(run: &Run) -> bool {
    let (mut found, mut shells) = (BTreeMap::new(), Vec::new());
    for (process, words) in running() {
        if let Some(bar) = which(&words) {
            found.entry(bar).or_insert(process);
        } else if let Some(folder) = shell(&words) {
            shells.push(folder.to_owned());
        }
    }
    let mut left = !shells.is_empty();
    for (bar, process) in found {
        println!(
            "\n{}",
            run.t("is_running_process_a_bar_of", &[("bold", bar.into()), ("pid", process.as_str().into())])
        );
        let stopped =
            run.may(&run.t("stop_now", &[("name", bar.into())]), false) && run.command(&["kill", &process]);
        left |= !stopped;
    }
    for folder in shells {
        println!("\n{}", run.t("another_quickshell_shell_is_running_if", &[("path", folder.into())]));
    }
    if has_program("systemctl") {
        for bar in OTHER_BARS {
            let unit = format!("{bar}.service");
            let said = Command::new("systemctl").args(["--user", "is-enabled", &unit]).output();
            if said.is_ok_and(|out| out.stdout.trim_ascii() == b"enabled") {
                println!(
                    "\n{}",
                    run.t(
                        "is_started_at_login_as_a",
                        &[("bold", bar.into()), ("unit", unit.as_str().into())]
                    )
                );
                let off = ["systemctl", "--user", "disable", "--now", &unit];
                if run.may(&run.t("switch_that_off", &[("unit", off.join(" ").into())]), false) {
                    run.command(&off);
                }
            }
        }
    }
    left
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bar_by_its_words() {
        let words = |all: &str| all.split(' ').map(Into::into).collect::<Vec<String>>();
        assert_eq!(which(&words("/usr/bin/waybar -c x")), Some("waybar"));
        assert_eq!(which(&words("gjs /usr/bin/hyprpanel")), Some("hyprpanel"));
        assert_eq!(which(&words("vim notes about waybar")), None);
        assert_eq!(shell(&words("qs -p /x/ostrobar")), Some("/x/ostrobar"));
        assert_eq!(shell(&words("qs -p /x/ostrobar ipc call theme dark")), None);
        assert_eq!(shell(&words("mkdir -p /x")), None);
    }
}
