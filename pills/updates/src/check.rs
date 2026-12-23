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
const HELPERS: [&str; 3] = ["yay", "paru", "pikaur"];
/// The longest time a check may take, in seconds.
const LONGEST: &str = "180";
/// The exit code of `timeout` when the program took too long.
const TOO_LONG: i32 = 124;
/// The exit code of `timeout` when the program isn't installed.
const NOT_THERE: i32 = 127;
/// How long to wait before a failed check is tried again.
const AGAIN_AFTER: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    pub name: String,
    pub from: String,
    pub to: String,
}

/// The result of the last check.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Found {
    /// When the check was made, in milliseconds since 1970.
    pub checked: i64,
    pub repositories: Vec<Package>,
    pub aur: Vec<Package>,
    pub helper: Option<String>,
    pub errors: Vec<String>,
    pub told: Told,
}

/// The names of the packages that the user has been told about. Only the names are saved, because the
/// packages may have been updated before the pill starts again.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Told {
    told: Vec<String>,
}

impl Found {
    pub fn count(&self) -> usize {
        self.repositories.len() + self.aur.len()
    }

    /// Returns the names of the packages that weren't there at the last check, and remembers what is there
    /// now.
    fn new_since(&mut self, before: &Self) -> Vec<String> {
        let names = self.repositories.iter().chain(&self.aur).map(|one| one.name.clone());
        self.told.told = names.collect();
        let new = self.told.told.iter().filter(|name| !before.told.told.contains(name)).cloned().collect();
        if !self.errors.is_empty() {
            // If a check failed, the packages it didn't find must not count as new the next time.
            let missed: Vec<_> =
                before.told.told.iter().filter(|name| !self.told.told.contains(name)).cloned().collect();
            self.told.told.extend(missed);
        }
        new
    }
}

/// Returns the AUR helper to use. `wanted` is the user's setting.
pub fn helper(wanted: &str) -> Option<&str> {
    let there = |name: &&str| is_installed(name);
    match wanted {
        "none" => None,
        "auto" | "" => HELPERS.into_iter().find(there),
        one => Some(one).filter(there),
    }
}

/// Finds the packages that can be updated now, and the names of those that are new since `before`.
pub fn check(now: i64, helper: Option<&str>, before: &Found) -> (Found, Vec<String>) {
    let mut found = Found { checked: now, helper: helper.map(Into::into), ..Found::default() };
    // `checkupdates` ends with 2 if there are no updates.
    match list("checkupdates", "--nocolor", 2) {
        Ok(all) => found.repositories = all,
        Err(e) => found.errors.push(e),
    }
    // The AUR helpers end with 1 if there are no updates.
    match helper.map(|helper| list(helper, "-Qua", 1)) {
        Some(Ok(all)) => found.aur = all,
        Some(Err(e)) => found.errors.push(e),
        None => {}
    }
    let new = found.new_since(before);
    (found, new)
}

/// Runs a program and reads its list. `none` is the exit code that means there are no updates.
fn list(program: &str, how: &str, none: i32) -> Result<Vec<Package>, String> {
    ask(program, how, none, true)
}

/// Does the work for `list`. `again` is whether a failed check is tried once more.
fn ask(program: &str, how: &str, none: i32, again: bool) -> Result<Vec<Package>, String> {
    let mut command = Command::new("timeout");
    let out = command.args([LONGEST, program, how]).stdin(Stdio::null()).output();
    let out = out.map_err(|e| format!("{program}: {e}"))?;
    let why = match out.status.code() {
        Some(code) if code == 0 || code == none => {
            return Ok(String::from_utf8_lossy(&out.stdout).lines().filter_map(package).collect());
        }
        Some(TOO_LONG) => format!("no answer in {LONGEST} s"),
        Some(NOT_THERE) => "not installed".into(),
        // If a check was cut off, it leaves a lock behind. `checkupdates` then fails once and removes the
        // lock, so the second try works.
        _ if again => {
            sleep(AGAIN_AFTER);
            return ask(program, how, none, false);
        }
        code => {
            let said = String::from_utf8_lossy(&out.stderr);
            let last = said.lines().rev().map(str::trim).find(|line| !line.is_empty());
            last.map_or_else(|| format!("failed ({})", code.unwrap_or(-1)), Into::into)
        }
    };
    Err(format!("{program}: {why}"))
}

/// Reads a line such as "firefox 133.0-1 -> 134.0-1".
fn package(line: &str) -> Option<Package> {
    let mut words = line.split_whitespace();
    let (name, from, arrow, to) = (words.next()?, words.next()?, words.next()?, words.next()?);
    (arrow == "->").then(|| Package { name: name.into(), from: from.into(), to: to.into() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(names: &[&str], errors: &[&str]) -> Found {
        let one = |name: &&str| Package { name: (*name).into(), from: "1".into(), to: "2".into() };
        let errors = errors.iter().map(|e| (*e).into()).collect();
        Found { repositories: names.iter().map(one).collect(), errors, ..Found::default() }
    }

    #[test]
    fn a_line_of_a_list() {
        let is = Package { name: "a".into(), from: "1:2-1".into(), to: "3-1".into() };
        assert_eq!(package("  a 1:2-1 -> 3-1 [ignored]"), Some(is));
        assert_eq!(package(":: Checking for updates..."), None);
    }

    #[test]
    fn each_is_told_once() {
        let mut first = found(&["a", "b"], &[]);
        assert_eq!(first.new_since(&Found::default()), ["a", "b"]);
        let mut failed = found(&[], &["checkupdates: no network"]);
        assert!(failed.new_since(&first).is_empty());
        let mut after = found(&["a", "b", "c"], &[]);
        assert_eq!(after.new_since(&failed), ["c"], "those from before it failed aren't new");
        let mut updated = found(&[], &[]);
        assert!(updated.new_since(&after).is_empty());
        assert_eq!(found(&["a"], &[]).new_since(&updated), ["a"], "another version, later");
    }
}
