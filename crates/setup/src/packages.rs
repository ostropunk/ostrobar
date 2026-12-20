//! The packages that the chosen pills need: those that aren't installed, through pacman, and an AUR helper for what's only there.

use crate::run::Run;
pub use ostrobar_core::programs::{is_installed as has_program, succeeds};
use std::{
    collections::BTreeMap,
    process::{Command, Stdio},
};

const HELPERS: [&str; 2] = ["yay", "paru"];
/// PipeWire's own JACK, asked for with it: else pacman asks which, and offers another first.
const SOUND: &str = "pipewire";
const JACK: (&str, &str) = ("jack", "pipewire-jack");

/// A package, and who needs it, in words.
pub type Needed = BTreeMap<String, Vec<String>>;

pub fn is_there() -> bool {
    has_program("pacman")
}

/// Those that aren't installed; one that another provides is.
pub fn missing<'a>(all: impl Iterator<Item = &'a str>) -> Vec<String> {
    let said = Command::new("pacman").arg("-T").args(all).stderr(Stdio::null()).output();
    let said = said.map(|out| String::from_utf8_lossy(&out.stdout).into_owned()).unwrap_or_default();
    said.lines().map(Into::into).collect()
}

/// Whether pacman's own repositories have it.
fn is_in_a_repository(package: &str) -> bool {
    succeeds(&["pacman", "-Sp", "--print-format", "%n", package])
}

pub fn install(run: &Run, mut needed: Needed) {
    if !is_there() {
        let names: Vec<_> = needed.into_keys().collect();
        println!("{} {}", run.t("no_pacman_here_the_names_are", &[]), names.join(", "));
        return;
    }
    let count = needed.len();
    let absent = if needed.is_empty() { Vec::new() } else { missing(needed.keys().map(String::as_str)) };
    needed.retain(|package, _| absent.contains(package));
    if needed.is_empty() {
        println!("{}", run.t("all_packages_are_installed", &[("count", count.into())]));
        return;
    }
    if needed.contains_key(SOUND) && !missing([JACK.0].into_iter()).is_empty() {
        needed.insert(JACK.1.into(), vec![SOUND.into()]);
    }
    let width = needed.keys().map(String::len).max().unwrap_or(0);
    for (package, who) in &needed {
        println!("  {package:width$}  {}", run.t("for", &[("who", who.join(", ").into())]));
    }
    let (ours, others): (Vec<_>, Vec<_>) =
        needed.into_keys().partition(|package| is_in_a_repository(package));
    if !ours.is_empty() {
        let question = run.t("install_the_from_the_repos_with", &[("count", ours.len().into())]);
        if run.dry || run.ask(&format!("\n{question}"), true) {
            let done = run.command(&[&["sudo", "pacman", "-S", "--needed"], &strs(&ours)[..]].concat());
            if !done {
                println!(
                    "{} {}",
                    run.bold("pacman_installed_nothing_an_error_or"),
                    run.t("the_pills_that_need_these_won", &[])
                );
            }
        }
    }
    if !others.is_empty() {
        let Some(helper) = HELPERS.into_iter().find(|helper| has_program(helper)) else {
            println!("\n{}", run.t("from_the_aur_with_an_aur", &[("packages", others.join(" ").into())]));
            return;
        };
        let values = [("count", others.len().into()), ("helper", helper.into())];
        if run.dry || run.ask(&format!("\n{}", run.t("install_the_from_the_aur_with", &values)), true) {
            run.command(&[&[helper, "-S", "--needed"], &strs(&others)[..]].concat());
        }
    }
    if !run.dry {
        let left = missing(ours.iter().chain(&others).map(String::as_str));
        if !left.is_empty() {
            println!("{} {}", run.t("still_missing", &[]), left.join(", "));
        }
    }
}

/// One, and what was installed for it alone, when the user says so.
pub fn remove(run: &Run, package: &str) {
    if !is_there() || !missing([package].into_iter()).is_empty() {
        return;
    }
    let question = run.t("remove_the_with_pacman_asks_for", &[("count", 1.into())]);
    println!("  {package}");
    if (run.dry || run.ask(&question, true)) && !run.command(&["sudo", "pacman", "-Rs", package]) {
        println!("{}", run.t("pacman_removed_nothing_an_error_one", &[]));
    }
}

fn strs(all: &[String]) -> Vec<&str> {
    all.iter().map(String::as_str).collect()
}
