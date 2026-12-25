//! Describes in words what changes in the config, one change per line. A change that has no description is
//! shown by the name of its setting, so that nothing is left out.

use crate::{apps, run::Run};
use ostrobar_core::{
    Object,
    catalogue::AvailablePill,
    config::{self, Config},
    layout::{self, Bar},
    pills::{self, Instances},
    problem::TextValue,
    rows::PillNames,
};
use serde_json::Value as Json;
use std::collections::{BTreeMap, BTreeSet};

/// The settings that are on or off, each with the keys of the texts for on and for off.
const SWITCHES: [(&str, &str, &str); 4] = [
    ("hoverPeek", "cards_on_hover", "cards_on_click"),
    ("keyboardVim", "arrows_hjkl", "arrows_only"),
    ("keyboardPeek", "cards_by_keyboard", "cards_wait"),
    ("reduceMotion", "less_motion", "more_motion"),
];
/// The settings that say where the pills are.
const PILL_SETTINGS: [&str; 4] = ["bar", "monitors", "modes", "services"];

/// Describes the changes from the current config, `current_text`, to `new_text`. The result is empty if they can't be
/// described, for example because the current config has a mistake in it.
pub fn describe_changes(run: &Run, current_text: &str, new_text: &str) -> Vec<String> {
    if !current_text.trim().is_empty() && config::read_object(current_text).is_err() {
        return Vec::new();
    }
    let new_config = &run.parse_config(new_text);
    let mut summary = Summary {
        run,
        old_config: run.config(),
        new_config,
        kinds: run.available_kinds(),
        lines: Vec::new(),
    };
    summary.describe_all();
    summary.lines
}

struct Summary<'a> {
    run: &'a Run,
    old_config: &'a Config,
    new_config: &'a Config,
    kinds: Vec<AvailablePill>,
    lines: Vec<String>,
}

