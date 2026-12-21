//! The packages that the chosen pills need: those that aren't installed, through the system's package manager (pacman, dnf, apt,
//! zypper, xbps), and on Arch an AUR helper for what's only there. The names are Arch's: elsewhere most are the same, and those
//! that aren't are named for the user to install.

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Manager {
    Pacman,
    Dnf,
    Apt,
    Zypper,
    Xbps,
}

impl Manager {
    /// The system's, by the program it has.
    fn here() -> Option<Self> {
        use Manager::*;
        [("pacman", Pacman), ("dnf", Dnf), ("apt-get", Apt), ("zypper", Zypper), ("xbps-install", Xbps)]
            .into_iter()
            .find(|(program, _)| has_program(program))
            .map(|(_, manager)| manager)
    }

    fn name(self) -> &'static str {
        match self {
            Self::Pacman => "pacman",
            Self::Dnf => "dnf",
            Self::Apt => "apt",
            Self::Zypper => "zypper",
            Self::Xbps => "xbps",
        }
    }

    /// Those of `all` that aren't installed, asked in one go where the manager can.
    fn missing(self, all: &[&str]) -> Vec<String> {
        let lines = |words: &[&str]| said(words, all).lines().map(str::to_owned).collect::<Vec<_>>();
        match self {
            // (pacman -T: those it lacks; one that another provides counts)
            Self::Pacman => lines(&["pacman", "-T"]),
            // (one "no package provides NAME" each)
            Self::Dnf | Self::Zypper => lines(&["rpm", "-q", "--whatprovides"])
                .iter()
                .filter_map(|line| line.strip_prefix("no package provides "))
                .map(str::to_owned)
                .collect(),
            Self::Apt => {
                let installed: Vec<_> = lines(&["dpkg-query", "-W", "-f=${Package} ${Status}\n"])
                    .into_iter()
                    .filter_map(|line| line.strip_suffix(" install ok installed").map(str::to_owned))
                    .collect();
                all.iter()
                    .filter(|package| !installed.iter().any(|one| one == *package))
                    .map(|&p| p.into())
                    .collect()
            }
            Self::Xbps => {
                all.iter().filter(|package| !succeeds(&["xbps-query", package])).map(|&p| p.into()).collect()
            }
        }
    }

    /// `all`, split: those its repositories have by that name, and the rest.
    fn available(self, all: Vec<String>) -> (Vec<String>, Vec<String>) {
        let asked: &[&str] = match self {
            Self::Dnf => {
                let found = said(&["dnf", "-q", "repoquery", "--qf", "%{name}\n"], &strs(&all));
                return all.into_iter().partition(|package| found.lines().any(|line| line == package));
            }
            Self::Pacman => &["pacman", "-Sp", "--print-format", "%n"],
            Self::Apt => &["apt-cache", "show"],
            Self::Zypper => &["zypper", "-q", "search", "-x"],
            Self::Xbps => &["xbps-query", "-R"],
        };
        all.into_iter().partition(|package| succeeds(&[asked, &[package.as_str()]].concat()))
    }

    fn install(self) -> &'static [&'static str] {
        match self {
            Self::Pacman => &["sudo", "pacman", "-S", "--needed"],
            Self::Dnf => &["sudo", "dnf", "install"],
            Self::Apt => &["sudo", "apt-get", "install"],
            Self::Zypper => &["sudo", "zypper", "install"],
            Self::Xbps => &["sudo", "xbps-install"],
        }
    }

    fn remove(self) -> &'static [&'static str] {
        match self {
            Self::Pacman => &["sudo", "pacman", "-Rs"],
            Self::Dnf => &["sudo", "dnf", "remove"],
            Self::Apt => &["sudo", "apt-get", "remove"],
            Self::Zypper => &["sudo", "zypper", "remove"],
            Self::Xbps => &["sudo", "xbps-remove", "-R"],
        }
    }
}

/// Whether there's a package manager it knows.
pub fn is_there() -> bool {
    Manager::here().is_some()
}

