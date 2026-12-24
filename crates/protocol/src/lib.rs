//! The messages between the bar and a pill. Each message is a JSON object on a line of its own. The pill
//! writes to its stdout and reads from its stdin. docs/reference/protocol.md describes how to use them.
//!
//! This crate has no drawing code and no GTK, so a pill never depends on how the bar draws.

pub mod check;
pub mod drawing;
pub mod geo;
pub mod line;
pub mod look;
pub mod message;
pub mod node;
pub mod simple;
pub mod view;

/// The version of the protocol. It only goes up when an older bar or pill can't cope with a change. A new
/// element, message or field isn't such a change, because a side that doesn't know it ignores it.
pub const API_VERSION: u32 = 1;
