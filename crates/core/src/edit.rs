//! Changes the user's config as text. One value changes at a time, and everything else stays as it is
//! written, such as the comments, the layout and the order. The functions take a text and return a text, and
//! leave reading and writing the file to others.

use crate::{
    Object, config, json_text, layout,
    rows::{self, PillNames},
};
use serde_json::{Value as Json, json};

/// The text that a new config file starts with.
pub const NEW_CONFIG_TEXT: &str =
    "// Your own settings for the bar, over its defaults (config.default.json).\n{\n}\n";

/// Changes a top-level setting. `None` or null removes it.
pub fn set_value(src: &str, key: &str, value: Option<&Json>) -> Option<String> {
    let value = value.filter(|v| !v.is_null());
    let change_text = |src: &str| match value {
        Some(value) => with_key(src, key, &write_lines(value)),
        None => without_key(src, key),
    };
    change_checked(src, change_text, |config| set_or_remove(config, key, value))
}

/// Replaces the rows in "bar" or "monitors". Each entry gets a line of its own.
pub fn set_rows(src: &str, key: &str, value: &Object) -> Option<String> {
    let value = Json::Object(value.clone());
    change_checked(
        src,
        |src| with_key(src, key, &write_rows(&value, 4)),
        |config| set_or_remove(config, key, Some(&value)),
    )
}

/// Changes some values inside an object, such as "look": { "radius": 8 }, one by one. Null removes a value,
/// and the object is removed too if it becomes empty.
pub fn change_object(src: &str, key: &str, changes: &Object) -> Option<String> {
    let change_text = |src: &str| {
        let src = changes.iter().try_fold(src.to_owned(), |src, (name, value)| {
            change_member(&src, key, name, Some(value).filter(|v| !v.is_null()))
        })?;
        let object_entry = find_entry(&src, &[key]);
        if object_entry.is_some_and(|object_entry| {
            object_entry.starts_with(&src, b'{') && read_entries(&src, object_entry.value_start).is_empty()
        }) {
            return without_key(&src, key);
        }
        Some(src)
    };
    change_checked(src, change_text, |config| {
        let mut object = config.get(key).and_then(Json::as_object).cloned().unwrap_or_default();
        changes
            .iter()
            .for_each(|(name, value)| set_or_remove(&mut object, name, Some(value).filter(|v| !v.is_null())));
        let new_object = (!object.is_empty()).then_some(Json::Object(object));
        // The object may not have existed before either. There is nothing to add then.
        set_or_remove(config, key, new_object.as_ref());
    })
}

/// Changes the settings of a pill, wherever it is named in the rows. If `wanted_settings` is given, just the entries
/// with exactly those settings change. If the user has no rows of their own, the default rows are written
/// first. Returns `None` if there is no such entry.
pub fn change_pill(
    src: &str,
    defaults: &str,
    name: &str,
    wanted_settings: Option<&Object>,
    changes: &Object,
) -> Option<String> {
    let src = with_user_bar(src, defaults)?;
    let before = config::read_object(&src).ok()?;
    let pill_mentions = all_mentions(&src, &before, name);
    // Start from the last entry, so that the positions of those before it stay correct.
    let mut edited_text = src.clone();
    let mut has_match = false;
    for pill_mention in pill_mentions.into_iter().rev() {
        let entry_settings = match pill_mention.settings_start {
            Some(settings) => config::read_object(&src[settings..pill_mention.settings_end]).ok()?,
            None => Object::new(),
        };
        if wanted_settings.is_some_and(|settings| layout::settings_of_pill(&entry_settings) != *settings) {
            continue;
        }
        has_match = true;
        let edited = match pill_mention.settings_start {
            Some(settings) => {
                let settings_text = &src[settings..pill_mention.settings_end];
                let new_settings_text =
                    changes.iter().try_fold(settings_text.to_owned(), |settings_text, (key, value)| {
                        change_entry(&settings_text, 0, key, Some(value).filter(|v| !v.is_null()))
                    })?;
                if read_entries(&new_settings_text, 0).is_empty() {
                    // No settings are left, so the entry becomes just the name again.
                    Json::from(name).to_string()
                } else {
                    format!(
                        "{}{new_settings_text}{}",
                        &src[pill_mention.start..settings],
                        &src[pill_mention.settings_end..pill_mention.end]
                    )
                }
            }
            None => {
                let mut new_settings = Object::new();
                changes.iter().for_each(|(key, value)| {
                    set_or_remove(&mut new_settings, key, Some(value).filter(|v| !v.is_null()))
                });
                if new_settings.is_empty() {
                    continue;
                }
                write_inline(&Json::Object(
                    [(name.to_owned(), Json::Object(new_settings))].into_iter().collect(),
                ))
            }
        };
        edited_text.replace_range(pill_mention.start..pill_mention.end, &edited);
    }
    if !has_match {
        return None;
    }
    // Check that nothing but those rows has changed.
    let after = config::read_object(&edited_text).ok()?;
    let without_pill_rows = |config: &Object| {
        let mut config = config.clone();
        let modes = config.get("modes").and_then(|modes| change_mode_bars(modes, |_| Some(Json::Null)));
        set_or_remove(&mut config, "modes", modes.as_ref());
        ["bar", "monitors", "services"].iter().for_each(|key| set_or_remove(&mut config, key, None));
        config
    };
    (without_pill_rows(&before) == without_pill_rows(&after)).then_some(edited_text)
}

