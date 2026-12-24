//! The page with each pill's own settings, which are described in the pill's `<Name>Config.json` and its
//! language files.

use crate::{
    Got,
    parts::{bold_accent, button, choice, column, faint, field, heading, line, row, stated, toggle},
};
use ostrobar_pill::Texts;
use ostrobar_protocol::node::Node;
use serde::Deserialize;
use serde_json::{Map, Value as Json, json};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pill {
    pub pill: String,
    pub instance: String,
    pub title: String,
    opens: bool,
    opens_as: Option<String>,
    side_text: Option<bool>,
    settings: Vec<Setting>,
    extras: Vec<Extra>,
    /// Whether the pill is told where the bar is, that is, the user's location.
    pub told: bool,
    /// What the pill stores about the user, in words. Empty if it stores nothing.
    pub keeps: String,
    /// The services that the pill gives without being on the bar, or empty if it has none. `kept` is whether
    /// it is kept running for them.
    gives: String,
    kept: bool,
    on_the_bar: bool,
    /// The setting that tells the instances apart, if the pill can be on the bar several times.
    pub several: Option<String>,
    /// The rows that the pill is in, such as "bar/right".
    pub places: Vec<String>,
}

/// A pill that isn't in use: it is on no bar, and isn't kept for its services.
#[derive(Debug, Deserialize)]
pub struct Other {
    pill: String,
    title: String,
    about: String,
    gives: String,
    needs: Vec<String>,
    installed: bool,
}

/// A bar that a pill can be put on.
#[derive(Debug, Clone, Deserialize)]
pub struct Bar {
    at: String,
    screen: Option<String>,
    mode: Option<String>,
    edge: String,
    rows: Vec<String>,
}

/// A pill that the user has begun to add.
#[derive(Debug)]
pub struct Adding {
    pub pill: String,
    /// The `at` of the bar that the pill will be on, once the user has chosen it.
    pub bar: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Setting {
    key: String,
    name: String,
    note: String,
    kind: String,
    value: Json,
    default: Json,
    /// Whether the user has set it.
    own: bool,
    options: Vec<Choice>,
}

#[derive(Debug, Deserialize)]
struct Choice {
    value: String,
    name: String,
    note: String,
}

#[derive(Debug, Deserialize)]
struct Extra {
    id: String,
    says: String,
    on: bool,
}

/// The action whose typed value wasn't valid, if any.
pub type Wrong = Option<String>;

impl Pill {
    fn text(&self, key: &str) -> &str {
        let its = self.settings.iter().find(|setting| setting.key == key);
        its.and_then(|setting| setting.value.as_str()).unwrap_or_default()
    }

    /// Returns the setting that tells this instance apart, in the form it has in the pill's entry. It is an
    /// empty object if the entry doesn't have one.
    pub fn id(&self) -> Json {
        let its =
            self.settings.iter().find(|setting| Some(&setting.key) == self.several.as_ref() && setting.own);
        its.map_or_else(|| json!({}), |its| json!({ &its.key: its.value }))
    }

    /// Returns the name of one of several instances: the name the user has given it, or otherwise its id.
    fn name(&self) -> String {
        let id = self.several.as_deref().map(|key| self.text(key)).unwrap_or_default();
        let named = [self.text("name"), id].into_iter().find(|name| !name.is_empty());
        named.unwrap_or(&self.title).to_owned()
    }

    /// Whether the setting `key` can have the value `id`. The setting that tells the instances apart can't be
    /// empty or the same as another instance's.
    pub fn may_be(&self, key: &str, id: &str, pills: &[Self]) -> bool {
        let others = pills.iter().filter(|one| one.pill == self.pill && one.instance != self.instance);
        self.several.as_deref() != Some(key)
            || !id.is_empty() && others.into_iter().all(|one| one.text(key) != id)
    }

