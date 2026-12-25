//! JSON as people write it, with `//` comments and trailing commas. Mistakes are reported with their line.

use serde_json::Value as Json;

/// The place where the text stops being valid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JsonError {
    pub line: usize,
    /// A comma is missing at the end of the line.
    pub is_comma_missing: bool,
}

pub fn read_json(source: &str) -> Result<Json, JsonError> {
    let plain_text = without_comments(source);
    serde_json::from_str(&plain_text).map_err(|e| {
        let line_start =
            plain_text.split_inclusive('\n').take(e.line().saturating_sub(1)).map(str::len).sum::<usize>();
        let position = (line_start + e.column().saturating_sub(1)).min(plain_text.len());
        let (before, after) = plain_text.as_bytes().split_at(position);
        // A value comes right after another value. The missing comma belongs after the first of them, which
        // may be several lines up.
        let last_value_end = before.iter().rposition(|c| !c.is_ascii_whitespace());
        let starts_value = after
            .first()
            .is_some_and(|c| matches!(c, b'"' | b'{' | b'[' | b'-' | b't' | b'f' | b'n' | b'0'..=b'9'));
        match last_value_end {
            Some(value_end) if starts_value && e.to_string().starts_with("expected `,`") => {
                JsonError { line: line_number(&plain_text, value_end), is_comma_missing: true }
            }
            // A string that is never closed is only noticed at the start of the next line, so the line before
            // is the right one.
            _ => JsonError {
                line: e.line().saturating_sub(usize::from(e.column() == 0)).max(1),
                is_comma_missing: false,
            },
        }
    })
}

/// Returns the line that a key at the top level is on.
pub fn line_of_key(source: &str, key: &str) -> Option<usize> {
    line_of_path(source, &[key])
}

/// Returns the line of a key that is inside others, given as a path such as `["bar", "left"]`.
pub fn line_of_path(source: &str, path: &[&str]) -> Option<usize> {
    let plain_text = without_comments(source);
    let (mut value_position, mut key_position) = (0, None);
    for key in path {
        let position = find_key(&plain_text, value_position, key)?;
        key_position = Some(position);
        let key_end = string_end(plain_text.as_bytes(), position);
        value_position = key_end + plain_text[key_end..].find(':')? + 1;
    }
    Some(line_number(&plain_text, key_position?))
}

/// Returns the position of `key` in the object that starts at `start`, after any spaces. Keys in objects
/// further in don't count.
fn find_key(plain_text: &str, start: usize, key: &str) -> Option<usize> {
    let bytes = plain_text.as_bytes();
    let mut position = start + plain_text[start..].find(|c: char| !c.is_whitespace())?;
    if bytes[position] != b'{' {
        return None;
    }
    let mut depth = 0_usize;
    while position < bytes.len() {
        match bytes[position] {
            b'{' | b'[' => depth += 1,
            b'}' | b']' if depth <= 1 => return None,
            b'}' | b']' => depth -= 1,
            b'"' => {
                let after_string = string_end(bytes, position);
                let is_key = plain_text[after_string..].trim_start().starts_with(':');
                if depth == 1 && is_key && plain_text.get(position + 1..after_string - 1) == Some(key) {
                    return Some(position);
                }
                position = after_string;
                continue;
            }
            _ => {}
        }
        position += 1;
    }
    None
}

fn line_number(source: &str, position: usize) -> usize {
    source.as_bytes()[..position.min(source.len())].iter().filter(|c| **c == b'\n').count() + 1
}

/// Returns the position just after the closing quote of the string that starts at `position`.
pub(crate) fn string_end(bytes: &[u8], start: usize) -> usize {
    let mut position = start + 1;
    while position < bytes.len() && bytes[position] != b'"' {
        position += if bytes[position] == b'\\' { 2 } else { 1 };
    }
    (position + 1).min(bytes.len())
}

/// Replaces comments and trailing commas with spaces, so that everything else keeps its position.
fn without_comments(source: &str) -> String {
    blank_out_comments(source, true)
}

/// Replaces comments with spaces, and trailing commas too if `blank_commas` is true.
pub(crate) fn blank_out_comments(source: &str, blank_commas: bool) -> String {
    let bytes = source.as_bytes();
    let mut result = bytes.to_vec();
    let mut last_comma = None;
    let mut position = 0;
    while position < bytes.len() {
        match bytes[position] {
            b'"' => {
                last_comma = None;
                position = string_end(bytes, position);
                continue;
            }
            b'/' if bytes.get(position + 1) == Some(&b'/') => {
                while position < bytes.len() && bytes[position] != b'\n' {
                    result[position] = b' ';
                    position += 1;
                }
                continue;
            }
            b',' => last_comma = Some(position),
            b'}' | b']' => {
                if let Some(comma_position) = last_comma.take().filter(|_| blank_commas) {
                    result[comma_position] = b' ';
                }
            }
            c if c.is_ascii_whitespace() => {}
            _ => last_comma = None,
        }
        position += 1;
    }
    // Only whole characters are replaced, so the text is still valid UTF-8.
    String::from_utf8(result).unwrap_or_default()
}
