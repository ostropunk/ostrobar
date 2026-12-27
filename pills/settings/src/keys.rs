//! The page for the keyboard shortcuts. The user changes the bar's keys by pressing new ones. The
//! compositor's other keys are listed below them.

use crate::elements::{button, column, copy_button, heading, help_text, label_text, line};
use crate::pages::page_sections;
use ostrobar_pill::{Texts, elements::small_wrapped_text};
use ostrobar_protocol::node::{Kind, Node};
use serde::Deserialize;
use serde_json::{Value as Json, json};

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Keys {
    parts: Vec<KeyGroup>,
    others: Vec<OtherKey>,
    needs: Option<MissingLine>,
}

#[derive(Debug, Deserialize)]
struct KeyGroup {
    part: String,
    title: String,
    actions: Vec<KeyAction>,
}

#[derive(Debug, Deserialize)]
struct KeyAction {
    action: String,
    label: String,
    keys: Vec<String>,
    problems: Vec<String>,
}

/// One of the compositor's own keys.
#[derive(Debug, Deserialize)]
struct OtherKey {
    keys: String,
    does: String,
    /// The title of the action if the key runs one of the bar's commands, otherwise empty.
    label: String,
    note: String,
    digits: Option<(u8, u8)>,
}

/// The line that is missing in the compositor's config, without which the bar's keys don't work.
#[derive(Debug, Deserialize)]
struct MissingLine {
    file: String,
    line: String,
}

/// The names in keys.json of the parts that don't belong to a pill.
const BAR_GROUP: &str = "bar";
const DESKTOP_GROUP: &str = "hyprland";
/// What `copied_line_id` in [`crate::SettingsPill`] is after the line for the compositor's config has been copied.
pub const COPIED_LINE_ID: &str = "keys";

impl Keys {
    pub fn missing_line(&self) -> Option<&str> {
        self.needs.as_ref().map(|needs| needs.line.as_str())
    }

    /// Builds what the user needs to add the missing line. It is empty if no line is missing.
    pub fn missing_line_nodes(&self, texts: &Texts, is_copied: bool) -> Vec<Node> {
        let Some(needs) = &self.needs else { return Vec::new() };
        let line_copy_button = copy_button(texts, None, is_copied, "copyLine");
        vec![
            help_text(texts.t("add_to_file", &[("file", needs.file.as_str().into())])),
            line(1.0, vec![small_wrapped_text(needs.line.clone(), "textSoft").grow(), line_copy_button]),
        ]
    }

    fn find_action(&self, name: &str) -> Option<(&KeyGroup, &KeyAction)> {
        let (group_name, action_name) = name.split_once('/')?;
        let group = self.parts.iter().find(|group| group.part == group_name)?;
        Some((group, group.actions.iter().find(|candidate| candidate.action == action_name)?))
    }

    /// Returns the change that adds a key to an action, or None if the action already has the key. `name` is
    /// the part and the action, such as "bar/bar.left".
    pub fn with_key(&self, name: &str, key: &str) -> Option<Json> {
        let (group, action) = self
            .find_action(name)
            .filter(|(_, action)| !action.keys.iter().any(|existing_key| existing_key == key))?;
        let keys: Vec<_> = action.keys.iter().map(String::as_str).chain([key]).collect();
        Some(json!({ "part": group.part, "action": action.action, "keys": keys }))
    }

    /// Returns the change that removes a key from an action, or None if the key has to stay. `name` is the
    /// part, the action and the key, such as "bar/bar.left/Left".
    pub fn without_key(&self, name: &str) -> Option<Json> {
        let mut name_parts = name.splitn(3, '/');
        let (group_name, action_name, key) = (name_parts.next()?, name_parts.next()?, name_parts.next()?);
        let (group, action) = self.find_action(&format!("{group_name}/{action_name}"))?;
        if is_required_key(&group.part, action) {
            return None;
        }
        let keys: Vec<_> = action.keys.iter().filter(|existing_key| *existing_key != key).collect();
        Some(json!({ "part": group.part, "action": action.action, "keys": keys }))
    }

    /// Builds the page. `is_copied` is whether the line has just been copied. `new_key_action` is the action that was last
    /// given a key, and a screen reader says what is wrong with it.
    pub fn page(&self, texts: &Texts, is_copied: bool, new_key_action: Option<&str>) -> Node {
        let t = |key: &str| texts.t(key, &[]);
        let mut groups = vec![vec![help_text(t("keys_intro"))]];
        for group in &self.parts {
            let mut nodes = Vec::new();
            nodes.push(heading(match group.part.as_str() {
                DESKTOP_GROUP => t("anywhere_on_the_desktop"),
                BAR_GROUP => t("in_the_bar_while_the_keyboard"),
                _ => texts.t("a_card_s_keys", &[("pill", group.title.as_str().into())]),
            }));
            if group.part == DESKTOP_GROUP {
                nodes.extend(self.missing_line_nodes(texts, is_copied));
            }
            nodes.extend(
                group.actions.iter().map(|action| action_node(&group.part, action, texts, new_key_action)),
            );
            groups.push(nodes);
        }
        if !self.others.is_empty() {
            let mut nodes = vec![heading(t("hyprland_s_other_keys"))];
            nodes.extend(self.others.iter().map(|other_key| other_key_node(other_key, texts)));
            groups.push(nodes);
        }
        page_sections(groups)
    }
}