/// Renames a setting in a pill's entries that have exactly the settings in `entry_settings`. Only the name of the
/// setting is rewritten.
pub fn rename_setting(
    src: &str,
    name: &str,
    entry_settings: &Object,
    old_name: &str,
    new_name: &str,
) -> Option<String> {
    let config = config::read_object(src).ok()?;
    let mut edited_text = src.to_owned();
    for settings_start in
        all_mentions(src, &config, name).into_iter().rev().filter_map(|mention| mention.settings_start)
    {
        let found_settings =
            config::read_object(&src[settings_start..value_end(src, settings_start)]).ok()?;
        if layout::settings_of_pill(&found_settings) != *entry_settings
            || found_settings.contains_key(new_name)
        {
            continue;
        }
        let setting = read_entries(src, settings_start)
            .into_iter()
            .find(|entry| entry.key.as_deref() == Some(old_name))?;
        let name_end = json_text::string_end(src.as_bytes(), setting.start);
        edited_text.replace_range(setting.start..name_end, &Json::from(new_name).to_string());
    }
    (edited_text != src && config::read_object(&edited_text).is_ok()).then_some(edited_text)
}

/// Finds every place where a pill is named, in the order they are written.
fn all_mentions(src: &str, config: &Object, name: &str) -> Vec<Mention> {
    let mut pill_mentions = Vec::new();
    for key in ["bar", "monitors", "services"] {
        if let Some(part) = find_entry(src, &[key]) {
            find_mentions(src, part.value_start, name, &mut pill_mentions);
        }
    }
    for mode in config.get("modes").and_then(Json::as_object).into_iter().flat_map(Object::keys) {
        if let Some(mode_bar) = find_entry(src, &["modes", mode, "bar"]) {
            find_mentions(src, mode_bar.value_start, name, &mut pill_mentions);
        }
    }
    pill_mentions.sort_by_key(|mention| mention.start);
    pill_mentions
}

/// Whether there is a comment inside the value of a top-level setting.
pub fn has_comments(src: &str, key: &str) -> bool {
    find_entry(src, &[key]).is_some_and(|entry| {
        json_text::blank_out_comments(src, false)[entry.value_start..entry.end]
            != src[entry.value_start..entry.end]
    })
}

/// Returns the line number of the pill's first entry with exactly these settings.
pub fn line_of_entry(src: &str, name: &str, entry_settings: &Object) -> Option<usize> {
    let config = config::read_object(src).ok()?;
    let pill_mention = all_mentions(src, &config, name).into_iter().find(|mention| {
        let found_settings =
            mention.settings_start.map(|settings| config::read_object(&src[settings..mention.settings_end]));
        found_settings.map_or_else(
            || entry_settings.is_empty(),
            |found_settings| {
                found_settings.is_ok_and(|found| layout::settings_of_pill(&found) == *entry_settings)
            },
        )
    })?;
    Some(src[..pill_mention.start].matches('\n').count() + 1)
}

/// Writes the default bar into the config if it has none. A change to one row needs all the rows to be there,
/// because the user's "bar" replaces the default one as a whole.
fn with_user_bar(src: &str, defaults: &str) -> Option<String> {
    if find_entry(src, &["bar"]).is_some() {
        return Some(src.to_owned());
    }
    let default_bar = find_entry(defaults, &["bar"])?;
    with_key(src, "bar", &defaults[default_bar.value_start..default_bar.end])
}

