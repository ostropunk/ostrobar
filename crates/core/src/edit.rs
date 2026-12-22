//! The user's config changed as text: one value at a time, and everything else (the comments, the layout,
//! the order) left as it's written. Text in, text out; the file is others' business.

use crate::{
    Object, config, layout,
    rows::{self, Names},
    text,
};
use serde_json::{Value as Json, json};

/// What a config that isn't there yet starts as.
pub const NEW: &str = "// Your own settings for the bar, over its defaults (config.default.json).\n{\n}\n";

/// A top-level setting; none (or null) takes it out.
pub fn value(src: &str, key: &str, value: Option<&Json>) -> Option<String> {
    let value = value.filter(|v| !v.is_null());
    let change = |src: &str| match value {
        Some(value) => with_key(src, key, &spaced(value)),
        None => without_key(src, key),
    };
    checked(src, change, |config| put(config, key, value))
}

/// The rows ("bar", "monitors") anew: a line for each entry.
pub fn rows(src: &str, key: &str, value: &Object) -> Option<String> {
    let value = Json::Object(value.clone());
    checked(src, |src| with_key(src, key, &laid_out(&value, 4)), |config| put(config, key, Some(&value)))
}

/// Some entries of an object there ("look": { "radius": 8 }), each on its own; none takes one out, and the
/// object too once it's empty.
pub fn members(src: &str, key: &str, changes: &Object) -> Option<String> {
    let change = |src: &str| {
        let src = changes.iter().try_fold(src.to_owned(), |src, (name, value)| {
            member(&src, key, name, Some(value).filter(|v| !v.is_null()))
        })?;
        let at = find(&src, &[key]);
        if at.is_some_and(|at| at.holds(&src, b'{') && entries(&src, at.value).is_empty()) {
            return without_key(&src, key);
        }
        Some(src)
    };
    checked(src, change, |config| {
        let mut own = config.get(key).and_then(Json::as_object).cloned().unwrap_or_default();
        changes.iter().for_each(|(name, value)| put(&mut own, name, Some(value).filter(|v| !v.is_null())));
        let left = (!own.is_empty()).then_some(Json::Object(own));
        // (nothing there before, and nothing now)
        put(config, key, left.as_ref());
    })
}

/// A pill's settings, wherever it's named in the rows: all of its entries, or `only` those with just these
/// settings. With no rows of the user's own, the defaults' are written in first. None: it isn't there.
pub fn pill(
    src: &str,
    defaults: &str,
    name: &str,
    only: Option<&Object>,
    changes: &Object,
) -> Option<String> {
    let src = with_own_bar(src, defaults)?;
    let before = config::object(&src).ok()?;
    let found = all_mentions(&src, &before, name);
    // (from the last, so the places before it stay right)
    let mut out = src.clone();
    let mut any = false;
    for at in found.into_iter().rev() {
        let own = match at.settings {
            Some(settings) => config::object(&src[settings..at.end_of_settings]).ok()?,
            None => Object::new(),
        };
        if only.is_some_and(|only| layout::own_settings(&own) != *only) {
            continue;
        }
        any = true;
        let edited = match at.settings {
            Some(settings) => {
                let whole = &src[settings..at.end_of_settings];
                let whole = changes.iter().try_fold(whole.to_owned(), |whole, (key, value)| {
                    entry(&whole, 0, key, Some(value).filter(|v| !v.is_null()))
                })?;
                if entries(&whole, 0).is_empty() {
                    // (none left: its name again)
                    Json::from(name).to_string()
                } else {
                    format!("{}{whole}{}", &src[at.start..settings], &src[at.end_of_settings..at.end])
                }
            }
            None => {
                let mut own = Object::new();
                changes
                    .iter()
                    .for_each(|(key, value)| put(&mut own, key, Some(value).filter(|v| !v.is_null())));
                if own.is_empty() {
                    continue;
                }
                inline(&Json::Object([(name.to_owned(), Json::Object(own))].into_iter().collect()))
            }
        };
        out.replace_range(at.start..at.end, &edited);
    }
    if !any {
        return None;
    }
    // everything but those rows is as it was
    let after = config::object(&out).ok()?;
    let others = |config: &Object| {
        let mut config = config.clone();
        let modes = config.get("modes").and_then(|modes| in_their_bars(modes, |_| Some(Json::Null)));
        put(&mut config, "modes", modes.as_ref());
        ["bar", "monitors", "services"].iter().for_each(|key| put(&mut config, key, None));
        config
    };
    (others(&before) == others(&after)).then_some(out)
}