/// Whether the action's only key has to stay. Without the keys for the bar itself, the bar can't be used with
/// the keyboard.
fn is_required_key(group_name: &str, action: &KeyAction) -> bool {
    group_name == BAR_GROUP && action.keys.len() == 1
}

fn action_node(group_name: &str, action: &KeyAction, texts: &Texts, new_key_action: Option<&str>) -> Node {
    let name = format!("{group_name}/{}", action.action);
    let mut children = vec![label_text(action.label.clone()).grow()];
    if action.keys.is_empty() {
        children.push(small_wrapped_text(texts.t("no_key", &[]), "textFaint"));
    }
    children.extend(action.keys.iter().map(|key| {
        let spoken_key = if is_required_key(group_name, action) { "the_only_key" } else { "remove_the_key" };
        let spoken =
            texts.t(spoken_key, &[("key", key.as_str().into()), ("action", action.label.as_str().into())]);
        let remove_action = format!("unkey:{name}/{key}");
        button(key.clone(), "", &remove_action).spoken(spoken).id(remove_action)
    }));
    let add_action = format!("key:{name}");
    let add_button = Kind::Button {
        label: "+".into(),
        icon: String::new(),
        action: add_action.clone(),
        accent: false,
        key_prompt: texts.t("press_a_key", &[]),
    };
    let spoken = texts.t("add_a_key_to", &[("action", action.label.as_str().into())]);
    children.push(Node::from(add_button).spoken(spoken).id(add_action));
    let mut nodes = vec![line(1.0, children).id(format!("keys {name}"))];
    nodes.extend(action.problems.iter().map(|problem| {
        let mut problem_node = small_wrapped_text(format!("⚠ {problem}"), "warning").spoken(problem.as_str());
        problem_node.announce = new_key_action == Some(name.as_str());
        problem_node
    }));
    column(0.5, nodes).id(format!("action {name}"))
}

fn other_key_node(other_key: &OtherKey, texts: &Texts) -> Node {
    let effect = match (other_key.does.as_str(), other_key.digits) {
        _ if !other_key.label.is_empty() => other_key.label.clone(),
        (effect @ ("focus" | "move"), Some((first, last))) => {
            let text_key = if effect == "focus" { "to_workspace" } else { "move_the_window_to_workspace" };
            texts.t(text_key, &[("range", format!("{first}–{last}").into())])
        }
        (effect, Some((first, last))) => format!("{effect} {first}–{last}"),
        (effect, None) => effect.into(),
    };
    let description =
        if other_key.note.is_empty() { effect } else { format!("{effect}  ·  {}", other_key.note) };
    let keys = small_wrapped_text(other_key.keys.clone(), "accent");
    line(2.0, vec![small_wrapped_text(description.clone(), "textSoft").grow(), keys])
        .spoken(format!("{}: {description}", other_key.keys))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use ostrobar_pill::{elements::view, load_texts};
    use ostrobar_protocol::{check, look::CardWidth, message::Surroundings};

    #[test]
    fn the_compositor_can_have_two_shortcuts_with_the_same_key() {
        let texts = load_texts(&Surroundings { language: "en".into(), ..Surroundings::default() });
        let other_key =
            |does: &str| json!({ "keys": "Super+D", "does": does, "label": "", "note": "", "digits": null });
        let keys: Keys =
            serde_json::from_value(json!({ "others": [other_key("start"), other_key("stop")] })).unwrap();
        let view = view(keys.page(&texts, false, None), "Keys".into(), CardWidth::M);
        assert_eq!(check::check_view(&view), check::Report::default());
    }

    #[test]
    fn keys_are_added_and_removed() {
        let action = |action: &str, keys: &[&str]| json!({ "action": action, "label": "x", "keys": keys, "problems": [] });
        let keys: Keys = serde_json::from_value(json!({ "parts": [
            { "part": "bar", "title": "", "actions": [action("bar.left", &["Left"]), action("bar.use", &["Return", "Space"])] },
            { "part": "mail", "title": "Mail", "actions": [action("mail.search", &["/"])] },
        ] }))
        .unwrap();
        let keys_of = |change: Option<Json>| change.map(|change| change["keys"].clone());
        assert_eq!(keys_of(keys.with_key("bar/bar.left", "a")), Some(json!(["Left", "a"])));
        assert_eq!(keys_of(keys.with_key("bar/bar.left", "Left")), None, "it has it");
        assert_eq!(keys_of(keys.without_key("bar/bar.left/Left")), None, "the only one");
        assert_eq!(keys_of(keys.without_key("bar/bar.use/Space")), Some(json!(["Return"])));
        assert_eq!(keys_of(keys.without_key("mail/mail.search//")), Some(json!([])));
    }
}
