//! Runs other programs in the background to get an answer from them.

use std::{
    env,
    path::Path,
    process::{Command, Stdio},
};

/// How long a program may take to answer, in seconds.
const ANSWER_TIME_LIMIT_SECONDS: &str = "5";

/// Whether the program exists. It can be given by name or by path.
pub fn is_installed(program: &str) -> bool {
    if program.contains('/') {
        return Path::new(program).is_file();
    }
    env::var_os("PATH").is_some_and(|search_path| {
        env::split_paths(&search_path).any(|folder| folder.join(program).is_file())
    })
}

/// Runs a program without its output, and returns whether it succeeded.
pub fn run_succeeds(command_line: &[&str]) -> bool {
    let mut command = Command::new(command_line[0]);
    command.args(&command_line[1..]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    command.status().is_ok_and(|status| status.success())
}

/// Returns what a program prints, or None if it fails or takes longer than a few seconds.
pub fn output_of(command_line: &[&str]) -> Option<String> {
    let output = Command::new("timeout")
        .arg(ANSWER_TIME_LIMIT_SECONDS)
        .args(command_line)
        .stdin(Stdio::null())
        .output()
        .ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// Quotes a word for a shell, if it needs to be quoted.
pub fn quote_for_shell(word: &str) -> String {
    if !word.is_empty() && word.chars().all(|c| c.is_alphanumeric() || "-_".contains(c)) {
        word.into()
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}
