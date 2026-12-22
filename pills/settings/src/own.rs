//! The page with each pill's own settings, as its `<Name>Config.json` and its languages tell of them.

use crate::{
    Got,
    parts::{bold_accent, button, choice, column, faint, field, heading, line, row, stated, toggle},
};
use ostrobar_pill::Words;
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
    /// It's told where the bar is.
    pub told: bool,
    /// What it keeps about the user.
    pub keeps: String,
    /// What it gives without being on the bar, if anything, and whether it's kept for that.
    gives: String,
    kept: bool,
    on_the_bar: bool,
    /// There may be many, told apart by this setting.
    pub several: Option<String>,
    /// The rows it's in.
    pub places: Vec<String>,
}

/// One that isn't there: on no bar, nor kept for what it gives.
#[derive(Debug, Deserialize)]
pub struct Other {
    pill: String,
    title: String,
    about: String,
    gives: String,
    needs: Vec<String>,
    installed: bool,
}

/// A bar one can be put on.
#[derive(Debug, Clone, Deserialize)]
pub struct Bar {
    at: String,
    screen: Option<String>,
    mode: Option<String>,
    edge: String,
    rows: Vec<String>,
}

/// One that's being added, once that's begun.
#[derive(Debug)]
pub struct Adding {
    pub pill: String,
    /// The bar it's to be on (its `at`), once it's chosen.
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

/// What was typed and can't be: the action it came with.
pub type Wrong = Option<String>;

impl Pill {
    fn text(&self, key: &str) -> &str {
        let its = self.settings.iter().find(|setting| setting.key == key);
        its.and_then(|setting| setting.value.as_str()).unwrap_or_default()
    }

    /// What tells it apart, as it has to be in its entry.
    pub fn id(&self) -> Json {
        let its =
            self.settings.iter().find(|setting| Some(&setting.key) == self.several.as_ref() && setting.own);
        its.map_or_else(|| json!({}), |its| json!({ &its.key: its.value }))
    }

    /// One of several: what the user calls it, else what tells it apart.
    fn name(&self) -> String {
        let id = self.several.as_deref().map(|key| self.text(key)).unwrap_or_default();
        let named = [self.text("name"), id].into_iter().find(|name| !name.is_empty());
        named.unwrap_or(&self.title).to_owned()
    }

    /// Whether what tells it apart can be this.
    pub fn may_be(&self, key: &str, id: &str, pills: &[Self]) -> bool {
        let others = pills.iter().filter(|one| one.pill == self.pill && one.instance != self.instance);
        self.several.as_deref() != Some(key)
            || !id.is_empty() && others.into_iter().all(|one| one.text(key) != id)
    }

