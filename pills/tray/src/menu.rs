//! An app's menu, as it says it (`com.canonical.dbusmenu`).

use gio::glib::{Variant, VariantDict};

/// No menu is deeper.
const DEEPEST: usize = 8;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Entry {
    pub id: i32,
    pub label: String,
    pub enabled: bool,
    pub separator: bool,
    /// One to turn on and off, and whether it's on.
    pub on: Option<bool>,
    /// An icon's name, or a picture's path.
    pub icon: String,
    /// It opens another menu; this is what's in it.
    pub opens: bool,
    pub entries: Vec<Entry>,
}

impl Entry {
    /// What `GetLayout` answers: (its number, the menu). `picture`: where an entry's own picture (a PNG) is kept.
    pub fn read(answer: &Variant, picture: &dyn Fn(&[u8]) -> Option<String>) -> Option<Self> {
        read(&answer.try_child_value(1)?, picture, 0)
    }

    /// The menu that's reached by these entries, one in the other, and as much of the way as there still is.
    pub fn follow(&self, path: &[i32]) -> Vec<&Self> {
        let mut all = vec![self];
        for id in path {
            let next = all.last().and_then(|at| at.entries.iter().find(|e| e.id == *id && e.opens));
            let Some(next) = next else { break };
            all.push(next);
        }
        all
    }
}

/// None: it isn't one, or isn't to be seen.
fn read(said: &Variant, picture: &dyn Fn(&[u8]) -> Option<String>, depth: usize) -> Option<Entry> {
    let its = VariantDict::new(Some(&said.try_child_value(1).filter(|its| its.type_().as_str() == "a{sv}")?));
    let word = |key: &str| its.lookup::<String>(key).ok().flatten().unwrap_or_default();
    let truth = |key: &str| its.lookup::<bool>(key).ok().flatten().unwrap_or(true);
    if !truth("visible") || depth > DEEPEST {
        return None;
    }
    let child = |one: Variant| read(&one.as_variant()?, picture, depth + 1);
    let entries: Vec<_> = said.try_child_value(2)?.iter().filter_map(child).collect();
    let data = its.lookup_value("icon-data", None);
    let drawn = data.as_ref().and_then(|data| data.fixed_array::<u8>().ok()).filter(|data| !data.is_empty());
    let named = word("icon-name");
    let on = (!word("toggle-type").is_empty())
        .then(|| its.lookup::<i32>("toggle-state").ok().flatten() == Some(1));
    Some(Entry {
        id: said.try_child_value(0)?.get()?,
        label: label(&word("label")),
        enabled: truth("enabled"),
        separator: word("type") == "separator",
        on,
        icon: if named.is_empty() { drawn.and_then(picture).unwrap_or_default() } else { named },
        opens: word("children-display") == "submenu" || !entries.is_empty(),
        entries,
    })
}

/// Without its mnemonic's underscore: "_Quit" → "Quit", "a__b" → "a_b".
fn label(said: &str) -> String {
    said.split("__").map(|part| part.replace('_', "")).collect::<Vec<_>>().join("_")
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn a_menu() {
        let said = Variant::parse(
            None,
            "(uint32 1, (0, {'children-display': <'submenu'>}, [
                <(1, {'label': <'_Open a__b'>, 'icon-name': <'open'>}, @av [])>,
                <(2, {'type': <'separator'>}, @av [])>,
                <(3, {'label': <'Gone'>, 'visible': <false>}, @av [])>,
                <(4, {'label': <'Mute'>, 'enabled': <false>, 'toggle-type': <'checkmark'>, 'toggle-state': <1>}, @av [])>,
                <(5, {'label': <'More'>, 'icon-data': <[byte 1, 2]>}, [<(6, {'label': <'In it'>}, @av [])>])>
            ]))",
        );
        let menu = Entry::read(&said.unwrap(), &|data| Some(format!("/{}", data.len()))).unwrap();
        let all: Vec<_> = menu.entries.iter().map(|e| (e.id, e.label.as_str(), e.icon.as_str())).collect();
        assert_eq!(all, [(1, "Open a_b", "open"), (2, "", ""), (4, "Mute", ""), (5, "More", "/2")]);
        assert!(menu.entries[1].separator && menu.entries[0].on.is_none() && !menu.entries[0].opens);
        assert!(menu.entries[2].on == Some(true) && !menu.entries[2].enabled);
        let at = |path: &[i32]| menu.follow(path).iter().map(|e| e.id).collect::<Vec<_>>();
        assert_eq!((at(&[5]), at(&[4, 6]), at(&[])), (vec![0, 5], vec![0], vec![0]));
    }
}
