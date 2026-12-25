//! The page with each pill's own settings, which are described in the pill's `<Name>Config.json` and its
//! language files.

use crate::{
    BarState,
    elements::{
        bold_accent, button, column, drop_down, field, heading, help_text, line, row, state_line, toggle,
    },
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
    extras: Vec<ExtraCapability>,
    /// Whether the pill is told where the bar is, that is, the user's location.
    pub knows_location: bool,
    /// What the pill stores about the user, in words. Empty if it stores nothing.
    pub stored_data: String,
    /// The services that the pill gives without being on the bar, or empty if it has none.
    /// `runs_in_background` is whether it is kept running for them.
    service_text: String,
    runs_in_background: bool,
    on_the_bar: bool,
    /// The setting that tells the instances apart, if the pill can be on the bar several times.
    pub id_setting: Option<String>,
    /// The rows that the pill is in, such as "bar/right".
    pub rows: Vec<String>,
}

/// A pill that isn't in use: it is on no bar, and isn't kept for its services.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnusedPill {
    pill: String,
    title: String,
    description: String,
    service_text: String,
    needs: Vec<String>,
    installed: bool,
}

/// A bar that a pill can be put on.
#[derive(Debug, Clone, Deserialize)]
pub struct Bar {
    path: String,
    screen: Option<String>,
    mode: Option<String>,
    edge: String,
    rows: Vec<String>,
}

/// A pill that the user has begun to add.
#[derive(Debug)]
pub struct PillAddition {
    pub pill: String,
    /// The [`Bar::path`] of the bar that the pill will be on, once the user has chosen it.
    pub bar: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Setting {
    key: String,
    name: String,
    note: String,
    kind: String,
    value: Json,
    default: Json,
    /// Whether the user has set it.
    is_set_by_user: bool,
    options: Vec<SettingOption>,
}

#[derive(Debug, Deserialize)]
struct SettingOption {
    value: String,
    name: String,
    note: String,
}

#[derive(Debug, Deserialize)]
struct ExtraCapability {
    id: String,
    description: String,
    on: bool,
}

/// The action whose typed value wasn't valid, if any.
pub type InvalidAction = Option<String>;

impl Pill {
    fn setting_text(&self, key: &str) -> &str {
        let setting = self.settings.iter().find(|setting| setting.key == key);
        setting.and_then(|setting| setting.value.as_str()).unwrap_or_default()
    }

    /// Returns the setting that tells this instance apart, in the form it has in the pill's entry. It is an
    /// empty object if the entry doesn't have one.
    pub fn identifying_setting(&self) -> Json {
        let setting = self
            .settings
            .iter()
            .find(|setting| Some(&setting.key) == self.id_setting.as_ref() && setting.is_set_by_user);
        setting.map_or_else(|| json!({}), |setting| json!({ &setting.key: setting.value }))
    }

    /// Returns the name of one of several instances: the name the user has given it, or otherwise its id.
    fn display_name(&self) -> String {
        let id = self.id_setting.as_deref().map(|key| self.setting_text(key)).unwrap_or_default();
        let name = [self.setting_text("name"), id].into_iter().find(|name| !name.is_empty());
        name.unwrap_or(&self.title).to_owned()
    }

    /// Whether the setting `key` can have the value `value`. The setting that tells the instances apart can't be
    /// empty or the same as another instance's.
    pub fn can_have_value(&self, key: &str, value: &str, pills: &[Self]) -> bool {
        let others = pills.iter().filter(|pill| pill.pill == self.pill && pill.instance != self.instance);
        self.id_setting.as_deref() != Some(key)
            || !value.is_empty() && others.into_iter().all(|pill| pill.setting_text(key) != value)
    }

