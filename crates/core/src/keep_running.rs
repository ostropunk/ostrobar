//! Keeps something running, by starting it again each time it ends.

use std::{
    io, thread,
    time::{Duration, Instant},
};

/// The time to wait before starting again, in milliseconds. It gets longer each time, up to the last value.
const RESTART_DELAYS_MS: [u64; 4] = [100, 500, 2_000, 5_000];
/// What has worked for this long is started again soon if it ends.
const STABLE_TIME: Duration = Duration::from_secs(10);

/// Runs `task` on a thread of its own, and starts it again each time it ends. `task` gets a function to call
/// when it has started properly. If it has worked for a while since then, it is started again soon. Otherwise the
/// waiting time gets longer each time, also for something that starts well and always ends at once, such as a
/// connection to a server that then refuses every question. `name` is used in the message when it fails.
pub fn keep_running(
    name: &'static str,
    mut task: impl FnMut(&mut dyn FnMut()) -> io::Result<()> + Send + 'static,
) {
    thread::spawn(move || {
        let mut restarts = Restarts::default();
        loop {
            let mut started_at = None;
            if let Err(e) = task(&mut || _ = started_at.get_or_insert_with(Instant::now)) {
                eprintln!("{name}: {e}");
            }
            thread::sleep(restarts.next_delay(started_at.map(|started_at| started_at.elapsed())));
        }
    });
}

#[derive(Debug, Default)]
struct Restarts {
    /// How many times in a row it has ended too soon.
    failed_tries: usize,
}

impl Restarts {
    /// Returns how long to wait now that the task has ended. `worked_for` is how long it worked, or None if it never
    /// started properly.
    fn next_delay(&mut self, worked_for: Option<Duration>) -> Duration {
        if worked_for.is_some_and(|worked_for| worked_for >= STABLE_TIME) {
            self.failed_tries = 0;
        }
        let delay_ms = RESTART_DELAYS_MS[self.failed_tries.min(RESTART_DELAYS_MS.len() - 1)];
        self.failed_tries += 1;
        Duration::from_millis(delay_ms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_ends_at_once_is_started_more_and_more_seldom() {
        let mut restarts = Restarts::default();
        let mut delays_ms = |worked_for: Option<Duration>| restarts.next_delay(worked_for).as_millis();
        let at_once = Some(Duration::from_millis(5));
        assert_eq!(
            [None, at_once, at_once, at_once, None].map(&mut delays_ms),
            [100, 500, 2_000, 5_000, 5_000]
        );
        assert_eq!([Some(STABLE_TIME), at_once].map(delays_ms), [100, 500], "it had worked well until now");
    }
}
