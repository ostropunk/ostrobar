//! Reads an entry's settings. The bar has already added the usual values and checked the types. If something
//! is missing anyway, it is read as empty.

use serde_json::Value as Json;
use std::{collections::BTreeMap, ops::RangeInclusive, sync::LazyLock};

/// An entry's settings in config.json, including the usual values.
pub type Settings = ostrobar_core::Object;

/// Reads a whole number, and keeps it within the range that makes sense for the setting.
pub fn number_setting(settings: &Settings, key: &str, range: RangeInclusive<i64>) -> i64 {
    let number = settings.get(key).and_then(Json::as_f64).unwrap_or_default();
    (number as i64).clamp(*range.start(), *range.end())
}

/// Reads a text.
pub fn text_setting<'a>(settings: &'a Settings, key: &str) -> &'a str {
    settings.get(key).and_then(Json::as_str).unwrap_or_default()
}

/// Reads a list of texts.
pub fn list_setting<'a>(settings: &'a Settings, key: &str) -> impl Iterator<Item = &'a str> {
    settings.get(key).and_then(Json::as_array).into_iter().flatten().filter_map(Json::as_str)
}

/// Whether something is turned on. Only `false` turns it off.
pub fn is_not_turned_off(settings: &Settings, key: &str) -> bool {
    settings.get(key) != Some(&Json::Bool(false))
}

/// Returns the first entry's settings. Use it for something that the pill only has one of, no matter how many
/// entries it has.
pub fn first_settings(instances: &BTreeMap<String, Settings>) -> &Settings {
    static NO_SETTINGS: LazyLock<Settings> = LazyLock::new(Settings::new);
    instances.values().next().unwrap_or(&NO_SETTINGS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn what_is_missing_or_of_another_kind_is_nothing() {
        let settings = json!({ "most": 500.7, "name": " a ", "off": false, "on": true, "odd": "no", "all": ["a", 1, "b"] });
        let settings = settings.as_object().cloned().unwrap_or_default();
        assert_eq!(
            (number_setting(&settings, "most", 1..=90), number_setting(&settings, "name", 1..=90)),
            (90, 1)
        );
        assert_eq!((text_setting(&settings, "name"), text_setting(&settings, "most")), (" a ", ""));
        assert_eq!(
            ["off", "on", "odd", "gone"].map(|key| is_not_turned_off(&settings, key)),
            [false, true, true, true]
        );
        assert_eq!(list_setting(&settings, "all").collect::<Vec<_>>(), ["a", "b"]);
        assert_eq!(list_setting(&settings, "name").count(), 0);
    }

    #[test]
    fn the_first_entry_or_nothing() {
        let settings_with = |n: i64| json!({ "n": n }).as_object().cloned().unwrap_or_default();
        let instances = BTreeMap::from([
            ("clock 2".to_owned(), settings_with(2)),
            ("clock".to_owned(), settings_with(1)),
        ]);
        assert_eq!(number_setting(first_settings(&instances), "n", 0..=9), 1);
        assert!(first_settings(&BTreeMap::new()).is_empty());
    }
}