/// A setting of a pill's entries by another name, in those with just these settings: nothing but the name is written anew.
pub fn rename(src: &str, name: &str, own: &Object, from: &str, to: &str) -> Option<String> {
    let config = config::object(src).ok()?;
    let mut out = src.to_owned();
    for settings in all_mentions(src, &config, name).into_iter().rev().filter_map(|at| at.settings) {
        let its = config::object(&src[settings..value_end(src, settings)]).ok()?;
        if layout::own_settings(&its) != *own || its.contains_key(to) {
            continue;
        }
        let key = entries(src, settings).into_iter().find(|one| one.key.as_deref() == Some(from))?;
        let end = text::string_end(src.as_bytes(), key.start);
        out.replace_range(key.start..end, &Json::from(to).to_string());
    }
    (out != src && config::object(&out).is_ok()).then_some(out)
}

/// Everywhere a pill is named, in the order it's written.
fn all_mentions(src: &str, config: &Object, name: &str) -> Vec<Mention> {
    let mut found = Vec::new();
    for key in ["bar", "monitors", "services"] {
        if let Some(at) = find(src, &[key]) {
            mentions(src, at.value, name, &mut found);
        }
    }
    for mode in config.get("modes").and_then(Json::as_object).into_iter().flat_map(Object::keys) {
        if let Some(at) = find(src, &["modes", mode, "bar"]) {
            mentions(src, at.value, name, &mut found);
        }
    }
    found.sort_by_key(|at| at.start);
    found
}

/// Whether there's a comment in what a top-level setting is.
pub fn has_comments(src: &str, key: &str) -> bool {
    find(src, &[key]).is_some_and(|at| text::blanked(src, false)[at.value..at.end] != src[at.value..at.end])
}

/// The line of a pill's first entry with just these settings.
pub fn line_of_entry(src: &str, name: &str, own: &Object) -> Option<usize> {
    let config = config::object(src).ok()?;
    let at = all_mentions(src, &config, name).into_iter().find(|at| {
        let its = at.settings.map(|settings| config::object(&src[settings..at.end_of_settings]));
        its.map_or_else(|| own.is_empty(), |its| its.is_ok_and(|its| layout::own_settings(&its) == *own))
    })?;
    Some(src[..at.start].matches('\n').count() + 1)
}

/// The default bar written in, when the config has none: a row is changed whole, so there has to be one.
fn with_own_bar(src: &str, defaults: &str) -> Option<String> {
    if find(src, &["bar"]).is_some() {
        return Some(src.to_owned());
    }
    let at = find(defaults, &["bar"])?;
    with_key(src, "bar", &defaults[at.value..at.end])
}

/// A pill last in a row ("bar", "right"; "modes", "game", "bar", "left"), its box and the rest of the row as they're written. The
/// rows a config has only from the defaults are written in first: `now` is the whole config as it holds. None: no such row.
pub fn add(src: &str, defaults: &str, now: &Object, row: &[&str], name: &str) -> Option<String> {
    add_entry(src, defaults, now, row, &name.into())
}

/// The same with an entry as it's to be: a pill's name, or that with settings.
pub fn add_entry(src: &str, defaults: &str, now: &Object, row: &[&str], new: &Json) -> Option<String> {
    add_as(src, defaults, now, row, new, &inline(new))
}