    /// Returns the value to write for `key`, from what the user chose or typed. Returns None if it isn't
    /// valid.
    pub fn parse_value(&self, key: &str, input: &Json) -> Option<Json> {
        let Some(text) = input.as_str() else { return Some(input.clone()) };
        let Some(setting) = self.settings.iter().find(|setting| setting.key == key) else {
            return Some(if text.is_empty() { Json::Null } else { json!(text) });
        };
        let read_number = |text: &str| {
            text.trim().replace(',', ".").parse::<f64>().ok().filter(|number| number.is_finite())
        };
        match setting.kind.as_str() {
            "text" => Some(json!(text.trim())),
            // If nothing is typed, the setting goes back to its default.
            _ if text.trim().is_empty() => Some(Json::Null),
            "number" => read_number(text).map(|number| json!(number)),
            "list" => {
                let parts = text.split(',').map(str::trim).filter(|part| !part.is_empty());
                if setting.is_number_list() {
                    parts.map(|part| read_number(part).map(|number| json!(number))).collect()
                } else {
                    Some(parts.collect())
                }
            }
            _ => None,
        }
    }
}

impl Setting {
    fn is_number_list(&self) -> bool {
        self.default.as_array().is_some_and(|values| values.iter().any(Json::is_number))
    }

    /// Whether the setting is too complex for a line of text, such as a place or a list of places.
    fn is_complex(&self) -> bool {
        let has_nested_values = |value: &Json| {
            value
                .as_array()
                .is_some_and(|values| values.iter().any(|item| item.is_object() || item.is_array()))
        };
        self.kind == "object" || has_nested_values(&self.default) || has_nested_values(&self.value)
    }
}

/// Returns a value as text, for a field or only to be shown.
fn value_text(value: &Json) -> String {
    match value {
        Json::Null => String::new(),
        Json::String(text) => text.clone(),
        Json::Array(values) => values.iter().map(value_text).collect::<Vec<_>>().join(", "),
        Json::Object(fields) => {
            fields.get("name").and_then(Json::as_str).map_or_else(|| value.to_string(), Into::into)
        }
        _ => value.to_string(),
    }
}

/// Builds the page. Each pill has a row, and the chosen one has its settings below it.
pub fn page(bar_state: &BarState, texts: &Texts, activity: &PageActivity) -> Node {
    let PageActivity { open_pill, invalid_action, addition, .. } = *activity;
    let mut nodes = Vec::new();
    nodes.extend(
        activity
            .has_failed
            .then(|| crate::elements::small_wrapped_text(texts.t("it_wasn_t_saved", &[]), "urgent")),
    );
    for pill in &bar_state.pills {
        if pill.id_setting.is_some() {
            let is_first = bar_state
                .pills
                .iter()
                .find(|other| other.pill == pill.pill)
                .is_some_and(|other| other.instance == pill.instance);
            nodes.extend(
                is_first
                    .then(|| multi_instance_nodes(pill, bar_state, texts, activity))
                    .into_iter()
                    .flatten(),
            );
            continue;
        }
        let is_open = open_pill == Some(pill.instance.as_str());
        // If there are several of the same pill, the settings that the user has changed show which one it is.
        let has_several = bar_state.pills.iter().filter(|other| other.pill == pill.pill).count() > 1;
        let changed_values = pill
            .settings
            .iter()
            .filter(|setting| has_several && setting.is_set_by_user)
            .map(|setting| value_text(&setting.value));
        let services_note = (!pill.on_the_bar).then(|| texts.t("background_services_only_not_on_the", &[]));
        let summary = changed_values.chain(services_note).collect::<Vec<_>>().join(", ");
        let icon = if is_open { "minus" } else { "plus" };
        nodes.push(row(&pill.title, summary, icon, format!("pill:{}", pill.instance)));
        if is_open {
            let setting_list = column(1.5, setting_nodes(pill, has_several, texts, invalid_action));
            nodes.push(setting_list.id(format!("its {}", pill.instance)));
        }
    }
    if nodes.is_empty() {
        nodes.push(help_text(texts.t("no_pill_on_the_bar_has", &[])));
    }
    if !bar_state.others.is_empty() {
        nodes.push(heading(texts.t("more_pills", &[])).id("more"));
        let addition_to =
            |unused_pill: &UnusedPill| addition.filter(|addition| addition.pill == unused_pill.pill);
        nodes.extend(bar_state.others.iter().map(|unused_pill| {
            unused_pill_node(unused_pill, texts, &bar_state.bars, addition_to(unused_pill))
        }));
    }
    column(1.0, nodes)
}

/// What the user is doing on the page.
#[derive(Debug, Clone, Copy)]
pub struct PageActivity<'a> {
    pub open_pill: Option<&'a str>,
    pub invalid_action: &'a InvalidAction,
    pub addition: Option<&'a PillAddition>,
    /// The instance that is about to be removed, while the user is asked about it.
    pub pill_to_remove: Option<&'a str>,
    /// Whether the last change failed.
    pub has_failed: bool,
}