/// Adds a pill last in a row. `row` is the path to it, such as "bar", "right" or "modes", "game", "bar",
/// "left". The rest of the row stays as it is written. If the config has the rows only from the defaults,
/// they are written first. `all_settings` is the whole config with the defaults. Returns `None` if there is no such
/// row.
pub fn add_pill(
    src: &str,
    defaults: &str,
    all_settings: &Object,
    row: &[&str],
    name: &str,
) -> Option<String> {
    add_entry(src, defaults, all_settings, row, &name.into())
}

/// Does the same as `add_pill` with a complete entry, which is a pill's name or an object with its settings.
pub fn add_entry(
    src: &str,
    defaults: &str,
    all_settings: &Object,
    row: &[&str],
    new_entry: &Json,
) -> Option<String> {
    add_entry_text(src, defaults, all_settings, row, new_entry, &write_inline(new_entry))
}

/// Moves a pill that is written beside the bar into a row, last in it. Its settings are copied as they are
/// written. If it is a list, each item becomes an entry.
pub fn move_into_row(
    src: &str,
    defaults: &str,
    all_settings: &Object,
    row: &[&str],
    name: &str,
) -> Option<String> {
    let top_entries = read_entries(src, object_start(src)?);
    let pill_index = top_entries.iter().position(|entry| entry.key.as_deref() == Some(name))?;
    let settings_texts = if top_entries[pill_index].starts_with(src, b'[') {
        read_entries(src, top_entries[pill_index].value_start)
            .into_iter()
            .map(|entry| &src[entry.value_start..entry.end])
            .collect()
    } else {
        vec![&src[top_entries[pill_index].value_start..top_entries[pill_index].end]]
    };
    settings_texts.into_iter().try_fold(
        without_entry_keep_comments(src, &top_entries, pill_index),
        |edited_text, text| {
            let entry_settings = config::read_object(text).ok()?;
            let new_entry = json!({ name: entry_settings });
            add_entry_text(
                &edited_text,
                defaults,
                all_settings,
                row,
                &new_entry,
                &format!("{{ {}: {text} }}", Json::from(name)),
            )
        },
    )
}

/// Adds an entry to a row. `text` is the entry as it is written into the file.
fn add_entry_text(
    src: &str,
    defaults: &str,
    all_settings: &Object,
    row: &[&str],
    new_entry: &Json,
    text: &str,
) -> Option<String> {
    let (row_name, outer_keys) = row.split_last()?;
    let src = match *row {
        ["bar", ..] => with_user_bar(src, defaults)?,
        [first, second, ..] if find_entry(src, &[first, second]).is_none() => {
            change_member(src, first, second, Some(all_settings.get(first)?.get(second)?))?
        }
        _ => src.to_owned(),
    };
    let change_text = |src: &str| {
        let existing_depth = (1..=row.len()).rev().find(|depth| find_entry(src, &row[..*depth]).is_some())?;
        let innermost = find_entry(src, &row[..existing_depth])?;
        if existing_depth == row.len() {
            return innermost
                .starts_with(src, b'[')
                .then(|| with_last_item(src, innermost.value_start, text));
        }
        // The row doesn't exist yet, or not even the bar that it is on.
        let (missing_key, inner_keys) = row[existing_depth..].split_first()?;
        let new_value = inner_keys.iter().rev().fold(json!([new_entry]), |inner, key| json!({ *key: inner }));
        innermost
            .starts_with(src, b'{')
            .then(|| change_entry(src, innermost.value_start, missing_key, Some(&new_value)))?
    };
    change_checked(&src, change_text, |config| {
        let row_owner = outer_keys
            .iter()
            .try_fold(config, |object, key| object.entry(*key).or_insert_with(|| json!({})).as_object_mut());
        let row_entries = row_owner.map(|object| object.entry(*row_name).or_insert_with(|| json!([])));
        row_entries
            .and_then(Json::as_array_mut)
            .into_iter()
            .for_each(|list| list.push(with_whole_numbers(new_entry)));
    })
}

