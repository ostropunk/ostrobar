//! Which pills are in the rows of the bar. It also makes rows with other pills: without some of them, or with
//! new ones added where the default bar has them.

use crate::{Object, layout::settings_of_pill};
use serde::Serialize;
use serde_json::Value as Json;
use std::collections::BTreeSet;

pub type PillNames = BTreeSet<String>;

pub(crate) const ROWS: [&str; 3] = ["left", "center", "right"];
pub(crate) const SIDE_ROWS: [&str; 3] = ["top", "middle", "bottom"];
/// The bars that are named after the edge they are at. Each has rows of its own.
const EDGE_KEYS: [&str; 3] = ["top", "bottom", "side"];

/// Returns those of the known pills that are somewhere in the rows.
pub fn known_names_in(rows: &Json, known_names: &PillNames) -> PillNames {
    let mut found_names = PillNames::new();
    collect_known_names(rows, known_names, &mut found_names);
    found_names
}

fn collect_known_names(rows: &Json, known_names: &PillNames, found_names: &mut PillNames) {
    match rows {
        Json::String(name) if known_names.contains(name) => _ = found_names.insert(name.clone()),
        Json::Array(entries) => {
            entries.iter().for_each(|entry| collect_known_names(entry, known_names, found_names))
        }
        Json::Object(entries) => {
            for (key, value) in entries {
                // A key with a list is a box or a row, even if it has the name of a pill. The settings of a
                // pill aren't searched.
                if !value.is_array() && known_names.contains(key) {
                    found_names.insert(key.clone());
                } else {
                    collect_known_names(value, known_names, found_names);
                }
            }
        }
        _ => {}
    }
}

/// Whether a screen has rows of its own, and not only another edge for the usual bar.
pub(crate) fn has_rows(screen_entry: &Object) -> bool {
    ROWS.iter().chain(&EDGE_KEYS).any(|key| screen_entry.contains_key(*key))
}

/// Whether a pill is on a bar. `bar` is the keys that lead to the bar in the config.
pub fn is_pill_on_bar(config: &Object, bar_keys: &[&str], name: &str) -> bool {
    let mut keys = bar_keys.iter();
    let first_value = keys.next().and_then(|key| config.get(*key));
    let rows = keys.try_fold(first_value, |value, key| Some(value?.get(*key))).flatten();
    rows.is_some_and(|rows| !known_names_in(rows, &PillNames::from([name.to_owned()])).is_empty())
}

/// A bar that a pill can be put on.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct ConfigBar {
    /// The keys that lead to the bar in the config, such as "bar" or "monitors/DP-1/side/left".
    pub path: String,
    /// The screen or the mode that the bar belongs to, if it isn't the usual bar.
    pub screen: Option<String>,
    pub mode: Option<String>,
    /// The edge that the rows are given for, or empty if the rows are given without an edge.
    pub edge: &'static str,
    pub rows: [&'static str; 3],
}

/// Returns every bar in the config: the usual bar with its edges and side bars, and the bars that screens and
/// modes have of their own.
pub fn all_bars(config: &Object) -> Vec<ConfigBar> {
    let no_rows = Json::Null;
    let mut bars = bars_in_rows(
        &ConfigBar { path: "bar".into(), ..ConfigBar::default() },
        config.get("bar").unwrap_or(&no_rows),
    );
    let entries_under = |key: &str| config.get(key).and_then(Json::as_object).into_iter().flatten();
    for (screen, screen_entry) in entries_under("monitors") {
        if screen_entry.as_object().is_some_and(has_rows) {
            let screen_bar = ConfigBar {
                path: format!("monitors/{screen}"),
                screen: Some(screen.clone()),
                ..ConfigBar::default()
            };
            bars.extend(bars_in_rows(&screen_bar, screen_entry));
        }
    }
    for (mode, mode_entry) in entries_under("modes") {
        let mode_rows = mode_entry.get("bar").unwrap_or(&no_rows);
        if *mode_rows != Json::Bool(false) {
            let mode_bar = ConfigBar {
                path: format!("modes/{mode}/bar"),
                mode: Some(mode.clone()),
                ..ConfigBar::default()
            };
            bars.extend(bars_in_rows(&mode_bar, mode_rows));
        }
    }
    bars
}

/// Whether an entry is this pill's, with exactly these settings.
fn is_entry(key: &str, value: &Json, name: &str, own_settings: &Object) -> bool {
    key == name && value.as_object().is_some_and(|settings| settings_of_pill(settings) == *own_settings)
}

