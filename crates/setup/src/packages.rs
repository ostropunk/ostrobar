//! Installs the packages that the chosen pills need and that are missing. It uses the system's package
//! manager: pacman, dnf, apt, zypper or xbps. On Arch, an AUR helper installs what is only in the AUR. The
//! package names are Arch's. Most are the same on other systems, and the user is told the names of those that
//! aren't, to install them by hand.

use crate::run::Run;
pub use ostrobar_core::programs::{is_installed as has_program, run_succeeds};
use std::{
    collections::BTreeMap,
    process::{Command, Stdio},
};

const AUR_HELPERS: [&str; 2] = ["yay", "paru"];
/// PipeWire's own version of JACK is installed together with PipeWire. Otherwise pacman asks which JACK to
/// use, and suggests another one first.
const SOUND_PACKAGE: &str = "pipewire";
const JACK_PACKAGES: (&str, &str) = ("jack", "pipewire-jack");

/// The packages to install, each with the names of what needs it, as shown to the user.
pub type NeededPackages = BTreeMap<String, Vec<String>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PackageManager {
    Pacman,
    Dnf,
    Apt,
    Zypper,
    Xbps,
}

impl PackageManager {
    /// Returns the system's package manager, found by its program.
    fn detect() -> Option<Self> {
        use PackageManager::*;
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

    /// Returns the packages in `packages` that aren't installed. They are looked up with a single command if the
    /// package manager can do that.
    fn missing_packages(self, packages: &[&str]) -> Vec<String> {
        let lines = |command: &[&str]| {
            command_output(command, packages).lines().map(str::to_owned).collect::<Vec<_>>()
        };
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
                packages
                    .iter()
                    .filter(|package| {
                        !installed.iter().any(|installed_package| installed_package == *package)
                    })
                    .map(|&package| package.into())
                    .collect()
            }
            Self::Xbps => packages
                .iter()
                .filter(|package| !run_succeeds(&["xbps-query", package]))
                .map(|&package| package.into())
                .collect(),
        }
    }

    /// Splits `packages` into the packages that the repositories have under that name, and the rest.
    fn split_by_availability(self, packages: Vec<String>) -> (Vec<String>, Vec<String>) {
        let query_command: &[&str] = match self {
            Self::Dnf => {
                let available =
                    command_output(&["dnf", "-q", "repoquery", "--qf", "%{name}\n"], &as_strs(&packages));
                return packages
                    .into_iter()
                    .partition(|package| available.lines().any(|line| line == package));
            }
            Self::Pacman => &["pacman", "-Sp", "--print-format", "%n"],
            Self::Apt => &["apt-cache", "show"],
            Self::Zypper => &["zypper", "-q", "search", "-x"],
            Self::Xbps => &["xbps-query", "-R"],
        };
        packages.into_iter().partition(|package| run_succeeds(&[query_command, &[package.as_str()]].concat()))
    }

    fn install_command(self) -> &'static [&'static str] {
        match self {
            Self::Pacman => &["sudo", "pacman", "-S", "--needed"],
            Self::Dnf => &["sudo", "dnf", "install"],
            Self::Apt => &["sudo", "apt-get", "install"],
            Self::Zypper => &["sudo", "zypper", "install"],
            Self::Xbps => &["sudo", "xbps-install"],
        }
    }

    /// Returns what a package is called here, where that isn't its name on Arch. This is for the few packages that the
    /// set-up itself installs.
    fn local_name(self, package: &str) -> &str {
        match (self, package) {
            (Self::Apt, "gcc") => "g++",
            (Self::Dnf | Self::Zypper, "gcc") => "gcc-c++",
            (Self::Dnf | Self::Zypper, "pkgconf") => "pkgconf-pkg-config",
            _ => package,
        }
    }

    fn remove_command(self) -> &'static [&'static str] {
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
pub fn has_package_manager() -> bool {
    PackageManager::detect().is_some()
}

/// Returns the packages that aren't installed. A package that another one provides counts as installed. The
/// list is empty if there is no supported package manager.
pub fn missing_packages<'a>(packages: impl Iterator<Item = &'a str>) -> Vec<String> {
    let packages: Vec<_> = packages.collect();
    match PackageManager::detect() {
        Some(manager) if !packages.is_empty() => manager.missing_packages(&packages),
        _ => Vec::new(),
    }
}

/// Returns the command that installs these packages, or `None` if there is no supported package manager.
pub fn install_command_for(packages: &[&str]) -> Option<Vec<String>> {
    let manager = PackageManager::detect()?;
    let local_names = packages.iter().map(|package| manager.local_name(package));
    Some(manager.install_command().iter().copied().chain(local_names).map(str::to_owned).collect())
}

/// Whether all of these packages are installed.
pub fn are_installed(packages: &[&str]) -> bool {
    PackageManager::detect().is_some_and(|manager| {
        let local_names: Vec<_> = packages.iter().map(|package| manager.local_name(package)).collect();
        manager.missing_packages(&local_names).is_empty()
    })
}

