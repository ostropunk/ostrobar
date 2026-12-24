//! The page for the keyboard shortcuts. The user changes the bar's keys by pressing new ones. The
//! compositor's other keys are listed below them.

use crate::pages::parts;
use crate::parts::{button, column, copy_button, faint, heading, line, named};
use ostrobar_pill::{Texts, parts::small_text};
use ostrobar_protocol::node::{Kind, Node};
use serde::Deserialize;
use serde_json::{Value as Json, json};

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Keys {
    parts: Vec<Part>,
    others: Vec<Other>,
    needs: Option<Needs>,
}

#[derive(Debug, Deserialize)]
struct Part {
    part: String,
    title: String,
    actions: Vec<Action>,
}

#[derive(Debug, Deserialize)]
struct Action {
    action: String,
    label: String,
    keys: Vec<String>,
    wrong: Vec<String>,
}

/// One of the compositor's own keys.
#[derive(Debug, Deserialize)]
struct Other {
    keys: String,
    does: String,
    /// The title of the action if the key runs one of the bar's commands, otherwise empty.
    label: String,
    note: String,
    digits: Option<(u8, u8)>,
}

/// The line that is missing in the compositor's config, without which the bar's keys don't work.
#[derive(Debug, Deserialize)]
struct Needs {
    file: String,
    line: String,
}

/// The names in keys.json of the parts that don't belong to a pill.
const BAR: &str = "bar";
const DESKTOP: &str = "hyprland";
/// What `copied` in [`crate::Settings`] is after the line for the compositor's config has been copied.
pub const LINE: &str = "keys";

impl Keys {
    pub fn line(&self) -> Option<&str> {
        self.needs.as_ref().map(|needs| needs.line.as_str())
    }

    fn find(&self, name: &str) -> Option<(&Part, &Action)> {
        let (part, action) = name.split_once('/')?;
        let part = self.parts.iter().find(|one| one.part == part)?;
        Some((part, part.actions.iter().find(|one| one.action == action)?))
    }

    /// Returns the change that adds a key to an action, or None if the action already has the key. `name` is
    /// the part and the action, such as "bar/bar.left".
    pub fn with(&self, name: &str, key: &str) -> Option<Json> {
        let (part, action) = self.find(name).filter(|(_, action)| !action.keys.iter().any(|k| k == key))?;
        let keys: Vec<_> = action.keys.iter().map(String::as_str).chain([key]).collect();
        Some(json!({ "part": part.part, "action": action.action, "keys": keys }))
    }

    /// Returns the change that removes a key from an action, or None if the key has to stay. `name` is the
    /// part, the action and the key, such as "bar/bar.left/Left".
    pub fn without(&self, name: &str) -> Option<Json> {
        let mut parts = name.splitn(3, '/');
        let (part, action, key) = (parts.next()?, parts.next()?, parts.next()?);
        let (part, action) = self.find(&format!("{part}/{action}"))?;
        if stays(&part.part, action) {
            return None;
        }
        let keys: Vec<_> = action.keys.iter().filter(|k| *k != key).collect();
        Some(json!({ "part": part.part, "action": action.action, "keys": keys }))
    }

    /// Builds the page. `copied` is whether the line has just been copied. `new` is the action that was last
    /// given a key, and a screen reader says what is wrong with it.
    pub fn page(&self, words: &Texts, copied: bool, new: Option<&str>) -> Node {
        let t = |key: &str| words.t(key, &[]);
        let mut groups = vec![vec![faint(t("keys_intro"))]];
        for part in &self.parts {
            let mut all = Vec::new();
            all.push(heading(match part.part.as_str() {
                DESKTOP => t("anywhere_on_the_desktop"),
                BAR => t("in_the_bar_while_the_keyboard"),
                _ => words.t("a_card_s_keys", &[("pill", part.title.as_str().into())]),
            }));
            if let Some(needs) = self.needs.as_ref().filter(|_| part.part == DESKTOP) {
                let copy = copy_button(words, None, copied, "copyLine");
                all.push(faint(words.t("add_to_file", &[("file", needs.file.as_str().into())])));
                all.push(line(1.0, vec![small_text(needs.line.clone(), "textSoft").grow(), copy]));
            }
            all.extend(part.actions.iter().map(|action| row(&part.part, action, words, new)));
            groups.push(all);
        }
        if !self.others.is_empty() {
            let mut all = vec![heading(t("hyprland_s_other_keys"))];
            all.extend(self.others.iter().map(|one| other(one, words)));
            groups.push(all);
        }
        parts(groups)
    }
}

