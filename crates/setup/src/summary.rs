//! Describes in words what changes in the config, one change per line. A change that has no description is
//! shown by the name of its setting, so that nothing is left out.

use crate::{apps, run::Run};
use ostrobar_core::{
    Object,
    catalogue::Kind,
    config::{self, Config},
    layout::{self, Bar},
    pills::{self, Instances},
    problem::Say,
    rows::Names,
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
const PILLS: [&str; 4] = ["bar", "monitors", "modes", "services"];

/// Describes the changes from the current config, `text`, to `new`. The result is empty if they can't be
/// described, for example because the current config has a mistake in it.
pub fn of(run: &Run, text: &str, new: &str) -> Vec<String> {
    if !text.trim().is_empty() && config::object(text).is_err() {
        return Vec::new();
    }
    let new = &run.config_of(new);
    let mut its = Summary { run, old: run.config(), new, kinds: run.kinds(), out: Vec::new() };
    its.all();
    its.out
}

struct Summary<'a> {
    run: &'a Run,
    old: &'a Config,
    new: &'a Config,
    kinds: Vec<Kind>,
    out: Vec<String>,
}

impl Summary<'_> {
    fn all(&mut self) {
        let (old, new) = (self.old, self.new);
        let mut left = differing(old.data(), new.data());
        left.remove("language");
        // The user's own configs are compared here, because the language is written even if it is the
        // default, when the system has another.
        if old.own().get("language") != new.own().get("language") {
            let name = self.run.name_of(new.text("language"));
            self.out.push(format!("{}: {name}", self.run.t("the_language", &[])));
        }
        if left.remove("theme") {
            self.out.push(format!("{}: {}", self.run.t("the_theme", &[]), new.text("theme")));
        }
        for (key, on, off) in SWITCHES {
            if left.remove(key) {
                self.say(if new.is_on(key) { on } else { off }, &[]);
            }
        }
        let of_pills: Vec<_> = PILLS.into_iter().filter(|key| left.contains(key)).collect();
        if !of_pills.is_empty() && self.pills() {
            of_pills.iter().for_each(|key| _ = left.remove(key));
        }
        if left.remove("extras") {
            self.extras();
        }
        if left.remove("themeApps") {
            self.apps();
        }
        if left.remove("look") {
            self.look();
        }
        left.into_iter().for_each(|key| self.other(key));
    }

    fn say(&mut self, key: &str, values: &[(&str, Say)]) {
        self.out.push(self.run.t(key, values));
    }

    fn other(&mut self, name: &str) {
        self.say("other_setting", &[("name", name.into())]);
    }

    /// Describes the pills that were added or removed, on a bar or in the background, those with changed
    /// settings, and whether pills have moved. Returns false if there is nothing to say.
    fn pills(&mut self) -> bool {
        let said = self.out.len();
        let (was, is) = (every_bar(self.old.data()), every_bar(self.new.data()));
        let there =
            |bars: &[(String, Bar)]| places(bars).into_iter().map(|place| place.pill).collect::<Names>();
        let (before, after) = (there(&was), there(&is));
        self.both_ways(&before, &after, "new_on_the_bar", "no_longer_on_the_bar");
        let kept = |config: &Config| config.services().into_iter().map(|pill| pill.name).collect::<Names>();
        self.both_ways(
            &kept(self.old),
            &kept(self.new),
            "run_in_the_background",
            "no_longer_in_the_background",
        );

        let (old, new) = (settings(self.old), settings(self.new));
        let is_other = |name: &&String| match (old.get(*name), new.get(*name)) {
            (Some(old), Some(new)) => {
                old.len() != new.len() || !old.values().all(|its| pills::instance(new, its).is_some())
            }
            _ => false,
        };
        let set: Names = old.keys().filter(is_other).cloned().collect();
        if !set.is_empty() {
            self.say("settings_for", &[("names", self.titles(&set))]);
        }

        let stay = |bars| {
            let mut all = places(bars);
            all.retain(|place| before.contains(&place.pill) && after.contains(&place.pill));
            all
        };
        if stay(&was) != stay(&is) {
            self.say("places_on_the_bar", &[]);
        }
        self.out.len() > said
    }

    fn extras(&mut self) {
        for id in members(self.old, self.new, "extras") {
            let of = self.kinds.iter().flat_map(|kind| &kind.extras).find(|(its, _)| *its == id);
            match of.map(|(_, says)| says.clone()) {
                Some(says) => {
                    let is_on = self.new.get("extras", &id) == Some(&Json::Bool(true));
                    self.say(if is_on { "turned_on" } else { "turned_off" }, &[("what", says.into())]);
                }
                None => self.other(&format!("extras.{id}")),
            }
        }
    }

    fn apps(&mut self) {
        let titles = apps::titles(self.run);
        let (mut came, mut went) = (Vec::new(), Vec::new());
        for app in members(self.old, self.new, "themeApps") {
            let title = titles.iter().find(|(name, _)| *name == app);
            match (title, apps::follows(self.old, &app), apps::follows(self.new, &app)) {
                (Some((_, title)), false, true) => came.push(title.as_str()),
                (Some((_, title)), true, false) => went.push(title.as_str()),
                // The app is only written out in the config now, or no longer is, and follows the theme or
                // not as before.
                (_, old, new) if old == new => {}
                _ => self.other(&format!("themeApps.{app}")),
            }
        }
        for (key, names) in [("follow_the_theme", came), ("no_longer_follow_the_theme", went)] {
            if !names.is_empty() {
                self.say(key, &[("names", names.join(", ").into())]);
            }
        }
    }

    /// Describes the bar's size in words, and the other settings of its look by name.
    fn look(&mut self) {
        for key in members(self.old, self.new, "look") {
            match self.new.get("look", &key).filter(|_| key == "scale") {
                Some(scale) => self.say("size_of_the_bar", &[("n", scale.to_string().into())]),
                None => self.other(&format!("look.{key}")),
            }
        }
    }

    /// Describes what was added and what was removed.
    fn both_ways(&mut self, old: &Names, new: &Names, came: &str, went: &str) {
        for (key, names) in [(came, new - old), (went, old - new)] {
            if !names.is_empty() {
                self.say(key, &[("names", self.titles(&names))]);
            }
        }
    }

    /// Returns the titles of the pills. A pill that isn't found is given by its name.
    fn titles(&self, names: &Names) -> Say {
        let title = |name: &String| {
            let kind = self.kinds.iter().find(|kind| kind.name == *name);
            kind.map_or(name, |kind| &kind.title).clone()
        };
        names.iter().map(title).collect::<Vec<_>>().join(", ").into()
    }
}