/// Returns the rows that a pill can be moved to, each with its path and name. `current_row` is the row it is in. The
/// last choice, with an empty path, is nowhere.
fn row_options(bar_state: &BarState, texts: &Texts, current_row: &str) -> Vec<(String, String)> {
    let is_in = |bar: &Bar| current_row.strip_prefix(&bar.path).is_some_and(|row| row.starts_with('/'));
    let bars: Vec<_> = bar_state.bars.iter().filter(|bar| bar.mode.is_none() || is_in(bar)).collect();
    let mut options = Vec::new();
    for bar in &bars {
        for row in &bar.rows {
            let name = texts.t(row_name(row), &[]);
            let name = if bars.len() > 1 { format!("{} · {name}", bar.display_name(texts)) } else { name };
            options.push((format!("{}/{row}", bar.path), name));
        }
    }
    options.push((String::new(), texts.t("nowhere", &[])));
    options
}

/// Builds the row for a pill that can be on the bar several times. When it is open, each instance has a
/// section with its place and its settings, and there is a button to add another.
fn multi_instance_nodes(
    first_instance: &Pill,
    bar_state: &BarState,
    texts: &Texts,
    activity: &PageActivity,
) -> Vec<Node> {
    let t = |key: &str| texts.t(key, &[]);
    let instances: Vec<_> = bar_state.pills.iter().filter(|pill| pill.pill == first_instance.pill).collect();
    let is_open = activity.open_pill == Some(first_instance.pill.as_str());
    let names = instances.iter().map(|instance| instance.display_name()).collect::<Vec<_>>().join(", ");
    let icon = if is_open { "minus" } else { "plus" };
    let mut nodes = vec![row(&first_instance.title, names, icon, format!("pill:{}", first_instance.pill))];
    if !is_open {
        return nodes;
    }
    // A mode's bar is only there while the mode is on, so a pill that is added to it would be out of sight.
    let bars: Vec<_> = bar_state.bars.iter().filter(|bar| bar.mode.is_none()).cloned().collect();
    match activity.addition.filter(|addition| addition.pill == first_instance.pill) {
        Some(addition) => nodes.extend(place_question(
            &first_instance.pill,
            &first_instance.title,
            "placeNew:",
            texts,
            &bars,
            addition,
        )),
        None => {
            let action = format!("add:{}", first_instance.pill);
            nodes.push(line(0.0, vec![button(t("add_one"), "plus", &action).id(action)]));
        }
    }
    for instance in &instances {
        let (name, remove_action) = (instance.display_name(), format!("removing:{}", instance.instance));
        let is_confirming = activity.pill_to_remove == Some(instance.instance.as_str());
        let mut title_line = vec![bold_accent(name.clone()).grow()];
        if !is_confirming {
            let spoken = texts.t("remove_this", &[("name", name.as_str().into())]);
            title_line
                .push(button(t("remove"), "minus", &remove_action).spoken(spoken).id(remove_action.clone()));
        }
        let mut section = vec![line(1.0, title_line)];
        section.extend(instance.rows.iter().map(|place| {
            let action = format!("place:{}:{place}", instance.instance);
            drop_down(t("its_place"), row_options(bar_state, texts, place), place, &action)
        }));
        if is_confirming {
            let question = texts.t("it_needs_a_place", &[("name", name.as_str().into())]);
            // This button has the id of the one that was pressed, so the keyboard focus stays there, and a
            // screen reader says why the user is asked.
            let keep_button =
                button(t("keep_it"), "", "removing:").spoken(format!("{question} {}", t("keep_it")));
            let remove_button =
                button(t("remove_it_anyway"), "minus", &format!("unplace:{}", instance.instance));
            section.push(crate::elements::small_wrapped_text(question, "urgent"));
            section.push(line(1.0, vec![keep_button.id(remove_action), remove_button]));
        }
        section.extend(instance.settings.iter().map(|setting| {
            let is_id = instance.id_setting.as_ref() == Some(&setting.key);
            setting_node(
                setting,
                is_id,
                texts,
                &format!("own:{}:{}", instance.instance, setting.key),
                activity.invalid_action,
            )
        }));
        nodes.push(column(1.0, section).id(format!("its {}", instance.instance)));
    }
    nodes
}

