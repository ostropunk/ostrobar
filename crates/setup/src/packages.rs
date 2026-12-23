//! Installs the packages that the chosen pills need and that are missing. It uses the system's package
//! manager: pacman, dnf, apt, zypper or xbps. On Arch, an AUR helper installs what is only in the AUR. The
//! package names are Arch's. Most are the same on other systems, and the user is told the names of those that
//! aren't, to install them by hand.

use crate::run::Run;
pub use ostrobar_core::programs::{is_installed as has_program, succeeds};
use std::{
    collections::BTreeMap,
    process::{Command, Stdio},
};

const HELPERS: [&str; 2] = ["yay", "paru"];
/// PipeWire's own version of JACK is installed together with PipeWire. Otherwise pacman asks which JACK to
/// use, and suggests another one first.
const SOUND: &str = "pipewire";
const JACK: (&str, &str) = ("jack", "pipewire-jack");

/// The packages to install, each with the names of what needs it, as shown to the user.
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
    /// Returns the system's package manager, found by its program.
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

    /// Returns the packages in `all` that aren't installed. They are looked up with a single command if the
    /// package manager can do that.
    fn missing(self, all: &[&str]) -> Vec<String> {
        let lines = |words: &[&str]| said(words, all).lines().map(str::to_owned).collect::<Vec<_>>();
        match self {
            // `pacman -T` prints the packages that are missing. A package that another one provides counts as
            // installed.
            Self::Pacman => lines(&["pacman", "-T"]),
            // rpm prints "no package provides NAME" for each missing package.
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

    /// Splits `all` into the packages that the repositories have under that name, and the rest.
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

/// Whether the system has a package manager that is supported here.
pub fn is_there() -> bool {
    Manager::here().is_some()
}

/// Returns the packages that aren't installed. A package that another one provides counts as installed. The
/// list is empty if there is no supported package manager.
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
        let values = [("manager", manager.name().into())];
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

/// Installs packages that Arch's repositories don't have through an AUR helper. Without a helper, the user is
/// told their names.
fn from_the_aur(run: &Run, others: &[String]) {
    let Some(helper) = HELPERS.into_iter().find(|helper| has_program(helper)) else {
        println!("\n{}", run.t("from_the_aur_with_an_aur", &[("packages", others.join(" ").into())]));
        return;
    };
    let values = [("helper", helper.into())];
    if run.dry || run.ask(&format!("\n{}", run.t("install_the_from_the_aur_with", &values)), true) {
        run.command(&[&[helper, "-S", "--needed"], &strs(others)[..]].concat());
    }
}

/// Removes a package, and what was installed only because of it, if the user agrees.
pub fn remove(run: &Run, package: &str) {
    let Some(manager) = Manager::here() else { return };
    if !missing([package].into_iter()).is_empty() {
        return;
    }
    let values = [("manager", manager.name().into())];
    let question = run.t("remove_the_with_pacman_asks_for", &values);
    println!("  {package}");
    if (run.dry || run.ask(&question, true)) && !run.command(&[manager.remove(), &[package]].concat()) {
        println!("{}", run.t("pacman_removed_nothing_an_error_one", &[("manager", manager.name().into())]));
    }
}

/// Runs a program with `words` and then `all` as its arguments, and returns what it prints, in English.
/// Whether the program succeeded doesn't matter.
fn said(words: &[&str], all: &[&str]) -> String {
    let done =
        Command::new(words[0]).args(&words[1..]).args(all).env("LC_ALL", "C").stderr(Stdio::null()).output();
    done.map(|out| String::from_utf8_lossy(&out.stdout).into_owned()).unwrap_or_default()
}

fn strs(all: &[String]) -> Vec<&str> {
    all.iter().map(String::as_str).collect()
}