    /// Returns the value to write for `key`, from what the user chose or typed. Returns None if it isn't
    /// valid.
    pub fn read(&self, key: &str, said: &Json) -> Option<Json> {
        let Some(text) = said.as_str() else { return Some(said.clone()) };
        let Some(setting) = self.settings.iter().find(|s| s.key == key) else {
            return Some(if text.is_empty() { Json::Null } else { json!(text) });
        };
        let number = |text: &str| text.trim().replace(',', ".").parse::<f64>().ok().filter(|n| n.is_finite());
        match setting.kind.as_str() {
            "text" => Some(json!(text.trim())),
            // If nothing is typed, the setting goes back to its default.
            _ if text.trim().is_empty() => Some(Json::Null),
            "number" => number(text).map(|n| json!(n)),
            "list" => {
                let parts = text.split(',').map(str::trim).filter(|p| !p.is_empty());
                if setting.numbers() {
                    parts.map(|p| number(p).map(|n| json!(n))).collect()
                } else {
                    Some(parts.collect())
                }
            }
            _ => None,
        }
    }
}

impl Setting {
    fn numbers(&self) -> bool {
        self.default.as_array().is_some_and(|all| all.iter().any(Json::is_number))
    }

    /// Whether the setting is too complex for a line of text, such as a place or a list of places.
    fn is_records(&self) -> bool {
        let deep = |v: &Json| {
            v.as_array().is_some_and(|all| all.iter().any(|one| one.is_object() || one.is_array()))
        };
        self.kind == "object" || deep(&self.default) || deep(&self.value)
    }
}

/// Returns a value as text, for a field or only to be shown.
fn shown(value: &Json) -> String {
    match value {
        Json::Null => String::new(),
        Json::String(text) => text.clone(),
        Json::Array(all) => all.iter().map(shown).collect::<Vec<_>>().join(", "),
        Json::Object(all) => {
            all.get("name").and_then(Json::as_str).map_or_else(|| value.to_string(), Into::into)
        }
        _ => value.to_string(),
    }
}

/// Builds the page. Each pill has a row, and the chosen one has its settings below it.
pub fn page(got: &Got, words: &Texts, now: &Doing) -> Node {
    let Doing { chosen, wrong, adding, .. } = *now;
    let mut all = Vec::new();
    all.extend(now.failed.then(|| crate::parts::small_text(words.t("it_wasn_t_saved", &[]), "urgent")));
    for pill in &got.pills {
        if pill.several.is_some() {
            let is_first =
                got.pills.iter().find(|p| p.pill == pill.pill).is_some_and(|p| p.instance == pill.instance);
            all.extend(is_first.then(|| each(pill, got, words, now)).into_iter().flatten());
            continue;
        }
        let open = chosen == Some(pill.instance.as_str());
        // If there are several of the same pill, the settings that the user has changed show which one it is.
        let several = got.pills.iter().filter(|p| p.pill == pill.pill).count() > 1;
        let own = pill.settings.iter().filter(|s| several && s.own).map(|s| shown(&s.value));
        let only = (!pill.on_the_bar).then(|| words.t("background_services_only_not_on_the", &[]));
        let own = own.chain(only).collect::<Vec<_>>().join(", ");
        let icon = if open { "minus" } else { "plus" };
        all.push(row(&pill.title, own, icon, format!("pill:{}", pill.instance)));
        if open {
            let its = column(1.5, settings(pill, several, words, wrong));
            all.push(its.id(format!("its {}", pill.instance)));
        }
    }
    if all.is_empty() {
        all.push(faint(words.t("no_pill_on_the_bar_has", &[])));
    }
    if !got.others.is_empty() {
        all.push(heading(words.t("more_pills", &[])).id("more"));
        let its = |one: &Other| adding.filter(|adding| adding.pill == one.pill);
        all.extend(got.others.iter().map(|one| other(one, words, &got.bars, its(one))));
    }
    column(1.0, all)
}

/// What the user is doing on the page.
#[derive(Debug, Clone, Copy)]
pub struct Doing<'a> {
    pub chosen: Option<&'a str>,
    pub wrong: &'a Wrong,
    pub adding: Option<&'a Adding>,
    /// The instance that is about to be removed, while the user is asked about it.
    pub removing: Option<&'a str>,
    /// Whether the last change failed.
    pub failed: bool,
}

/// Returns the rows that a pill can be moved to, each with its path and name. `now` is the row it is in. The
/// last choice, with an empty path, is nowhere.
fn rows(got: &Got, words: &Texts, now: &str) -> Vec<(String, String)> {
    let is_in = |bar: &Bar| now.strip_prefix(&bar.at).is_some_and(|row| row.starts_with('/'));
    let bars: Vec<_> = got.bars.iter().filter(|bar| bar.mode.is_none() || is_in(bar)).collect();
    let mut all = Vec::new();
    for bar in &bars {
        for row in &bar.rows {
            let name = words.t(row_name(row), &[]);
            let name = if bars.len() > 1 { format!("{} · {name}", bar.name(words)) } else { name };
            all.push((format!("{}/{row}", bar.at), name));
        }
    }
    all.push((String::new(), words.t("nowhere", &[])));
    all
}

