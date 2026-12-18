//! What's kept going: started again each time it ends.

use std::{io, thread, time::Duration};

/// How long until it's started again, in ms; longer each time, up to the last.
const AGAIN: [u64; 4] = [100, 500, 2_000, 5_000];

/// Runs `what` on a thread of its own, and again each time it ends; it calls what it's given once it's under way.
/// `name`: what's said to have failed.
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
