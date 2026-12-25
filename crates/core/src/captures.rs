//! What screenshots, recordings and screen sharing show of the bar and of apps, as `"captures"` in config.json says.

use crate::{
    Object,
    folders::Folders,
    pill_settings::{ActiveEntry, PillTexts},
    pills::{self, InstalledPill},
};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use std::collections::{BTreeMap, BTreeSet};

/// The name under "apps" that stands for all windows that ask for a password. The windows are in
/// [`PASSWORD_PROMPTS`].
pub const PASSWORD_PROMPTS_NAME: &str = "passwordPrompts";

/// The window classes of the programs that ask for a password.
const PASSWORD_PROMPTS: [&str; 13] = [
    "gcr-prompter",
    "hyprpolkitagent",
    "lxqt-openssh-askpass",
    "lxqt-policykit-agent",
    "mate-polkit",
    "org.gnupg.pinentry-qt",
    "org.gnupg.pinentry-qt5",
    "org.kde.ksshaskpass",
    "org.kde.polkit-kde-authentication-agent-1",
    "pinentry-gnome3",
    "pinentry-gtk",
    "pinentry-qt",
    "polkit-gnome-authentication-agent-1",
];

/// The window classes of password managers. The bar suggests leaving them out.
const PASSWORD_MANAGERS: [&str; 9] = [
    "1password",
    "bitwarden",
    "com.bitwarden.desktop",
    "org.gnome.seahorse.Application",
    "org.gnome.World.Secrets",
    "org.kde.kwalletmanager",
    "org.keepassxc.KeePassXC",
    "proton-pass",
    "Proton Pass",
];

/// What captures show of something.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Visibility {
    #[default]
    Shown,
    LeftOut,
    /// Others see that something is there, but not what. Only an app can have this.
    BlackBox,
}

impl Visibility {
    pub fn name(self) -> &'static str {
        match self {
            Self::Shown => "shown",
            Self::LeftOut => "leftOut",
            Self::BlackBox => "blackBox",
        }
    }

    /// The choices for a pill.
    const FOR_PILLS: &[Self] = &[Self::Shown, Self::LeftOut];
    const FOR_APPS: &[Self] = &[Self::Shown, Self::LeftOut, Self::BlackBox];

    /// Reads one of `choices`. Anything else, such as a misspelled word, leaves the thing out, because the user has
    /// tried to hide something.
    fn read(setting: &Json, choices: &[Self]) -> Self {
        choices.iter().copied().find(|choice| setting == choice.name()).unwrap_or(Self::LeftOut)
    }
}

/// The choice for the bar or the popups that hides them as soon as the user hides something else that they can show, such
/// as an app's windows or a mail. It is the default.
const AUTOMATIC: &str = "automatic";
const CHOICES_FOR_BAR: [&str; 3] = [AUTOMATIC, "shown", "leftOut"];

/// `"captures"` in config.json.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureSettings {
    /// The user's own choice for the bar and for the popups. None is [`AUTOMATIC`].
    bar: Option<Visibility>,
    popups: Option<Visibility>,
    pub pills: BTreeMap<String, Visibility>,
    pub apps: BTreeMap<String, Visibility>,
}

impl CaptureSettings {
    /// `all_settings` is the whole config with the defaults.
    pub fn new(all_settings: &Object) -> Self {
        let captures = all_settings.get("captures");
        let read_one = |key: &str| {
            let setting =
                captures.and_then(|captures| captures.get(key)).filter(|value| *value != AUTOMATIC)?;
            Some(Visibility::read(setting, Visibility::FOR_PILLS))
        };
        let read_several = |key: &str, choices| {
            let settings = captures.and_then(|captures| captures.get(key)).and_then(Json::as_object);
            let read_entry =
                |(name, setting): (&String, &Json)| (name.clone(), Visibility::read(setting, choices));
            settings.into_iter().flatten().map(read_entry).collect()
        };
        Self {
            bar: read_one("bar"),
            popups: read_one("popups"),
            pills: read_several("pills", Visibility::FOR_PILLS),
            apps: read_several("apps", Visibility::FOR_APPS),
        }
    }

