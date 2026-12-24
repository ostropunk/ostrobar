//! Programs of the user's own that give a pill its data, such as the weather from their own station. See
//! docs/reference/providers.md. A pill that takes them has `"providers"` in its `<Name>Config.json`, with the
//! name of the setting that chooses one.

use crate::{config, folders, folders::Folders};
use serde_json::Value as Json;
use std::path::PathBuf;

/// The version of the format.
pub const API: u64 = 1;
/// The most credits that are shown for a provider.
const CREDITS: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Provider {
    /// The name of its folder, which is also its name in the user's config.
    pub id: String,
    pub name: String,
    /// Where the data comes from, each with the address of a page or an empty text.
    pub credits: Vec<(String, String)>,
    /// Whether it can also plan trips. This is only for departures.
    pub plans_trips: bool,
    /// The program with its arguments. It is empty if there is no such provider.
    pub program: Vec<PathBuf>,
}

impl Provider {
    /// Returns what stands in for a provider that the user has chosen but that isn't there.
    pub fn missing(id: &str) -> Self {
        Self { id: id.into(), name: id.into(), credits: Vec::new(), plans_trips: false, program: Vec::new() }
    }
}

/// Lists the user's providers for a pill, without those that can't be used.
pub fn all(folders: &Folders, pill: &str) -> Vec<Provider> {
    let there = std::fs::read_dir(folders.providers()).into_iter().flatten().flatten();
    let mut ids: Vec<_> = there.filter_map(|one| one.file_name().into_string().ok()).collect();
    ids.sort();
    ids.iter().filter_map(|id| read(folders, pill, id).ok()).collect()
}

/// Reads one of the user's providers. The error says what is wrong with it, for the log.
pub fn read(folders: &Folders, pill: &str, id: &str) -> Result<Provider, String> {
    let is_plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    if id.is_empty() || !id.chars().all(is_plain) {
        return Err(format!("\"{id}\" can't be the name of a provider"));
    }
    let folder = folders.providers().join(id);
    let file = folder.join("Provider.json");
    let text = folders::read(&file).map_err(|e| format!("{}: {e:?}", file.display()))?;
    let text = text.ok_or_else(|| format!("{} isn't there", file.display()))?;
    let about = config::object(&text).map_err(|e| format!("{}: line {}", file.display(), e.line))?;
    if about.get("api").and_then(Json::as_u64) != Some(API) {
        return Err(format!("{}: \"api\" isn't {API}", file.display()));
    }
    let its = about.get("pill").and_then(Json::as_str).unwrap_or_default();
    if its != pill {
        return Err(format!("the provider \"{id}\" is for \"{its}\", not for \"{pill}\""));
    }
    let program = match [folder.join("provider"), folder.join("provider.py")] {
        [program, _] if program.is_file() => vec![program],
        [_, script] if script.is_file() => vec!["python3".into(), script],
        _ => return Err(format!("{} has no \"provider\" or \"provider.py\"", folder.display())),
    };
    let text = |of: Option<&Json>| of.and_then(Json::as_str).unwrap_or_default().trim().to_owned();
    let credit = |one: &Json| Some((text(one.get("text")), text(one.get("link"))));
    let credits = about.get("credits").and_then(Json::as_array).into_iter().flatten().filter_map(credit);
    let is_web = |link: &str| link.starts_with("https://") || link.starts_with("http://");
    let credits = credits.filter(|(said, _)| !said.is_empty()).take(CREDITS);
    let name = text(about.get("name"));
    Ok(Provider {
        id: id.into(),
        name: if name.is_empty() { id.into() } else { name },
        credits: credits
            .map(|(said, link)| (said, Some(link).filter(|l| is_web(l)).unwrap_or_default()))
            .collect(),
        plans_trips: about.get("trips") == Some(&Json::Bool(true)),
        program,
    })
}

/// Returns the pill's setting that chooses a provider, if the pill takes the user's own.
pub(crate) fn setting(about: &crate::Object) -> Option<&str> {
    about.get("providers").and_then(Json::as_str)
}
