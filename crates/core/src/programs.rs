//! Other programs, asked and not shown.

use std::{
    env,
    path::Path,
    process::{Command, Stdio},
};

/// Whether there's such a program, by its name or its path.
pub fn is_installed(program: &str) -> bool {
    if program.contains('/') {
        return Path::new(program).is_file();
    }
    env::var_os("PATH").is_some_and(|all| env::split_paths(&all).any(|folder| folder.join(program).is_file()))
}

/// Runs one that only answers. Whether it went well.
pub fn succeeds(words: &[&str]) -> bool {
    let mut ask = Command::new(words[0]);
    ask.args(&words[1..]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    ask.status().is_ok_and(|done| done.success())
}

/// For a shell, where it needs it.
pub fn quoted(word: &str) -> String {
    if !word.is_empty() && word.chars().all(|c| c.is_alphanumeric() || "-_".contains(c)) {
        word.into()
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}
