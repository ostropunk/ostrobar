//! The three parts of a pill: the tab on the bar, the peek that opens under the pointer, and the full card
//! that stays open.

use crate::{look::CardWidth, node::Node};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Part {
    Tab,
    Peek,
    Full,
}

/// One part of a pill, as it is to be shown. A tab only uses `root` and `title`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub root: Node,
    /// The heading of the card, and what a screen reader calls it.
    pub title: String,
    #[serde(default)]
    pub width: CardWidth,
    /// The style that the pill suggests. If the user has chosen a card or a panel, that is used instead.
    #[serde(default)]
    pub style: Style,
    /// The id of the element that gets the keyboard when the view opens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Style {
    /// The card grows out of the whole box, with the tabs along its top.
    #[default]
    Card,
    /// The panel opens below the bar, joined to the pill by a bridge.
    Panel,
    /// The pill itself turns into the card. This only works for a pill at the end of its box, on the side
    /// that the card grows away from. Otherwise it is a `card`.
    Grown,
}

impl View {
    /// Replaces the elements that have the same ids as the new ones. If one of the ids isn't in the view,
    /// nothing is replaced, and the error says which id it was.
    pub fn replace_nodes(&mut self, nodes: Vec<Node>) -> Result<(), String> {
        let mut new_root = self.root.clone();
        for node in nodes {
            let id = node.id.clone().ok_or("an update without an id")?;
            let old_node = new_root.find_mut(&id).ok_or_else(|| format!("no \"{id}\" in the view"))?;
            *old_node = node;
        }
        self.root = new_root;
        Ok(())
    }
}
