//! Reads an app's menu, which it sends through the D-Bus interface `com.canonical.dbusmenu`.

use gio::glib::{Variant, VariantDict};

/// How many levels of submenus are read.
const MAX_DEPTH: usize = 8;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct MenuEntry {
    pub id: i32,
    pub label: String,
    pub is_enabled: bool,
    pub is_separator: bool,
    /// Whether the entry is turned on. None if it isn't something that can be turned on and off.
    pub toggle_state: Option<bool>,
    /// The name of an icon, or the path of a picture.
    pub icon: String,
    /// The entry opens a submenu, and `entries` is what is in it.
    pub opens_submenu: bool,
    pub entries: Vec<MenuEntry>,
}

impl MenuEntry {
    /// Reads the answer to `GetLayout`, which is the version of the menu and the menu itself. `save_picture` saves
    /// an entry's own picture, which is a PNG, and returns its path.
    pub fn read(answer: &Variant, save_picture: &dyn Fn(&[u8]) -> Option<String>) -> Option<Self> {
        read_entry(&answer.try_child_value(1)?, save_picture, 0)
    }

    /// Follows a path of entry ids into the submenus. Returns every menu on the way, beginning with this one.
    /// If a submenu is gone, it stops there.
    pub fn open_menus(&self, path: &[i32]) -> Vec<&Self> {
        let mut menus = vec![self];
        for id in path {
            let submenu =
                menus.last().and_then(|menu| menu.entries.iter().find(|e| e.id == *id && e.opens_submenu));
            let Some(submenu) = submenu else { break };
            menus.push(submenu);
        }
        menus
    }
}

/// Reads one entry. Returns None if it can't be read or is hidden.
fn read_entry(
    layout: &Variant,
    save_picture: &dyn Fn(&[u8]) -> Option<String>,
    depth: usize,
) -> Option<MenuEntry> {
    let properties = VariantDict::new(Some(
        &layout.try_child_value(1).filter(|properties| properties.type_().as_str() == "a{sv}")?,
    ));
    let read_text = |key: &str| properties.lookup::<String>(key).ok().flatten().unwrap_or_default();
    let read_flag = |key: &str| properties.lookup::<bool>(key).ok().flatten().unwrap_or(true);
    if !read_flag("visible") || depth > MAX_DEPTH {
        return None;
    }
    let read_child = |child: Variant| read_entry(&child.as_variant()?, save_picture, depth + 1);
    let entries: Vec<_> = layout.try_child_value(2)?.iter().filter_map(read_child).collect();
    let icon_data = properties.lookup_value("icon-data", None);
    let picture_data =
        icon_data.as_ref().and_then(|data| data.fixed_array::<u8>().ok()).filter(|data| !data.is_empty());
    let icon_name = read_text("icon-name");
    let toggle_state = (!read_text("toggle-type").is_empty())
        .then(|| properties.lookup::<i32>("toggle-state").ok().flatten() == Some(1));
    Some(MenuEntry {
        id: layout.try_child_value(0)?.get()?,
        label: clean_label(&read_text("label")),
        is_enabled: read_flag("enabled"),
        is_separator: read_text("type") == "separator",
        toggle_state,
        icon: if icon_name.is_empty() {
            picture_data.and_then(save_picture).unwrap_or_default()
        } else {
            icon_name
        },
        opens_submenu: read_text("children-display") == "submenu" || !entries.is_empty(),
        entries,
    })
}

/// Removes the underscore that marks the shortcut letter: "_Quit" becomes "Quit". A double underscore is a
/// real one, so "a__b" becomes "a_b".
fn clean_label(label: &str) -> String {
    label.split("__").map(|part| part.replace('_', "")).collect::<Vec<_>>().join("_")
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn a_menu_is_read() {
        let answer = Variant::parse(
            None,
            "(uint32 1, (0, {'children-display': <'submenu'>}, [
                <(1, {'label': <'_Open a__b'>, 'icon-name': <'open'>}, @av [])>,
                <(2, {'type': <'separator'>}, @av [])>,
                <(3, {'label': <'Gone'>, 'visible': <false>}, @av [])>,
                <(4, {'label': <'Mute'>, 'enabled': <false>, 'toggle-type': <'checkmark'>, 'toggle-state': <1>}, @av [])>,
                <(5, {'label': <'More'>, 'icon-data': <[byte 1, 2]>}, [<(6, {'label': <'In it'>}, @av [])>])>
            ]))",
        );
        let menu = MenuEntry::read(&answer.unwrap(), &|data| Some(format!("/{}", data.len()))).unwrap();
        let entries: Vec<_> =
            menu.entries.iter().map(|e| (e.id, e.label.as_str(), e.icon.as_str())).collect();
        assert_eq!(entries, [(1, "Open a_b", "open"), (2, "", ""), (4, "Mute", ""), (5, "More", "/2")]);
        assert!(
            menu.entries[1].is_separator
                && menu.entries[0].toggle_state.is_none()
                && !menu.entries[0].opens_submenu
        );
        assert!(menu.entries[2].toggle_state == Some(true) && !menu.entries[2].is_enabled);
        let open_ids = |path: &[i32]| menu.open_menus(path).iter().map(|e| e.id).collect::<Vec<_>>();
        assert_eq!((open_ids(&[5]), open_ids(&[4, 6]), open_ids(&[])), (vec![0, 5], vec![0], vec![0]));
    }
}
