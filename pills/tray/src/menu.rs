//! Reads an app's menu, which it sends through the D-Bus interface `com.canonical.dbusmenu`.

use gio::glib::{Variant, VariantDict};

/// How many levels of submenus are read.
const DEEPEST: usize = 8;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Entry {
    pub id: i32,
    pub label: String,
    pub enabled: bool,
    pub separator: bool,
    /// Whether the entry is turned on. None if it isn't something that can be turned on and off.
    pub on: Option<bool>,
    /// The name of an icon, or the path of a picture.
    pub icon: String,
    /// The entry opens a submenu, and `entries` is what is in it.
    pub opens: bool,
    pub entries: Vec<Entry>,
}

impl Entry {
    /// Reads the answer to `GetLayout`, which is the version of the menu and the menu itself. `picture` saves
    /// an entry's own picture, which is a PNG, and returns its path.
    pub fn read(answer: &Variant, picture: &dyn Fn(&[u8]) -> Option<String>) -> Option<Self> {
        read(&answer.try_child_value(1)?, picture, 0)
    }

    /// Follows a path of entry ids into the submenus. Returns every menu on the way, beginning with this one.
    /// If a submenu is gone, it stops there.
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

/// Reads one entry. Returns None if it can't be read or is hidden.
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

/// Removes the underscore that marks the shortcut letter: "_Quit" becomes "Quit". A double underscore is a
/// real one, so "a__b" becomes "a_b".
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