fn unused_pill_node(pill: &UnusedPill, texts: &Texts, bars: &[Bar], addition: Option<&PillAddition>) -> Node {
    let t = |key: &str| texts.t(key, &[]);
    let (sign, state) = if pill.installed { ("✓", "installed") } else { ("↓", "not_installed") };
    let title = state_line(bold_accent(pill.title.clone()), &pill.title, sign, &t(state), pill.installed);
    let mut notes = vec![help_text(pill.description.clone())];
    if !pill.service_text.is_empty() {
        notes.push(help_text(
            texts.t("background_service", &[("service", pill.service_text.as_str().into())]),
        ));
    }
    if !pill.needs.is_empty() {
        notes.push(help_text(texts.t("needs", &[("needs", pill.needs.join(", ").into())])));
    }
    let mut nodes = vec![title];
    nodes.extend(notes);
    nodes.extend(match addition {
        Some(addition) => place_question(&pill.pill, &pill.title, "setUp:add/", texts, bars, addition),
        None => vec![line(1.0, add_buttons(pill, texts))],
    });
    column(0.5, nodes).id(format!("other {}", pill.pill))
}

fn add_buttons(pill: &UnusedPill, texts: &Texts) -> Vec<Node> {
    let name = pill.title.as_str();
    let add_action = format!("add:{}", pill.pill);
    let mut buttons = vec![
        button(texts.t("add", &[]), "plus", &add_action)
            .spoken(texts.t("add_pill", &[("name", name.into())]))
            .id(add_action),
    ];
    if !pill.service_text.is_empty() {
        // A pill that is installed can be added without a terminal.
        let action_prefix = if pill.installed { "service:" } else { "setUp:add-services/" };
        let action = format!("{action_prefix}{}", pill.pill);
        let spoken = texts.t("add_only_the_background_services_of", &[("type", name.into())]);
        buttons.push(
            button(texts.t("add_only_background_services", &[]), "", &action).spoken(spoken).id(action),
        );
    }
    buttons
}

/// Asks where to add a pill: first on which bar, if there are several, and then in which row. `action_prefix` is the
/// beginning of the action that the row's button sends, before the pill and the row.
fn place_question(
    pill: &str,
    title: &str,
    action_prefix: &str,
    texts: &Texts,
    bars: &[Bar],
    addition: &PillAddition,
) -> Vec<Node> {
    let t = |key: &str| texts.t(key, &[]);
    let chosen_bar = bars.iter().find(|bar| addition.bar.as_ref() == Some(&bar.path));
    let chosen_bar = chosen_bar.or(if let [only_bar] = bars { Some(only_bar) } else { None });
    let place_button = |label: String, action: String| {
        let spoken =
            texts.t("add_pill_to_place", &[("name", title.into()), ("place_label", label.as_str().into())]);
        button(label, "", &action).spoken(spoken).id(action)
    };
    let (question, mut place_buttons): (_, Vec<_>) = match chosen_bar {
        None => {
            let bar_button = |bar: &Bar| place_button(bar.display_name(texts), format!("addTo:{}", bar.path));
            (t("which_bar"), bars.iter().map(bar_button).collect())
        }
        Some(bar) => {
            let row_button = |row: &String| {
                place_button(t(row_name(row)), format!("{action_prefix}{pill}/{}/{row}", bar.path))
            };
            let question = if bars.len() > 1 {
                format!("{} · {}", bar.display_name(texts), t("which_row"))
            } else {
                t("where_on_the_bar")
            };
            (question, bar.rows.iter().map(row_button).collect())
        }
    };
    place_buttons.push(button(t("cancel"), "", "add:"));
    vec![help_text(question), line(1.0, place_buttons)]
}

