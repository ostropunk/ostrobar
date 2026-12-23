//! Checks docs/reference/protocol.md and sharing.md: the examples must be valid, and everything in the
//! protocol must be described.

#![allow(clippy::panic)] // the helpers here are test code too

use ostrobar_protocol::{
    check,
    look::{COLORS, STEPS},
    message::{FromPill, ToPill},
    node::Kind,
    simple,
};

const PAGE: &str = include_str!("../../../docs/reference/protocol.md");
const SHARING: &str = include_str!("../../../docs/reference/sharing.md");

#[test]
fn every_example_is_right() {
    let mut kind = None;
    let mut read = 0;
    for line in PAGE.lines().chain(SHARING.lines()) {
        if let Some(fence) = line.strip_prefix("```") {
            kind = fence.strip_prefix("json ");
            continue;
        }
        match kind {
            Some("pill") => match serde_json::from_str(line).unwrap_or_else(|e| panic!("{e}: {line}")) {
                FromPill::Unknown => panic!("no such message: {line}"),
                FromPill::Show { view, .. } => {
                    assert_eq!(check::view(&view), check::Report::default(), "{line}");
                }
                FromPill::Update { nodes, .. } => {
                    assert!(nodes.iter().all(|n| n.id.is_some() && n.kind != Kind::Unknown), "{line}");
                }
                _ => {}
            },
            Some("bar") => {
                let message: ToPill = serde_json::from_str(line).unwrap_or_else(|e| panic!("{e}: {line}"));
                assert_ne!(message, ToPill::Unknown, "{line}");
            }
            Some("simple") => {
                let shown = simple::read(line, "x").unwrap_or_else(|e| panic!("{e}: {line}"));
                assert!(check::view(&shown.peek.expect("a card")).ok());
            }
            Some(other) => panic!("an example of what? {other}"),
            None => continue,
        }
        read += 1;
    }
    assert!(read >= 14, "only {read} examples found");
}

/// Reads the names from the source code, so that the test fails if a new one isn't on the page.
#[test]
fn every_message_element_and_shape_is_in_the_page() {
    let sources = [
        ("ToPill", include_str!("../src/message.rs")),
        ("FromPill", include_str!("../src/message.rs")),
        ("Kind", include_str!("../src/node.rs")),
        ("Shape", include_str!("../src/drawing.rs")),
    ];
    for (name, source) in sources {
        let (_, body) = source.split_once(&format!("pub enum {name} {{\n")).expect("the enum");
        let (body, _) = body.split_once("\n}").expect("its end");
        // A variant is indented one step, and its fields are indented more.
        let variants = body.lines().filter_map(|l| l.strip_prefix("    "));
        let variants = variants.filter(|l| l.starts_with(|c: char| c.is_ascii_uppercase()));
        let mut found = 0;
        for variant in variants {
            let word: String = variant.chars().take_while(char::is_ascii_alphanumeric).collect();
            if word == "Unknown" {
                continue;
            }
            let tag = word[..1].to_lowercase() + &word[1..];
            assert!(PAGE.contains(&format!("`{tag}`")), "{name}: `{tag}` is not in protocol.md");
            found += 1;
        }
        assert!(found > 3, "{name}: only {found} found");
    }
}

#[test]
fn the_looks_and_limits_in_the_page_are_the_codes() {
    for color in COLORS {
        assert!(PAGE.contains(&format!("`{color}`")), "{color}");
    }
    assert!(PAGE.contains(&STEPS.map(|s| s.to_string()).join(", ")));
    for limit in [check::NODES, check::DEPTH, check::SHAPES] {
        assert!(PAGE.contains(&format!(" {limit} ")), "{limit}");
    }
}
