//! Which pills are in the rows of the bar. It also makes rows with other pills: without some of them, or with
//! new ones added where the default bar has them.

use crate::{Object, layout::own_settings};
use serde::Serialize;
use serde_json::Value as Json;
use std::collections::BTreeSet;

pub type Names = BTreeSet<String>;

pub(crate) const ROWS: [&str; 3] = ["left", "center", "right"];
pub(crate) const SIDE_ROWS: [&str; 3] = ["top", "middle", "bottom"];
/// The bars that are named after the edge they are at. Each has rows of its own.
const EDGES: [&str; 3] = ["top", "bottom", "side"];

/// Returns those of the `known` pills that are somewhere in the rows.
pub fn names(rows: &Json, known: &Names) -> Names {
    let mut found = Names::new();
    look(rows, known, &mut found);
    found
}

fn look(rows: &Json, known: &Names, found: &mut Names) {
    match rows {
        Json::String(name) if known.contains(name) => _ = found.insert(name.clone()),
        Json::Array(all) => all.iter().for_each(|one| look(one, known, found)),
        Json::Object(all) => {
            for (key, value) in all {
                // A key with a list is a box or a row, even if it has the name of a pill. The settings of a
                // pill aren't searched.
                if !value.is_array() && known.contains(key) {
                    found.insert(key.clone());
                } else {
                    look(value, known, found);
                }
            }
        }
        _ => {}
    }
}

/// Whether a screen has rows of its own, and not only another edge for the usual bar.
pub(crate) fn has_rows(own: &Object) -> bool {
    ROWS.iter().chain(&EDGES).any(|key| own.contains_key(*key))
}

/// Whether a pill is on a bar. `bar` is the keys that lead to the bar in the config.
pub fn is_on(config: &Object, bar: &[&str], name: &str) -> bool {
    let mut keys = bar.iter();
    let first = keys.next().and_then(|key| config.get(*key));
    let its = keys.try_fold(first, |at, key| Some(at?.get(*key))).flatten();
    its.is_some_and(|rows| !names(rows, &Names::from([name.to_owned()])).is_empty())
}

/// A bar that a pill can be put on.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Bar {
    /// The keys that lead to the bar in the config, such as "bar" or "monitors/DP-1/side/left".
    pub at: String,
    /// The screen or the mode that the bar belongs to, if it isn't the usual bar.
    pub screen: Option<String>,
    pub mode: Option<String>,
    /// The edge that the rows are given for, or empty if the rows are given without an edge.
    pub edge: &'static str,
    pub rows: [&'static str; 3],
}

/// Returns every bar in the config: the usual bar with its edges and side bars, and the bars that screens and
/// modes have of their own.
pub fn bars(config: &Object) -> Vec<Bar> {
    let nothing = Json::Null;
    let mut all = bars_in(&Bar { at: "bar".into(), ..Bar::default() }, config.get("bar").unwrap_or(&nothing));
    let named = |key: &str| config.get(key).and_then(Json::as_object).into_iter().flatten();
    for (screen, own) in named("monitors") {
        if own.as_object().is_some_and(has_rows) {
            let its =
                Bar { at: format!("monitors/{screen}"), screen: Some(screen.clone()), ..Bar::default() };
            all.extend(bars_in(&its, own));
        }
    }
    for (mode, its) in named("modes") {
        let bar = its.get("bar").unwrap_or(&nothing);
        if *bar != Json::Bool(false) {
            let its = Bar { at: format!("modes/{mode}/bar"), mode: Some(mode.clone()), ..Bar::default() };
            all.extend(bars_in(&its, bar));
        }
    }
    all
}

/// Whether an entry is this pill's, with exactly these settings.
fn is_entry(key: &str, its: &Json, name: &str, own: &Object) -> bool {
    key == name && its.as_object().is_some_and(|its| own_settings(its) == *own)
}

/// Returns the rows without one of a pill's entries. A box where the pill was alone is removed too, but a row
/// stays even if it is empty.
pub(crate) fn without(rows: &Json, name: &str, own: &Object) -> Json {
    match rows {
        Json::Object(all) => all.iter().map(|(key, its)| (key.clone(), without(its, name, own))).collect(),
        Json::Array(all) => all.iter().filter_map(|entry| entry_without(entry, name, own)).collect(),
        _ => rows.clone(),
    }
}

fn entry_without(entry: &Json, name: &str, own: &Object) -> Option<Json> {
    let Json::Object(all) = entry else {
        return (entry != name || !own.is_empty()).then(|| entry.clone());
    };
    let mut left = Object::new();
    for (key, its) in all {
        let its = if its.is_array() { without(its, name, own) } else { its.clone() };
        let is_empty = its.as_array().is_some_and(Vec::is_empty);
        if !is_empty && !is_entry(key, &its, name, own) {
            left.insert(key.clone(), its);
        }
    }
    let holds = left.values().any(|its| its.is_array() || its.is_object());
    (holds || left.len() == all.len()).then_some(Json::Object(left))
}

