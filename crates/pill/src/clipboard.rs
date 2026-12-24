//! Copies to the clipboard.

use crate::launch::command_in_own_scope;
use std::{
    io::{self, Write},
    process::Stdio,
    thread,
};

/// Copies `content`, and returns when it can be pasted. `args` are given to `wl-copy`, such as
/// `["--type", "image/png"]`.
///
/// `wl-copy` keeps running to hand out what was copied. It isn't stopped together with the pill, so the user
/// can still paste after the pill has been restarted.
pub fn copy(args: &[&str], content: &[u8]) -> io::Result<()> {
    let mut command = command_in_own_scope("wl-copy");
    // If `wl-copy` had the pill's own stdout, it would keep the connection to the bar open.
    command.args(args).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut wl_copy = command.spawn()?;
    if let Some(mut stdin) = wl_copy.stdin.take() {
        stdin.write_all(content)?;
    }
    let status = wl_copy.wait()?;
    if status.success() { Ok(()) } else { Err(io::Error::other(format!("wl-copy: {status}"))) }
}

/// Copies a text without waiting for it. If it fails, that is only written to the log.
pub fn copy_text(text: String) {
    thread::spawn(move || {
        if let Err(error) = copy(&[], text.as_bytes()) {
            eprintln!("the text wasn't copied: {error}");
        }
    });
}