/// A pill that's written beside the bar, last in a row: its settings as they're written there, or each of a list of them.
pub fn into_row(src: &str, defaults: &str, now: &Object, row: &[&str], name: &str) -> Option<String> {
    let all = entries(src, opening(src)?);
    let n = all.iter().position(|one| one.key.as_deref() == Some(name))?;
    let its = if all[n].holds(src, b'[') {
        entries(src, all[n].value).into_iter().map(|one| &src[one.value..one.end]).collect()
    } else {
        vec![&src[all[n].value..all[n].end]]
    };
    its.into_iter().try_fold(without_only(src, &all, n), |out, text| {
        let own = config::object(text).ok()?;
        let new = json!({ name: own });
        add_as(&out, defaults, now, row, &new, &format!("{{ {}: {text} }}", Json::from(name)))
    })
}

/// `text`: the entry as it's to be written.
fn add_as(src: &str, defaults: &str, now: &Object, row: &[&str], new: &Json, text: &str) -> Option<String> {
    let (last, outer) = row.split_last()?;
    let src = match *row {
        ["bar", ..] => with_own_bar(src, defaults)?,
        [first, second, ..] if find(src, &[first, second]).is_none() => {
            member(src, first, second, Some(now.get(first)?.get(second)?))?
        }
        _ => src.to_owned(),
    };
    let change = |src: &str| {
        let there = (1..=row.len()).rev().find(|n| find(src, &row[..*n]).is_some())?;
        let at = find(src, &row[..there])?;
        if there == row.len() {
            return at.holds(src, b'[').then(|| with_last(src, at.value, text));
        }
        // (the row isn't there yet, or the bar it's on)
        let (next, rest) = row[there..].split_first()?;
        let new = rest.iter().rev().fold(json!([new]), |inner, key| json!({ *key: inner }));
        at.holds(src, b'{').then(|| entry(src, at.value, next, Some(&new)))?
    };
    checked(&src, change, |config| {
        let inner = outer
            .iter()
            .try_fold(config, |at, key| at.entry(*key).or_insert_with(|| json!({})).as_object_mut());
        let list = inner.map(|at| at.entry(*last).or_insert_with(|| json!([])));
        list.and_then(Json::as_array_mut).into_iter().for_each(|list| list.push(whole(new)));
    })
}

/// Without a pill: on the bar, on the screens' and the modes' own, and among those kept for what they give. `now`: the whole config as
/// it holds.
pub fn remove(src: &str, now: &Object, name: &str) -> Option<String> {
    let (its, none) = (Names::from([name.to_owned()]), Names::new());
    let fewer = |rows: &Json| rows.as_object().map(|rows| Json::from(rows::only(rows, &none, &its)));
    let mut src = src.to_owned();
    for key in ["bar", "monitors", "modes"] {
        let Some(now) = now.get(key) else { continue };
        let left = if key == "modes" { in_their_bars(now, fewer) } else { fewer(now) };
        if let Some(Json::Object(left)) = left.filter(|left| left != now) {
            src = self::rows(&src, key, &left)?;
        }
    }
    let kept = layout::with_service(now, name, None);
    if kept.as_ref() != now.get("services") {
        src = value(&src, "services", kept.as_ref())?;
    }
    Some(src)
}

/// Without one of a pill's entries, the one with just these settings: in a row, or in every row it's in. Only its own text goes, and
/// a box that it was alone in; the comments stay. Gives the entry too, as it was written. None: it isn't there.
pub fn remove_entry(src: &str, name: &str, own: &Object, row: Option<&str>) -> Option<(String, Json)> {
    let before = config::object(src).ok()?;
    let places = row.map_or_else(|| rows::places(&before, name, own), |row| vec![row.into()]);
    let (mut out, mut was) = (src.to_owned(), None);
    for place in places {
        let path: Vec<_> = place.split('/').collect();
        while let Some(at) = find(&out, &path) {
            let Some((left, entry)) = cut(&out, at.value, name, own) else { break };
            (out, was) = (left, Some(entry));
            if row.is_some() {
                break;
            }
        }
    }
    let after = config::object(&out).ok()?;
    let others = |config: &Object| {
        let mut config = config.clone();
        for key in ["bar", "monitors", "modes"] {
            let Some(now) = config.get(key) else { continue };
            let fewer = |rows: &Json| Some(rows::without(rows, name, own));
            let left = if key == "modes" { in_their_bars(now, fewer) } else { fewer(now) };
            put(&mut config, key, left.as_ref());
        }
        config
    };
    was.filter(|_| others(&before) == others(&after)).map(|was| (out, was))
}

