//! Other programs, asked and not shown.

use std::{
    env,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// In seconds.
const PATIENCE: &str = "5";

/// Whether there's such a program, by its name or its path.
pub fn is_installed(program: &str) -> bool {
    if program.contains('/') {
        return Path::new(program).is_file();
    }
    found(program).is_some()
}

/// Which one runs, by its name alone: the first in PATH.
pub fn found(name: &str) -> Option<PathBuf> {
    env::split_paths(&env::var_os("PATH")?).map(|folder| folder.join(name)).find(|program| program.is_file())
}

/// Runs one that only answers. Whether it went well.
pub fn succeeds(words: &[&str]) -> bool {
    let mut ask = Command::new(words[0]);
    ask.args(&words[1..]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    ask.status().is_ok_and(|done| done.success())
}

/// What one says, if it went well; it has a few seconds.
pub fn asked(words: &[&str]) -> Option<String> {
    let done = Command::new("timeout").arg(PATIENCE).args(words).stdin(Stdio::null()).output().ok()?;
    done.status.success().then(|| String::from_utf8_lossy(&done.stdout).trim().to_owned())
}

/// For a shell, where it needs it.
pub fn quoted(word: &str) -> String {
    if !word.is_empty() && word.chars().all(|c| c.is_alphanumeric() || "-_".contains(c)) {
        word.into()
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}
