//! How long to wait before something that failed is tried again.

const MINUTE_MS: i64 = 60_000;

/// Returns how long to wait before something that has failed is tried again, in milliseconds: a minute after the
/// first time, and then twice as long each time, but at most `longest_ms`. Use it for everything that a pill asks a
/// service on the web for. Without a pause, a pill would ask again and again when there is no network.
pub fn retry_pause_ms(failed_tries: usize, longest_ms: i64) -> i64 {
    // After this many doublings it is longer than a month.
    let doublings = failed_tries.saturating_sub(1).min(16);
    (MINUTE_MS << doublings).min(longest_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_pause_is_longer_but_there_is_always_one() {
        let pauses =
            [0, 1, 2, 3, 5, 6, usize::MAX].map(|tries| retry_pause_ms(tries, 30 * MINUTE_MS) / MINUTE_MS);
        assert_eq!(pauses, [1, 1, 2, 4, 16, 30, 30]);
    }
}