/// Removes a pill everywhere: from the bar, from the bars that screens and modes have of their own, and from
/// the services. `all_settings` is the whole config with the defaults.
pub fn remove_pill(src: &str, all_settings: &Object, name: &str) -> Option<String> {
    let (pill_names, no_names) = (PillNames::from([name.to_owned()]), PillNames::new());
    let without_pill = |rows: &Json| {
        rows.as_object().map(|rows| Json::from(rows::rows_with_only(rows, &no_names, &pill_names)))
    };
    let mut edited_text = src.to_owned();
    for key in ["bar", "monitors", "modes"] {
        let Some(rows) = all_settings.get(key) else { continue };
        let remaining =
            if key == "modes" { change_mode_bars(rows, without_pill) } else { without_pill(rows) };
        if let Some(Json::Object(remaining)) = remaining.filter(|remaining| remaining != rows) {
            edited_text = self::set_rows(&edited_text, key, &remaining)?;
        }
    }
    let remaining_services = layout::with_service(all_settings, name, None);
    if remaining_services.as_ref() != all_settings.get("services") {
        edited_text = set_value(&edited_text, "services", remaining_services.as_ref())?;
    }
    Some(edited_text)
}

/// Removes the pill's entry that has exactly these settings, from one row or from every row that it is in.
/// Only the entry's own text is removed, and its box if it was alone in it. Comments stay. Also returns the
/// entry as it was. Returns `None` if there is no such entry.
pub fn remove_entry(
    src: &str,
    name: &str,
    entry_settings: &Object,
    row: Option<&str>,
) -> Option<(String, Json)> {
    let before = config::read_object(src).ok()?;
    let places =
        row.map_or_else(|| rows::rows_with_entry(&before, name, entry_settings), |row| vec![row.into()]);
    let (mut edited_text, mut removed_entry) = (src.to_owned(), None);
    for place in places {
        let path: Vec<_> = place.split('/').collect();
        while let Some(row_entry) = find_entry(&edited_text, &path) {
            let Some((remaining_text, entry)) =
                cut_entry(&edited_text, row_entry.value_start, name, entry_settings)
            else {
                break;
            };
            (edited_text, removed_entry) = (remaining_text, Some(entry));
            if row.is_some() {
                break;
            }
        }
    }
    let after = config::read_object(&edited_text).ok()?;
    let without_entry = |config: &Object| {
        let mut config = config.clone();
        for key in ["bar", "monitors", "modes"] {
            let Some(rows) = config.get(key) else { continue };
            let remove_from_rows = |rows: &Json| Some(rows::without_entry(rows, name, entry_settings));
            let remaining = if key == "modes" {
                change_mode_bars(rows, remove_from_rows)
            } else {
                remove_from_rows(rows)
            };
            set_or_remove(&mut config, key, remaining.as_ref());
        }
        config
    };
    removed_entry
        .filter(|_| without_entry(&before) == without_entry(&after))
        .map(|entry| (edited_text, entry))
}

/// Removes the first such entry from the list at `list_start`, or from a box in it.
fn cut_entry(src: &str, list_start: usize, name: &str, entry_settings: &Object) -> Option<(String, Json)> {
    if src.as_bytes().get(list_start) != Some(&b'[') {
        return None;
    }
    let list_entries = read_entries(src, list_start);
    for (index, list_entry) in list_entries.iter().enumerate() {
        let entry_text = &src[list_entry.value_start..list_entry.end];
        if !list_entry.starts_with(src, b'{') {
            if entry_settings.is_empty()
                && serde_json::from_str::<String>(entry_text).is_ok_and(|pill_name| pill_name == name)
            {
                return Some((without_entry_keep_comments(src, &list_entries, index), name.into()));
            }
            continue;
        }
        let entry = config::read_object(entry_text).ok()?;
        let found_settings = entry.get(name).and_then(Json::as_object).filter(|_| entry.len() == 1);
        if let Some(found_settings) = found_settings {
            if layout::settings_of_pill(found_settings) == *entry_settings {
                return Some((without_entry_keep_comments(src, &list_entries, index), Json::Object(entry)));
            }
            continue;
        }
        let box_entries = read_entries(src, list_entry.value_start);
        for (box_index, box_list) in box_entries.iter().enumerate() {
            let Some((remaining_text, removed_entry)) =
                cut_entry(src, box_list.value_start, name, entry_settings)
            else {
                continue;
            };
            if !read_entries(&remaining_text, box_list.value_start).is_empty() {
                return Some((remaining_text, removed_entry));
            }
            let has_other_rows = |(other_index, box_entry): (usize, &JsonMember)| {
                other_index != box_index
                    && (box_entry.starts_with(src, b'[') || box_entry.starts_with(src, b'{'))
            };
            let is_shared = box_entries.iter().enumerate().any(has_other_rows);
            return Some((
                if is_shared {
                    without_entry_keep_comments(src, &box_entries, box_index)
                } else {
                    without_entry_keep_comments(src, &list_entries, index)
                },
                removed_entry,
            ));
        }
    }
    None
}