/// Returns the rows without one of a pill's entries. A box where the pill was alone is removed too, but a row
/// stays even if it is empty.
pub(crate) fn without_entry(rows: &Json, name: &str, own_settings: &Object) -> Json {
    match rows {
        Json::Object(members) => members
            .iter()
            .map(|(key, value)| (key.clone(), without_entry(value, name, own_settings)))
            .collect(),
        Json::Array(entries) => {
            entries.iter().filter_map(|entry| entry_or_none(entry, name, own_settings)).collect()
        }
        _ => rows.clone(),
    }
}

fn entry_or_none(entry: &Json, name: &str, own_settings: &Object) -> Option<Json> {
    let Json::Object(members) = entry else {
        return (entry != name || !own_settings.is_empty()).then(|| entry.clone());
    };
    let mut remaining = Object::new();
    for (key, value) in members {
        let value = if value.is_array() { without_entry(value, name, own_settings) } else { value.clone() };
        let is_empty = value.as_array().is_some_and(Vec::is_empty);
        if !is_empty && !is_entry(key, &value, name, own_settings) {
            remaining.insert(key.clone(), value);
        }
    }
    let has_pills = remaining.values().any(|value| value.is_array() || value.is_object());
    (has_pills || remaining.len() == members.len()).then_some(Json::Object(remaining))
}

/// Returns the entry of every pill on the bars, with the settings that the user gave it. Entries are in the
/// order of the bars, and equal entries are only included once.
pub fn all_entries(config: &Object) -> Vec<(String, Object)> {
    let mut entries = Vec::new();
    for (_, row) in all_rows(config) {
        collect_entries(&row, &mut entries);
    }
    entries
}

/// Returns every row in the config, with the path to it, such as "bar/right".
fn all_rows(config: &Object) -> Vec<(String, Json)> {
    let config_value = Json::Object(config.clone());
    let row_paths = all_bars(config).into_iter().flat_map(|ConfigBar { path, rows, .. }| {
        rows.into_iter().map(move |row| format!("{path}/{row}")).collect::<Vec<_>>()
    });
    row_paths
        .filter_map(|path| {
            let row = path.split('/').try_fold(&config_value, |object, key| object.get(key))?.clone();
            Some((path, row))
        })
        .collect()
}

/// Returns the settings that are written next to the pills in a box, but that a box doesn't have. Each has
/// the path of its row and the box's name before it, such as "bar/right/clock.colour".
pub(crate) fn unknown_box_settings(config: &Object) -> Vec<String> {
    let mut unknown_settings = Vec::new();
    for (path, row) in all_rows(config) {
        for members in row.as_array().into_iter().flatten().filter_map(Json::as_object) {
            let Some((box_name, _)) = members.iter().find(|(_, value)| value.is_array()) else { continue };
            let names = members
                .keys()
                .filter(|name| *name != box_name && !["anchor", "cardsOpenTowards"].contains(&name.as_str()));
            unknown_settings.extend(names.map(|name| format!("{path}/{box_name}.{name}")));
        }
    }
    unknown_settings
}

fn collect_entries(list: &Json, entries: &mut Vec<(String, Object)>) {
    for entry in list.as_array().into_iter().flatten() {
        let pill_entry = match entry {
            Json::String(name) => Some((name.clone(), Object::new())),
            Json::Object(members) => {
                members.values().for_each(|inner| collect_entries(inner, entries));
                let name_and_settings =
                    members.iter().find_map(|(name, settings)| Some((name, settings.as_object()?)));
                name_and_settings.map(|(name, settings)| (name.clone(), settings_of_pill(settings)))
            }
            _ => None,
        };
        entries.extend(pill_entry.filter(|pill_entry| !entries.contains(pill_entry)));
    }
}

/// Returns the rows that a pill's entry is in, each as the keys that lead to it, such as "bar/right".
pub fn rows_with_entry(config: &Object, name: &str, own_settings: &Object) -> Vec<String> {
    let config_value = Json::Object(config.clone());
    let mut row_paths = Vec::new();
    for bar in all_bars(config) {
        for row in bar.rows {
            let row_path = format!("{}/{row}", bar.path);
            let row_value = row_path.split('/').try_fold(&config_value, |object, key| object.get(key));
            if row_value.is_some_and(|row_value| without_entry(row_value, name, own_settings) != *row_value) {
                row_paths.push(row_path);
            }
        }
    }
    row_paths
}

/// Returns the row for a pill when no row is chosen, as the keys that lead to it. It is the last row of the
/// bar, or of the first of its edges if the bar only has rows for edges.
pub fn default_row_path(config: &Object) -> String {
    let bar = default_bar(config.get("bar").unwrap_or(&Json::Null));
    format!("{}/{}", bar.path, bar.rows[2])
}

/// Returns the bar where new pills go. It is the one with rows given without an edge, or the first edge if
/// there are only edges.
fn default_bar(rows: &Json) -> ConfigBar {
    let usual_bar = ConfigBar { path: "bar".into(), rows: ROWS, ..ConfigBar::default() };
    bars_in_rows(&usual_bar, rows).into_iter().next().unwrap_or(usual_bar)
}