impl Summary<'_> {
    fn describe_all(&mut self) {
        let (old_config, new_config) = (self.old_config, self.new_config);
        let mut keys_left = differing_keys(old_config.all_settings(), new_config.all_settings());
        keys_left.remove("language");
        // The user's own configs are compared here, because the language is written even if it is the
        // default, when the system has another.
        if old_config.user_settings().get("language") != new_config.user_settings().get("language") {
            let name = self.run.language_name(new_config.text_setting("language"));
            self.lines.push(format!("{}: {name}", self.run.t("the_language", &[])));
        }
        if keys_left.remove("theme") {
            self.lines.push(format!(
                "{}: {}",
                self.run.t("the_theme", &[]),
                new_config.text_setting("theme")
            ));
        }
        for (key, on_text, off_text) in SWITCHES {
            if keys_left.remove(key) {
                self.add_line(if new_config.is_on(key) { on_text } else { off_text }, &[]);
            }
        }
        let pill_keys: Vec<_> = PILL_SETTINGS.into_iter().filter(|key| keys_left.contains(key)).collect();
        if !pill_keys.is_empty() && self.describe_pills() {
            pill_keys.iter().for_each(|key| _ = keys_left.remove(key));
        }
        if keys_left.remove("extras") {
            self.describe_extras();
        }
        if keys_left.remove("themeApps") {
            self.describe_apps();
        }
        if keys_left.remove("look") {
            self.describe_look();
        }
        keys_left.into_iter().for_each(|key| self.add_other_setting(key));
    }

    fn add_line(&mut self, key: &str, values: &[(&str, TextValue)]) {
        self.lines.push(self.run.t(key, values));
    }

    fn add_other_setting(&mut self, name: &str) {
        self.add_line("other_setting", &[("name", name.into())]);
    }

    /// Describes the pills that were added or removed, on a bar or in the background, those with changed
    /// settings, and whether pills have moved. Returns false if there is nothing to say.
    fn describe_pills(&mut self) -> bool {
        let count_before = self.lines.len();
        let (old_bars, new_bars) =
            (every_bar(self.old_config.all_settings()), every_bar(self.new_config.all_settings()));
        let pills_on_bars = |bars: &[(String, Bar)]| {
            pill_places(bars).into_iter().map(|place| place.pill).collect::<PillNames>()
        };
        let (pills_before, pills_after) = (pills_on_bars(&old_bars), pills_on_bars(&new_bars));
        self.describe_added_and_removed(
            &pills_before,
            &pills_after,
            "new_on_the_bar",
            "no_longer_on_the_bar",
        );
        let service_names =
            |config: &Config| config.services().into_iter().map(|pill| pill.name).collect::<PillNames>();
        self.describe_added_and_removed(
            &service_names(self.old_config),
            &service_names(self.new_config),
            "run_in_the_background",
            "no_longer_in_the_background",
        );

        let (old_settings, new_settings) =
            (settings_by_pill(self.old_config), settings_by_pill(self.new_config));
        let is_changed = |name: &&String| match (old_settings.get(*name), new_settings.get(*name)) {
            (Some(old_instances), Some(new_instances)) => {
                old_instances.len() != new_instances.len()
                    || !old_instances
                        .values()
                        .all(|instance| pills::instance_name(new_instances, instance).is_some())
            }
            _ => false,
        };
        let changed_pills: PillNames = old_settings.keys().filter(is_changed).cloned().collect();
        if !changed_pills.is_empty() {
            self.add_line("settings_for", &[("names", self.pill_titles(&changed_pills))]);
        }

        let remaining_places = |bars| {
            let mut remaining = pill_places(bars);
            remaining.retain(|place| pills_before.contains(&place.pill) && pills_after.contains(&place.pill));
            remaining
        };
        if remaining_places(&old_bars) != remaining_places(&new_bars) {
            self.add_line("places_on_the_bar", &[]);
        }
        self.lines.len() > count_before
    }

    fn describe_extras(&mut self) {
        for id in differing_members(self.old_config, self.new_config, "extras") {
            let extra = self.kinds.iter().flat_map(|kind| &kind.extras).find(|(extra_id, _)| *extra_id == id);
            match extra.map(|(_, description)| description.clone()) {
                Some(description) => {
                    let is_on = self.new_config.get("extras", &id) == Some(&Json::Bool(true));
                    self.add_line(
                        if is_on { "turned_on" } else { "turned_off" },
                        &[("what", description.into())],
                    );
                }
                None => self.add_other_setting(&format!("extras.{id}")),
            }
        }
    }

    fn describe_apps(&mut self) {
        let titles = apps::app_titles(self.run);
        let (mut added_titles, mut removed_titles) = (Vec::new(), Vec::new());
        for app in differing_members(self.old_config, self.new_config, "themeApps") {
            let title = titles.iter().find(|(name, _)| *name == app);
            match (
                title,
                apps::is_app_themed(self.old_config, &app),
                apps::is_app_themed(self.new_config, &app),
            ) {
                (Some((_, title)), false, true) => added_titles.push(title.as_str()),
                (Some((_, title)), true, false) => removed_titles.push(title.as_str()),
                // The app is only written out in the config now, or no longer is, and follows the theme or
                // not as before.
                (_, was_themed, is_themed) if was_themed == is_themed => {}
                _ => self.add_other_setting(&format!("themeApps.{app}")),
            }
        }
        for (key, changed_titles) in
            [("follow_the_theme", added_titles), ("no_longer_follow_the_theme", removed_titles)]
        {
            if !changed_titles.is_empty() {
                self.add_line(key, &[("names", changed_titles.join(", ").into())]);
            }
        }
    }

    /// Describes the bar's size in words, and the other settings of its look by name.
    fn describe_look(&mut self) {
        for key in differing_members(self.old_config, self.new_config, "look") {
            match self.new_config.get("look", &key).filter(|_| key == "scale") {
                Some(scale) => self.add_line("size_of_the_bar", &[("n", scale.to_string().into())]),
                None => self.add_other_setting(&format!("look.{key}")),
            }
        }
    }

    /// Describes what was added and what was removed.
    fn describe_added_and_removed(
        &mut self,
        old_names: &PillNames,
        new_names: &PillNames,
        added_text: &str,
        removed_text: &str,
    ) {
        for (key, names) in [(added_text, new_names - old_names), (removed_text, old_names - new_names)] {
            if !names.is_empty() {
                self.add_line(key, &[("names", self.pill_titles(&names))]);
            }
        }
    }

    /// Returns the titles of the pills. A pill that isn't found is given by its name.
    fn pill_titles(&self, names: &PillNames) -> TextValue {
        let title = |name: &String| {
            let kind = self.kinds.iter().find(|kind| kind.name == *name);
            kind.map_or(name, |kind| &kind.title).clone()
        };
        names.iter().map(title).collect::<Vec<_>>().join(", ").into()
    }
}

