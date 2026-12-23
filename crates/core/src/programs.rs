//! Runs other programs in the background to get an answer from them.

use std::{
    env,
    path::Path,
    process::{Command, Stdio},
};

/// How long a program may take to answer, in seconds.
const PATIENCE: &str = "5";

/// Whether the program exists. It can be given by name or by path.
pub fn is_installed(program: &str) -> bool {
    if program.contains('/') {
        return Path::new(program).is_file();
    }
    env::var_os("PATH").is_some_and(|all| env::split_paths(&all).any(|folder| folder.join(program).is_file()))
}

/// Runs a program without its output, and returns whether it succeeded.
pub fn succeeds(words: &[&str]) -> bool {
    let mut ask = Command::new(words[0]);
    ask.args(&words[1..]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    ask.status().is_ok_and(|done| done.success())
}

/// Returns what a program prints, or None if it fails or takes longer than a few seconds.
pub fn asked(words: &[&str]) -> Option<String> {
    let done = Command::new("timeout").arg(PATIENCE).args(words).stdin(Stdio::null()).output().ok()?;
    done.status.success().then(|| String::from_utf8_lossy(&done.stdout).trim().to_owned())
}

/// Quotes a word for a shell, if it needs to be quoted.
pub fn quoted(word: &str) -> String {
    if !word.is_empty() && word.chars().all(|c| c.is_alphanumeric() || "-_".contains(c)) {
        word.into()
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}
