//! What a pill that manages the bar can ask for and change. The settings card needs nothing more from the bar
//! than this.

use crate::{
    Object,
    about::{self, ActivePill},
    config::{self, Config},
    folders::{self, Folders},
    layout,
    location::{LocationKind, LocationSetting, Locations},
    pills::InstalledPill,
    rows,
    setup::{self, Setup},
    theme,
};
use serde_json::{Value as Json, json};

/// The colours that a theme is previewed with in the list of themes.
const PREVIEW_COLORS: [&str; 10] =
    ["bg", "border", "text", "accent", "red", "yellow", "green", "aqua", "blue", "purple"];

/// Returns the things that are asked for by name, in one object:
///
/// - "settings": the settings that apply now.
/// - "own": what the user has in config.json.
/// - "theme" and "themes": the current theme, and all of them.
/// - "language" and "languages": the current language, and all of them.
/// - "sizes": the sizes in "look".
/// - "pills": the pills that are on the bar, with their settings.
/// - "others": the pills that aren't on the bar, whether they are installed or not.
/// - "bars": the bars that a pill can be put on.
/// - "wallpaper": the wallpaper that is shown, and whether it is the theme's or the user's.
/// - "places": which of the user's places are saved, and where they are kept.
///
/// No answer says where the user's places are.
pub fn requested_values(
    setup: &Setup,
    pills_on_bar: &[ActivePill],
    names: &[String],
) -> Result<Json, String> {
    let mut values = Object::new();
    for name in names {
        let value = match name.as_str() {
            "settings" => without_locations(setup.config.all_settings()),
            "own" => without_locations(setup.config.user_settings()),
            "places" => saved_locations(setup.config.user_settings()),
            "theme" => {
                json!({ "name": setup.theme.name, "light": setup.theme.is_light, "made": setup.theme_origin() })
            }
            "themes" => list_themes(&setup.folders),
            "language" => json!(setup.language.code),
            "languages" => list_languages(&setup.folders),
            "sizes" => json!(setup.look_sizes()),
            "wallpaper" => setup.wallpaper_info(),
            "pills" => {
                let pill_details = |pill: &ActivePill| {
                    about::pill_page(&setup.folders, &setup.language.code, setup.config.all_settings(), pill)
                };
                json!(pills_on_bar.iter().filter_map(pill_details).collect::<Vec<_>>())
            }
            "others" => json!(about::inactive_pills(&setup.folders, &setup.language.code, pills_on_bar)),
            "bars" => json!(rows::all_bars(setup.config.all_settings())),
            _ => return Err(format!("there's no \"{name}\" to get")),
        };
        values.insert(name.clone(), value);
    }
    Ok(Json::Object(values))
}

fn without_locations(config: &Object) -> Json {
    let is_location = |key: &String| LocationKind::ALL.iter().any(|kind| kind.setting_name() == key);
    Json::Object(
        config
            .iter()
            .filter(|(key, _)| !is_location(key))
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect(),
    )
}

/// Returns where each of the user's places is saved: "keyring", "config" if it is text in config.json, or ""
/// if the user hasn't given it.
fn saved_locations(own_config: &Object) -> Json {
    let locations = Locations::new(own_config);
    let saved_in = |kind| match locations.setting(kind) {
        LocationSetting::InConfig(_) => "config",
        LocationSetting::InKeyring => "keyring",
        LocationSetting::NotSet => "",
    };
    json!({ "bar": saved_in(LocationKind::Bar), "home": saved_in(LocationKind::Home), "atHome": locations.bar_location_kind() == LocationKind::Home })
}

fn list_themes(folders: &Folders) -> Json {
    let user_config = Config::new(&folders.default_config(), &folders.user_config());
    let theme_entry = |name: &String| {
        let file = setup::read_theme_file(folders, name)?;
        let theme = theme::Theme::new(name, &file, &user_config);
        let colors: Object = PREVIEW_COLORS
            .iter()
            .map(|color| ((*color).to_owned(), json!(theme.color_named(color).to_hex())))
            .collect();
        let (scheme, variant) = name.split_once('/')?;
        let text_from_file =
            |key: &str, fallback: &str| file.get(key).and_then(Json::as_str).unwrap_or(fallback).to_owned();
        Some(json!({
            "name": name, "scheme": scheme, "title": text_from_file("name", scheme), "variant": text_from_file("variant", variant),
            "light": theme.is_light, "order": file.get("order").and_then(Json::as_f64).unwrap_or(100.0), "colors": colors,
        }))
    };
    folders.theme_names().iter().filter_map(theme_entry).collect()
}

/// Returns every language with its own name for itself, such as "Svenska".
fn list_languages(folders: &Folders) -> Json {
    let language_entry = |code: String| {
        let text = folders::read_file(&folders.language_file(&code)).ok().flatten()?;
        let file = config::read_object(&text).ok()?;
        let name = file.get("name").and_then(Json::as_str).unwrap_or(&code).to_owned();
        Some(json!({ "code": code, "name": name }))
    };
    folders.language_codes().into_iter().filter_map(language_entry).collect()
}

