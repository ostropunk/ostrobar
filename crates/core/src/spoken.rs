//! What a screen reader says for a tab: its name, and what it shows.

use crate::side::is_glyph;
use ostrobar_protocol::{
    node::{Kind, Node},
    view::View,
};

/// "Weather: 14°". What it shows is left out when the name says it already.
pub fn tab(view: &View) -> String {
    let mut words = Vec::new();
    collect(&view.root, &mut words);
    let (name, shows) = (clean(&view.name), words.join(" "));
    if shows.is_empty() || name.to_lowercase().contains(&shows.to_lowercase()) {
        name
    } else if name.is_empty() {
        shows
    } else {
        format!("{name}: {shows}")
    }
}

/// A node's words: its `spoken` for all that's in it, else its texts.
fn collect(node: &Node, into: &mut Vec<String>) {
    let own = match (&node.spoken, &node.kind) {
        (Some(spoken), _) => spoken.clone(),
        (None, Kind::Text { text, .. } | Kind::Heading { text }) => text.clone(),
        (None, Kind::Rich { runs, .. }) => runs.iter().map(|run| run.text.as_str()).collect(),
        (None, Kind::Badge { count }) => count.to_string(),
        (None, Kind::Meter { text: Some(text), .. }) => text.clone(),
        _ => return node.children().iter().for_each(|child| collect(child, into)),
    };
    let own = clean(&own);
    if !own.is_empty() {
        into.push(own);
    }
}

/// Without icons, and the marks nobody hears.
fn clean(text: &str) -> String {
    let heard = |c: &char| {
        !is_private(*c) && !matches!(u32::from(*c), 0x200E | 0x200F | 0x2066..=0x2069 | 0x2300..=0x23FF)
    };
    text.chars().filter(heard).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The icon font's own characters (a symbol like → or ★ has a name to say).
fn is_private(c: char) -> bool {
    is_glyph(c) && matches!(u32::from(c), 0xE000..=0xF8FF | 0xF_0000..)
}
