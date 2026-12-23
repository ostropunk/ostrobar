//! Keeps something running, by starting it again each time it ends.

use std::{io, thread, time::Duration};

/// The time to wait before starting again, in milliseconds. It gets longer each time, up to the last value.
const AGAIN: [u64; 4] = [100, 500, 2_000, 5_000];

/// Runs `what` on a thread of its own, and starts it again each time it ends. `what` gets a function to call
/// when it has started properly, and the waiting time is then short again. `name` is used in the message when
/// it fails.
pub fn keep(name: &'static str, mut what: impl FnMut(&mut dyn FnMut()) -> io::Result<()> + Send + 'static) {
    thread::spawn(move || {
        let mut tries = 0;
        loop {
            if let Err(e) = what(&mut || tries = 0) {
                eprintln!("{name}: {e}");
            }
            thread::sleep(Duration::from_millis(AGAIN[tries.min(AGAIN.len() - 1)]));
            tries += 1;
        }
    });
}
