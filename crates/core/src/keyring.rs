//! What's kept in the keyring (GNOME Keyring, KeePassXC …), through `secret-tool`.

use std::{
    io::Write,
    process::{Command, Output, Stdio},
    time::{Duration, Instant},
};

/// How long the user has to unlock it, in seconds.
pub const UNLOCKED_WITHIN: u32 = 120;
/// For what's answered without the user, in seconds.
const AT_ONCE: u32 = 10;

/// A secret, its first line. It waits while the user is asked to unlock the keyring, at most that long: not for the
/// bar's own thread. None: it isn't there, there's no keyring, or it wasn't unlocked.
///
/// (`timeout` ends it, not the bar: on a locked keyring `secret-tool` waits for good, and would be left behind by a bar
/// that's gone.)
pub fn read(service: &str, account: &str, seconds: u32) -> Option<String> {
    look(service, account, seconds).ok().flatten()
}

/// The same, but it tells a keyring that wasn't unlocked in that time (or isn't there: `Closed`, both) from one that's
/// open: without the secret, or the user wouldn't have it read.
pub fn look(service: &str, account: &str, seconds: u32) -> Result<Option<String>, Unkept> {
    let until = Instant::now() + Duration::from_secs(seconds.into());
    // (KeePassXC answers a search once the user has unlocked it, and `secret-tool` only waits 25 s for that)
    if !search(service, account, seconds).ok_or(Unkept::Closed)? {
        return Ok(None);
    }
    // (never 0: that's no limit to `timeout`)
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
        // (GNOME Keyring finds what's locked too, and only asks the user when it's read)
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
    /// There's no keyring, or no `secret-tool`.
    None,
    /// It wasn't unlocked in that time, or wouldn't do it.
    Closed,
}

/// Keeps a secret, under a label that says what it is. It waits for the user as [`read`] does.
pub fn store(service: &str, account: &str, label: &str, secret: &str, seconds: u32) -> Result<(), Unkept> {
    if !is_there() {
        return Err(Unkept::None);
    }
    let label = format!("--label={label}");
    let mut tool = tool(seconds, &["store", &label, "service", service, "account", account]);
    // (the secret comes on its input, never on its command line)
    let run = tool.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    let mut run = run.map_err(|_| Unkept::None)?;
    let given = run.stdin.take().is_some_and(|mut to| to.write_all(secret.as_bytes()).is_ok());
    match run.wait().map_err(|_| Unkept::Closed)?.code() {
        Some(0) if given => Ok(()),
        // (`timeout`'s, when there's no such program)
        Some(126 | 127) => Err(Unkept::None),
        _ => Err(Unkept::Closed),
    }
}

/// Takes it out, if it's there. It waits for the user as [`read`] does.
pub fn clear(service: &str, account: &str, seconds: u32) -> Result<(), Unkept> {
    match search(service, account, seconds) {
        Some(true) => {}
        Some(false) => return Ok(()),
        None if is_there() => return Err(Unkept::Closed),
        None => return Err(Unkept::None),
    }
    // (`clear` leaves what's locked where it is, and says nothing: reading it has it unlocked)
    read(service, account, seconds);
    let mut tool = tool(seconds, &["clear", "service", service, "account", account]);
    if let Err(e) = tool.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status() {
        log::warn!("nothing can be taken out of the keyring: {e}");
    }
    if has(service, account) == Some(false) { Ok(()) } else { Err(Unkept::Closed) }
}

/// There's a keyring, locked or not. The user isn't asked anything.
pub fn is_there() -> bool {
    let what = ["/org/freedesktop/secrets", "org.freedesktop.Secret.Service", "Collections"];
    ask("get-property", &what, AT_ONCE).is_some()
}

/// It's unlocked: nothing that's done with it now asks the user for the password.
pub fn is_open() -> bool {
    let what = ["/org/freedesktop/secrets/aliases/default", "org.freedesktop.Secret.Collection", "Locked"];
    ask("get-property", &what, AT_ONCE).is_some_and(|given| given.stdout.starts_with(b"b false"))
}

/// Whether it's there, without reading it. The user isn't asked anything. None: there's no keyring, or it's locked. (Even
/// a search has KeePassXC ask the user to unlock it, and it stands still meanwhile.)
pub fn has(service: &str, account: &str) -> Option<bool> {
    is_open().then(|| search(service, account, AT_ONCE)).flatten()
}

fn search(service: &str, account: &str, seconds: u32) -> Option<bool> {
    let what = ["/org/freedesktop/secrets", "org.freedesktop.Secret.Service", "SearchItems", "a{ss}", "2"];
    let given = ask("call", &[&what[..], &["service", service, "account", account]].concat(), seconds)?;
    // ("aoao 1 "/org/…/7" 0": those that are unlocked, and those that aren't)
    Some(given.stdout.contains(&b'/'))
}

/// The keyring itself, on D-Bus. None: it isn't there, or didn't answer in that time.
fn ask(how: &str, what: &[&str], seconds: u32) -> Option<Output> {
    let mut ask = Command::new("busctl");
    ask.args(["--user", &format!("--timeout={seconds}"), how, "org.freedesktop.secrets"]).args(what);
    ask.stdin(Stdio::null()).stderr(Stdio::null()).output().ok().filter(|given| given.status.success())
}
