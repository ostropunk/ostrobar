//! Which pills are in the bar's rows, and the rows with others: pills taken out, and new ones where the default bar has them.

use crate::Object;
use serde_json::Value as Json;
use std::collections::BTreeSet;

pub type Names = BTreeSet<String>;

const ROWS: [&str; 3] = ["left", "center", "right"];
const SIDE_ROWS: [&str; 3] = ["top", "middle", "bottom"];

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

/// Where new pills go, and what its rows are called: the rows given straight; with only edges of their own, the first of them.
fn rows_for_more(bar: &mut Object) -> (&mut Object, [&'static str; 3]) {
    let straight = ROWS.iter().any(|row| bar.get(*row).is_some_and(Json::is_array));
    let is_edge = |value: Option<&Json>| value.is_some_and(Json::is_object);
    if !straight {
        if let Some(edge) = ["top", "bottom"].into_iter().find(|edge| is_edge(bar.get(*edge))) {
            return (object_in(bar, edge), ROWS);
        }
        let side = bar.get("side").cloned().unwrap_or_default();
        if let Some(edge) = ["left", "right"].into_iter().find(|edge| is_edge(side.get(*edge))) {
            return (object_in(object_in(bar, "side"), edge), SIDE_ROWS);
        }
    }
    (bar, ROWS)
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
