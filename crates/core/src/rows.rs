//! Which pills are in the bar's rows, and the rows with others: pills taken out, and new ones where the default bar has them.

use crate::{Object, layout::own_settings};
use serde::Serialize;
use serde_json::Value as Json;
use std::collections::BTreeSet;

pub type Names = BTreeSet<String>;

pub(crate) const ROWS: [&str; 3] = ["left", "center", "right"];
pub(crate) const SIDE_ROWS: [&str; 3] = ["top", "middle", "bottom"];
/// Bars given by where they are, each with rows.
const EDGES: [&str; 3] = ["top", "bottom", "side"];

/// The pills somewhere in there, of those that are `known`.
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
                // (a list is a box or a row, whatever it's called; a pill's settings aren't looked through)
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

/// Whether a screen has rows of its own, and not only another edge.
pub(crate) fn has_rows(own: &Object) -> bool {
    ROWS.iter().chain(&EDGES).any(|key| own.contains_key(*key))
}

/// Whether a pill is on a bar, given by the keys to it.
pub fn is_on(config: &Object, bar: &[&str], name: &str) -> bool {
    let mut keys = bar.iter();
    let first = keys.next().and_then(|key| config.get(*key));
    let its = keys.try_fold(first, |at, key| Some(at?.get(*key))).flatten();
    its.is_some_and(|rows| !names(rows, &Names::from([name.to_owned()])).is_empty())
}

/// A bar that a pill can be put on.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Bar {
    /// The keys to it: "bar", "monitors/DP-1/side/left".
    pub at: String,
    /// Whose it is, when it's a screen's or a mode's own.
    pub screen: Option<String>,
    pub mode: Option<String>,
    /// Empty: the bar's rows are given without an edge.
    pub edge: &'static str,
    pub rows: [&'static str; 3],
}

/// Every one there is: the bar itself, its edges and side bars, the screens' and the modes' with bars of their own.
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

/// Whether an entry is a pill's with just these settings.
fn is_entry(key: &str, its: &Json, name: &str, own: &Object) -> bool {
    key == name && its.as_object().is_some_and(|its| own_settings(its) == *own)
}

/// Rows without one of a pill's entries. A box that it was alone in goes too; a row stays.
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

/// Every pill's entry on the bars, with what's the user's own in it: each once, in their order.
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

/// The rows a pill's entry is in, the keys to each: "bar/right".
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

/// Where one goes that isn't given a row, the keys to it: the last row of the bar, or of the first of its edges.
pub fn usual(config: &Object) -> String {
    let bar = first(config.get("bar").unwrap_or(&Json::Null));
    format!("{}/{}", bar.at, bar.rows[2])
}

/// Where new pills go: the rows given straight; with only edges of their own, the first of them.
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

/// An entry without the known pills that aren't to be kept. None: nothing's left of it.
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
                    // the box's own ("grow")
                    out.insert(key.clone(), value.clone());
                }
            }
            any.then_some(Json::Object(out))
        }
        _ => Some(entry.clone()),
    }
}

/// The rows with fewer pills: straight, or under their edges.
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

/// The bar's rows with just the `chosen` pills: those there stay where they are, the rest go where `default` has them.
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
            // before the first that the default bar has after it
            let later: Names = entries[at + 1..].iter().flat_map(|e| names(e, known)).collect();
            put_before(list, new, &later, known);
        }
    }
    // one that isn't on the default bar: before those at the row's end that end the default bar too
    let end = default.get("right").and_then(Json::as_array).and_then(|row| row.last());
    let last = end.map(|entry| names(entry, known)).unwrap_or_default();
    for name in left {
        let list = row_of(rows, &called("right"));
        let at = list.iter().rposition(|one| names(one, known).is_disjoint(&last)).map_or(0, |at| at + 1);
        list.insert(at, Json::String(name));
    }
    bar
}

/// An entry of the default bar's with only these pills: everything named there is a pill, also one that isn't `known`.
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

/// Its box is there already: the pills go into it, each before the first that comes after it in the default bar.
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

/// The bar that new pills go on, and what its rows are called.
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
