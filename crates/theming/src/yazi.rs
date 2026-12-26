//! yazi gets the theme as a flavor. While yazi follows the theme, its theme.toml names that flavor. New
//! windows use it.

use crate::{
    desk::{ChangeResult, Desk, read_or_empty, remove_file, split_section, write_if_changed},
    theme_request::ThemeRequest,
};

const OUR_FLAVOR: &str = "[flavor]\ndark = \"ostrobar\"\nlight = \"ostrobar\"\n";
/// The file where the user's own `[flavor]` section is saved until it is restored.
const SAVED_FLAVOR_FILE: &str = "yazi-flavor.toml";

pub fn update_files(desk: &Desk, theme_request: Option<&ThemeRequest>) -> ChangeResult {
    let (config_folder, saved_flavor_file) = (desk.config.join("yazi"), desk.output.join(SAVED_FLAVOR_FILE));
    let (theme_file, link) = (config_folder.join("theme.toml"), config_folder.join("flavors/ostrobar.yazi"));
    if !config_folder.is_dir() {
        return Ok(false);
    }
    let (flavor, rest) = split_section(&read_or_empty(&theme_file)?, "flavor");
    let with_flavor = |flavor: &str| {
        let (flavor, rest) = (flavor.trim_end(), rest.trim_start_matches('\n'));
        let separator = if flavor.is_empty() {
            ""
        } else if rest.is_empty() {
            "\n"
        } else {
            "\n\n"
        };
        format!("{flavor}{separator}{rest}")
    };
    let Some(theme_request) = theme_request else {
        let mut has_changed = desk.unlink(&link, "yazi")?;
        // The user may have removed the link, or the flavor couldn't be put back the last time.
        if (has_changed || saved_flavor_file.exists()) && flavor.trim() == OUR_FLAVOR.trim() {
            has_changed |= write_if_changed(&theme_file, &with_flavor(&read_or_empty(&saved_flavor_file)?))?;
        }
        remove_file(&saved_flavor_file)?;
        return Ok(has_changed | desk.remove_files(&["yazi/flavor.toml", "yazi/tmtheme.xml"])?);
    };
    let mut has_changed = desk.make_file("yazi/flavor.toml", "yazi.toml", theme_request)?;
    has_changed |= desk.make_file("yazi/tmtheme.xml", "yazi.tmTheme", theme_request)?;
    has_changed |= desk.link(&link, "yazi")?;
    if flavor.trim() != OUR_FLAVOR.trim() {
        write_if_changed(&saved_flavor_file, &flavor)?;
        has_changed |= write_if_changed(&theme_file, &with_flavor(OUR_FLAVOR))?;
    }
    Ok(has_changed)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::{desk::tests::TestHome, theme_request::tests::sample_theme_request};
    use std::fs;

    #[test]
    fn the_users_own_flavor_comes_back() {
        let home = TestHome::new("yazi");
        let theme_file = home.desk.config.join("yazi/theme.toml");
        fs::create_dir_all(theme_file.parent().unwrap()).unwrap();
        let theme_request = sample_theme_request("nord/dark", false, "#ff8000");
        for own_text in
            ["[flavor]\ndark = \"mine\"\n\n[mgr]\na = 1\n", "[mgr]\na = 1\n", "[flavor]\ndark = \"mine\"\n"]
        {
            fs::write(&theme_file, own_text).unwrap();
            assert_eq!(update_files(&home.desk, Some(&theme_request)), Ok(true));
            assert_eq!(update_files(&home.desk, Some(&theme_request)), Ok(false));
            assert!(read_or_empty(&theme_file).unwrap().starts_with(OUR_FLAVOR));
            assert_eq!(update_files(&home.desk, None), Ok(true));
            assert_eq!(read_or_empty(&theme_file).unwrap(), own_text);
        }
    }

    #[test]
    fn the_users_own_flavor_comes_back_if_the_link_is_gone_or_a_file_could_not_be_written() {
        use std::os::unix::fs::PermissionsExt;
        let home = TestHome::new("yazi-link");
        let config_folder = home.desk.config.join("yazi");
        let theme_file = config_folder.join("theme.toml");
        let own_text = "[flavor]\ndark = \"mine\"\n";
        write_if_changed(&theme_file, own_text).unwrap();
        let theme_request = sample_theme_request("nord/dark", false, "#ff8000");
        update_files(&home.desk, Some(&theme_request)).unwrap();
        fs::remove_file(config_folder.join("flavors/ostrobar.yazi")).unwrap();
        assert_eq!(update_files(&home.desk, None), Ok(true));
        assert_eq!(read_or_empty(&theme_file).unwrap(), own_text);

        update_files(&home.desk, Some(&theme_request)).unwrap();
        let set_mode = |mode| fs::set_permissions(&config_folder, fs::Permissions::from_mode(mode)).unwrap();
        set_mode(0o500);
        assert!(update_files(&home.desk, None).is_err());
        set_mode(0o700);
        assert_eq!(update_files(&home.desk, None), Ok(true));
        assert_eq!(read_or_empty(&theme_file).unwrap(), own_text);
        assert_eq!(update_files(&home.desk, None), Ok(false));
    }
}
