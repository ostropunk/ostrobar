//! Finds the packages that can be updated, with the package manager's own programs. Nothing here installs
//! anything.

use ostrobar_pill::is_installed;
use serde::{Deserialize, Serialize};
use std::{
    process::{Command, Stdio},
    thread::sleep,
    time::Duration,
};

/// The AUR helpers that the pill knows. The first one that is installed is used.
const AUR_HELPERS: [&str; 3] = ["yay", "paru", "pikaur"];
/// The longest time a check may take, in seconds.
const CHECK_TIME_LIMIT_SECONDS: &str = "180";
/// The exit code of `timeout` when the program took too long.
const TIMED_OUT_EXIT_CODE: i32 = 124;
/// The exit code of `timeout` when the program isn't installed.
const NOT_FOUND_EXIT_CODE: i32 = 127;
/// How long to wait before a failed check is tried again.
const RETRY_DELAY: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    pub name: String,
    pub old_version: String,
    pub new_version: String,
}

/// The result of the last check.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CheckResult {
    /// When the check was made, in milliseconds since 1970.
    pub checked_at: i64,
    pub repositories: Vec<Package>,
    pub aur: Vec<Package>,
    pub helper: Option<String>,
    pub errors: Vec<String>,
    pub notified: NotifiedPackages,
}

/// The names of the packages that the user has been told about. Only the names are saved, because the
/// packages may have been updated before the pill starts again.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct NotifiedPackages {
    names: Vec<String>,
}

impl CheckResult {
    pub fn update_count(&self) -> usize {
        self.repositories.len() + self.aur.len()
    }

    /// Returns the names of the packages that weren't there at the last check, and remembers what is there
    /// now.
    fn mark_notified_and_return_new(&mut self, last_result: &Self) -> Vec<String> {
        let names = self.repositories.iter().chain(&self.aur).map(|package| package.name.clone());
        self.notified.names = names.collect();
        let new_names = self
            .notified
            .names
            .iter()
            .filter(|name| !last_result.notified.names.contains(name))
            .cloned()
            .collect();
        if !self.errors.is_empty() {
            // If a check failed, the packages it didn't find must not count as new the next time.
            let missed: Vec<_> = last_result
                .notified
                .names
                .iter()
                .filter(|name| !self.notified.names.contains(name))
                .cloned()
                .collect();
            self.notified.names.extend(missed);
        }
        new_names
    }
}

/// Returns the AUR helper to use. `setting` is the user's setting.
pub fn find_helper(setting: &str) -> Option<&str> {
    let is_usable = |name: &&str| is_installed(name);
    match setting {
        "none" => None,
        "auto" | "" => AUR_HELPERS.into_iter().find(is_usable),
        name => Some(name).filter(is_usable),
    }
}

/// Finds the packages that can be updated now, and the names of those that are new since `last_result`.
pub fn check_for_updates(
    now: i64,
    helper: Option<&str>,
    last_result: &CheckResult,
) -> (CheckResult, Vec<String>) {
    let mut result =
        CheckResult { checked_at: now, helper: helper.map(Into::into), ..CheckResult::default() };
    // `checkupdates` ends with 2 if there are no updates.
    match list_updates("checkupdates", "--nocolor", 2) {
        Ok(packages) => result.repositories = packages,
        Err(e) => result.errors.push(e),
    }
    // The AUR helpers end with 1 if there are no updates.
    match helper.map(|helper| list_updates(helper, "-Qua", 1)) {
        Some(Ok(packages)) => result.aur = packages,
        Some(Err(e)) => result.errors.push(e),
        None => {}
    }
    let new_names = result.mark_notified_and_return_new(last_result);
    (result, new_names)
}

/// Runs a program and reads its list. `no_updates_code` is the exit code that means there are no updates.
fn list_updates(program: &str, option: &str, no_updates_code: i32) -> Result<Vec<Package>, String> {
    run_check(program, option, no_updates_code, true)
}

/// Does the work for `list_updates`. `can_retry` is whether a failed check is tried once more.
fn run_check(
    program: &str,
    option: &str,
    no_updates_code: i32,
    can_retry: bool,
) -> Result<Vec<Package>, String> {
    let mut command = Command::new("timeout");
    let output = command.args([CHECK_TIME_LIMIT_SECONDS, program, option]).stdin(Stdio::null()).output();
    let output = output.map_err(|e| format!("{program}: {e}"))?;
    let problem = match output.status.code() {
        Some(code) if code == 0 || code == no_updates_code => {
            return Ok(String::from_utf8_lossy(&output.stdout).lines().filter_map(parse_package).collect());
        }
        Some(TIMED_OUT_EXIT_CODE) => format!("no answer in {CHECK_TIME_LIMIT_SECONDS} s"),
        Some(NOT_FOUND_EXIT_CODE) => "not installed".into(),
        // If a check was cut off, it leaves a lock behind. `checkupdates` then fails once and removes the
        // lock, so the second try works.
        _ if can_retry => {
            sleep(RETRY_DELAY);
            return run_check(program, option, no_updates_code, false);
        }
        code => {
            let error_text = String::from_utf8_lossy(&output.stderr);
            let last_line = error_text.lines().rev().map(str::trim).find(|line| !line.is_empty());
            last_line.map_or_else(|| format!("failed ({})", code.unwrap_or(-1)), Into::into)
        }
    };
    Err(format!("{program}: {problem}"))
}

/// Reads a line such as "firefox 133.0-1 -> 134.0-1".
fn parse_package(line: &str) -> Option<Package> {
    let mut words = line.split_whitespace();
    let (name, old_version, arrow, new_version) =
        (words.next()?, words.next()?, words.next()?, words.next()?);
    (arrow == "->").then(|| Package {
        name: name.into(),
        old_version: old_version.into(),
        new_version: new_version.into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check_result(names: &[&str], errors: &[&str]) -> CheckResult {
        let package =
            |name: &&str| Package { name: (*name).into(), old_version: "1".into(), new_version: "2".into() };
        let errors = errors.iter().map(|e| (*e).into()).collect();
        CheckResult { repositories: names.iter().map(package).collect(), errors, ..CheckResult::default() }
    }

    #[test]
    fn a_package_line_is_read() {
        let expected = Package { name: "a".into(), old_version: "1:2-1".into(), new_version: "3-1".into() };
        assert_eq!(parse_package("  a 1:2-1 -> 3-1 [ignored]"), Some(expected));
        assert_eq!(parse_package(":: Checking for updates..."), None);
    }

    #[test]
    fn each_is_told_once() {
        let mut first_check = check_result(&["a", "b"], &[]);
        assert_eq!(first_check.mark_notified_and_return_new(&CheckResult::default()), ["a", "b"]);
        let mut failed = check_result(&[], &["checkupdates: no network"]);
        assert!(failed.mark_notified_and_return_new(&first_check).is_empty());
        let mut later_check = check_result(&["a", "b", "c"], &[]);
        assert_eq!(
            later_check.mark_notified_and_return_new(&failed),
            ["c"],
            "those from before it failed aren't new"
        );
        let mut updated = check_result(&[], &[]);
        assert!(updated.mark_notified_and_return_new(&later_check).is_empty());
        assert_eq!(
            check_result(&["a"], &[]).mark_notified_and_return_new(&updated),
            ["a"],
            "another version, later"
        );
    }
}
