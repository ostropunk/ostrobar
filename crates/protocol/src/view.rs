//! A pill's three parts: its tab on the bar, its peek (hovered) and its full view (pinned).

use crate::{look::CardWidth, node::Node};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Part {
    Tab,
    Peek,
    Full,
}

/// One part as the pill wants it shown. A tab uses only `root` and `name`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub root: Node,
    /// What it's called by a screen reader, and in a card's heading.
    pub name: String,
    #[serde(default)]
    pub width: CardWidth,
    /// Only the pill's default: the user's choice of card or panel wins.
    #[serde(default)]
    pub style: Style,
    /// What gets the keyboard when it opens, by id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Style {
    /// Grown out of the whole box, the tabs along its top.
    #[default]
    Card,
    /// Under the bar, joined to the pill by a bridge.
    Panel,
    /// Grown out of the pill alone, which turns into it, when the pill is at the end of its box the card grows away from;
    /// else as `card`.
    Grown,
}

impl View {
    /// Puts each node in the place of the one with its id. All or nothing: an id that isn't in the view
    /// leaves it as it was, and is the error.
    pub fn update(&mut self, nodes: Vec<Node>) -> Result<(), String> {
        let mut next = self.root.clone();
        for node in nodes {
            let id = node.id.clone().ok_or("an update without an id")?;
            let place = find(&mut next, &id).ok_or_else(|| format!("no \"{id}\" in the view"))?;
            *place = node;
        }
        self.root = next;
        Ok(())
    }
}

fn find<'a>(node: &'a mut Node, id: &str) -> Option<&'a mut Node> {
    if node.id.as_deref() == Some(id) {
        return Some(node);
    }
    node.children_mut().iter_mut().find_map(|child| find(child, id))
}