/// The first such entry in the list at `open`, or in a box there.
fn cut(src: &str, open: usize, name: &str, own: &Object) -> Option<(String, Json)> {
    if src.as_bytes().get(open) != Some(&b'[') {
        return None;
    }
    let all = entries(src, open);
    for (n, one) in all.iter().enumerate() {
        let text = &src[one.value..one.end];
        if !one.holds(src, b'{') {
            if own.is_empty() && serde_json::from_str::<String>(text).is_ok_and(|text| text == name) {
                return Some((without_only(src, &all, n), name.into()));
            }
            continue;
        }
        let entry = config::object(text).ok()?;
        let its = entry.get(name).and_then(Json::as_object).filter(|_| entry.len() == 1);
        if let Some(its) = its {
            if layout::own_settings(its) == *own {
                return Some((without_only(src, &all, n), Json::Object(entry)));
            }
            continue;
        }
        let inner = entries(src, one.value);
        for (at, list) in inner.iter().enumerate() {
            let Some((left, was)) = cut(src, list.value, name, own) else { continue };
            if !entries(&left, list.value).is_empty() {
                return Some((left, was));
            }
            let holds =
                |(other, it): (usize, &Entry)| other != at && (it.holds(src, b'[') || it.holds(src, b'{'));
            let is_shared = inner.iter().enumerate().any(holds);
            return Some((
                if is_shared { without_only(src, &inner, at) } else { without_only(src, &all, n) },
                was,
            ));
        }
    }
    None
}

/// Without one of them, but with every comment there is.
fn without_only(src: &str, all: &[Entry], n: usize) -> String {
    let at = &all[n];
    let (mut start, mut end) = (at.start, at.comma.map_or(at.end, |comma| comma + 1));
    let line = line_start(src, start);
    if src[line..start].trim().is_empty() && src[end..line_end(src, end)].trim().is_empty() {
        (start, end) = (line, (line_end(src, end) + 1).min(src.len()));
    } else {
        end += src[end..].len() - src[end..].trim_start_matches([' ', '\t']).len();
    }
    let mut left = format!("{}{}", &src[..start], &src[end..]);
    if at.comma.is_none()
        && let Some(comma) = n.checked_sub(1).and_then(|before| all[before].comma)
    {
        left.remove(comma);
    }
    left
}

/// The modes with other bars, but nothing else of theirs: an app they're for may be called as a pill is.
fn in_their_bars(modes: &Json, other: impl Fn(&Json) -> Option<Json>) -> Option<Json> {
    let mut modes = modes.clone();
    for mode in modes.as_object_mut()?.values_mut() {
        if let Some(bar) = mode.get_mut("bar")
            && let Some(left) = other(bar)
        {
            *bar = left;
        }
    }
    Some(modes)
}

/// The change, if it did to the config just what it was to do: a mistake here shan't reach the user's file.
fn checked(
    src: &str,
    change: impl FnOnce(&str) -> Option<String>,
    expected: impl FnOnce(&mut Object),
) -> Option<String> {
    let mut config = config::object(src).ok()?;
    let out = change(src)?;
    expected(&mut config);
    // (as numbers are: the file may have 90.0)
    let as_numbers = |config: Object| whole(&Json::Object(config));
    let same = config::object(&out).is_ok_and(|now| as_numbers(now) == as_numbers(config));
    if !same {
        log::error!("a change to the config would have done something else, so it isn't made");
    }
    same.then_some(out)
}

/// A number without decimals as one: 90 isn't 90.0 to who compares them.
pub(crate) fn whole(value: &Json) -> Json {
    match value {
        Json::Number(n) => match n.as_f64().filter(|n| n.fract() == 0.0 && n.abs() < 1e15) {
            Some(n) => Json::from(n as i64),
            None => value.clone(),
        },
        Json::Array(all) => all.iter().map(whole).collect(),
        Json::Object(all) => all.iter().map(|(key, v)| (key.clone(), whole(v))).collect(),
        _ => value.clone(),
    }
}

