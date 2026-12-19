//! What's kept in the keyring (GNOME Keyring, KeePassXC …), through `secret-tool`.

use std::{
    io::Write,
    process::{Command, Stdio},
};

/// How long the user has to unlock it, in seconds.
pub const UNLOCKED_WITHIN: u32 = 120;

/// A secret, its first line. It waits while the user is asked to unlock the keyring, at most that long: not for the
/// bar's own thread. None: it isn't there, there's no keyring, or it wasn't unlocked.
///
/// (`timeout` ends it, not the bar: on a locked keyring `secret-tool` waits for good, and would be left behind by a bar
/// that's gone.)
pub fn read(service: &str, account: &str, seconds: u32) -> Option<String> {
    let mut tool = tool(seconds, &["lookup", "service", service, "account", account]);
    let given = match tool.stdin(Stdio::null()).stderr(Stdio::null()).output() {
        Ok(given) => given,
        Err(e) => {
            log::warn!("the keyring can't be read: {e}");
            return None;
        }
    };
    let said = String::from_utf8(given.stdout).ok()?;
    let first = said.lines().next().filter(|line| !line.is_empty());
    first.filter(|_| given.status.success()).map(Into::into)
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
    if has(service, account).is_none() {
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
    match has(service, account) {
        None => return Err(Unkept::None),
        Some(false) => return Ok(()),
        Some(true) => {}
    }
    // (`clear` leaves what's locked where it is, and says nothing: reading it has it unlocked)
    read(service, account, seconds);
    let mut tool = tool(seconds, &["clear", "service", service, "account", account]);
    if let Err(e) = tool.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status() {
        log::warn!("nothing can be taken out of the keyring: {e}");
    }
    if has(service, account) == Some(false) { Ok(()) } else { Err(Unkept::Closed) }
}

/// It's unlocked: nothing that's done with it now asks the user for the password.
pub fn is_open() -> bool {
    let mut ask = Command::new("busctl");
    ask.args(["--user", "--timeout=10", "get-property", "org.freedesktop.secrets"]);
    ask.args(["/org/freedesktop/secrets/aliases/default", "org.freedesktop.Secret.Collection", "Locked"]);
    let given = ask.stdin(Stdio::null()).stderr(Stdio::null()).output();
    given.is_ok_and(|given| given.stdout.starts_with(b"b false"))
}

/// Whether it's there, locked or not, without reading it. None: there's no keyring.
pub fn has(service: &str, account: &str) -> Option<bool> {
    let mut ask = Command::new("busctl");
    ask.args(["--user", "--timeout=10", "call", "org.freedesktop.secrets", "/org/freedesktop/secrets"]);
    ask.args(["org.freedesktop.Secret.Service", "SearchItems", "a{ss}", "2"]);
    ask.args(["service", service, "account", account]);
    let given = ask.stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    // ("aoao 1 "/org/…/7" 0": those that are unlocked, and those that aren't)
    given.status.success().then(|| given.stdout.contains(&b'/'))
}