fn bars_in_rows(base_bar: &ConfigBar, rows: &Json) -> Vec<ConfigBar> {
    let has_key = |key: &&str| rows.get(*key).is_some();
    let has_own_rows = ROWS.iter().any(has_key) || !EDGE_KEYS.iter().any(has_key);
    let bar_without_edge = has_own_rows.then(|| ConfigBar { rows: ROWS, ..base_bar.clone() });
    let edges =
        [("top", "", ROWS), ("bottom", "", ROWS), ("left", "side", SIDE_ROWS), ("right", "side", SIDE_ROWS)];
    let edges = edges.into_iter().filter_map(|(edge, side, names)| {
        let (path, edge_rows) = match side {
            "" => (format!("{}/{edge}", base_bar.path), rows.get(edge)),
            side => {
                (format!("{}/{side}/{edge}", base_bar.path), rows.get(side).and_then(|sides| sides.get(edge)))
            }
        };
        edge_rows.is_some_and(Json::is_object).then(|| ConfigBar {
            path,
            edge,
            rows: names,
            ..base_bar.clone()
        })
    });
    bar_without_edge.into_iter().chain(edges).collect()
}

/// Returns an entry without the known pills that aren't in `wanted_names`, or None if nothing is left of it.
fn entry_with_only(entry: &Json, wanted_names: &PillNames, known_names: &PillNames) -> Option<Json> {
    match entry {
        Json::String(name) => {
            (wanted_names.contains(name) || !known_names.contains(name)).then(|| entry.clone())
        }
        Json::Object(members) => {
            let mut result = Object::new();
            let mut has_pills = false;
            for (key, value) in members {
                if let Some(box_entries) = value.as_array() {
                    let inner_entries: Vec<_> = box_entries
                        .iter()
                        .filter_map(|inner_entry| entry_with_only(inner_entry, wanted_names, known_names))
                        .collect();
                    if inner_entries.is_empty() {
                        continue;
                    }
                    has_pills = true;
                    result.insert(key.clone(), Json::Array(inner_entries));
                } else if value.is_object() || known_names.contains(key) {
                    if known_names.contains(key) && !wanted_names.contains(key) {
                        continue;
                    }
                    has_pills = true;
                    result.insert(key.clone(), value.clone());
                } else {
                    // A setting of the box itself, such as "cardsOpenTowards".
                    result.insert(key.clone(), value.clone());
                }
            }
            has_pills.then_some(Json::Object(result))
        }
        _ => Some(entry.clone()),
    }
}

/// Returns the rows without the known pills that aren't in `wanted_names`. The rows can be directly in `layout`, or
/// under their edges.
pub fn rows_with_only(layout: &Object, wanted_names: &PillNames, known_names: &PillNames) -> Object {
    let filter_row = |(key, value): (&String, &Json)| {
        let value = match value {
            Json::Array(row) => {
                row.iter().filter_map(|entry| entry_with_only(entry, wanted_names, known_names)).collect()
            }
            Json::Object(edge) => Json::Object(rows_with_only(edge, wanted_names, known_names)),
            _ => value.clone(),
        };
        (key.clone(), value)
    };
    layout.iter().map(filter_row).collect()
}

/// Returns the bar's rows with only the chosen pills. Pills that are already there stay where they are, and
/// the others go where `default` has them.
pub fn rows_with_pills(
    bar: &Object,
    default: &Object,
    chosen_names: &PillNames,
    known_names: &PillNames,
) -> Object {
    let mut bar = rows_with_only(bar, chosen_names, known_names);
    let present_names = known_names_in(&Json::Object(bar.clone()), known_names);
    let missing_names: PillNames = chosen_names.difference(&present_names).cloned().collect();
    if missing_names.is_empty() {
        return bar;
    }
    let (rows, row_names) = rows_for_new_pills(&mut bar);
    let row_name_for = |row: &str| {
        ROWS.iter()
            .position(|default_row| *default_row == row)
            .map_or(row, |index| row_names[index])
            .to_owned()
    };
    let mut still_missing = missing_names;
    for (row, entries) in default {
        let entries = entries.as_array().map(Vec::as_slice).unwrap_or_default();
        for (index, entry) in entries.iter().enumerate() {
            let Some(new_entry) = default_entry_with_only(entry, &still_missing, known_names) else {
                continue;
            };
            let new_names = known_names_in(&new_entry, known_names);
            still_missing.retain(|name| !new_names.contains(name));
            let target_row = row_named(rows, &row_name_for(row));
            if join_existing_box(target_row, &new_entry, entry, known_names) {
                continue;
            }
            // The pill goes before the first pill that comes after it on the default bar.
            let later_names: PillNames = entries[index + 1..]
                .iter()
                .flat_map(|later_entry| known_names_in(later_entry, known_names))
                .collect();
            insert_before(target_row, new_entry, &later_names, known_names);
        }
    }
    // A pill that isn't on the default bar goes at the end of the right row, but before the pills that are
    // last on the default bar as well.
    let last_entry = default.get("right").and_then(Json::as_array).and_then(|row| row.last());
    let last_names = last_entry.map(|entry| known_names_in(entry, known_names)).unwrap_or_default();
    for name in still_missing {
        let right_row = row_named(rows, &row_name_for("right"));
        let insert_index = right_row
            .iter()
            .rposition(|entry| known_names_in(entry, known_names).is_disjoint(&last_names))
            .map_or(0, |index| index + 1);
        right_row.insert(insert_index, Json::String(name));
    }
    bar
}

