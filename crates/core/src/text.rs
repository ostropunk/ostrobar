//! JSON as people write it: with `//` comments and trailing commas, and mistakes told by their line.

use serde_json::Value as Json;

/// Where the text stops making sense.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mistake {
    pub line: usize,
    /// A comma is missing at the end of that line.
    pub comma: bool,
}

pub fn read(src: &str) -> Result<Json, Mistake> {
    let plain = plain(src);
    serde_json::from_str(&plain).map_err(|e| {
        let line_start =
            plain.split_inclusive('\n').take(e.line().saturating_sub(1)).map(str::len).sum::<usize>();
        let at = (line_start + e.column().saturating_sub(1)).min(plain.len());
        let (before, from) = plain.as_bytes().split_at(at);
        // a value right after one that ended: the comma is missing where that one is, maybe lines above
        let ended = before.iter().rposition(|c| !c.is_ascii_whitespace());
        let starts = from
            .first()
            .is_some_and(|c| matches!(c, b'"' | b'{' | b'[' | b'-' | b't' | b'f' | b'n' | b'0'..=b'9'));
        match ended {
            Some(end) if starts && e.to_string().starts_with("expected `,`") => {
                Mistake { line: line_at(&plain, end), comma: true }
            }
            // (a string never closed is noticed at the start of the next line)
            _ => Mistake { line: e.line().saturating_sub(usize::from(e.column() == 0)).max(1), comma: false },
        }
    })
}

/// The line a top-level key is on.
pub fn line_of(src: &str, key: &str) -> Option<usize> {
    line_within(src, &[key])
}

/// The line of a key inside others: `["bar", "left"]`.
pub fn line_within(src: &str, path: &[&str]) -> Option<usize> {
    let plain = plain(src);
    let (mut value, mut key_at) = (0, None);
    for key in path {
        let at = find_key(&plain, value, key)?;
        key_at = Some(at);
        let end = string_end(plain.as_bytes(), at);
        value = end + plain[end..].find(':')? + 1;
    }
    Some(line_at(&plain, key_at?))
}

/// Where `key` is in the object that starts at `from` (spaces aside), not in one further in.
fn find_key(plain: &str, from: usize, key: &str) -> Option<usize> {
    let bytes = plain.as_bytes();
    let mut i = from + plain[from..].find(|c: char| !c.is_whitespace())?;
    if bytes[i] != b'{' {
        return None;
    }
    let mut depth = 0_usize;
    while i < bytes.len() {
        match bytes[i] {
            b'{' | b'[' => depth += 1,
            b'}' | b']' if depth <= 1 => return None,
            b'}' | b']' => depth -= 1,
            b'"' => {
                let end = string_end(bytes, i);
                let is_key = plain[end..].trim_start().starts_with(':');
                if depth == 1 && is_key && plain.get(i + 1..end - 1) == Some(key) {
                    return Some(i);
                }
                i = end;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn line_at(src: &str, at: usize) -> usize {
    src.as_bytes()[..at.min(src.len())].iter().filter(|c| **c == b'\n').count() + 1
}

/// Just past the closing quote of the string that starts at `i`.
pub(crate) fn string_end(src: &[u8], i: usize) -> usize {
    let mut j = i + 1;
    while j < src.len() && src[j] != b'"' {
        j += if src[j] == b'\\' { 2 } else { 1 };
    }
    (j + 1).min(src.len())
}

/// Comments and trailing commas become spaces, so every place is still where it was.
fn plain(src: &str) -> String {
    blanked(src, true)
}

/// Without comments, or trailing commas either.
pub(crate) fn blanked(src: &str, commas: bool) -> String {
    let bytes = src.as_bytes();
    let mut out = bytes.to_vec();
    let mut comma = None;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                comma = None;
                i = string_end(bytes, i);
                continue;
            }
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                while i < bytes.len() && bytes[i] != b'\n' {
                    out[i] = b' ';
                    i += 1;
                }
                continue;
            }
            b',' => comma = Some(i),
            b'}' | b']' => {
                if let Some(at) = comma.take().filter(|_| commas) {
                    out[at] = b' ';
                }
            }
            c if c.is_ascii_whitespace() => {}
            _ => comma = None,
        }
        i += 1;
    }
    // (whole characters are replaced, so it's still UTF-8)
    String::from_utf8(out).unwrap_or_default()
}