fn put(object: &mut Object, key: &str, value: Option<&Json>) {
    match value {
        Some(value) => _ = object.insert(key.into(), whole(value)),
        None => _ = object.shift_remove(key),
    }
}

/// The comment lines right over each entry of a top-level object, and the one after it on its line.
pub fn comments(src: &str, key: &str) -> Vec<(String, Vec<String>)> {
    let Some(at) = find(src, &[key]) else { return Vec::new() };
    let said = |line: &str| line.trim().strip_prefix("//").map(|c| c.trim().to_owned());
    let one = |entry: Entry| {
        let line = src[..entry.start].rfind('\n').map_or(0, |i| i + 1);
        let mut lines: Vec<_> = src[..line].lines().rev().map_while(said).collect();
        lines.reverse();
        let rest = src[entry.end..].lines().next().unwrap_or_default();
        lines.extend(rest.find("//").and_then(|i| said(&rest[i..])));
        Some((entry.key?, lines))
    };
    entries(src, at.value).into_iter().filter_map(one).collect()
}

// ── writing ──

/// On one line, as the config writes them: `{ "a": ["b", 1] }`.
fn inline(value: &Json) -> String {
    match value {
        Json::Array(all) => format!("[{}]", all.iter().map(inline).collect::<Vec<_>>().join(", ")),
        Json::Object(all) if all.is_empty() => "{}".into(),
        Json::Object(all) => {
            let each = all.iter().map(|(key, v)| format!("{}: {}", Json::from(key.as_str()), inline(v)));
            format!("{{ {} }}", each.collect::<Vec<_>>().join(", "))
        }
        _ => whole(value).to_string(),
    }
}

/// A list of objects (rows) has a line for each.
fn spaced(value: &Json) -> String {
    match value.as_array().filter(|all| !all.is_empty() && all.iter().all(|v| v.is_object() || v.is_array()))
    {
        Some(all) => {
            let lines: Vec<_> = all.iter().map(|v| format!("        {}", inline(v))).collect();
            format!("[\n{}\n    ]", lines.join(",\n"))
        }
        None => inline(value),
    }
}

/// What has rows in it, however deep, on lines of its own.
fn laid_out(value: &Json, indent: usize) -> String {
    let pad = " ".repeat(indent);
    let lines = |open: char, all: Vec<String>, close: char| match all.is_empty() {
        true => format!("{open}{close}"),
        false => {
            let all: Vec<_> = all.iter().map(|one| format!("{pad}    {one}")).collect();
            format!("{open}\n{}\n{pad}{close}", all.join(",\n"))
        }
    };
    match value {
        Json::Array(row) => lines('[', row.iter().map(inline).collect(), ']'),
        Json::Object(all) => {
            let one = |(key, v): (&String, &Json)| {
                format!("{}: {}", Json::from(key.as_str()), laid_out(v, indent + 4))
            };
            lines('{', all.iter().map(one).collect(), '}')
        }
        _ => inline(value),
    }
}

// ── changing ──

fn with_key(src: &str, key: &str, json: &str) -> Option<String> {
    if let Some(at) = find(src, &[key]) {
        return Some(format!("{}{json}{}", &src[..at.value], &src[at.end..]));
    }
    let open = opening(src)?;
    let comma = if entries(src, open).is_empty() { "" } else { "," };
    let key = Json::from(key);
    Some(format!("{}\n    {key}: {json}{comma}{}", &src[..=open], &src[open + 1..]))
}

fn without_key(src: &str, key: &str) -> Option<String> {
    let open = opening(src)?;
    let all = entries(src, open);
    match all.iter().position(|e| e.key.as_deref() == Some(key)) {
        None => Some(src.into()),
        Some(_) if all.len() == 1 => Some(format!("{}{{\n}}{}", &src[..open], &src[value_end(src, open)..])),
        Some(n) => Some(without(src, &all, n)),
    }
}

