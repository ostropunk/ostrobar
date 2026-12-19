//! What a pill that manages the bar may ask for and change: a settings card needs no more of the bar than this.

use crate::{
    Object,
    about::{self, OnBar},
    config::{self, Config},
    folders::{self, Folders},
    layout,
    location::{Places, Says, Which},
    pills::Found,
    setup::{self, Setup},
    theme,
};
use serde_json::{Value as Json, json};

/// The colours a theme is shown by.
const SHOWN: [&str; 10] =
    ["bg", "border", "text", "accent", "red", "yellow", "green", "aqua", "blue", "purple"];

/// What's asked for by name, in one object: "settings" (what holds now), "own" (the user's), "theme", "themes",
/// "language", "languages", "sizes", "pills" (those on the bar, with their settings), "services" (others that could run without being on it), "wallpaper" (the one that's shown, and whose it is), "places" (which of the user's
/// there are, and where they're kept). Where the places are isn't in any of it.
pub fn get(setup: &Setup, on_bar: &[OnBar], what: &[String]) -> Result<Json, String> {
    let mut all = Object::new();
    for name in what {
        let value = match name.as_str() {
            "settings" => without_places(setup.config.data()),
            "own" => without_places(setup.config.own()),
            "places" => places(setup.config.own()),
            "theme" => json!({ "name": setup.theme.name, "light": setup.theme.light, "made": setup.made() }),
            "themes" => themes(&setup.folders),
            "language" => json!(setup.language.code),
            "languages" => languages(&setup.folders),
            "sizes" => json!(setup.sizes()),
            "wallpaper" => setup.wallpaper(),
            "pills" => {
                let one =
                    |p: &OnBar| about::about(&setup.folders, &setup.language.code, setup.config.data(), p);
                json!(on_bar.iter().filter_map(one).collect::<Vec<_>>())
            }
            "services" => json!(about::offered(&setup.folders, &setup.language.code, on_bar)),
            _ => return Err(format!("there's no \"{name}\" to get")),
        };
        all.insert(name.clone(), value);
    }
    Ok(Json::Object(all))
}

fn without_places(config: &Object) -> Json {
    let is_place = |key: &String| Which::ALL.iter().any(|which| which.key() == key);
    Json::Object(
        config.iter().filter(|(key, _)| !is_place(key)).map(|(k, v)| (k.clone(), v.clone())).collect(),
    )
}

/// Each "keyring", "config" (written there as text), or "" when the user has none.
fn places(own: &Object) -> Json {
    let places = Places::new(own);
    let kept = |which| match places.find(which) {
        Says::Place(_) => "config",
        Says::InKeyring => "keyring",
        Says::Nothing => "",
    };
    json!({ "bar": kept(Which::Bar), "home": kept(Which::Home), "atHome": places.bar() == Which::Home })
}

fn themes(folders: &Folders) -> Json {
    let bare = Config::new(&folders.default_config(), &folders.user_config());
    let one = |name: &String| {
        let file = setup::theme_file(folders, name)?;
        let look = theme::Theme::new(name, &file, &bare);
        let colors: Object = SHOWN.iter().map(|c| ((*c).to_owned(), json!(look.role(c).hex()))).collect();
        let (scheme, variant) = name.split_once('/')?;
        let said =
            |key: &str, otherwise: &str| file.get(key).and_then(Json::as_str).unwrap_or(otherwise).to_owned();
        Some(json!({
            "name": name, "scheme": scheme, "title": said("name", scheme), "variant": said("variant", variant),
            "light": look.light, "order": file.get("order").and_then(Json::as_f64).unwrap_or(100.0), "colors": colors,
        }))
    };
    folders.themes().iter().filter_map(one).collect()
}

/// Each by its own name ("Svenska").
fn languages(folders: &Folders) -> Json {
    let one = |code: String| {
        let text = folders::read(&folders.language(&code)).ok().flatten()?;
        let file = config::object(&text).ok()?;
        let name = file.get("name").and_then(Json::as_str).unwrap_or(&code).to_owned();
        Some(json!({ "code": code, "name": name }))
    };
    folders.languages().into_iter().filter_map(one).collect()
}