/// Removes one entry, but keeps every comment.
fn without_entry_keep_comments(src: &str, siblings: &[JsonMember], index: usize) -> String {
    let removed = &siblings[index];
    let (mut start, mut end) = (removed.start, removed.comma.map_or(removed.end, |comma| comma + 1));
    let first_line = line_start(src, start);
    if src[first_line..start].trim().is_empty() && src[end..line_end(src, end)].trim().is_empty() {
        (start, end) = (first_line, (line_end(src, end) + 1).min(src.len()));
    } else {
        end += src[end..].len() - src[end..].trim_start_matches([' ', '\t']).len();
    }
    let mut remaining_text = format!("{}{}", &src[..start], &src[end..]);
    if removed.comma.is_none()
        && let Some(comma) = index.checked_sub(1).and_then(|before| siblings[before].comma)
    {
        remaining_text.remove(comma);
    }
    remaining_text
}

/// Changes the bars that modes have, and nothing else in the modes. Other parts may contain the same name,
/// because the app that a mode is for can be called the same as a pill.
fn change_mode_bars(modes: &Json, changed_bar: impl Fn(&Json) -> Option<Json>) -> Option<Json> {
    let mut changed_modes = modes.clone();
    for mode in changed_modes.as_object_mut()?.values_mut() {
        if let Some(bar) = mode.get_mut("bar")
            && let Some(new_bar) = changed_bar(bar)
        {
            *bar = new_bar;
        }
    }
    Some(changed_modes)
}

/// Makes a change, and returns the result only if it did exactly what was expected. A mistake in this code
/// must not reach the user's file.
fn change_checked(
    src: &str,
    change_text: impl FnOnce(&str) -> Option<String>,
    change_expected: impl FnOnce(&mut Object),
) -> Option<String> {
    let mut expected_config = config::read_object(src).ok()?;
    let edited_text = change_text(src)?;
    change_expected(&mut expected_config);
    // Compare the numbers by value, because the file may have 90.0.
    let normalized = |config: Object| with_whole_numbers(&Json::Object(config));
    let is_as_expected = config::read_object(&edited_text)
        .is_ok_and(|edited_config| normalized(edited_config) == normalized(expected_config));
    if !is_as_expected {
        log::error!("a change to the config would have done something else, so it isn't made");
    }
    is_as_expected.then_some(edited_text)
}

/// Writes numbers without decimals as whole numbers. Otherwise, 90 and 90.0 wouldn't be equal in a
/// comparison.
pub(crate) fn with_whole_numbers(value: &Json) -> Json {
    match value {
        Json::Number(n) => match n.as_f64().filter(|n| n.fract() == 0.0 && n.abs() < 1e15) {
            Some(n) => Json::from(n as i64),
            None => value.clone(),
        },
        Json::Array(items) => items.iter().map(with_whole_numbers).collect(),
        Json::Object(members) => {
            members.iter().map(|(key, v)| (key.clone(), with_whole_numbers(v))).collect()
        }
        _ => value.clone(),
    }
}

fn set_or_remove(object: &mut Object, key: &str, value: Option<&Json>) {
    match value {
        Some(value) => _ = object.insert(key.into(), with_whole_numbers(value)),
        None => _ = object.shift_remove(key),
    }
}