/// Returns an entry of the default bar with only the pills in `wanted_names`. Every name in the entry counts as a
/// pill, even if it isn't in `known_names`.
fn default_entry_with_only(entry: &Json, wanted_names: &PillNames, known_names: &PillNames) -> Option<Json> {
    let mut all_names = known_names.clone();
    collect_all_names(entry, &mut all_names);
    entry_with_only(entry, wanted_names, &all_names)
        .filter(|new_entry| !known_names_in(new_entry, known_names).is_empty())
}

fn collect_all_names(entry: &Json, found_names: &mut PillNames) {
    match entry {
        Json::String(name) => _ = found_names.insert(name.clone()),
        Json::Array(entries) => entries.iter().for_each(|entry| collect_all_names(entry, found_names)),
        Json::Object(members) => {
            for (key, value) in members {
                match value {
                    Json::Array(_) => collect_all_names(value, found_names),
                    Json::Object(_) => _ = found_names.insert(key.clone()),
                    _ => {}
                }
            }
        }
        _ => {}
    }
}

/// If the box of these pills already exists, puts the pills in it and returns true. Each pill goes before the
/// first pill that comes after it in the box on the default bar.
fn join_existing_box(
    list: &mut [Json],
    new_entry: &Json,
    default_entry: &Json,
    known_names: &PillNames,
) -> bool {
    let box_name = |entry: &Json| {
        entry.as_object()?.iter().find(|(_, value)| value.is_array()).map(|(key, _)| key.clone())
    };
    let Some(name) = box_name(new_entry) else { return false };
    let existing_box = list.iter_mut().find_map(|entry| entry.get_mut(&name)?.as_array_mut());
    let (Some(existing_box), Some(new_pills), Some(default_order)) =
        (existing_box, new_entry[&name].as_array(), default_entry[&name].as_array())
    else {
        return false;
    };
    for pill in new_pills {
        let pill_names = known_names_in(pill, known_names);
        let later_entries =
            default_order.iter().skip_while(|entry| known_names_in(entry, known_names) != pill_names).skip(1);
        let later_names: PillNames = later_entries
            .flat_map(|entry| known_names_in(entry, known_names))
            .filter(|name| !pill_names.contains(name))
            .collect();
        insert_before(existing_box, pill.clone(), &later_names, known_names);
    }
    true
}

fn insert_before(list: &mut Vec<Json>, new_entry: Json, names: &PillNames, known_names: &PillNames) {
    let insert_index = list
        .iter()
        .position(|entry| !known_names_in(entry, known_names).is_disjoint(names))
        .unwrap_or(list.len());
    list.insert(insert_index, new_entry);
}

/// Returns the rows of the bar where new pills go, and the names of those rows.
fn rows_for_new_pills(bar: &mut Object) -> (&mut Object, [&'static str; 3]) {
    let target_bar = default_bar(&Json::Object(bar.clone()));
    (target_bar.path.split('/').skip(1).fold(bar, |object, key| object_at_key(object, key)), target_bar.rows)
}

fn object_at_key<'a>(object: &'a mut Object, key: &str) -> &'a mut Object {
    let entry = object.entry(key).or_insert_with(|| Json::Object(Object::new()));
    if !entry.is_object() {
        *entry = Json::Object(Object::new());
    }
    match entry {
        Json::Object(inner) => inner,
        _ => unreachable!("made one just now"),
    }
}

fn row_named<'a>(rows: &'a mut Object, name: &str) -> &'a mut Vec<Json> {
    let entry = rows.entry(name).or_insert_with(|| Json::Array(Vec::new()));
    if !entry.is_array() {
        *entry = Json::Array(Vec::new());
    }
    match entry {
        Json::Array(row) => row,
        _ => unreachable!("made one just now"),
    }
}