/// A change to the user's config that's been found right.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub key: String,
    /// An entry of that object ("look": "radius"), not all of it.
    pub member: Option<String>,
    /// None: back to the default.
    pub value: Option<Json>,
}

/// `{ "key": "look", "member": "radius", "value": 8 }`: only settings the bar has, each of its own kind.
/// And of "extras", those that the pills on the bar have.
pub fn change(setup: &Setup, on_bar: &[OnBar], data: &Json) -> Result<Change, String> {
    let text = |key: &str| data.get(key).and_then(Json::as_str).map(ToOwned::to_owned);
    let key = text("key").ok_or("which setting? (\"key\")")?;
    if Which::ALL.iter().any(|which| which.key() == key) {
        return Err(format!("\"{key}\" is set with `place`"));
    }
    let member = text("member");
    let value = data.get("value").filter(|v| !v.is_null()).cloned();
    let its = setup.config.kind_of(&key).ok_or_else(|| format!("the bar has no \"{key}\""))?;
    let kind_of = |its: &str, value: &Json, name: &str| {
        let kind = config::kind(value);
        if its == kind { Ok(()) } else { Err(format!("\"{name}\" is {its}, not {kind}")) }
    };
    match (&member, &value) {
        (None, Some(value)) => kind_of(its, value, &key)?,
        (Some(member), value) => {
            let object = setup.config.default_of(&key).and_then(Json::as_object);
            let object = object.ok_or_else(|| format!("\"{key}\" has nothing in it"))?;
            let size = setup.sizes().into_iter().find(|s| key == "look" && s.key == member);
            let extra = key == "extras" && on_bar.iter().any(|p| has_extra(&setup.folders, &p.pill, member));
            let yes = Json::Bool(true);
            match (size, object.get(member).or(extra.then_some(&yes)), value) {
                (Some(size), _, Some(value)) => {
                    let right = value.as_f64().is_some_and(|v| (size.least..=size.most).contains(&v));
                    if !right {
                        return Err(format!("\"{member}\" is a number from {} to {}", size.least, size.most));
                    }
                }
                (None, Some(default), Some(value)) => kind_of(config::kind(default), value, member)?,
                (None, None, Some(_)) => return Err(format!("\"{key}\" has no \"{member}\"")),
                (_, _, None) => {}
            }
        }
        (None, None) => {}
    }
    Ok(Change { key, member, value })
}

/// `{ "pill": "battery", "on": true }`: kept for what it gives without being on the bar, or not any more. Gives what
/// `"services"` is to be, and the extras to turn on: they're part of that.
pub fn service(setup: &Setup, on_bar: &[OnBar], data: &Json) -> Result<(Option<Json>, Object), String> {
    let pill = data.get("pill").and_then(Json::as_str).unwrap_or_default();
    let on = data.get("on").and_then(Json::as_bool).ok_or("on or off? (\"on\")")?;
    let mut all = setup.config.data().get("services").and_then(Json::as_array).cloned().unwrap_or_default();
    let is = |entry: &Json| layout::pill(entry).is_some_and(|kept| kept.name == pill);
    let mut extras = Object::new();
    if !on {
        all.retain(|entry| !is(entry));
    } else if !all.iter().any(is) {
        let found = Found::new(&setup.folders, pill).ok().filter(|found| found.service().is_some());
        let found = found.ok_or_else(|| format!("\"{pill}\" gives nothing without being on the bar"))?;
        // (with the settings it has on the bar)
        let own = on_bar.iter().find(|p| p.pill == pill).map(|p| &p.own).filter(|own| !own.is_empty());
        all.push(own.map_or_else(|| json!(pill), |own| json!({ pill: own })));
        let its = found.about.get("extras").and_then(Json::as_object).into_iter().flatten();
        extras = its.map(|(id, _)| (id.clone(), Json::Bool(true))).collect();
    }
    Ok(((!all.is_empty()).then_some(Json::Array(all)), extras))
}

fn has_extra(folders: &Folders, pill: &str, id: &str) -> bool {
    Found::new(folders, pill).is_ok_and(|f| f.about.get("extras").and_then(|e| e.get(id)).is_some())
}