/// Returns the key of a row's name in the language files.
fn row_name(row: &str) -> &'static str {
    match row {
        "left" => "left_in_sentence",
        "center" => "centre",
        "right" => "right_in_sentence",
        "top" => "top_in_sentence",
        "middle" => "middle",
        _ => "bottom_in_sentence",
    }
}

impl Bar {
    /// Returns the bar's name, such as "the left side bar · DP-1".
    fn display_name(&self, texts: &Texts) -> String {
        let owner = self.mode.as_ref().map(|mode| texts.t("mode", &[("mode", mode.as_str().into())]));
        let owner = owner.or_else(|| self.screen.clone());
        let name_key = match (self.edge.as_str(), &owner) {
            // For rows that belong to a screen or a mode as a whole, the name of the screen or mode is
            // enough.
            ("", Some(owner)) => return owner.clone(),
            ("top", _) => "the_top_bar",
            ("bottom", _) => "the_bottom_bar",
            ("left", _) => "the_left_side_bar",
            ("right", _) => "the_right_side_bar",
            _ => "the_bar",
        };
        let bar_name = texts.t(name_key, &[]);
        owner.map_or_else(|| bar_name.clone(), |owner| format!("{bar_name} · {owner}"))
    }
}

/// Builds a pill's settings. `has_several` is whether the same pill is there more than once.
fn setting_nodes(pill: &Pill, has_several: bool, texts: &Texts, invalid_action: &InvalidAction) -> Vec<Node> {
    let t = |key: &str| texts.t(key, &[]);
    let mut nodes = Vec::new();
    if !pill.service_text.is_empty() {
        let services_toggle =
            toggle(t("background_services"), pill.runs_in_background, &format!("service:{}", pill.pill));
        let note_key =
            if pill.on_the_bar { "kept_they_go_on_working_when" } else { "not_kept_they_stop_and_the" };
        nodes.push(column(
            0.5,
            vec![services_toggle, help_text(format!("{}\n{}", pill.service_text, t(note_key)))],
        ));
    }
    for extra in &pill.extras {
        let text_values = [("label", t("extra").into()), ("choice", extra.description.as_str().into())];
        let spoken = texts.t("choice_in", &text_values);
        let extra_toggle = toggle(t("extra"), extra.on, &format!("extra:{}", extra.id)).spoken(spoken);
        nodes.push(column(0.5, vec![extra_toggle, help_text(extra.description.clone())]));
    }
    let own_action = |key: &str| format!("own:{}:{key}", pill.instance);
    if pill.opens {
        let style_options = [("", "its_own"), ("card", "opens_as_card"), ("panel", "opens_as_panel")];
        let style_options = style_options.map(|(value, name)| (value.to_owned(), t(name))).to_vec();
        let current_style = pill.opens_as.as_deref().unwrap_or_default();
        let style_choice = drop_down(t("opens_as"), style_options, current_style, &own_action("opensAs"));
        nodes.push(column(0.5, vec![style_choice, help_text(t("how_it_opens_on_hover_and"))]));
    }
    if let Some(is_on) = pill.side_text {
        let side_text_toggle = toggle(t("text_on_a_side_bar"), is_on, &own_action("sideText"));
        nodes.push(column(0.5, vec![side_text_toggle, help_text(t("on_a_side_bar_its_text_too"))]));
    }
    nodes.extend(
        pill.settings
            .iter()
            .map(|setting| setting_node(setting, false, texts, &own_action(&setting.key), invalid_action)),
    );
    // The button removes every instance of the pill.
    let remove_label = t(if has_several { "take_all_of_these_off" } else { "take_it_off" });
    let spoken = format!("{}: {remove_label}", pill.title);
    nodes.push(button(remove_label, "minus", &format!("setUp:remove/{}", pill.pill)).spoken(spoken));
    nodes
}