/// Builds the row for a pill that can be on the bar several times. When it is open, each instance has a
/// section with its place and its settings, and there is a button to add another.
fn each(first: &Pill, got: &Got, words: &Texts, now: &Doing) -> Vec<Node> {
    let t = |key: &str| words.t(key, &[]);
    let its: Vec<_> = got.pills.iter().filter(|one| one.pill == first.pill).collect();
    let open = now.chosen == Some(first.pill.as_str());
    let names = its.iter().map(|one| one.name()).collect::<Vec<_>>().join(", ");
    let icon = if open { "minus" } else { "plus" };
    let mut all = vec![row(&first.title, names, icon, format!("pill:{}", first.pill))];
    if !open {
        return all;
    }
    // A mode's bar is only there while the mode is on, so a pill that is added to it would be out of sight.
    let bars: Vec<_> = got.bars.iter().filter(|bar| bar.mode.is_none()).cloned().collect();
    match now.adding.filter(|adding| adding.pill == first.pill) {
        Some(adding) => all.extend(where_to(&first.pill, &first.title, "placeNew:", words, &bars, adding)),
        None => {
            let action = format!("add:{}", first.pill);
            all.push(line(0.0, vec![button(t("add_one"), "plus", &action).id(action)]));
        }
    }
    for one in &its {
        let (name, removing) = (one.name(), format!("removing:{}", one.instance));
        let asks = now.removing == Some(one.instance.as_str());
        let mut title = vec![bold_accent(name.clone()).grow()];
        if !asks {
            let says = words.t("remove_this", &[("name", name.as_str().into())]);
            title.push(button(t("remove"), "minus", &removing).spoken(says).id(removing.clone()));
        }
        let mut section = vec![line(1.0, title)];
        section.extend(one.places.iter().map(|at| {
            let action = format!("place:{}:{at}", one.instance);
            choice(t("its_place"), rows(got, words, at), at, &action)
        }));
        if asks {
            let why = words.t("it_needs_a_place", &[("name", name.as_str().into())]);
            // This button has the id of the one that was pressed, so the keyboard focus stays there, and a
            // screen reader says why the user is asked.
            let keep = button(t("keep_it"), "", "removing:").spoken(format!("{why} {}", t("keep_it")));
            let remove = button(t("remove_it_anyway"), "minus", &format!("unplace:{}", one.instance));
            section.push(crate::parts::small_text(why, "urgent"));
            section.push(line(1.0, vec![keep.id(removing), remove]));
        }
        section.extend(one.settings.iter().map(|s| {
            let is_id = one.several.as_ref() == Some(&s.key);
            setting(s, is_id, words, &format!("own:{}:{}", one.instance, s.key), now.wrong)
        }));
        all.push(column(1.0, section).id(format!("its {}", one.instance)));
    }
    all
}

fn other(one: &Other, words: &Texts, bars: &[Bar], adding: Option<&Adding>) -> Node {
    let t = |key: &str| words.t(key, &[]);
    let (sign, state) = if one.installed { ("✓", "downloaded") } else { ("↓", "not_downloaded") };
    let title = stated(bold_accent(one.title.clone()), &one.title, sign, &t(state), one.installed);
    let mut about = vec![faint(one.about.clone())];
    if !one.gives.is_empty() {
        about.push(faint(words.t("background_services_2", &[("service", one.gives.as_str().into())])));
    }
    if !one.needs.is_empty() {
        about.push(faint(words.t("needs", &[("needs", one.needs.join(", ").into())])));
    }
    let mut all = vec![title];
    all.extend(about);
    all.extend(match adding {
        Some(adding) => where_to(&one.pill, &one.title, "setUp:add/", words, bars, adding),
        None => vec![line(1.0, ways(one, words))],
    });
    column(0.5, all).id(format!("other {}", one.pill))
}