    fn is_app_hidden(&self) -> bool {
        self.apps.values().any(|app| *app != Visibility::Shown)
    }

    fn is_pill_hidden(&self) -> bool {
        self.pills.values().any(|pill| *pill != Visibility::Shown)
    }

    /// Whether captures show the bar. All pills and cards are in one layer, which can only be left out as a whole. So
    /// if one pill is left out, the whole bar is. The bar also shows the titles and pictures of windows, so it is left out
    /// when an app is, unless the user has chosen otherwise.
    pub fn is_bar_shown(&self) -> bool {
        let is_shown = self.bar.map_or(!self.is_app_hidden(), |bar| bar == Visibility::Shown);
        is_shown && !self.is_pill_hidden()
    }

    /// Whether captures show the popups that say nothing for themselves. Most pills and apps send ordinary notifications,
    /// and one program shows them all. Who sent one isn't always known, so all are left out as soon as a pill or an app is,
    /// unless the user has chosen otherwise.
    pub fn are_all_popups_shown(&self) -> bool {
        let is_something_hidden = self.is_app_hidden() || self.is_pill_hidden();
        self.popups.map_or(!is_something_hidden, |popups| popups == Visibility::Shown)
    }

    /// Whether captures leave anything out, or show a black box somewhere.
    pub fn leaves_something_out(&self) -> bool {
        !self.is_bar_shown() || !self.are_all_popups_shown() || self.is_app_hidden()
    }

    /// Whether captures show a pill's popups. `own_choice` is what the group of popups says for itself. A pill that is
    /// left out has its popups left out, whatever the group says.
    pub fn are_popups_shown(&self, pill: &str, own_choice: Option<bool>) -> bool {
        self.pills.get(pill).is_none_or(|pill| *pill == Visibility::Shown)
            && own_choice.unwrap_or_else(|| self.are_all_popups_shown())
    }

    /// Returns the window classes of the apps with this visibility.
    pub fn window_classes(&self, visibility: Visibility) -> BTreeSet<&str> {
        let apps = self.apps.iter().filter(|(_, app)| **app == visibility).map(|(name, _)| name.as_str());
        apps.flat_map(
            |name| if name == PASSWORD_PROMPTS_NAME { PASSWORD_PROMPTS.to_vec() } else { vec![name] },
        )
        .collect()
    }
}

/// Finds the choices in the user's `"captures"` that don't exist. Returns the path to each, its text and the choices that
/// there are.
pub(crate) fn unknown_choices(user_settings: &Object) -> Vec<(Vec<String>, String, String)> {
    let mut unknown_choices = Vec::new();
    let Some(captures) = user_settings.get("captures") else { return unknown_choices };
    let mut check = |path: &[&str], setting: &Json, choice_names: &[&str]| {
        if !choice_names.iter().any(|name| setting == name) {
            let text = setting.as_str().map_or_else(|| setting.to_string(), ToOwned::to_owned);
            let path = path.iter().map(|&key| key.to_owned()).collect();
            unknown_choices.push((path, text, choice_names.join(", ")));
        }
    };
    for key in ["bar", "popups"] {
        if let Some(setting) = captures.get(key) {
            check(&["captures", key], setting, &CHOICES_FOR_BAR);
        }
    }
    for (key, choices) in [("pills", Visibility::FOR_PILLS), ("apps", Visibility::FOR_APPS)] {
        let choice_names: Vec<_> = choices.iter().map(|choice| choice.name()).collect();
        for (name, setting) in captures.get(key).and_then(Json::as_object).into_iter().flatten() {
            check(&["captures", key, name], setting, &choice_names);
        }
    }
    unknown_choices
}