/// Returns the comments of each entry in a top-level object: the lines directly above it, and the comment
/// after it on the same line.
pub fn comments(src: &str, key: &str) -> Vec<(String, Vec<String>)> {
    let Some(object_entry) = find_entry(src, &[key]) else { return Vec::new() };
    let comment_text = |line: &str| line.trim().strip_prefix("//").map(|c| c.trim().to_owned());
    let entry_comments = |entry: JsonMember| {
        let line_start = src[..entry.start].rfind('\n').map_or(0, |i| i + 1);
        let mut lines: Vec<_> = src[..line_start].lines().rev().map_while(comment_text).collect();
        lines.reverse();
        let rest_of_line = src[entry.end..].lines().next().unwrap_or_default();
        lines.extend(rest_of_line.find("//").and_then(|i| comment_text(&rest_of_line[i..])));
        Some((entry.key?, lines))
    };
    read_entries(src, object_entry.value_start).into_iter().filter_map(entry_comments).collect()
}

// ── writing ──

/// Writes a value on one line, in the style of the config: `{ "a": ["b", 1] }`.
fn write_inline(value: &Json) -> String {
    match value {
        Json::Array(items) => format!("[{}]", items.iter().map(write_inline).collect::<Vec<_>>().join(", ")),
        Json::Object(members) if members.is_empty() => "{}".into(),
        Json::Object(members) => {
            let member_texts =
                members.iter().map(|(key, v)| format!("{}: {}", Json::from(key.as_str()), write_inline(v)));
            format!("{{ {} }}", member_texts.collect::<Vec<_>>().join(", "))
        }
        _ => with_whole_numbers(value).to_string(),
    }
}

/// Writes a list of objects or lists with one line for each, and anything else on one line.
fn write_lines(value: &Json) -> String {
    match value
        .as_array()
        .filter(|items| !items.is_empty() && items.iter().all(|v| v.is_object() || v.is_array()))
    {
        Some(items) => {
            let lines: Vec<_> = items.iter().map(|v| format!("        {}", write_inline(v))).collect();
            format!("[\n{}\n    ]", lines.join(",\n"))
        }
        None => write_inline(value),
    }
}

/// Writes a value that has rows in it with a line for each entry, however deep the rows are.
fn write_rows(value: &Json, indent: usize) -> String {
    let padding = " ".repeat(indent);
    let bracketed = |open: char, items: Vec<String>, close: char| match items.is_empty() {
        true => format!("{open}{close}"),
        false => {
            let lines: Vec<_> = items.iter().map(|item| format!("{padding}    {item}")).collect();
            format!("{open}\n{}\n{padding}{close}", lines.join(",\n"))
        }
    };
    match value {
        Json::Array(row) => bracketed('[', row.iter().map(write_inline).collect(), ']'),
        Json::Object(members) => {
            let write_member = |(key, v): (&String, &Json)| {
                format!("{}: {}", Json::from(key.as_str()), write_rows(v, indent + 4))
            };
            bracketed('{', members.iter().map(write_member).collect(), '}')
        }
        _ => write_inline(value),
    }
}

// ── changing ──

fn with_key(src: &str, key: &str, json: &str) -> Option<String> {
    if let Some(old_entry) = find_entry(src, &[key]) {
        return Some(format!("{}{json}{}", &src[..old_entry.value_start], &src[old_entry.end..]));
    }
    let object_start = object_start(src)?;
    let comma = if read_entries(src, object_start).is_empty() { "" } else { "," };
    let key = Json::from(key);
    Some(format!("{}\n    {key}: {json}{comma}{}", &src[..=object_start], &src[object_start + 1..]))
}

fn without_key(src: &str, key: &str) -> Option<String> {
    let object_start = object_start(src)?;
    let top_entries = read_entries(src, object_start);
    match top_entries.iter().position(|e| e.key.as_deref() == Some(key)) {
        None => Some(src.into()),
        Some(_) if top_entries.len() == 1 => {
            Some(format!("{}{{\n}}{}", &src[..object_start], &src[value_end(src, object_start)..]))
        }
        Some(index) => Some(without_entry_and_comment(src, &top_entries, index)),
    }
}

fn change_member(src: &str, key: &str, name: &str, value: Option<&Json>) -> Option<String> {
    match find_entry(src, &[key]).filter(|entry| entry.starts_with(src, b'{')) {
        Some(object_entry) => change_entry(src, object_entry.value_start, name, value),
        None => match value {
            Some(value) => {
                with_key(src, key, &format!("{{ {}: {} }}", Json::from(name), write_inline(value)))
            }
            None => Some(src.into()),
        },
    }
}

