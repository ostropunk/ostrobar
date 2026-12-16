//! What's kept in the keyring (GNOME Keyring, KeePassXC …), read through `secret-tool`.

use std::process::{Command, Stdio};

/// How long the user has to unlock it, in seconds.
pub const UNLOCKED_WITHIN: u32 = 120;

/// A secret, its first line. It waits while the user is asked to unlock the keyring, at most that long: not for the
/// bar's own thread. None: it isn't there, there's no keyring, or it wasn't unlocked.
///
/// (`timeout` ends it, not the bar: on a locked keyring `secret-tool` waits for good, and would be left behind by a bar
/// that's gone.)
pub fn read(service: &str, account: &str, seconds: u32) -> Option<String> {
    let mut tool = Command::new("timeout");
    tool.arg(seconds.to_string()).args(["secret-tool", "lookup", "service", service, "account", account]);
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