/// A change to the user's config that has been checked and is valid.
#[derive(Debug, Clone, PartialEq)]
pub struct SettingChange {
    pub key: String,
    /// The key inside the object `key`, such as "radius" in "look". With None, the change is to the whole of
    /// `key`.
    pub member: Option<String>,
    /// With None, the setting goes back to its usual value.
    pub value: Option<Json>,
}

/// Checks a change such as `{ "key": "look", "member": "radius", "value": 8 }`. The bar must have the
/// setting, and the value must be of the right type. In "extras", the member must be an extra of a pill on
/// the bar.
pub fn check_change(
    setup: &Setup,
    pills_on_bar: &[ActivePill],
    data: &Json,
) -> Result<SettingChange, String> {
    let text_field = |key: &str| data.get(key).and_then(Json::as_str).map(ToOwned::to_owned);
    let key = text_field("key").ok_or("which setting? (\"key\")")?;
    if LocationKind::ALL.iter().any(|kind| kind.setting_name() == key) {
        return Err(format!("\"{key}\" is set with `place`"));
    }
    let member = text_field("member");
    let value = data.get("value").filter(|value| !value.is_null()).cloned();
    let expected_kind = setup.config.setting_kind(&key).ok_or_else(|| format!("the bar has no \"{key}\""))?;
    let check_kind = |expected_kind: &str, value: &Json, name: &str| {
        let actual_kind = config::value_kind(value);
        if expected_kind == actual_kind {
            Ok(())
        } else {
            Err(format!("\"{name}\" is {expected_kind}, not {actual_kind}"))
        }
    };
    match (&member, &value) {
        (None, Some(value)) => check_kind(expected_kind, value, &key)?,
        (Some(member), value) => {
            let members = setup.config.default_value(&key).and_then(Json::as_object);
            let members = members.ok_or_else(|| format!("\"{key}\" has nothing in it"))?;
            let size = setup.look_sizes().into_iter().find(|size| key == "look" && size.key == member);
            let is_extra = key == "extras"
                && pills_on_bar.iter().any(|pill| has_extra(&setup.folders, &pill.pill, member));
            let extra_example = Json::Bool(true);
            match (size, members.get(member).or(is_extra.then_some(&extra_example)), value) {
                (Some(size), _, Some(value)) => {
                    let is_in_range =
                        value.as_f64().is_some_and(|number| (size.least..=size.most).contains(&number));
                    if !is_in_range {
                        return Err(format!("\"{member}\" is a number from {} to {}", size.least, size.most));
                    }
                }
                (None, Some(default), Some(value)) => check_kind(config::value_kind(default), value, member)?,
                (None, None, Some(_)) => return Err(format!("\"{key}\" has no \"{member}\"")),
                (_, _, None) => {}
            }
        }
        (None, None) => {}
    }
    Ok(SettingChange { key, member, value })
}

/// Handles `{ "pill": "battery", "on": true }`, which decides whether a pill runs for its services even when
/// it isn't on the bar. Returns the new value of `"services"`, and the extras to turn on. The extras are
/// turned on together with the pill because they are part of its services.
pub fn change_service(
    setup: &Setup,
    pills_on_bar: &[ActivePill],
    data: &Json,
) -> Result<(Option<Json>, Object), String> {
    let pill_name = data.get("pill").and_then(Json::as_str).unwrap_or_default();
    let turn_on = data.get("on").and_then(Json::as_bool).ok_or("on or off? (\"on\")")?;
    let mut extras = Object::new();
    let entry = if turn_on {
        let installed_pill = InstalledPill::new(&setup.folders, pill_name)
            .ok()
            .filter(|installed_pill| installed_pill.service_description().is_some());
        let installed_pill = installed_pill
            .ok_or_else(|| format!("\"{pill_name}\" gives nothing without being on the bar"))?;
        if !setup.config.services().iter().any(|service| service.name == pill_name) {
            let pill_extras =
                installed_pill.config.get("extras").and_then(Json::as_object).into_iter().flatten();
            extras = pill_extras.map(|(id, _)| (id.clone(), Json::Bool(true))).collect();
        }
        // The service gets the settings that the pill has on the bar.
        let settings = pills_on_bar
            .iter()
            .find(|pill| pill.pill == pill_name)
            .map(|pill| &pill.entry_settings)
            .filter(|settings| !settings.is_empty());
        Some(settings.map_or_else(|| json!(pill_name), |settings| json!({ pill_name: settings })))
    } else {
        None
    };
    Ok((layout::with_service(setup.config.all_settings(), pill_name, entry), extras))
}

fn has_extra(folders: &Folders, pill: &str, id: &str) -> bool {
    InstalledPill::new(folders, pill).is_ok_and(|installed_pill| {
        installed_pill.config.get("extras").and_then(|extras| extras.get(id)).is_some()
    })
}
