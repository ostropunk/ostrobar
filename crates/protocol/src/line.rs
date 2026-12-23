//! Reads lines from a program that may send anything, without ever keeping more than the limit in memory.

use std::io::{self, BufRead};

#[derive(Debug, PartialEq, Eq)]
pub enum Line {
    Text(String),
    /// The line was longer than the limit, or wasn't UTF-8. All of it has been skipped.
    Refused(&'static str),
    End,
}

/// Reads the next line, without its line break. If the stream ends in the middle of a line, that part counts
/// as a line.
pub fn read(from: &mut impl BufRead, limit: usize) -> io::Result<Line> {
    let mut line = Vec::new();
    let (mut any, mut too_long) = (false, false);
    loop {
        let chunk = match from.fill_buf() {
            Ok(chunk) => chunk,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        if chunk.is_empty() && !any {
            return Ok(Line::End);
        }
        any = true;
        let end = chunk.iter().position(|&b| b == b'\n');
        let part = &chunk[..end.unwrap_or(chunk.len())];
        if line.len() + part.len() > limit {
            too_long = true;
            line = Vec::new();
        }
        if !too_long {
            line.extend_from_slice(part);
        }
        let (used, last) = (end.map_or(chunk.len(), |e| e + 1), end.is_some() || chunk.is_empty());
        from.consume(used);
        if last {
            return Ok(if too_long {
                Line::Refused("too long")
            } else {
                String::from_utf8(line).map_or(Line::Refused("not UTF-8"), Line::Text)
            });
        }
    }
}