fn member(src: &str, key: &str, name: &str, value: Option<&Json>) -> Option<String> {
    match find(src, &[key]).filter(|at| at.holds(src, b'{')) {
        Some(at) => entry(src, at.value, name, value),
        None => match value {
            Some(value) => with_key(src, key, &format!("{{ {}: {} }}", Json::from(name), inline(value))),
            None => Some(src.into()),
        },
    }
}

/// An entry of the object at `open`.
fn entry(src: &str, open: usize, name: &str, value: Option<&Json>) -> Option<String> {
    let all = entries(src, open);
    let n = all.iter().position(|e| e.key.as_deref() == Some(name));
    let end = value_end(src, open);
    Some(match (value, n) {
        (None, None) => src.into(),
        (None, Some(_)) if all.len() == 1 => format!("{}{{}}{}", &src[..open], &src[end..]),
        (None, Some(n)) => without(src, &all, n),
        (Some(value), Some(n)) => format!("{}{}{}", &src[..all[n].value], inline(value), &src[all[n].end..]),
        (Some(value), None) => {
            let entry = format!("{}: {}", Json::from(name), inline(value));
            match all.last() {
                Some(last) => format!("{}, {entry}{}", &src[..last.end], &src[last.end..]),
                None => format!("{}{{ {entry} }}{}", &src[..open], &src[end..]),
            }
        }
    })
}

fn line_start(src: &str, at: usize) -> usize {
    src[..at].rfind('\n').map_or(0, |i| i + 1)
}

fn line_end(src: &str, at: usize) -> usize {
    src[at..].find('\n').map_or(src.len(), |i| at + i)
}

/// The list at `open` with one more, on a line of its own where the last one is.
fn with_last(src: &str, open: usize, json: &str) -> String {
    let all = entries(src, open);
    let Some(last) = all.last() else {
        return format!("{}[{json}]{}", &src[..open], &src[value_end(src, open)..]);
    };
    let indent = &src[line_start(src, last.start)..last.start];
    let after = last.comma.map_or(last.end, |comma| comma + 1);
    let end = line_end(src, after);
    let rest = &src[after..end];
    if indent.trim().is_empty() && (rest.trim().is_empty() || rest.trim().starts_with("//")) {
        return format!("{},{rest}\n{indent}{json}{}", &src[..last.end], &src[end..]);
    }
    format!("{}, {json}{}", &src[..last.end], &src[after..])
}

/// Without one entry and a comma: its whole lines when it stands alone on them, with the comment right over
/// it; else just itself.
fn without(src: &str, all: &[Entry], n: usize) -> String {
    let at = &all[n];
    let Some(comma) = at.comma else {
        let rest = &src[at.end..line_end(src, at.end)];
        let end = if rest.trim().is_empty() { line_end(src, at.end) } else { at.end };
        // (the last one goes with the comma before it)
        let before = all[..n].last().and_then(|e| e.comma).unwrap_or(at.start);
        return format!("{}{}", &src[..before], &src[end..]);
    };
    let after = comma + 1;
    let mut line = line_start(src, at.start);
    let ends_line = src[after..line_end(src, after)].trim().is_empty();
    if ends_line && src[line..at.start].trim().is_empty() {
        while line > 0 {
            let before = line_start(src, line - 1);
            if !src[before..line].trim().starts_with("//") {
                break;
            }
            line = before;
        }
        return format!("{}{}", &src[..line], &src[(line_end(src, after) + 1).min(src.len())..]);
    }
    let blank = |c: char| c == ' ' || c == '\t';
    if ends_line {
        return format!("{}{}", src[..at.start].trim_end_matches(blank), &src[after..]);
    }
    format!("{}{}", &src[..at.start], src[after..].trim_start_matches(blank))
}

// ── finding ──

#[derive(Debug)]
struct Entry {
    key: Option<String>,
    start: usize,
    value: usize,
    end: usize,
    comma: Option<usize>,
}

impl Entry {
    fn holds(&self, src: &str, bracket: u8) -> bool {
        src.as_bytes().get(self.value) == Some(&bracket)
    }
}

