//! Tests reading JSON with comments, and finding where its mistakes are.

use ostrobar_core::text::{Mistake, line_of, line_within, read};
use serde_json::json;

fn mistake(src: &str) -> Option<(usize, bool)> {
    read(src).err().map(|Mistake { line, comma }| (line, comma))
}

#[test]
fn comments_and_trailing_commas() {
    let src = "// a\n{ \"u\": \"http://x\", // å\n \"l\": [1, 2,], // b\n}";
    assert_eq!(read(src), Ok(json!({ "u": "http://x", "l": [1, 2] })));
    // Inside a string, these characters are ordinary text.
    assert_eq!(read(r#"{ "a": ", ] // \" ,}" }"#), Ok(json!({ "a": ", ] // \" ,}" })));
}

#[test]
fn a_mistake_is_on_its_line() {
    assert_eq!(
        mistake("{\n  \"a\": 1\n\n  \"b\": 2\n}"),
        Some((2, true)),
        "the line the comma is missing from"
    );
    assert_eq!(mistake("{\n  \"a\": 1 // é, not here\n  \"b\": 2\n}"), Some((2, true)));
    assert_eq!(mistake("{\n  \"a\" 1\n}"), Some((2, false)), "a colon missing isn't a comma missing");
    assert_eq!(mistake("{\n  \"a\": 1,\n  \"b\": nope\n}"), Some((3, false)));
    assert_eq!(mistake("{\n  \"a\": \"open,\n  \"b\": 1\n}"), Some((2, false)), "a text never closed");
    assert!(mistake("{ \"a\": [1, 2 }").is_some());
    assert!(mistake("").is_some());
}

#[test]
fn the_line_of_a_key() {
    let src = "{\n  // \"bar\": no\n  \"x\": { \"bar\": 1 },\n  \"say\": \"bar\",\n  \"bar\": {\n    \"b:x\": [{ \"left\": 1 }],\n    \"left\": 5\n  }\n}";
    assert_eq!(line_of(src, "bar"), Some(5));
    assert_eq!(line_within(src, &["bar", "left"]), Some(7));
    assert_eq!(line_within(src, &["bar", "b:x"]), Some(6));
    assert_eq!(line_within(src, &["say", "left"]), None);
    assert_eq!(line_of(src, "nope"), None);
    assert_eq!(line_of("{ \"a\": \"broken", "a"), Some(1));
}
