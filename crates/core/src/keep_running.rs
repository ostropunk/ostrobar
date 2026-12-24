//! Keeps something running, by starting it again each time it ends.

use std::{io, thread, time::Duration};

/// The time to wait before starting again, in milliseconds. It gets longer each time, up to the last value.
const RESTART_DELAYS_MS: [u64; 4] = [100, 500, 2_000, 5_000];

/// Runs `task` on a thread of its own, and starts it again each time it ends. `task` gets a function to call
/// when it has started properly, and the waiting time is then short again. `name` is used in the message when
/// it fails.
pub fn keep_running(
    name: &'static str,
    mut task: impl FnMut(&mut dyn FnMut()) -> io::Result<()> + Send + 'static,
) {
    thread::spawn(move || {
        let mut failed_tries = 0;
        loop {
            if let Err(e) = task(&mut || failed_tries = 0) {
                eprintln!("{name}: {e}");
            }
            thread::sleep(Duration::from_millis(
                RESTART_DELAYS_MS[failed_tries.min(RESTART_DELAYS_MS.len() - 1)],
            ));
            failed_tries += 1;
        }
    });
}