/// Returns the entry of every pill on the bars, with the settings that the user gave it. Entries are in the
/// order of the bars, and equal entries are only included once.
pub fn entries(config: &Object) -> Vec<(String, Object)> {
    let whole = Json::Object(config.clone());
    let mut all = Vec::new();
    for bar in bars(config) {
        for row in bar.rows {
            let at = format!("{}/{row}", bar.at);
            if let Some(its) = at.split('/').try_fold(&whole, |at, key| at.get(key)) {
                entries_in(its, &mut all);
            }
        }
    }
    all
}

fn entries_in(list: &Json, all: &mut Vec<(String, Object)>) {
    for entry in list.as_array().into_iter().flatten() {
        let one = match entry {
            Json::String(name) => Some((name.clone(), Object::new())),
            Json::Object(its) => {
                its.values().for_each(|inner| entries_in(inner, all));
                let one = its.iter().find_map(|(name, own)| Some((name, own.as_object()?)));
                one.map(|(name, own)| (name.clone(), own_settings(own)))
            }
            _ => None,
        };
        all.extend(one.filter(|one| !all.contains(one)));
    }
}

/// Returns the rows that a pill's entry is in, each as the keys that lead to it, such as "bar/right".
pub fn places(config: &Object, name: &str, own: &Object) -> Vec<String> {
    let whole = Json::Object(config.clone());
    let mut all = Vec::new();
    for bar in bars(config) {
        for row in bar.rows {
            let at = format!("{}/{row}", bar.at);
            let its = at.split('/').try_fold(&whole, |at, key| at.get(key));
            if its.is_some_and(|its| without(its, name, own) != *its) {
                all.push(at);
            }
        }
    }
    all
}

/// Returns the row for a pill when no row is chosen, as the keys that lead to it. It is the last row of the
/// bar, or of the first of its edges if the bar only has rows for edges.
pub fn usual(config: &Object) -> String {
    let bar = first(config.get("bar").unwrap_or(&Json::Null));
    format!("{}/{}", bar.at, bar.rows[2])
}

/// Returns the bar where new pills go. It is the one with rows given without an edge, or the first edge if
/// there are only edges.
fn first(rows: &Json) -> Bar {
    let whole = Bar { at: "bar".into(), rows: ROWS, ..Bar::default() };
    bars_in(&whole, rows).into_iter().next().unwrap_or(whole)
}

fn bars_in(whole: &Bar, rows: &Json) -> Vec<Bar> {
    let has = |key: &&str| rows.get(*key).is_some();
    let itself = ROWS.iter().any(has) || !EDGES.iter().any(has);
    let itself = itself.then(|| Bar { rows: ROWS, ..whole.clone() });
    let edges =
        [("top", "", ROWS), ("bottom", "", ROWS), ("left", "side", SIDE_ROWS), ("right", "side", SIDE_ROWS)];
    let edges = edges.into_iter().filter_map(|(edge, side, names)| {
        let (at, its) = match side {
            "" => (format!("{}/{edge}", whole.at), rows.get(edge)),
            side => (format!("{}/{side}/{edge}", whole.at), rows.get(side).and_then(|all| all.get(edge))),
        };
        its.is_some_and(Json::is_object).then(|| Bar { at, edge, rows: names, ..whole.clone() })
    });
    itself.into_iter().chain(edges).collect()
}

/// Returns an entry without the known pills that aren't in `keep`, or None if nothing is left of it.
fn kept(entry: &Json, keep: &Names, known: &Names) -> Option<Json> {
    match entry {
        Json::String(name) => (keep.contains(name) || !known.contains(name)).then(|| entry.clone()),
        Json::Object(all) => {
            let mut out = Object::new();
            let mut any = false;
            for (key, value) in all {
                if let Some(list) = value.as_array() {
                    let inner: Vec<_> = list.iter().filter_map(|one| kept(one, keep, known)).collect();
                    if inner.is_empty() {
                        continue;
                    }
                    any = true;
                    out.insert(key.clone(), Json::Array(inner));
                } else if value.is_object() || known.contains(key) {
                    if known.contains(key) && !keep.contains(key) {
                        continue;
                    }
                    any = true;
                    out.insert(key.clone(), value.clone());
                } else {
                    // A setting of the box itself, such as "grow".
                    out.insert(key.clone(), value.clone());
                }
            }
            any.then_some(Json::Object(out))
        }
        _ => Some(entry.clone()),
    }
}

/// Returns the rows without the known pills that aren't in `keep`. The rows can be directly in `layout`, or
/// under their edges.
pub fn only(layout: &Object, keep: &Names, known: &Names) -> Object {
    let one = |(key, value): (&String, &Json)| {
        let value = match value {
            Json::Array(row) => row.iter().filter_map(|entry| kept(entry, keep, known)).collect(),
            Json::Object(edge) => Json::Object(only(edge, keep, known)),
            _ => value.clone(),
        };
        (key.clone(), value)
    };
    layout.iter().map(one).collect()
}