/// Returns the keys whose values differ between the two objects.
fn differing<'a>(old: &'a Object, new: &'a Object) -> BTreeSet<&'a str> {
    old.keys().chain(new.keys()).filter(|key| old.get(*key) != new.get(*key)).map(String::as_str).collect()
}

/// Returns the keys that differ inside one of the config's objects, such as "look".
fn members(old: &Config, new: &Config, key: &str) -> Vec<String> {
    let its = |config: &Config| config.data().get(key).and_then(Json::as_object).cloned().unwrap_or_default();
    differing(&its(old), &its(new)).into_iter().map(str::to_owned).collect()
}

/// Returns every bar in the config, including those of particular screens and of the modes. The text with
/// each says where it is in the config, such as "monitors/DP-1", and is empty for the usual bar.
fn every_bar(data: &Object) -> Vec<(String, Bar)> {
    let named = |key: &str| data.get(key).and_then(Json::as_object).into_iter().flatten();
    let itself = layout::bars(data, "", None).into_iter().map(|bar| (String::new(), bar));
    let screens = named("monitors").flat_map(|(screen, _)| {
        layout::bars(data, screen, None).into_iter().map(move |bar| (format!("monitors/{screen}"), bar))
    });
    let modes = named("modes").filter_map(|(mode, its)| Some((mode, its.get("bar")?)));
    let modes = modes.flat_map(|(mode, rows)| {
        layout::bars(data, "", Some(rows)).into_iter().map(move |bar| (format!("modes/{mode}"), bar))
    });
    itself.chain(screens).chain(modes).collect()
}

/// Where a pill is: the bar and the row in `at`, and the name of its box.
#[derive(PartialEq)]
struct Place {
    at: String,
    of_box: String,
    pill: String,
}

fn places(bars: &[(String, Bar)]) -> Vec<Place> {
    let mut all = Vec::new();
    for (at, bar) in bars {
        for (row, boxes) in [("start", &bar.start), ("center", &bar.center), ("end", &bar.end)] {
            for one in boxes {
                all.extend(one.pills.iter().map(|pill| Place {
                    at: format!("{at}/{}/{row}", bar.edge.name()),
                    of_box: one.name.clone(),
                    pill: pill.name.clone(),
                }));
            }
        }
    }
    all
}

/// Returns every pill in the config, wherever it is, with the settings of each instance. Those on the usual
/// bar come first.
pub fn settings(config: &Config) -> BTreeMap<String, Instances> {
    let bars: Vec<_> = every_bar(config.data()).into_iter().map(|(_, bar)| bar).collect();
    let mut all = pills::wanted(&bars);
    pills::add_services(&mut all, &config.services());
    all
}