/// Whether the action's only key has to stay. Without the keys for the bar itself, the bar can't be used with
/// the keyboard.
fn stays(part: &str, action: &Action) -> bool {
    part == BAR && action.keys.len() == 1
}

fn row(part: &str, action: &Action, words: &Texts, new: Option<&str>) -> Node {
    let name = format!("{part}/{}", action.action);
    let mut its = vec![named(action.label.clone()).grow()];
    if action.keys.is_empty() {
        its.push(small_text(words.t("no_key", &[]), "textFaint"));
    }
    its.extend(action.keys.iter().map(|key| {
        let said = if stays(part, action) { "the_only_key" } else { "remove_the_key" };
        let said = words.t(said, &[("key", key.as_str().into()), ("action", action.label.as_str().into())]);
        let take = format!("unkey:{name}/{key}");
        button(key.clone(), "", &take).spoken(said).id(take)
    }));
    let add = format!("key:{name}");
    let listens = Kind::Button {
        label: "+".into(),
        icon: String::new(),
        action: add.clone(),
        accent: false,
        listens: words.t("press_a_key", &[]),
    };
    let said = words.t("add_a_key_to", &[("action", action.label.as_str().into())]);
    its.push(Node::from(listens).spoken(said).id(add));
    let mut all = vec![line(1.0, its).id(format!("keys {name}"))];
    all.extend(action.wrong.iter().map(|wrong| {
        let mut why = small_text(format!("⚠ {wrong}"), "warning").spoken(wrong.as_str());
        why.announce = new == Some(name.as_str());
        why
    }));
    column(0.5, all).id(format!("action {name}"))
}

fn other(one: &Other, words: &Texts) -> Node {
    let does = match (one.does.as_str(), one.digits) {
        _ if !one.label.is_empty() => one.label.clone(),
        (does @ ("focus" | "move"), Some((first, last))) => {
            let key = if does == "focus" { "to_workspace" } else { "move_the_window_to_workspace" };
            words.t(key, &[("range", format!("{first}–{last}").into())])
        }
        (does, Some((first, last))) => format!("{does} {first}–{last}"),
        (does, None) => does.into(),
    };
    let said = if one.note.is_empty() { does } else { format!("{does}  ·  {}", one.note) };
    let keys = small_text(one.keys.clone(), "accent");
    line(2.0, vec![small_text(said.clone(), "textSoft").grow(), keys])
        .spoken(format!("{}: {said}", one.keys))
        .id(format!("other {}", one.keys))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn a_key_more_or_less() {
        let action = |action: &str, keys: &[&str]| json!({ "action": action, "label": "x", "keys": keys, "wrong": [] });
        let keys: Keys = serde_json::from_value(json!({ "parts": [
            { "part": "bar", "title": "", "actions": [action("bar.left", &["Left"]), action("bar.use", &["Return", "Space"])] },
            { "part": "mail", "title": "Mail", "actions": [action("mail.search", &["/"])] },
        ] }))
        .unwrap();
        let of = |change: Option<Json>| change.map(|change| change["keys"].clone());
        assert_eq!(of(keys.with("bar/bar.left", "a")), Some(json!(["Left", "a"])));
        assert_eq!(of(keys.with("bar/bar.left", "Left")), None, "it has it");
        assert_eq!(of(keys.without("bar/bar.left/Left")), None, "the only one");
        assert_eq!(of(keys.without("bar/bar.use/Space")), Some(json!(["Return"])));
        assert_eq!(of(keys.without("mail/mail.search//")), Some(json!([])));
    }
}