/// A pill or an app in the summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListedPart {
    /// The pill's name or the app's window class. It is the name under "pills" or "apps" in the setting.
    pub name: String,
    /// The title in the user's language. It is empty for [`PASSWORD_PROMPTS_NAME`].
    pub title: String,
    pub visibility: Visibility,
    /// Whether it says that it shows private things, or is known to do so.
    pub is_suggested: bool,
}

/// What a pill that manages the bar gets as "captures".
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureSummary {
    /// What captures show of the bar and the popups, with all that the user has hidden.
    pub bar: Visibility,
    pub popups: Visibility,
    pub leaves_something_out: bool,
    /// The pills in use, and those that the setting names.
    pub pills: Vec<ListedPart>,
    /// The apps with a window open, those that the setting names, and the password managers that are installed.
    pub apps: Vec<ListedPart>,
}

impl CaptureSummary {
    /// Returns what to write in the setting for the bar or the popups when the user turns its switch on or off. Null
    /// removes it, so that they are hidden again by themselves when something else is.
    pub fn choice_for_switch(&self, is_hidden: bool) -> Json {
        let mut parts = self.pills.iter().chain(&self.apps);
        if is_hidden {
            Visibility::LeftOut.name().into()
        } else if parts.any(|part| part.visibility != Visibility::Shown) {
            Visibility::Shown.name().into()
        } else {
            Json::Null
        }
    }

    /// `open_apps` are the window classes of the open windows. `app_title` returns the title of an app that is installed.
    pub fn new(
        settings: &CaptureSettings,
        folders: &Folders,
        language: &str,
        active_pills: &[ActiveEntry],
        open_apps: impl IntoIterator<Item = String>,
        app_title: impl Fn(&str) -> Option<String>,
    ) -> Self {
        let visibility_of = |parts: &BTreeMap<String, Visibility>, name: &str| {
            parts.get(name).copied().unwrap_or(Visibility::Shown)
        };
        let pill_names: BTreeSet<_> =
            active_pills.iter().map(|pill| &pill.pill).chain(settings.pills.keys()).cloned().collect();
        let describe_pill = |name: String| {
            let title = InstalledPill::new(folders, &name)
                .ok()
                .and_then(|pill| PillTexts::read_folder(&pill.folder, language).text("pill_name"));
            ListedPart {
                title: title.unwrap_or_else(|| name.clone()),
                visibility: visibility_of(&settings.pills, &name),
                is_suggested: pills::read_pill_config(folders, &name).get("private")
                    == Some(&Json::Bool(true)),
                name,
            }
        };
        let installed_managers = PASSWORD_MANAGERS.iter().filter(|name| app_title(name).is_some());
        let mut app_names: BTreeSet<_> = open_apps.into_iter().filter(|name| !name.is_empty()).collect();
        app_names.extend(settings.apps.keys().cloned());
        app_names.extend(installed_managers.map(|&name| name.to_owned()));
        app_names.insert(PASSWORD_PROMPTS_NAME.to_owned());
        let describe_app = |name: String| {
            let is_prompts = name == PASSWORD_PROMPTS_NAME;
            ListedPart {
                title: if is_prompts {
                    String::new()
                } else {
                    app_title(&name).unwrap_or_else(|| name.clone())
                },
                visibility: visibility_of(&settings.apps, &name),
                is_suggested: is_prompts || PASSWORD_MANAGERS.contains(&name.as_str()),
                name,
            }
        };
        let shown_if = |is_shown| if is_shown { Visibility::Shown } else { Visibility::LeftOut };
        let by_title = |mut parts: Vec<ListedPart>| {
            parts.sort_by_key(|part| part.title.to_lowercase());
            parts
        };
        Self {
            bar: shown_if(settings.is_bar_shown()),
            popups: shown_if(settings.are_all_popups_shown()),
            leaves_something_out: settings.leaves_something_out(),
            pills: by_title(pill_names.into_iter().map(describe_pill).collect()),
            apps: by_title(app_names.into_iter().map(describe_app).collect()),
        }
    }
}
