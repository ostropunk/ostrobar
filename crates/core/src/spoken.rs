//! What a screen reader says for a tab: the tab's name, and what it shows.

use crate::side::is_glyph;
use ostrobar_protocol::{
    node::{Kind, Node},
    view::View,
};

/// Returns the text for a tab, such as "Weather: 14°". What the tab shows is left out if the name already
/// says it.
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

/// Returns the texts that are said when they change in an open card: those of the nodes with `announce`.
pub fn news(root: &Node) -> Vec<String> {
    let mut all = Vec::new();
    if root.announce {
        collect(root, &mut all);
        return vec![all.join(" ")].into_iter().filter(|said| !said.is_empty()).collect();
    }
    root.children().iter().for_each(|child| all.extend(news(child)));
    all
}

/// Collects the words of a node. If the node has a `spoken` text, that text replaces everything in the node.
/// Otherwise the texts in it are used.
fn collect(node: &Node, into: &mut Vec<String>) {
    let own = match (&node.spoken, &node.kind) {
        (Some(spoken), _) => spoken.clone(),
        (None, Kind::Text { text, .. } | Kind::Heading { text }) => text.clone(),
        (None, Kind::Rich { runs, .. }) => runs.iter().map(|run| run.text.as_str()).collect(),
        (None, Kind::Badge { count }) => count.to_string(),
        (None, Kind::Meter { text: Some(text), .. }) => text.clone(),
        (None, Kind::Row { label, value, .. }) if value.is_empty() => label.clone(),
        (None, Kind::Row { label, value, .. }) => format!("{label}, {value}"),
        _ => return node.children().iter().for_each(|child| collect(child, into)),
    };
    let own = clean(&own);
    if !own.is_empty() {
        into.push(own);
    }
}

/// Removes icons and other characters that shouldn't be read out.
fn clean(text: &str) -> String {
    let heard = |c: &char| {
        !is_private(*c) && !matches!(u32::from(*c), 0x200E | 0x200F | 0x2066..=0x2069 | 0x2300..=0x23FF)
    };
    text.chars().filter(heard).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether a character is one of the icon font's own. Symbols such as → and ★ aren't, because a screen reader
/// has names for them.
fn is_private(c: char) -> bool {
    is_glyph(c) && matches!(u32::from(c), 0xE000..=0xF8FF | 0xF_0000..)
}