    /// What `key` is to be, of what was chosen or typed. None: it can't be that.
    pub fn read(&self, key: &str, said: &Json) -> Option<Json> {
        let Some(text) = said.as_str() else { return Some(said.clone()) };
        let Some(setting) = self.settings.iter().find(|s| s.key == key) else {
            return Some(if text.is_empty() { Json::Null } else { json!(text) });
        };
        let number = |text: &str| text.trim().replace(',', ".").parse::<f64>().ok().filter(|n| n.is_finite());
        match setting.kind.as_str() {
            "text" => Some(json!(text.trim())),
            // (nothing typed: the default)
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

    /// One that's more than a line of text: a place, a list of them.
    fn is_records(&self) -> bool {
        let deep = |v: &Json| {
            v.as_array().is_some_and(|all| all.iter().any(|one| one.is_object() || one.is_array()))
        };
        self.kind == "object" || deep(&self.default) || deep(&self.value)
    }
}

/// A value in a field, or to look at.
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

/// Each pill is a row, and the one that's chosen has its settings under it.
pub fn page(got: &Got, words: &Words, now: &Doing) -> Node {
    let Doing { chosen, wrong, adding, .. } = *now;
    let mut all = Vec::new();
    all.extend(now.failed.then(|| crate::parts::small(words.t("it_wasn_t_saved", &[]), "urgent")));
    for pill in &got.pills {
        if pill.several.is_some() {
            let is_first =
                got.pills.iter().find(|p| p.pill == pill.pill).is_some_and(|p| p.instance == pill.instance);
            all.extend(is_first.then(|| each(pill, got, words, now)).into_iter().flatten());
            continue;
        }
        let open = chosen == Some(pill.instance.as_str());
        // (which of several: by what's the user's own in it)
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

/// What's being done on the page.
#[derive(Debug, Clone, Copy)]
pub struct Doing<'a> {
    pub chosen: Option<&'a str>,
    pub wrong: &'a Wrong,
    pub adding: Option<&'a Adding>,
    /// One that's about to be removed: the instance.
    pub removing: Option<&'a str>,
    /// The last change couldn't be made.
    pub failed: bool,
}

/// The rows there are to choose from, with where it is now, and nowhere.
fn rows(got: &Got, words: &Words, now: &str) -> Vec<(String, String)> {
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

/// A pill there may be many of: they're all under one row, each a section with its place, and a button for one more.
fn each(first: &Pill, got: &Got, words: &Words, now: &Doing) -> Vec<Node> {
    let t = |key: &str| words.t(key, &[]);
    let its: Vec<_> = got.pills.iter().filter(|one| one.pill == first.pill).collect();
    let open = now.chosen == Some(first.pill.as_str());
    let names = its.iter().map(|one| one.name()).collect::<Vec<_>>().join(", ");
    let icon = if open { "minus" } else { "plus" };
    let mut all = vec![row(&first.title, names, icon, format!("pill:{}", first.pill))];
    if !open {
        return all;
    }
    // (a mode's bar isn't there but while it's on: what's put there would be out of sight here)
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
            // (where the keyboard was: a screen reader says why it's asked)
            let keep = button(t("keep_it"), "", "removing:").spoken(format!("{why} {}", t("keep_it")));
            let remove = button(t("remove_it_anyway"), "minus", &format!("unplace:{}", one.instance));
            section.push(crate::parts::small(why, "urgent"));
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

fn other(one: &Other, words: &Words, bars: &[Bar], adding: Option<&Adding>) -> Node {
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

fn ways(one: &Other, words: &Words) -> Vec<Node> {
    let name = one.title.as_str();
    let add = format!("add:{}", one.pill);
    let mut all = vec![
        button(words.t("add", &[]), "plus", &add).spoken(words.t("add_2", &[("name", name.into())])).id(add),
    ];
    if !one.gives.is_empty() {
        // (one that's there needs no terminal)
        let how = if one.installed { "service:" } else { "setUp:add-services/" };
        let action = format!("{how}{}", one.pill);
        let spoken = words.t("add_only_the_background_services_of", &[("type", name.into())]);
        all.push(button(words.t("add_only_background_services", &[]), "", &action).spoken(spoken).id(action));
    }
    all
}

/// Which bar, when there are several, then which row: a terminal does the rest.
/// `then`: the action's start, before the pill and the row.
fn where_to(pill: &str, title: &str, then: &str, words: &Words, bars: &[Bar], adding: &Adding) -> Vec<Node> {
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

/// A row's name's key.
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
    /// "the left side bar · DP-1".
    fn name(&self, words: &Words) -> String {
        let whose = self.mode.as_ref().map(|mode| words.t("mode", &[("mode", mode.as_str().into())]));
        let whose = whose.or_else(|| self.screen.clone());
        let its = match (self.edge.as_str(), &whose) {
            // (a screen's or a mode's own rows: its name says it)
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

/// `several`: there are more of the same pill.
fn settings(pill: &Pill, several: bool, words: &Words, wrong: &Wrong) -> Vec<Node> {
    let t = |key: &str| words.t(key, &[]);
    let mut all = Vec::new();
    if !pill.gives.is_empty() {
        let kept = toggle(t("background_services"), pill.kept, &format!("service:{}", pill.pill));
        let what =
            if pill.on_the_bar { "kept_they_go_on_working_when" } else { "not_kept_they_stop_and_the" };
        all.push(column(0.5, vec![kept, faint(format!("{}\n{}", pill.gives, t(what)))]));
    }
    for extra in &pill.extras {
        let says =
            words.t(if extra.on { "extra_on" } else { "extra_off" }, &[("says", extra.says.as_str().into())]);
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
    // (it takes them all)
    let take = t(if several { "take_all_of_these_off" } else { "take_it_off" });
    let off = format!("{}: {take}", pill.title);
    all.push(button(take, "minus", &format!("setUp:remove/{}", pill.pill)).spoken(off));
    all
}

fn setting(it: &Setting, is_id: bool, words: &Words, action: &str, wrong: &Wrong) -> Node {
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
        all.push(crate::parts::small(t(why), "urgent"));
    }
    if !notes.is_empty() {
        all.push(faint(notes.join("\n")));
    }
    column(0.5, all)
}

/// A new one of a pill there may be many of, last in a row, with an id that's free.
pub fn new(pills: &[Pill], pill: &str, row: &str) -> Option<Json> {
    let its: Vec<_> = pills.iter().filter(|one| one.pill == pill).collect();
    let key = its.first()?.several.as_deref()?;
    let id = (1..).map(|n| n.to_string()).find(|id| its.iter().all(|one| one.text(key) != id))?;
    Some(json!({ "pill": pill, "row": row, "own": { key: id } }))
}

/// What `own:INSTANCE:KEY` is about.
pub fn find<'a>(pills: &'a [Pill], name: &'a str) -> Option<(&'a Pill, &'a str)> {
    let (instance, key) = name.split_once(':')?;
    Some((pills.iter().find(|p| p.instance == instance)?, key))
}

/// One setting of a pill's entry.
pub fn change(pill: &Pill, key: &str, value: Json) -> Json {
    let all = [
        ("pill", json!(pill.pill)),
        ("instance", json!(pill.instance)),
        ("key", json!(key)),
        ("value", value),
    ];
    Json::Object(all.into_iter().map(|(k, v)| (k.to_owned(), v)).collect::<Map<_, _>>())
}