/// Returns the keys whose values differ between the two objects.
fn differing_keys<'a>(old: &'a Object, new: &'a Object) -> BTreeSet<&'a str> {
    old.keys().chain(new.keys()).filter(|key| old.get(*key) != new.get(*key)).map(String::as_str).collect()
}

/// Returns the keys that differ inside one of the config's objects, such as "look".
fn differing_members(old_config: &Config, new_config: &Config, key: &str) -> Vec<String> {
    let object_at = |config: &Config| {
        config.all_settings().get(key).and_then(Json::as_object).cloned().unwrap_or_default()
    };
    differing_keys(&object_at(old_config), &object_at(new_config)).into_iter().map(str::to_owned).collect()
}

/// Returns every bar in the config, including those of particular screens and of the modes. The text with
/// each says where it is in the config, such as "monitors/DP-1", and is empty for the usual bar.
fn every_bar(data: &Object) -> Vec<(String, Bar)> {
    let named_entries = |key: &str| data.get(key).and_then(Json::as_object).into_iter().flatten();
    let usual_bars = layout::bars_on_screen(data, "", None).into_iter().map(|bar| (String::new(), bar));
    let screens = named_entries("monitors").flat_map(|(screen, _)| {
        layout::bars_on_screen(data, screen, None)
            .into_iter()
            .map(move |bar| (format!("monitors/{screen}"), bar))
    });
    let modes =
        named_entries("modes").filter_map(|(mode, mode_settings)| Some((mode, mode_settings.get("bar")?)));
    let modes = modes.flat_map(|(mode, rows)| {
        layout::bars_on_screen(data, "", Some(rows))
            .into_iter()
            .map(move |bar| (format!("modes/{mode}"), bar))
    });
    usual_bars.chain(screens).chain(modes).collect()
}

/// Where a pill is: the bar and the row in `row_path`, and the name of its box.
#[derive(PartialEq)]
struct Place {
    row_path: String,
    box_name: String,
    pill: String,
}

fn pill_places(bars: &[(String, Bar)]) -> Vec<Place> {
    let mut all_places = Vec::new();
    for (bar_path, bar) in bars {
        for (row, boxes) in [("start", &bar.start), ("center", &bar.center), ("end", &bar.end)] {
            for pill_box in boxes {
                all_places.extend(pill_box.pills.iter().map(|pill| Place {
                    row_path: format!("{bar_path}/{}/{row}", bar.edge.name()),
                    box_name: pill_box.name.clone(),
                    pill: pill.name.clone(),
                }));
            }
        }
    }
    all_places
}

/// Returns every pill in the config, wherever it is, with the settings of each instance. Those on the usual
/// bar come first.
pub fn settings_by_pill(config: &Config) -> BTreeMap<String, Instances> {
    let bars: Vec<_> = every_bar(config.all_settings()).into_iter().map(|(_, bar)| bar).collect();
    let mut instances = pills::instances_on_bars(&bars);
    pills::add_service_pills(&mut instances, &config.services());
    instances
}