fn setting_node(
    setting: &Setting,
    is_id: bool,
    texts: &Texts,
    action: &str,
    invalid_action: &InvalidAction,
) -> Node {
    let t = |key: &str| texts.t(key, &[]);
    let mut notes = Vec::new();
    let control = if setting.is_complex() {
        notes.push(t(if setting.kind == "object" {
            "set_in_its_card_or_its"
        } else {
            "set_in_config_json_the_pill"
        }));
        row(&setting.name, value_text(&setting.value), "", String::new())
    } else if setting.kind == "boolean" {
        toggle(setting.name.clone(), setting.value == true, action)
    } else if setting.options.is_empty() {
        let value = value_text(&setting.value);
        field(setting.name.clone(), if value.is_empty() { t("empty") } else { String::new() }, value, action)
    } else {
        let mut options: Vec<_> =
            setting.options.iter().map(|option| (option.value.clone(), option.name.clone())).collect();
        let value = value_text(&setting.value);
        if !options.iter().any(|(option_value, _)| *option_value == value) {
            options.push((value.clone(), value.clone()));
        }
        drop_down(setting.name.clone(), options, &value, action)
    };
    let is_invalid = invalid_action.as_deref() == Some(action);
    let problem_key = if is_id { "each_needs_an_id_of_its_own" } else { "not_a_number" };
    let control =
        if is_invalid { control.spoken(format!("{}: {}", setting.name, t(problem_key))) } else { control };
    let mut children = vec![control.grow()];
    if setting.is_set_by_user && !is_id && !setting.is_complex() && setting.kind != "boolean" {
        let spoken = format!("{}: {}", setting.name, t("reset"));
        children
            .push(button(String::new(), "restart", &action.replacen("own:", "default:", 1)).spoken(spoken));
    }
    let option_notes = setting
        .options
        .iter()
        .filter(|option| !option.note.is_empty())
        .map(|option| format!("{}: {}", option.name, option.note));
    notes.splice(0..0, option_notes);
    if !setting.note.is_empty() {
        notes.insert(0, setting.note.clone());
    }
    let mut nodes = vec![line(1.0, children).id(format!("row:{action}"))];
    if is_invalid {
        nodes.push(crate::elements::small_wrapped_text(t(problem_key), "urgent"));
    }
    if !notes.is_empty() {
        nodes.push(help_text(notes.join("\n")));
    }
    column(0.5, nodes)
}

/// Returns a new instance of a pill that can be on the bar several times, for the end of a row, with an id
/// that isn't in use.
pub fn new_instance(pills: &[Pill], pill: &str, row: &str) -> Option<Json> {
    let instances: Vec<_> = pills.iter().filter(|instance| instance.pill == pill).collect();
    let key = instances.first()?.id_setting.as_deref()?;
    let id = (1..)
        .map(|number| number.to_string())
        .find(|id| instances.iter().all(|instance| instance.setting_text(key) != id))?;
    Some(json!({ "pill": pill, "row": row, "identifyingSettings": { key: id } }))
}

/// Returns the pill and the key that an action `own:INSTANCE:KEY` is about. `name` is the part after "own:".
pub fn find_setting<'a>(pills: &'a [Pill], name: &'a str) -> Option<(&'a Pill, &'a str)> {
    let (instance, key) = name.split_once(':')?;
    Some((pills.iter().find(|pill| pill.instance == instance)?, key))
}

/// Returns the change of one setting in a pill's entry.
pub fn setting_change(pill: &Pill, key: &str, value: Json) -> Json {
    let fields = [
        ("pill", json!(pill.pill)),
        ("instance", json!(pill.instance)),
        ("key", json!(key)),
        ("value", value),
    ];
    Json::Object(
        fields
            .into_iter()
            .map(|(field_name, field_value)| (field_name.to_owned(), field_value))
            .collect::<Map<_, _>>(),
    )
}