/// Installs packages that the user has already agreed to. Returns whether the package manager succeeded. If there is
/// none that is supported, the user is told the names.
pub fn install_agreed(run: &Run, packages: &[&str]) -> bool {
    if let Some(command) = install_command_for(packages) {
        return run.run_command(&as_strs(&command));
    }
    println!("  {} {}", run.t("no_pacman_here_the_names_are", &[]), packages.join(", "));
    false
}

pub fn install_packages(run: &Run, mut needed: NeededPackages) {
    let Some(manager) = PackageManager::detect() else {
        let names: Vec<_> = needed.into_keys().collect();
        println!("{} {}", run.t("no_pacman_here_the_names_are", &[]), names.join(", "));
        return;
    };
    let count = needed.len();
    let absent_packages = missing_packages(needed.keys().map(String::as_str));
    needed.retain(|package, _| absent_packages.contains(package));
    if needed.is_empty() {
        println!("{}", run.t("all_packages_are_installed", &[("count", count.into())]));
        return;
    }
    if manager == PackageManager::Pacman
        && needed.contains_key(SOUND_PACKAGE)
        && !missing_packages([JACK_PACKAGES.0].into_iter()).is_empty()
    {
        needed.insert(JACK_PACKAGES.1.into(), vec![SOUND_PACKAGE.into()]);
    }
    let width = needed.keys().map(String::len).max().unwrap_or(0);
    for (package, reasons) in &needed {
        println!("  {package:width$}  {}", run.t("for", &[("who", reasons.join(", ").into())]));
    }
    let (repo_packages, other_packages) = manager.split_by_availability(needed.into_keys().collect());
    if !repo_packages.is_empty() {
        let values = [("manager", manager.name().into())];
        let question = run.t("install_the_from_the_repos_with", &values);
        if run.is_dry_run || run.ask_yes_no(&format!("\n{question}"), true) {
            let is_installed =
                run.run_command(&[manager.install_command(), &as_strs(&repo_packages)[..]].concat());
            if !is_installed {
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
    if !other_packages.is_empty() {
        if manager == PackageManager::Pacman {
            install_from_aur(run, &other_packages);
        } else {
            let values = [("manager", manager.name().into()), ("packages", other_packages.join(" ").into())];
            println!("\n{}", run.t("not_under_these_names_here", &values));
        }
    }
    if !run.is_dry_run {
        let still_missing = missing_packages(repo_packages.iter().chain(&other_packages).map(String::as_str));
        if !still_missing.is_empty() {
            println!("{} {}", run.t("still_missing", &[]), still_missing.join(", "));
        }
    }
}

/// Installs packages that Arch's repositories don't have through an AUR helper. Without a helper, the user is
/// told their names.
fn install_from_aur(run: &Run, packages: &[String]) {
    let Some(helper) = AUR_HELPERS.into_iter().find(|helper| has_program(helper)) else {
        println!("\n{}", run.t("from_the_aur_with_an_aur", &[("packages", packages.join(" ").into())]));
        return;
    };
    let values = [("helper", helper.into())];
    if run.is_dry_run
        || run.ask_yes_no(&format!("\n{}", run.t("install_the_from_the_aur_with", &values)), true)
    {
        run.run_command(&[&[helper, "-S", "--needed"], &as_strs(packages)[..]].concat());
    }
}

/// Removes a package, and what was installed only because of it, if the user agrees.
pub fn remove_package(run: &Run, package: &str) {
    let Some(manager) = PackageManager::detect() else { return };
    if !missing_packages([package].into_iter()).is_empty() {
        return;
    }
    let values = [("manager", manager.name().into())];
    let question = run.t("remove_the_with_pacman_asks_for", &values);
    println!("  {package}");
    if (run.is_dry_run || run.ask_yes_no(&question, true))
        && !run.run_command(&[manager.remove_command(), &[package]].concat())
    {
        println!("{}", run.t("pacman_removed_nothing_an_error_one", &[("manager", manager.name().into())]));
    }
}

/// Runs a program with `command` and then `arguments` as its arguments, and returns what it prints, in English.
/// Whether the program succeeded doesn't matter.
fn command_output(command: &[&str], arguments: &[&str]) -> String {
    let result = Command::new(command[0])
        .args(&command[1..])
        .args(arguments)
        .env("LC_ALL", "C")
        .stderr(Stdio::null())
        .output();
    result.map(|output| String::from_utf8_lossy(&output.stdout).into_owned()).unwrap_or_default()
}

fn as_strs(texts: &[String]) -> Vec<&str> {
    texts.iter().map(String::as_str).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_compiler_has_its_local_name() {
        assert_eq!(PackageManager::Pacman.local_name("gcc"), "gcc");
        assert_eq!(PackageManager::Apt.local_name("gcc"), "g++");
        assert_eq!(PackageManager::Dnf.local_name("gcc"), "gcc-c++");
        assert_eq!(PackageManager::Dnf.local_name("make"), "make");
    }
}
