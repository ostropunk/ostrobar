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
pub fn read_line(reader: &mut impl BufRead, max_bytes: usize) -> io::Result<Line> {
    let mut line = Vec::new();
    let (mut has_started, mut is_too_long) = (false, false);
    loop {
        let chunk = match reader.fill_buf() {
            Ok(chunk) => chunk,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        if chunk.is_empty() && !has_started {
            return Ok(Line::End);
        }
        has_started = true;
        let line_end = chunk.iter().position(|&byte| byte == b'\n');
        let line_part = &chunk[..line_end.unwrap_or(chunk.len())];
        if line.len() + line_part.len() > max_bytes {
            is_too_long = true;
            line = Vec::new();
        }
        if !is_too_long {
            line.extend_from_slice(line_part);
        }
        let (used_bytes, is_finished) =
            (line_end.map_or(chunk.len(), |line_end| line_end + 1), line_end.is_some() || chunk.is_empty());
        reader.consume(used_bytes);
        if is_finished {
            return Ok(if is_too_long {
                Line::Refused("too long")
            } else {
                String::from_utf8(line).map_or(Line::Refused("not UTF-8"), Line::Text)
            });
        }
    }
}