/// Those that aren't installed; one that another provides is. Without a package manager it knows: none.
pub fn missing<'a>(all: impl Iterator<Item = &'a str>) -> Vec<String> {
    let all: Vec<_> = all.collect();
    match Manager::here() {
        Some(manager) if !all.is_empty() => manager.missing(&all),
        _ => Vec::new(),
    }
}

pub fn install(run: &Run, mut needed: Needed) {
    let Some(manager) = Manager::here() else {
        let names: Vec<_> = needed.into_keys().collect();
        println!("{} {}", run.t("no_pacman_here_the_names_are", &[]), names.join(", "));
        return;
    };
    let count = needed.len();
    let absent = missing(needed.keys().map(String::as_str));
    needed.retain(|package, _| absent.contains(package));
    if needed.is_empty() {
        println!("{}", run.t("all_packages_are_installed", &[("count", count.into())]));
        return;
    }
    if manager == Manager::Pacman && needed.contains_key(SOUND) && !missing([JACK.0].into_iter()).is_empty() {
        needed.insert(JACK.1.into(), vec![SOUND.into()]);
    }
    let width = needed.keys().map(String::len).max().unwrap_or(0);
    for (package, who) in &needed {
        println!("  {package:width$}  {}", run.t("for", &[("who", who.join(", ").into())]));
    }
    let (ours, others) = manager.available(needed.into_keys().collect());
    if !ours.is_empty() {
        let values = [("count", ours.len().into()), ("manager", manager.name().into())];
        let question = run.t("install_the_from_the_repos_with", &values);
        if run.dry || run.ask(&format!("\n{question}"), true) {
            let done = run.command(&[manager.install(), &strs(&ours)[..]].concat());
            if !done {
                println!(
                    "{} {}",
                    run.bold_text(
                        &run.t("pacman_installed_nothing_an_error_or", &[("manager", manager.name().into())])
                    ),
                    run.t("the_pills_that_need_these_won", &[])
                );
            }
        }
    }
    if !others.is_empty() {
        if manager == Manager::Pacman {
            from_the_aur(run, &others);
        } else {
            let values = [("manager", manager.name().into()), ("packages", others.join(" ").into())];
            println!("\n{}", run.t("not_under_these_names_here", &values));
        }
    }
    if !run.dry {
        let left = missing(ours.iter().chain(&others).map(String::as_str));
        if !left.is_empty() {
            println!("{} {}", run.t("still_missing", &[]), left.join(", "));
        }
    }
}

/// On Arch, what the repositories don't have: through an AUR helper, if there's one.
fn from_the_aur(run: &Run, others: &[String]) {
    let Some(helper) = HELPERS.into_iter().find(|helper| has_program(helper)) else {
        println!("\n{}", run.t("from_the_aur_with_an_aur", &[("packages", others.join(" ").into())]));
        return;
    };
    let values = [("count", others.len().into()), ("helper", helper.into())];
    if run.dry || run.ask(&format!("\n{}", run.t("install_the_from_the_aur_with", &values)), true) {
        run.command(&[&[helper, "-S", "--needed"], &strs(others)[..]].concat());
    }
}

/// One, and what was installed for it alone, when the user says so.
pub fn remove(run: &Run, package: &str) {
    let Some(manager) = Manager::here() else { return };
    if !missing([package].into_iter()).is_empty() {
        return;
    }
    let values = [("count", 1.into()), ("manager", manager.name().into())];
    let question = run.t("remove_the_with_pacman_asks_for", &values);
    println!("  {package}");
    if (run.dry || run.ask(&question, true)) && !run.command(&[manager.remove(), &[package]].concat()) {
        println!("{}", run.t("pacman_removed_nothing_an_error_one", &[("manager", manager.name().into())]));
    }
}

/// What a program prints with these words and `all` after them, in English, whatever it ends with.
fn said(words: &[&str], all: &[&str]) -> String {
    let done =
        Command::new(words[0]).args(&words[1..]).args(all).env("LC_ALL", "C").stderr(Stdio::null()).output();
    done.map(|out| String::from_utf8_lossy(&out.stdout).into_owned()).unwrap_or_default()
}

fn strs(all: &[String]) -> Vec<&str> {
    all.iter().map(String::as_str).collect()
}
