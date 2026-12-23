//! Stores secrets in the user's keyring, such as GNOME Keyring or KeePassXC, with the program `secret-tool`.

use std::{
    io::Write,
    process::{Command, Output, Stdio},
    time::{Duration, Instant},
};

/// How long the user has to unlock the keyring, in seconds.
pub const UNLOCKED_WITHIN: u32 = 120;
/// The time limit for questions that are answered without the user, in seconds.
const AT_ONCE: u32 = 10;

/// Reads the first line of a secret. If the keyring is locked, this waits up to `seconds` for the user to
/// unlock it, so it must not run on the bar's main thread. Returns `None` if there is no such secret, if
/// there is no keyring, or if it wasn't unlocked.
///
/// The time limit is set with the program `timeout`, not by the bar. On a locked keyring, `secret-tool` waits
/// forever, and it would be left running if the bar ended.
pub fn read(service: &str, account: &str, seconds: u32) -> Option<String> {
    look(service, account, seconds).ok().flatten()
}

/// Reads a secret like [`read`], but tells apart why there is none. `Err(Closed)` means that the keyring
/// wasn't unlocked in time, or that there is no keyring. `Ok(None)` means that the keyring is open, but
/// doesn't have the secret or the user refused to let it be read.
pub fn look(service: &str, account: &str, seconds: u32) -> Result<Option<String>, Unkept> {
    let until = Instant::now() + Duration::from_secs(seconds.into());
    // Search first. KeePassXC doesn't answer a search until the user has unlocked it, and `secret-tool`
    // itself waits only 25 seconds for that.
    if !search(service, account, seconds).ok_or(Unkept::Closed)? {
        return Ok(None);
    }
    // This must never be 0, because `timeout` takes that as no limit.
    let left = until.saturating_duration_since(Instant::now()).as_secs() as u32 + 1;
    let mut tool = tool(left, &["lookup", "service", service, "account", account]);
    let given = match tool.stdin(Stdio::null()).stderr(Stdio::null()).output() {
        Ok(given) => given,
        Err(e) => {
            log::warn!("the keyring can't be read: {e}");
            return Ok(None);
        }
    };
    let said = String::from_utf8(given.stdout).unwrap_or_default();
    let first = said.lines().next().filter(|line| !line.is_empty());
    match first.filter(|_| given.status.success()) {
        Some(secret) => Ok(Some(secret.into())),
        // GNOME Keyring also finds secrets that are locked, and only asks the user when one is read.
        None if is_open() => Ok(None),
        None => Err(Unkept::Closed),
    }
}

fn tool(seconds: u32, args: &[&str]) -> Command {
    let mut tool = Command::new("timeout");
    tool.arg(seconds.to_string()).arg("secret-tool").args(args);
    tool
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unkept {
    /// There is no keyring, or `secret-tool` isn't installed.
    None,
    /// The keyring wasn't unlocked in time, or it refused.
    Closed,
}

/// Saves a secret, with a label that tells the user what it is. It waits for the user in the same way as
/// [`read`].
pub fn store(service: &str, account: &str, label: &str, secret: &str, seconds: u32) -> Result<(), Unkept> {
    if !is_there() {
        return Err(Unkept::None);
    }
    let label = format!("--label={label}");
    let mut tool = tool(seconds, &["store", &label, "service", service, "account", account]);
    // The secret is written to the program's stdin. Everyone on the computer can read a command line.
    let run = tool.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    let mut run = run.map_err(|_| Unkept::None)?;
    let given = run.stdin.take().is_some_and(|mut to| to.write_all(secret.as_bytes()).is_ok());
    match run.wait().map_err(|_| Unkept::Closed)?.code() {
        Some(0) if given => Ok(()),
        // `timeout` ends with these codes when it can't run the program.
        Some(126 | 127) => Err(Unkept::None),
        _ => Err(Unkept::Closed),
    }
}

/// Removes a secret, if it is there. It waits for the user in the same way as [`read`].
pub fn clear(service: &str, account: &str, seconds: u32) -> Result<(), Unkept> {
    match search(service, account, seconds) {
        Some(true) => {}
        Some(false) => return Ok(()),
        None if is_there() => return Err(Unkept::Closed),
        None => return Err(Unkept::None),
    }
    // `secret-tool clear` leaves a locked secret where it is, without saying so. Reading the secret first
    // makes the keyring ask the user to unlock it.
    read(service, account, seconds);
    let mut tool = tool(seconds, &["clear", "service", service, "account", account]);
    if let Err(e) = tool.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status() {
        log::warn!("nothing can be taken out of the keyring: {e}");
    }
    if has(service, account) == Some(false) { Ok(()) } else { Err(Unkept::Closed) }
}

/// Whether there is a keyring, locked or not. The user isn't asked anything.
pub fn is_there() -> bool {
    let what = ["/org/freedesktop/secrets", "org.freedesktop.Secret.Service", "Collections"];
    ask("get-property", &what, AT_ONCE).is_some()
}

/// Whether the keyring is unlocked. If it is, using it doesn't make it ask the user for the password.
pub fn is_open() -> bool {
    let what = ["/org/freedesktop/secrets/aliases/default", "org.freedesktop.Secret.Collection", "Locked"];
    ask("get-property", &what, AT_ONCE).is_some_and(|given| given.stdout.starts_with(b"b false"))
}

/// Whether a secret exists, without reading it. The user isn't asked anything. Returns `None` if there is no
/// keyring, or if it is locked. A locked keyring isn't even searched, because KeePassXC then asks the user to
/// unlock it, and is frozen until they answer.
pub fn has(service: &str, account: &str) -> Option<bool> {
    is_open().then(|| search(service, account, AT_ONCE)).flatten()
}

fn search(service: &str, account: &str, seconds: u32) -> Option<bool> {
    let what = ["/org/freedesktop/secrets", "org.freedesktop.Secret.Service", "SearchItems", "a{ss}", "2"];
    let given = ask("call", &[&what[..], &["service", service, "account", account]].concat(), seconds)?;
    // The answer is two lists, first the unlocked secrets and then the locked ones, such as `aoao 1
    // "/org/…/7" 0`. A slash means that there is at least one.
    Some(given.stdout.contains(&b'/'))
}

/// Asks the keyring directly over D-Bus. Returns `None` if there is no keyring, or if it didn't answer in
/// time.
fn ask(how: &str, what: &[&str], seconds: u32) -> Option<Output> {
    let mut ask = Command::new("busctl");
    ask.args(["--user", &format!("--timeout={seconds}"), how, "org.freedesktop.secrets"]).args(what);
    ask.stdin(Stdio::null()).stderr(Stdio::null()).output().ok().filter(|given| given.status.success())
}