/// The outer "{".
fn opening(src: &str) -> Option<usize> {
    let plain = text::blanked(src, false);
    let at = plain.find(|c: char| !c.is_whitespace())?;
    (plain.as_bytes()[at] == b'{').then_some(at)
}

/// A key inside others.
fn find(src: &str, path: &[&str]) -> Option<Entry> {
    let mut at = opening(src)?;
    let mut found = None;
    for key in path {
        let entry = entries(src, at).into_iter().find(|e| e.key.as_deref() == Some(*key))?;
        at = entry.value;
        found = Some(entry);
    }
    found
}

/// What's in the object or list at `open`.
fn entries(src: &str, open: usize) -> Vec<Entry> {
    let plain = text::blanked(src, false);
    let bytes = plain.as_bytes();
    let gap = |mut i: usize| {
        while bytes.get(i).is_some_and(u8::is_ascii_whitespace) {
            i += 1;
        }
        i
    };
    let mut all = Vec::new();
    let Some(object) = bytes.get(open).filter(|b| matches!(b, b'{' | b'[')).map(|b| *b == b'{') else {
        return all;
    };
    let mut i = gap(open + 1);
    while i < bytes.len() && !matches!(bytes[i], b'}' | b']') {
        let start = i;
        let mut key = None;
        if object {
            let end = text::string_end(bytes, i);
            key = serde_json::from_str(&plain[i..end]).ok();
            i = gap(gap(end) + 1);
        }
        let (value, end) = (i, end_of(bytes, i));
        let next = gap(end);
        let comma = (bytes.get(next) == Some(&b',')).then_some(next);
        all.push(Entry { key, start, value, end, comma });
        // (a text that makes no sense doesn't go on for ever)
        let on = comma.map_or(next, |c| gap(c + 1));
        if on <= start || comma.is_none() {
            break;
        }
        i = on;
    }
    all
}

fn value_end(src: &str, at: usize) -> usize {
    end_of(text::blanked(src, false).as_bytes(), at)
}

/// The end of the value that starts here.
fn end_of(bytes: &[u8], at: usize) -> usize {
    let mut i = at;
    let mut depth = 0_usize;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                i = text::string_end(bytes, i);
                if depth == 0 {
                    return i;
                }
                continue;
            }
            b'{' | b'[' => depth += 1,
            b'}' | b']' if depth == 0 => return i,
            b'}' | b']' => {
                depth -= 1;
                if depth == 0 {
                    return i + 1;
                }
            }
            b',' if depth == 0 => return i,
            c if depth == 0 && c.is_ascii_whitespace() => return i,
            _ => {}
        }
        i += 1;
    }
    i
}

/// Where a pill is named in some rows.
#[derive(Debug)]
struct Mention {
    start: usize,
    end: usize,
    /// Its settings' object, when it has one.
    settings: Option<usize>,
    end_of_settings: usize,
}

fn mentions(src: &str, at: usize, name: &str, into: &mut Vec<Mention>) {
    let list = src.as_bytes().get(at) == Some(&b'[');
    for entry in entries(src, at) {
        let value = &src[entry.value..entry.end];
        if list && serde_json::from_str::<String>(value).is_ok_and(|s| s == name) {
            let (start, end) = (entry.value, entry.end);
            into.push(Mention { start, end, settings: None, end_of_settings: end });
        } else if list && entry.holds(src, b'{') {
            // { "weather": { … } } is the pill; { "box": [ … ] } has some in it
            let inner = entries(src, entry.value);
            match inner.iter().find(|e| e.key.as_deref() == Some(name) && e.holds(src, b'{')) {
                Some(own) if inner.len() == 1 => into.push(Mention {
                    start: entry.value,
                    end: entry.end,
                    settings: Some(own.value),
                    end_of_settings: own.end,
                }),
                _ => inner
                    .iter()
                    .filter(|e| e.holds(src, b'['))
                    .for_each(|e| mentions(src, e.value, name, into)),
            }
        } else if !list && (entry.holds(src, b'{') || entry.holds(src, b'[')) {
            mentions(src, entry.value, name, into);
        }
    }
}
