//! yazi gets the theme as a flavor. While yazi follows the theme, its theme.toml names that flavor. New
//! windows use it.

use crate::{
    desk::{Desk, Done, read, remove, table, write},
    order::Order,
};

const OURS: &str = "[flavor]\ndark = \"ostrobar\"\nlight = \"ostrobar\"\n";
/// The file where the user's own `[flavor]` section is saved until it is restored.
const KEPT: &str = "yazi-flavor.toml";

pub fn files(desk: &Desk, order: Option<&Order>) -> Done {
    let (config, kept) = (desk.config.join("yazi"), desk.out.join(KEPT));
    let (theme, link) = (config.join("theme.toml"), config.join("flavors/ostrobar.yazi"));
    if !config.is_dir() {
        return Ok(false);
    }
    let (flavor, rest) = table(&read(&theme)?, "flavor");
    let with = |flavor: &str| {
        let (flavor, rest) = (flavor.trim_end(), rest.trim_start_matches('\n'));
        let between = if flavor.is_empty() {
            ""
        } else if rest.is_empty() {
            "\n"
        } else {
            "\n\n"
        };
        format!("{flavor}{between}{rest}")
    };
    let Some(order) = order else {
        let was_on = desk.unlink(&link, "yazi")?;
        if was_on && flavor.trim() == OURS.trim() {
            write(&theme, &with(&read(&kept)?))?;
        }
        remove(&kept)?;
        return Ok(was_on | desk.unmake(&["yazi/flavor.toml", "yazi/tmtheme.xml"])?);
    };
    let mut changed = desk.make("yazi/flavor.toml", "yazi.toml", order)?;
    changed |= desk.make("yazi/tmtheme.xml", "yazi.tmTheme", order)?;
    changed |= desk.link(&link, "yazi")?;
    if flavor.trim() != OURS.trim() {
        write(&kept, &flavor)?;
        changed |= write(&theme, &with(OURS))?;
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::{desk::tests::Home, order::tests::order};
    use std::fs;

    #[test]
    fn the_users_own_flavor_comes_back() {
        let home = Home::new("yazi");
        let theme = home.0.config.join("yazi/theme.toml");
        fs::create_dir_all(theme.parent().unwrap()).unwrap();
        let order = order("nord/dark", false, "#ff8000");
        for own in
            ["[flavor]\ndark = \"mine\"\n\n[mgr]\na = 1\n", "[mgr]\na = 1\n", "[flavor]\ndark = \"mine\"\n"]
        {
            fs::write(&theme, own).unwrap();
            assert_eq!(files(&home.0, Some(&order)), Ok(true));
            assert_eq!(files(&home.0, Some(&order)), Ok(false));
            assert!(read(&theme).unwrap().starts_with(OURS));
            assert_eq!(files(&home.0, None), Ok(true));
            assert_eq!(read(&theme).unwrap(), own);
        }
    }
}
