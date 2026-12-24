//! Programs of the user's own that give a pill its data, such as the weather from their own station. See
//! docs/reference/providers.md. A pill that takes them has `"providers"` in its `<Name>Config.json`, with the
//! name of the setting that chooses one.

use crate::{config, folders, folders::Folders};
use serde_json::Value as Json;
use std::path::PathBuf;

/// The version of the format.
pub const PROVIDER_API_VERSION: u64 = 1;
/// The most credits that are shown for a provider.
const MAX_CREDITS: usize = 5;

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
pub fn list_providers(folders: &Folders, pill: &str) -> Vec<Provider> {
    let folder_entries = std::fs::read_dir(folders.providers_folder()).into_iter().flatten().flatten();
    let mut ids: Vec<_> = folder_entries.filter_map(|entry| entry.file_name().into_string().ok()).collect();
    ids.sort();
    ids.iter().filter_map(|id| read_provider(folders, pill, id).ok()).collect()
}

/// Reads one of the user's providers. The error says what is wrong with it, for the log.
pub fn read_provider(folders: &Folders, pill: &str, id: &str) -> Result<Provider, String> {
    let is_allowed = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    if id.is_empty() || !id.chars().all(is_allowed) {
        return Err(format!("\"{id}\" can't be the name of a provider"));
    }
    let folder = folders.providers_folder().join(id);
    let file = folder.join("Provider.json");
    let text = folders::read_file(&file).map_err(|e| format!("{}: {e:?}", file.display()))?;
    let text = text.ok_or_else(|| format!("{} isn't there", file.display()))?;
    let manifest = config::read_object(&text).map_err(|e| format!("{}: line {}", file.display(), e.line))?;
    if manifest.get("api").and_then(Json::as_u64) != Some(PROVIDER_API_VERSION) {
        return Err(format!("{}: \"api\" isn't {PROVIDER_API_VERSION}", file.display()));
    }
    let pill_in_manifest = manifest.get("pill").and_then(Json::as_str).unwrap_or_default();
    if pill_in_manifest != pill {
        return Err(format!("the provider \"{id}\" is for \"{pill_in_manifest}\", not for \"{pill}\""));
    }
    let program = match [folder.join("provider"), folder.join("provider.py")] {
        [program, _] if program.is_file() => vec![program],
        [_, script] if script.is_file() => vec!["python3".into(), script],
        _ => return Err(format!("{} has no \"provider\" or \"provider.py\"", folder.display())),
    };
    let trimmed_text =
        |value: Option<&Json>| value.and_then(Json::as_str).unwrap_or_default().trim().to_owned();
    let read_credit = |entry: &Json| Some((trimmed_text(entry.get("text")), trimmed_text(entry.get("link"))));
    let credits =
        manifest.get("credits").and_then(Json::as_array).into_iter().flatten().filter_map(read_credit);
    let is_web = |link: &str| link.starts_with("https://") || link.starts_with("http://");
    let credits = credits.filter(|(source, _)| !source.is_empty()).take(MAX_CREDITS);
    let name = trimmed_text(manifest.get("name"));
    Ok(Provider {
        id: id.into(),
        name: if name.is_empty() { id.into() } else { name },
        credits: credits
            .map(|(source, link)| (source, Some(link).filter(|address| is_web(address)).unwrap_or_default()))
            .collect(),
        plans_trips: manifest.get("trips") == Some(&Json::Bool(true)),
        program,
    })
}

/// Returns the pill's setting that chooses a provider, if the pill takes the user's own.
pub(crate) fn provider_setting(pill_config: &crate::Object) -> Option<&str> {
    pill_config.get("providers").and_then(Json::as_str)
}
