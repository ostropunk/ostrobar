//! Stores secrets in the user's keyring, such as GNOME Keyring or KeePassXC, with the program `secret-tool`.

use std::{
    io::Write,
    process::{Command, Output, Stdio},
    time::{Duration, Instant},
};

/// How long the user has to unlock the keyring, in seconds.
pub const UNLOCK_TIME_LIMIT_SECONDS: u32 = 120;
/// The time limit for questions that are answered without the user, in seconds.
const ANSWER_TIME_LIMIT_SECONDS: u32 = 10;

/// Reads the first line of a secret. If the keyring is locked, this waits up to `time_limit_seconds` for the user to
/// unlock it, so it must not run on the bar's main thread. Returns `None` if there is no such secret, if
/// there is no keyring, or if it wasn't unlocked.
///
/// The time limit is set with the program `timeout`, not by the bar. On a locked keyring, `secret-tool` waits
/// forever, and it would be left running if the bar ended.
pub fn read_secret(service: &str, account: &str, time_limit_seconds: u32) -> Option<String> {
    try_read_secret(service, account, time_limit_seconds).ok().flatten()
}

/// Reads a secret like [`read_secret`], but tells apart why there is none. An error means that the keyring
/// wasn't unlocked in time, or that there is no keyring. `Ok(None)` means that the keyring is open, but
/// doesn't have the secret or the user refused to let it be read.
pub fn try_read_secret(
    service: &str,
    account: &str,
    time_limit_seconds: u32,
) -> Result<Option<String>, KeyringError> {
    let deadline = Instant::now() + Duration::from_secs(time_limit_seconds.into());
    // Search first. KeePassXC doesn't answer a search until the user has unlocked it, and `secret-tool`
    // itself waits only 25 seconds for that.
    if !find_secret(service, account, time_limit_seconds).ok_or(KeyringError::NotUnlocked)? {
        return Ok(None);
    }
    // This must never be 0, because `timeout` takes that as no limit.
    let seconds_left = deadline.saturating_duration_since(Instant::now()).as_secs() as u32 + 1;
    let mut command = secret_tool(seconds_left, &["lookup", "service", service, "account", account]);
    let output = match command.stdin(Stdio::null()).stderr(Stdio::null()).output() {
        Ok(output) => output,
        Err(e) => {
            log::warn!("the keyring can't be read: {e}");
            return Err(KeyringError::NoKeyring);
        }
    };
    let text = String::from_utf8(output.stdout).unwrap_or_default();
    let first_line = text.lines().next().filter(|line| !line.is_empty());
    match first_line.filter(|_| output.status.success()) {
        Some(secret) => Ok(Some(secret.into())),
        // GNOME Keyring also finds secrets that are locked, and only asks the user when one is read.
        None if is_unlocked() => Ok(None),
        None => Err(KeyringError::NotUnlocked),
    }
}

fn secret_tool(time_limit_seconds: u32, args: &[&str]) -> Command {
    let mut command = Command::new("timeout");
    command.arg(time_limit_seconds.to_string()).arg("secret-tool").args(args);
    command
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyringError {
    /// There is no keyring, or `secret-tool` isn't installed.
    NoKeyring,
    /// The keyring wasn't unlocked in time, or it refused.
    NotUnlocked,
}

/// Saves a secret, with a label that tells the user what it is. It waits for the user in the same way as
/// [`read_secret`].
pub fn save_secret(
    service: &str,
    account: &str,
    label: &str,
    secret: &str,
    time_limit_seconds: u32,
) -> Result<(), KeyringError> {
    if !has_keyring() {
        return Err(KeyringError::NoKeyring);
    }
    let label = format!("--label={label}");
    let mut command =
        secret_tool(time_limit_seconds, &["store", &label, "service", service, "account", account]);
    // The secret is written to the program's stdin. Everyone on the computer can read a command line.
    let started = command.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    let mut process = started.map_err(|_| KeyringError::NoKeyring)?;
    let is_secret_written =
        process.stdin.take().is_some_and(|mut stdin| stdin.write_all(secret.as_bytes()).is_ok());
    match process.wait().map_err(|_| KeyringError::NotUnlocked)?.code() {
        Some(0) if is_secret_written => Ok(()),
        // `timeout` ends with these codes when it can't run the program.
        Some(126 | 127) => Err(KeyringError::NoKeyring),
        _ => Err(KeyringError::NotUnlocked),
    }
}

/// Removes a secret, if it is there. It waits for the user in the same way as [`read_secret`].
pub fn remove_secret(service: &str, account: &str, time_limit_seconds: u32) -> Result<(), KeyringError> {
    match find_secret(service, account, time_limit_seconds) {
        Some(true) => {}
        Some(false) => return Ok(()),
        None if has_keyring() => return Err(KeyringError::NotUnlocked),
        None => return Err(KeyringError::NoKeyring),
    }
    // `secret-tool clear` leaves a locked secret where it is, without saying so. Reading the secret first
    // makes the keyring ask the user to unlock it.
    read_secret(service, account, time_limit_seconds);
    let mut command = secret_tool(time_limit_seconds, &["clear", "service", service, "account", account]);
    if let Err(e) = command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status() {
        log::warn!("nothing can be taken out of the keyring: {e}");
    }
    if has_secret(service, account) == Some(false) { Ok(()) } else { Err(KeyringError::NotUnlocked) }
}

/// Whether there is a keyring, locked or not. The user isn't asked anything.
pub fn has_keyring() -> bool {
    let property = ["/org/freedesktop/secrets", "org.freedesktop.Secret.Service", "Collections"];
    ask_keyring("get-property", &property, ANSWER_TIME_LIMIT_SECONDS).is_some()
}

/// Whether the keyring is unlocked. If it is, using it doesn't make it ask the user for the password.
pub fn is_unlocked() -> bool {
    let property =
        ["/org/freedesktop/secrets/aliases/default", "org.freedesktop.Secret.Collection", "Locked"];
    ask_keyring("get-property", &property, ANSWER_TIME_LIMIT_SECONDS)
        .is_some_and(|output| output.stdout.starts_with(b"b false"))
}

/// Whether a secret exists, without reading it. The user isn't asked anything. Returns `None` if there is no
/// keyring, or if it is locked. A locked keyring isn't even searched, because KeePassXC then asks the user to
/// unlock it, and is frozen until they answer.
pub fn has_secret(service: &str, account: &str) -> Option<bool> {
    is_unlocked().then(|| find_secret(service, account, ANSWER_TIME_LIMIT_SECONDS)).flatten()
}

fn find_secret(service: &str, account: &str, time_limit_seconds: u32) -> Option<bool> {
    let search_call =
        ["/org/freedesktop/secrets", "org.freedesktop.Secret.Service", "SearchItems", "a{ss}", "2"];
    let output = ask_keyring(
        "call",
        &[&search_call[..], &["service", service, "account", account]].concat(),
        time_limit_seconds,
    )?;
    // The answer is two lists, first the unlocked secrets and then the locked ones, such as `aoao 1
    // "/org/…/7" 0`. A slash means that there is at least one.
    Some(output.stdout.contains(&b'/'))
}

/// Asks the keyring directly over D-Bus. Returns `None` if there is no keyring, or if it didn't answer in
/// time.
fn ask_keyring(method: &str, arguments: &[&str], time_limit_seconds: u32) -> Option<Output> {
    let mut command = Command::new("busctl");
    command
        .args(["--user", &format!("--timeout={time_limit_seconds}"), method, "org.freedesktop.secrets"])
        .args(arguments);
    command.stdin(Stdio::null()).stderr(Stdio::null()).output().ok().filter(|output| output.status.success())
}