/// Changes, adds or removes an entry in the object at `object_start`.
fn change_entry(src: &str, object_start: usize, name: &str, value: Option<&Json>) -> Option<String> {
    let members = read_entries(src, object_start);
    let member_index = members.iter().position(|e| e.key.as_deref() == Some(name));
    let object_end = value_end(src, object_start);
    Some(match (value, member_index) {
        (None, None) => src.into(),
        (None, Some(_)) if members.len() == 1 => {
            format!("{}{{}}{}", &src[..object_start], &src[object_end..])
        }
        (None, Some(index)) => without_entry_and_comment(src, &members, index),
        (Some(value), Some(index)) => format!(
            "{}{}{}",
            &src[..members[index].value_start],
            write_inline(value),
            &src[members[index].end..]
        ),
        (Some(value), None) => {
            let member_text = format!("{}: {}", Json::from(name), write_inline(value));
            match members.last() {
                Some(last) => format!("{}, {member_text}{}", &src[..last.end], &src[last.end..]),
                None => format!("{}{{ {member_text} }}{}", &src[..object_start], &src[object_end..]),
            }
        }
    })
}

fn line_start(src: &str, position: usize) -> usize {
    src[..position].rfind('\n').map_or(0, |i| i + 1)
}

fn line_end(src: &str, position: usize) -> usize {
    src[position..].find('\n').map_or(src.len(), |i| position + i)
}

/// Adds an item to the list at `list_start`. It gets a line of its own if the last item has one.
fn with_last_item(src: &str, list_start: usize, json: &str) -> String {
    let items = read_entries(src, list_start);
    let Some(last) = items.last() else {
        return format!("{}[{json}]{}", &src[..list_start], &src[value_end(src, list_start)..]);
    };
    let indent = &src[line_start(src, last.start)..last.start];
    let rest_start = last.comma.map_or(last.end, |comma| comma + 1);
    let end_of_line = line_end(src, rest_start);
    let rest_of_line = &src[rest_start..end_of_line];
    if indent.trim().is_empty() && (rest_of_line.trim().is_empty() || rest_of_line.trim().starts_with("//")) {
        return format!("{},{rest_of_line}\n{indent}{json}{}", &src[..last.end], &src[end_of_line..]);
    }
    format!("{}, {json}{}", &src[..last.end], &src[rest_start..])
}

/// Removes one entry and a comma. If the entry has its lines for itself, they are removed as a whole,
/// together with the comment directly above. Otherwise only the entry is removed.
fn without_entry_and_comment(src: &str, siblings: &[JsonMember], index: usize) -> String {
    let removed = &siblings[index];
    let Some(comma) = removed.comma else {
        let rest_of_line = &src[removed.end..line_end(src, removed.end)];
        let end = if rest_of_line.trim().is_empty() { line_end(src, removed.end) } else { removed.end };
        // The last entry has no comma after it, so the comma before it is removed.
        let removed_start = siblings[..index].last().and_then(|e| e.comma).unwrap_or(removed.start);
        return format!("{}{}", &src[..removed_start], &src[end..]);
    };
    let rest_start = comma + 1;
    let mut first_line = line_start(src, removed.start);
    let ends_line = src[rest_start..line_end(src, rest_start)].trim().is_empty();
    if ends_line && src[first_line..removed.start].trim().is_empty() {
        while first_line > 0 {
            let line_above = line_start(src, first_line - 1);
            if !src[line_above..first_line].trim().starts_with("//") {
                break;
            }
            first_line = line_above;
        }
        return format!("{}{}", &src[..first_line], &src[(line_end(src, rest_start) + 1).min(src.len())..]);
    }
    let is_blank = |c: char| c == ' ' || c == '\t';
    if ends_line {
        return format!("{}{}", src[..removed.start].trim_end_matches(is_blank), &src[rest_start..]);
    }
    format!("{}{}", &src[..removed.start], src[rest_start..].trim_start_matches(is_blank))
}

// ── finding ──

#[derive(Debug)]
struct JsonMember {
    key: Option<String>,
    /// Where the entry starts, which is at its key in an object.
    start: usize,
    value_start: usize,
    end: usize,
    /// Where the comma after the entry is, if it has one.
    comma: Option<usize>,
}

impl JsonMember {
    fn starts_with(&self, src: &str, bracket: u8) -> bool {
        src.as_bytes().get(self.value_start) == Some(&bracket)
    }
}