/// Returns the bar's rows with only the `chosen` pills. Pills that are already there stay where they are, and
/// the others go where `default` has them.
pub fn with(bar: &Object, default: &Object, chosen: &Names, known: &Names) -> Object {
    let mut bar = only(bar, chosen, known);
    let there = names(&Json::Object(bar.clone()), known);
    let missing: Names = chosen.difference(&there).cloned().collect();
    if missing.is_empty() {
        return bar;
    }
    let (rows, called) = rows_for_more(&mut bar);
    let called = |row: &str| ROWS.iter().position(|r| *r == row).map_or(row, |at| called[at]).to_owned();
    let mut left = missing;
    for (row, entries) in default {
        let entries = entries.as_array().map(Vec::as_slice).unwrap_or_default();
        for (at, entry) in entries.iter().enumerate() {
            let Some(new) = pills_of(entry, &left, known) else { continue };
            let its = names(&new, known);
            left.retain(|name| !its.contains(name));
            let list = row_of(rows, &called(row));
            if join(list, &new, entry, known) {
                continue;
            }
            // The pill goes before the first pill that comes after it on the default bar.
            let later: Names = entries[at + 1..].iter().flat_map(|e| names(e, known)).collect();
            put_before(list, new, &later, known);
        }
    }
    // A pill that isn't on the default bar goes at the end of the right row, but before the pills that are
    // last on the default bar as well.
    let end = default.get("right").and_then(Json::as_array).and_then(|row| row.last());
    let last = end.map(|entry| names(entry, known)).unwrap_or_default();
    for name in left {
        let list = row_of(rows, &called("right"));
        let at = list.iter().rposition(|one| names(one, known).is_disjoint(&last)).map_or(0, |at| at + 1);
        list.insert(at, Json::String(name));
    }
    bar
}

/// Returns an entry of the default bar with only the pills in `these`. Every name in the entry counts as a
/// pill, even if it isn't in `known`.
fn pills_of(entry: &Json, these: &Names, known: &Names) -> Option<Json> {
    let mut all = known.clone();
    named(entry, &mut all);
    kept(entry, these, &all).filter(|new| !names(new, known).is_empty())
}

fn named(entry: &Json, found: &mut Names) {
    match entry {
        Json::String(name) => _ = found.insert(name.clone()),
        Json::Array(all) => all.iter().for_each(|one| named(one, found)),
        Json::Object(all) => {
            for (key, value) in all {
                match value {
                    Json::Array(_) => named(value, found),
                    Json::Object(_) => _ = found.insert(key.clone()),
                    _ => {}
                }
            }
        }
        _ => {}
    }
}

/// If the box of these pills already exists, puts the pills in it and returns true. Each pill goes before the
/// first pill that comes after it in the box on the default bar.
fn join(list: &mut [Json], new: &Json, default: &Json, known: &Names) -> bool {
    let boxed = |entry: &Json| entry.as_object()?.iter().find(|(_, v)| v.is_array()).map(|(k, _)| k.clone());
    let Some(name) = boxed(new) else { return false };
    let same = list.iter_mut().find_map(|entry| entry.get_mut(&name)?.as_array_mut());
    let (Some(same), Some(all), Some(order)) = (same, new[&name].as_array(), default[&name].as_array())
    else {
        return false;
    };
    for pill in all {
        let its = names(pill, known);
        let after = order.iter().skip_while(|one| names(one, known) != its).skip(1);
        let after: Names =
            after.flat_map(|one| names(one, known)).filter(|name| !its.contains(name)).collect();
        put_before(same, pill.clone(), &after, known);
    }
    true
}

fn put_before(list: &mut Vec<Json>, new: Json, these: &Names, known: &Names) {
    let at = list.iter().position(|one| !names(one, known).is_disjoint(these)).unwrap_or(list.len());
    list.insert(at, new);
}

/// Returns the rows of the bar where new pills go, and the names of those rows.
fn rows_for_more(bar: &mut Object) -> (&mut Object, [&'static str; 3]) {
    let its = first(&Json::Object(bar.clone()));
    (its.at.split('/').skip(1).fold(bar, |at, key| object_in(at, key)), its.rows)
}

fn object_in<'a>(object: &'a mut Object, key: &str) -> &'a mut Object {
    let entry = object.entry(key).or_insert_with(|| Json::Object(Object::new()));
    if !entry.is_object() {
        *entry = Json::Object(Object::new());
    }
    match entry {
        Json::Object(inner) => inner,
        _ => unreachable!("made one just now"),
    }
}

fn row_of<'a>(rows: &'a mut Object, name: &str) -> &'a mut Vec<Json> {
    let entry = rows.entry(name).or_insert_with(|| Json::Array(Vec::new()));
    if !entry.is_array() {
        *entry = Json::Array(Vec::new());
    }
    match entry {
        Json::Array(row) => row,
        _ => unreachable!("made one just now"),
    }
}
