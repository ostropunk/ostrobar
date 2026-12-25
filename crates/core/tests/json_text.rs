//! Tests reading JSON with comments, and finding where its mistakes are.

use ostrobar_core::json_text::{JsonError, line_of_key, line_of_path, read_json};
use serde_json::json;

fn error_in(source: &str) -> Option<(usize, bool)> {
    read_json(source).err().map(|JsonError { line, is_comma_missing: comma }| (line, comma))
}

#[test]
fn comments_and_trailing_commas() {
    let source = "// a\n{ \"u\": \"http://x\", // å\n \"l\": [1, 2,], // b\n}";
    assert_eq!(read_json(source), Ok(json!({ "u": "http://x", "l": [1, 2] })));
    // Inside a string, these characters are ordinary text.
    assert_eq!(read_json(r#"{ "a": ", ] // \" ,}" }"#), Ok(json!({ "a": ", ] // \" ,}" })));
}

#[test]
fn a_mistake_is_on_its_line() {
    assert_eq!(
        error_in("{\n  \"a\": 1\n\n  \"b\": 2\n}"),
        Some((2, true)),
        "the line the comma is missing from"
    );
    assert_eq!(error_in("{\n  \"a\": 1 // é, not here\n  \"b\": 2\n}"), Some((2, true)));
    assert_eq!(error_in("{\n  \"a\" 1\n}"), Some((2, false)), "a colon missing isn't a comma missing");
    assert_eq!(error_in("{\n  \"a\": 1,\n  \"b\": nope\n}"), Some((3, false)));
    assert_eq!(error_in("{\n  \"a\": \"open,\n  \"b\": 1\n}"), Some((2, false)), "a text never closed");
    assert!(error_in("{ \"a\": [1, 2 }").is_some());
    assert!(error_in("").is_some());
}

#[test]
fn the_line_of_a_key() {
    let source = "{\n  // \"bar\": no\n  \"x\": { \"bar\": 1 },\n  \"say\": \"bar\",\n  \"bar\": {\n    \"b:x\": [{ \"left\": 1 }],\n    \"left\": 5\n  }\n}";
    assert_eq!(line_of_key(source, "bar"), Some(5));
    assert_eq!(line_of_path(source, &["bar", "left"]), Some(7));
    assert_eq!(line_of_path(source, &["bar", "b:x"]), Some(6));
    assert_eq!(line_of_path(source, &["say", "left"]), None);
    assert_eq!(line_of_key(source, "nope"), None);
    assert_eq!(line_of_key("{ \"a\": \"broken", "a"), Some(1));
}
