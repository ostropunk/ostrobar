//! What the bar and a pill say to each other. One JSON object a line: the pill's stdout to the bar,
//! the bar's to the pill's stdin. How it's used: docs/reference/protocol.md.
//!
//! No drawing and no toolkit here, so a pill never depends on how the bar draws.

pub mod check;
pub mod drawing;
pub mod geo;
pub mod line;
pub mod look;
pub mod message;
pub mod node;
pub mod simple;
pub mod view;

/// The version of the API. It goes up only for a change an older side can't live with: a new element,
/// message or field doesn't count, the side that doesn't know it passes it by.
pub const API: u32 = 1;