fn ways(one: &Other, words: &Texts) -> Vec<Node> {
    let name = one.title.as_str();
    let add = format!("add:{}", one.pill);
    let mut all = vec![
        button(words.t("add", &[]), "plus", &add).spoken(words.t("add_2", &[("name", name.into())])).id(add),
    ];
    if !one.gives.is_empty() {
        // A pill that is installed can be added without a terminal.
        let how = if one.installed { "service:" } else { "setUp:add-services/" };
        let action = format!("{how}{}", one.pill);
        let spoken = words.t("add_only_the_background_services_of", &[("type", name.into())]);
        all.push(button(words.t("add_only_background_services", &[]), "", &action).spoken(spoken).id(action));
    }
    all
}

/// Asks where to add a pill: first on which bar, if there are several, and then in which row. `then` is the
/// beginning of the action that the row's button sends, before the pill and the row.
fn where_to(pill: &str, title: &str, then: &str, words: &Texts, bars: &[Bar], adding: &Adding) -> Vec<Node> {
    let t = |key: &str| words.t(key, &[]);
    let chosen = bars.iter().find(|bar| adding.bar.as_ref() == Some(&bar.at));
    let chosen = chosen.or(if let [only] = bars { Some(only) } else { None });
    let place = |label: String, action: String| {
        let spoken = words.t("add_3", &[("name", title.into()), ("place_label", label.as_str().into())]);
        button(label, "", &action).spoken(spoken).id(action)
    };
    let (question, mut places): (_, Vec<_>) = match chosen {
        None => {
            let its = |bar: &Bar| place(bar.name(words), format!("addTo:{}", bar.at));
            (t("which_bar"), bars.iter().map(its).collect())
        }
        Some(bar) => {
            let its = |row: &String| place(t(row_name(row)), format!("{then}{pill}/{}/{row}", bar.at));
            let question = if bars.len() > 1 {
                format!("{} · {}", bar.name(words), t("which_row"))
            } else {
                t("where_on_the_bar")
            };
            (question, bar.rows.iter().map(its).collect())
        }
    };
    places.push(button(t("cancel"), "", "add:"));
    vec![faint(question), line(1.0, places)]
}

/// Returns the key of a row's name in the language files.
fn row_name(row: &str) -> &'static str {
    match row {
        "left" => "left_2",
        "center" => "centre",
        "right" => "right_2",
        "top" => "top_2",
        "middle" => "middle",
        _ => "bottom_2",
    }
}

impl Bar {
    /// Returns the bar's name, such as "the left side bar · DP-1".
    fn name(&self, words: &Texts) -> String {
        let whose = self.mode.as_ref().map(|mode| words.t("mode", &[("mode", mode.as_str().into())]));
        let whose = whose.or_else(|| self.screen.clone());
        let its = match (self.edge.as_str(), &whose) {
            // For rows that belong to a screen or a mode as a whole, the name of the screen or mode is
            // enough.
            ("", Some(whose)) => return whose.clone(),
            ("top", _) => "the_top_bar",
            ("bottom", _) => "the_bottom_bar",
            ("left", _) => "the_left_side_bar",
            ("right", _) => "the_right_side_bar",
            _ => "the_bar",
        };
        let its = words.t(its, &[]);
        whose.map_or_else(|| its.clone(), |whose| format!("{its} · {whose}"))
    }
}

/// Builds a pill's settings. `several` is whether the same pill is there more than once.
fn settings(pill: &Pill, several: bool, words: &Texts, wrong: &Wrong) -> Vec<Node> {
    let t = |key: &str| words.t(key, &[]);
    let mut all = Vec::new();
    if !pill.gives.is_empty() {
        let kept = toggle(t("background_services"), pill.kept, &format!("service:{}", pill.pill));
        let what =
            if pill.on_the_bar { "kept_they_go_on_working_when" } else { "not_kept_they_stop_and_the" };
        all.push(column(0.5, vec![kept, faint(format!("{}\n{}", pill.gives, t(what)))]));
    }
    for extra in &pill.extras {
        let says = [("label", t("extra").into()), ("choice", extra.says.as_str().into())];
        let says = words.t("choice_in", &says);
        let on = toggle(t("extra"), extra.on, &format!("extra:{}", extra.id)).spoken(says);
        all.push(column(0.5, vec![on, faint(extra.says.clone())]));
    }
    let action = |key: &str| format!("own:{}:{key}", pill.instance);
    if pill.opens {
        let ways = [("", "its_own"), ("card", "opens_as_card"), ("panel", "opens_as_panel")];
        let ways = ways.map(|(value, name)| (value.to_owned(), t(name))).to_vec();
        let now = pill.opens_as.as_deref().unwrap_or_default();
        let way = choice(t("opens_as"), ways, now, &action("opensAs"));
        all.push(column(0.5, vec![way, faint(t("how_it_opens_on_hover_and"))]));
    }
    if let Some(on) = pill.side_text {
        let text = toggle(t("text_on_a_side_bar"), on, &action("sideText"));
        all.push(column(0.5, vec![text, faint(t("on_a_side_bar_its_text_too"))]));
    }
    all.extend(pill.settings.iter().map(|s| setting(s, false, words, &action(&s.key), wrong)));
    // The button removes every instance of the pill.
    let take = t(if several { "take_all_of_these_off" } else { "take_it_off" });
    let off = format!("{}: {take}", pill.title);
    all.push(button(take, "minus", &format!("setUp:remove/{}", pill.pill)).spoken(off));
    all
}