/// Finds the outermost "{".
fn object_start(src: &str) -> Option<usize> {
    let blanked_text = json_text::blank_out_comments(src, false);
    let position = blanked_text.find(|c: char| !c.is_whitespace())?;
    (blanked_text.as_bytes()[position] == b'{').then_some(position)
}

/// Finds a key inside other keys.
fn find_entry(src: &str, path: &[&str]) -> Option<JsonMember> {
    let mut container_start = object_start(src)?;
    let mut found_entry = None;
    for key in path {
        let entry =
            read_entries(src, container_start).into_iter().find(|e| e.key.as_deref() == Some(*key))?;
        container_start = entry.value_start;
        found_entry = Some(entry);
    }
    found_entry
}

/// Lists what is in the object or list at `container_start`.
fn read_entries(src: &str, container_start: usize) -> Vec<JsonMember> {
    let blanked_text = json_text::blank_out_comments(src, false);
    let bytes = blanked_text.as_bytes();
    let skip_spaces = |mut i: usize| {
        while bytes.get(i).is_some_and(u8::is_ascii_whitespace) {
            i += 1;
        }
        i
    };
    let mut found_entries = Vec::new();
    let Some(is_object) = bytes.get(container_start).filter(|b| matches!(b, b'{' | b'[')).map(|b| *b == b'{')
    else {
        return found_entries;
    };
    let mut i = skip_spaces(container_start + 1);
    while i < bytes.len() && !matches!(bytes[i], b'}' | b']') {
        let start = i;
        let mut key = None;
        if is_object {
            let key_end = json_text::string_end(bytes, i);
            key = serde_json::from_str(&blanked_text[i..key_end]).ok();
            i = skip_spaces(skip_spaces(key_end) + 1);
        }
        let (value_start, end) = (i, find_value_end(bytes, i));
        let after_value = skip_spaces(end);
        let comma = (bytes.get(after_value) == Some(&b',')).then_some(after_value);
        found_entries.push(JsonMember { key, start, value_start, end, comma });
        // Stop if there is no progress, so that a text that makes no sense can't cause an endless loop.
        let next_start = comma.map_or(after_value, |c| skip_spaces(c + 1));
        if next_start <= start || comma.is_none() {
            break;
        }
        i = next_start;
    }
    found_entries
}

fn value_end(src: &str, value_start: usize) -> usize {
    find_value_end(json_text::blank_out_comments(src, false).as_bytes(), value_start)
}

/// Returns the end of the value that starts at `value_start`.
fn find_value_end(bytes: &[u8], value_start: usize) -> usize {
    let mut i = value_start;
    let mut depth = 0_usize;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                i = json_text::string_end(bytes, i);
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

/// A place where a pill is named in a row.
#[derive(Debug)]
struct Mention {
    start: usize,
    end: usize,
    /// Where the object with its settings starts, if it has one.
    settings_start: Option<usize>,
    settings_end: usize,
}

fn find_mentions(src: &str, container_start: usize, name: &str, found_mentions: &mut Vec<Mention>) {
    let is_list = src.as_bytes().get(container_start) == Some(&b'[');
    for entry in read_entries(src, container_start) {
        let value_text = &src[entry.value_start..entry.end];
        if is_list && serde_json::from_str::<String>(value_text).is_ok_and(|s| s == name) {
            let (start, end) = (entry.value_start, entry.end);
            found_mentions.push(Mention { start, end, settings_start: None, settings_end: end });
        } else if is_list && entry.starts_with(src, b'{') {
            // { "weather": { … } } is the pill itself, but { "box": [ … ] } is a box that may contain it.
            let members = read_entries(src, entry.value_start);
            match members.iter().find(|e| e.key.as_deref() == Some(name) && e.starts_with(src, b'{')) {
                Some(settings) if members.len() == 1 => found_mentions.push(Mention {
                    start: entry.value_start,
                    end: entry.end,
                    settings_start: Some(settings.value_start),
                    settings_end: settings.end,
                }),
                _ => members
                    .iter()
                    .filter(|e| e.starts_with(src, b'['))
                    .for_each(|e| find_mentions(src, e.value_start, name, found_mentions)),
            }
        } else if !is_list && (entry.starts_with(src, b'{') || entry.starts_with(src, b'[')) {
            find_mentions(src, entry.value_start, name, found_mentions);
        }
    }
}
