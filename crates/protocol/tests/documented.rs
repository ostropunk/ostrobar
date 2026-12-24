//! Checks docs/reference/protocol.md and sharing.md: the examples must be valid, and everything in the
//! protocol must be described.

#![allow(clippy::panic)] // the helpers here are test code too

use ostrobar_protocol::{
    check,
    look::{COLORS, SPACING_STEPS},
    message::{FromPill, ToPill},
    node::Kind,
    simple,
};

const PROTOCOL_PAGE: &str = include_str!("../../../docs/reference/protocol.md");
const SHARING_PAGE: &str = include_str!("../../../docs/reference/sharing.md");

#[test]
fn every_example_is_right() {
    let mut example_kind = None;
    let mut example_count = 0;
    for line in PROTOCOL_PAGE.lines().chain(SHARING_PAGE.lines()) {
        if let Some(fence) = line.strip_prefix("```") {
            example_kind = fence.strip_prefix("json ");
            continue;
        }
        match example_kind {
            Some("pill") => match serde_json::from_str(line).unwrap_or_else(|e| panic!("{e}: {line}")) {
                FromPill::Unknown => panic!("no such message: {line}"),
                FromPill::Show { view, .. } => {
                    assert_eq!(check::check_view(&view), check::Report::default(), "{line}");
                }
                FromPill::Update { nodes, .. } => {
                    assert!(
                        nodes.iter().all(|node| node.id.is_some() && node.kind != Kind::Unknown),
                        "{line}"
                    );
                }
                _ => {}
            },
            Some("bar") => {
                let message: ToPill = serde_json::from_str(line).unwrap_or_else(|e| panic!("{e}: {line}"));
                assert_ne!(message, ToPill::Unknown, "{line}");
            }
            Some("simple") => {
                let views = simple::read_views(line, "x").unwrap_or_else(|e| panic!("{e}: {line}"));
                assert!(check::check_view(&views.peek.expect("a card")).is_accepted());
            }
            Some(other) => panic!("an example of what? {other}"),
            None => continue,
        }
        example_count += 1;
    }
    assert!(example_count >= 14, "only {example_count} examples found");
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
        let (_, after_start) = source.split_once(&format!("pub enum {name} {{\n")).expect("the enum");
        let (variants_text, _) = after_start.split_once("\n}").expect("its end");
        // A variant is indented one step, and its fields are indented more.
        let variants = variants_text.lines().filter_map(|line| line.strip_prefix("    "));
        let variants = variants.filter(|line| line.starts_with(|c: char| c.is_ascii_uppercase()));
        let mut variant_count = 0;
        for variant in variants {
            let variant_name: String = variant.chars().take_while(char::is_ascii_alphanumeric).collect();
            if variant_name == "Unknown" {
                continue;
            }
            let tag = variant_name[..1].to_lowercase() + &variant_name[1..];
            assert!(PROTOCOL_PAGE.contains(&format!("`{tag}`")), "{name}: `{tag}` is not in protocol.md");
            variant_count += 1;
        }
        assert!(variant_count > 3, "{name}: only {variant_count} found");
    }
}

#[test]
fn the_looks_and_limits_in_the_page_are_the_codes() {
    for color in COLORS {
        assert!(PROTOCOL_PAGE.contains(&format!("`{color}`")), "{color}");
    }
    assert!(PROTOCOL_PAGE.contains(&SPACING_STEPS.map(|step| step.to_string()).join(", ")));
    for limit in [check::MAX_NODES, check::MAX_DEPTH, check::MAX_SHAPES] {
        assert!(PROTOCOL_PAGE.contains(&format!(" {limit} ")), "{limit}");
    }
}