fn setting(it: &Setting, is_id: bool, words: &Texts, action: &str, wrong: &Wrong) -> Node {
    let t = |key: &str| words.t(key, &[]);
    let mut notes = Vec::new();
    let what = if it.is_records() {
        notes.push(t(if it.kind == "object" {
            "set_in_its_card_or_its"
        } else {
            "set_in_config_json_the_pill"
        }));
        row(&it.name, shown(&it.value), "", String::new())
    } else if it.kind == "boolean" {
        toggle(it.name.clone(), it.value == true, action)
    } else if it.options.is_empty() {
        let now = shown(&it.value);
        field(it.name.clone(), if now.is_empty() { t("empty") } else { String::new() }, now, action)
    } else {
        let mut options: Vec<_> = it.options.iter().map(|o| (o.value.clone(), o.name.clone())).collect();
        let now = shown(&it.value);
        if !options.iter().any(|(value, _)| *value == now) {
            options.push((now.clone(), now.clone()));
        }
        choice(it.name.clone(), options, &now, action)
    };
    let wrong = wrong.as_deref() == Some(action);
    let why = if is_id { "each_needs_an_id_of_its_own" } else { "not_a_number" };
    let what = if wrong { what.spoken(format!("{}: {}", it.name, t(why))) } else { what };
    let mut parts = vec![what.grow()];
    if it.own && !is_id && !it.is_records() && it.kind != "boolean" {
        let said = format!("{}: {}", it.name, t("reset"));
        parts.push(button(String::new(), "restart", &action.replacen("own:", "default:", 1)).spoken(said));
    }
    let listed = it.options.iter().filter(|o| !o.note.is_empty()).map(|o| format!("{}: {}", o.name, o.note));
    notes.splice(0..0, listed);
    if !it.note.is_empty() {
        notes.insert(0, it.note.clone());
    }
    let mut all = vec![line(1.0, parts).id(format!("row:{action}"))];
    if wrong {
        all.push(crate::parts::small_text(t(why), "urgent"));
    }
    if !notes.is_empty() {
        all.push(faint(notes.join("\n")));
    }
    column(0.5, all)
}

/// Returns a new instance of a pill that can be on the bar several times, for the end of a row, with an id
/// that isn't in use.
pub fn new(pills: &[Pill], pill: &str, row: &str) -> Option<Json> {
    let its: Vec<_> = pills.iter().filter(|one| one.pill == pill).collect();
    let key = its.first()?.several.as_deref()?;
    let id = (1..).map(|n| n.to_string()).find(|id| its.iter().all(|one| one.text(key) != id))?;
    Some(json!({ "pill": pill, "row": row, "own": { key: id } }))
}

/// Returns the pill and the key that an action `own:INSTANCE:KEY` is about. `name` is the part after "own:".
pub fn find<'a>(pills: &'a [Pill], name: &'a str) -> Option<(&'a Pill, &'a str)> {
    let (instance, key) = name.split_once(':')?;
    Some((pills.iter().find(|p| p.instance == instance)?, key))
}

/// Returns the change of one setting in a pill's entry.
pub fn change(pill: &Pill, key: &str, value: Json) -> Json {
    let all = [
        ("pill", json!(pill.pill)),
        ("instance", json!(pill.instance)),
        ("key", json!(key)),
        ("value", value),
    ];
    Json::Object(all.into_iter().map(|(k, v)| (k.to_owned(), v)).collect::<Map<_, _>>())
}
