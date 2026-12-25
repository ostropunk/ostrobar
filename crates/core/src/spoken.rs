//! What a screen reader says for a tab: the tab's name, and what it shows.

use crate::side::is_icon;
use ostrobar_protocol::{
    node::{Kind, Node},
    view::View,
};

/// Returns the text for a tab, such as "Weather: 14°". What the tab shows is left out if the name already
/// says it.
pub fn tab_description(view: &View) -> String {
    let mut words = Vec::new();
    collect_words(&view.root, &mut words);
    let (name, shown_text) = (without_icons(&view.title), words.join(" "));
    if shown_text.is_empty() || name.to_lowercase().contains(&shown_text.to_lowercase()) {
        name
    } else if name.is_empty() {
        shown_text
    } else {
        format!("{name}: {shown_text}")
    }
}

/// Returns the texts that are said when they change in an open card: those of the nodes with `announce`.
pub fn announced_texts(root: &Node) -> Vec<String> {
    let mut announced = Vec::new();
    if root.announce {
        collect_words(root, &mut announced);
        return vec![announced.join(" ")].into_iter().filter(|text| !text.is_empty()).collect();
    }
    root.children().iter().for_each(|child| announced.extend(announced_texts(child)));
    announced
}

/// Collects the words of a node. If the node has a `spoken` text, that text replaces everything in the node.
/// Otherwise the texts in it are used.
fn collect_words(node: &Node, words: &mut Vec<String>) {
    let own_text = match (&node.spoken, &node.kind) {
        (Some(spoken), _) => spoken.clone(),
        (None, Kind::Text { text, .. } | Kind::Heading { text }) => text.clone(),
        (None, Kind::Rich { runs, .. }) => runs.iter().map(|run| run.text.as_str()).collect(),
        (None, Kind::Badge { count }) => count.to_string(),
        (None, Kind::Meter { text: Some(text), .. }) => text.clone(),
        (None, Kind::Row { label, value, .. }) if value.is_empty() => label.clone(),
        (None, Kind::Row { label, value, .. }) => format!("{label}, {value}"),
        _ => return node.children().iter().for_each(|child| collect_words(child, words)),
    };
    let own_text = without_icons(&own_text);
    if !own_text.is_empty() {
        words.push(own_text);
    }
}

/// Removes icons and other characters that shouldn't be read out.
fn without_icons(text: &str) -> String {
    let is_readable = |c: &char| {
        !is_private_icon(*c) && !matches!(u32::from(*c), 0x200E | 0x200F | 0x2066..=0x2069 | 0x2300..=0x23FF)
    };
    text.chars().filter(is_readable).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether a character is one of the icon font's own. Symbols such as → and ★ aren't, because a screen reader
/// has names for them.
fn is_private_icon(c: char) -> bool {
    is_icon(c) && matches!(u32::from(c), 0xE000..=0xF8FF | 0xF_0000..)
}
