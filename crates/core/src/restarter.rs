//! What the bar and `ostrobar-restarter`, which starts it again after a crash, have agreed on.

/// The environment variable that tells the bar that `ostrobar-restarter` has started it. Its value is the process id of
/// that program.
pub const RESTARTER_VARIABLE: &str = "OSTROBAR_RESTARTER";
