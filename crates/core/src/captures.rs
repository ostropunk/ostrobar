//! What screenshots, recordings and screen sharing show of the bar and of apps, as `"captures"` in config.json says.

use crate::{
    Object,
    folders::Folders,
    pill_settings::{ActiveEntry, PillTexts},
    pills::{self, InstalledPill, NOTIFICATIONS_BUS_NAME},
};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use std::collections::{BTreeMap, BTreeSet};

/// The name under "apps" that stands for all windows that ask for a password. The windows are in
/// [`PASSWORD_PROMPTS`].
pub const PASSWORD_PROMPTS_NAME: &str = "passwordPrompts";

/// The window classes of the programs that ask for a password. The comment beside each says where the name comes from. A
/// wrong name means that a password window is shown, so add none from memory. A window with GTK or Qt is named after the
/// program's file when the program sets no name.
const PASSWORD_PROMPTS: [&str; 16] = [
    "gcr-prompter",           // GNOME's keyring and pinentry-gnome3. The program's file, gcr 3.41.2
    "hyprpolkitagent",        // appClass in src/ui/Dialog.cpp
    "lxqt-openssh-askpass",   // The program's file in CMakeLists.txt
    "lxqt-policykit-agent",   // The program's file in CMakeLists.txt
    "org.gnupg.pinentry-qt",  // setDesktopFileName in qt/main.cpp
    "org.gnupg.pinentry-qt5", // setDesktopFileName in qt5/main.cpp
    "org.kde.ksecretd",       // KDE's wallet. KAboutData in src/runtime/ksecretd/main.cpp
    "org.kde.ksshaskpass",    // KAboutData in src/main.cpp
    "org.kde.kwalletd6",      // KDE's older wallet. KAboutData in kwallet 6.5
    "org.kde.polkit-kde-authentication-agent-1", // KAboutData in main.cpp
    "pinentry",               // The link that Debian starts pinentry-gtk-2 through
    "pinentry-gtk",           // The program's file in Arch
    "pinentry-gtk-2",         // The program's file in gtk+-2/Makefile.am
    "pinentry-qt",            // The program's file, for X11
    "polkit-gnome-authentication-agent-1", // The program's file in src/Makefile.am
    "polkit-mate-authentication-agent-1", // The program's file in src/Makefile.am
];

/// The password managers that the bar suggests leaving out, each with all the names that its windows can have. The first
/// one is written in the setting. The same holds here: none from memory.
const PASSWORD_MANAGERS: [&[&str]; 7] = [
    // StartupWMClass in its desktop file for Flathub. The second is the desktop file's own name in 1Password's package,
    // and isn't confirmed as a window class.
    &["1Password", "com.onepassword.OnePassword"],
    // desktopName in apps/desktop/src/package.json, which Electron uses as the window's name.
    &["bitwarden"],
    // application_id in meson.build: now, and up to version 43.
    &["org.gnome.Seahorse", "org.gnome.seahorse.Application"],
    // application_id in meson.build.
    &["org.gnome.World.Secrets"],
    // KAboutData in src/manager/main.cpp.
    &["org.kde.kwalletmanager"],
    // setDesktopFileName in src/main.cpp, and StartupWMClass in its desktop file for X11.
    &["org.keepassxc.KeePassXC", "keepassxc"],
    // StartupWMClass in its desktop file for Flathub, and the name that Flathub's build gives the window.
    &["Proton Pass", "me.proton.Pass"],
];

/// Returns all names that the windows of this app can have. Upper and lower case are the same.
fn names_of_app(name: &str) -> Vec<&str> {
    if name == PASSWORD_PROMPTS_NAME {
        return PASSWORD_PROMPTS.to_vec();
    }
    find_manager(name).map_or_else(|| vec![name], <[_]>::to_vec)
}

fn find_manager(name: &str) -> Option<&'static [&'static str]> {
    PASSWORD_MANAGERS.into_iter().find(|names| contains_name(names, name))
}

fn contains_name(names: &[&str], name: &str) -> bool {
    names.iter().any(|known_name| known_name.eq_ignore_ascii_case(name))
}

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
    /// Something in the setting is written in a way that can't be understood, so the user may have tried to hide something. The
    /// bar and all popups are then left out, whatever else the setting says.
    has_mistakes: bool,
    pub pills: BTreeMap<String, Visibility>,
    pub apps: BTreeMap<String, Visibility>,
    /// The only apps that captures show, by the names in the setting. None if captures show everything that isn't hidden.
    chosen_apps: Option<BTreeSet<String>>,
    /// The screen that the virtual screen shows, or empty.
    shared_screen: String,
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
            has_mistakes: captures.is_some_and(|captures| !mistakes(captures).is_empty()),
            pills: read_several("pills", Visibility::FOR_PILLS),
            apps: read_several("apps", Visibility::FOR_APPS),
            chosen_apps: captures.and_then(read_chosen_apps),
            shared_screen: captures
                .and_then(|captures| captures.get("sharedScreen")?.as_str())
                .unwrap_or_default()
                .into(),
        }
    }

    /// Returns the name of the screen that a virtual screen shows, for the user to share instead of the real one. None if the user
    /// doesn't want a virtual screen.
    pub fn shared_screen(&self) -> Option<&str> {
        Some(self.shared_screen.as_str()).filter(|screen| !screen.is_empty())
    }

    fn is_app_hidden(&self) -> bool {
        self.apps.values().any(|app| *app != Visibility::Shown)
    }

    fn is_pill_hidden(&self) -> bool {
        self.hidden_pills().next().is_some()
    }

    /// Whether the bar and all popups are hidden, whatever the user has chosen for them.
    fn is_bar_always_hidden(&self) -> bool {
        self.has_mistakes || self.has_only_chosen_apps()
    }

    /// Whether captures show the bar with all its pills and cards. They are in one layer, which can only be left out as a
    /// whole.
    pub fn is_bar_shown(&self) -> bool {
        self.is_rest_of_bar_shown() && !self.is_pill_hidden()
    }

    /// Whether captures may show the pills that aren't hidden. The bar also shows the titles and pictures of windows, so it is
    /// left out when an app is, unless the user has chosen otherwise.
    fn is_rest_of_bar_shown(&self) -> bool {
        let is_shown = self.bar.map_or(!self.is_app_hidden(), |bar| bar == Visibility::Shown);
        is_shown && !self.is_bar_always_hidden()
    }

    /// Returns the pills to leave out of a copy of the bar that captures show instead of the bar itself. It is None if captures
    /// show the whole bar or nothing of it. A pill that lists everybody's notifications is left out as the popups are, because the
    /// list has those of the hidden pills too.
    pub fn pills_left_out_of_copy(&self, folders: &Folders) -> Option<BTreeSet<String>> {
        let installed_pills = folders.pill_names();
        let has_copy = self.is_pill_hidden()
            && self.is_rest_of_bar_shown()
            && self.hidden_pills().all(|name| installed_pills.iter().any(|pill| pill == name));
        if !has_copy {
            return None;
        }
        let lists_hidden_notifications = |name: &String| {
            !self.are_all_popups_shown()
                && !self.pills.contains_key(name)
                && pills::takes_bus_name(folders, name, NOTIFICATIONS_BUS_NAME)
        };
        let hidden_pills = self.hidden_pills().map(ToOwned::to_owned);
        let listing_pills = installed_pills.iter().filter(|name| lists_hidden_notifications(name)).cloned();
        Some(hidden_pills.chain(listing_pills).collect())
    }

    fn hidden_pills(&self) -> impl Iterator<Item = &str> {
        self.pills.iter().filter(|(_, pill)| **pill != Visibility::Shown).map(|(name, _)| name.as_str())
    }

    /// Whether captures show the popups that say nothing for themselves. Most pills and apps send ordinary notifications,
    /// and one program shows them all. Who sent one isn't always known, so all are left out as soon as a pill or an app is,
    /// unless the user has chosen otherwise.
    pub fn are_all_popups_shown(&self) -> bool {
        let is_something_hidden = self.is_app_hidden() || self.is_pill_hidden();
        let is_shown = self.popups.map_or(!is_something_hidden, |popups| popups == Visibility::Shown);
        is_shown && !self.is_bar_always_hidden()
    }

    /// Whether captures show only the apps that the user has chosen.
    pub fn has_only_chosen_apps(&self) -> bool {
        self.chosen_apps.is_some()
    }

    /// Whether captures leave anything out, or show a black box somewhere.
    pub fn leaves_something_out(&self) -> bool {
        !self.is_bar_shown() || !self.are_all_popups_shown() || self.is_app_hidden()
    }

    /// Whether captures show a pill's popups. `own_choice` is what the group of popups says for itself. A pill that is
    /// left out has its popups left out, whatever the group says.
    pub fn are_popups_shown(&self, pill: &str, own_choice: Option<bool>) -> bool {
        !self.is_bar_always_hidden()
            && self.pills.get(pill).is_none_or(|pill| *pill == Visibility::Shown)
            && own_choice.unwrap_or_else(|| self.are_all_popups_shown())
    }

    /// Returns the window classes of the apps with this visibility.
    pub fn window_classes(&self, visibility: Visibility) -> BTreeSet<&str> {
        let apps = self.apps.iter().filter(|(_, app)| **app == visibility).map(|(name, _)| name.as_str());
        apps.flat_map(names_of_app).collect()
    }

    /// Returns the window classes of the only apps that captures show, or None if captures show everything that isn't hidden.
    pub fn chosen_window_classes(&self) -> Option<BTreeSet<&str>> {
        Some(self.chosen_apps.as_ref()?.iter().flat_map(|name| names_of_app(name)).collect())
    }
}

/// Returns the names in "chosenApps" if "onlyChosenApps" is on. Anything else than false turns it on, because the user has
/// tried to hide something.
fn read_chosen_apps(captures: &Json) -> Option<BTreeSet<String>> {
    captures.get("onlyChosenApps").filter(|setting| **setting != false)?;
    let names = captures.get("chosenApps").and_then(Json::as_array).into_iter().flatten();
    Some(names.filter_map(Json::as_str).filter(|name| !name.is_empty()).map(ToOwned::to_owned).collect())
}

/// Finds what is written in the wrong way in `"captures"`: names that it doesn't have, and something else than an object where
/// one is needed. Returns the path to each, from "captures". A choice that doesn't exist is in [`unknown_choices`] instead.
pub(crate) fn mistakes(captures: &Json) -> Vec<Vec<&str>> {
    let Some(settings) = captures.as_object() else { return vec![vec!["captures"]] };
    let is_mistake = |(name, setting): &(&String, &Json)| match name.as_str() {
        "bar" | "popups" => false,
        "pills" | "apps" => !setting.is_object(),
        "onlyChosenApps" => !setting.is_boolean(),
        "sharedScreen" => !setting.is_string(),
        "chosenApps" => !setting.as_array().is_some_and(|names| names.iter().all(Json::is_string)),
        _ => true,
    };
    settings.iter().filter(is_mistake).map(|(name, _)| vec!["captures", name.as_str()]).collect()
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
    /// Whether the app has a window open now that the bar recognises. It is always false for a pill.
    #[serde(default)]
    pub is_open: bool,
    /// Whether the user has hidden a pill that isn't installed, or an app that has no window open now and isn't installed under
    /// this name. The name may be misspelled.
    #[serde(default)]
    pub is_not_found: bool,
    /// Whether the app is one of those that captures show when they show only chosen apps. It is always false for a pill.
    #[serde(default)]
    pub is_chosen: bool,
}

/// What a pill that manages the bar gets as "captures".
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureSummary {
    /// What captures show of the bar and the popups, with all that the user has hidden.
    pub bar: Visibility,
    pub popups: Visibility,
    /// Whether the user has said in plain words that captures show the bar or the popups, also when something else is
    /// hidden.
    #[serde(default)]
    pub is_bar_shown_by_choice: bool,
    #[serde(default)]
    pub are_popups_shown_by_choice: bool,
    pub leaves_something_out: bool,
    /// Whether captures show only the apps that the user has chosen, and not the bar or anything else.
    #[serde(default)]
    pub has_only_chosen_apps: bool,
    /// Whether that can be turned on now. It needs the compositor's capture plugin.
    #[serde(default)]
    pub can_have_only_chosen_apps: bool,
    /// Whether captures can show the rest of the bar when a pill is hidden. Otherwise the whole bar is hidden with it.
    #[serde(default)]
    pub can_show_rest_of_bar: bool,
    /// The name of the screen that the virtual screen for sharing shows. It is empty if there is no virtual screen.
    #[serde(default)]
    pub shared_screen: String,
    /// The names of the user's screens.
    #[serde(default)]
    pub screens: Vec<String>,
    /// Whether there can be a virtual screen for sharing now. It needs a new enough capture plugin.
    #[serde(default)]
    pub can_share_screen: bool,
    /// The pills in use, and those that the setting names.
    pub pills: Vec<ListedPart>,
    /// The apps with a window open, those that the setting names, and the password managers that are installed.
    pub apps: Vec<ListedPart>,
}

impl CaptureSummary {
    /// Returns the titles of the pills that hide the whole bar, because they are hidden and the rest can't be shown.
    pub fn titles_that_hide_bar(&self) -> Vec<&str> {
        // With the plugin, only a name that no pill has hides the whole bar.
        let has_plugin = self.can_have_only_chosen_apps;
        let hides_bar = |pill: &&ListedPart| {
            pill.visibility != Visibility::Shown
                && !self.can_show_rest_of_bar
                && (pill.is_not_found || !has_plugin)
        };
        self.pills.iter().filter(hides_bar).map(|pill| pill.title.as_str()).collect()
    }

    /// Carries out the switch that hides the bar or the popups. `member` is "bar" or "popups". Returns what to write in the
    /// setting, or None if the switch can't do that now. Null removes the setting, so that they are hidden again by
    /// themselves when something else is.
    pub fn turn_switch(&mut self, member: &str, is_hidden: bool) -> Option<Json> {
        let is_something_hidden =
            |parts: &[ListedPart]| parts.iter().any(|part| part.visibility != Visibility::Shown);
        // Without a choice, a hidden app hides both, and a hidden pill only the popups.
        let needs_choice =
            is_something_hidden(&self.apps) || member == "popups" && is_something_hidden(&self.pills);
        let choice = match is_hidden {
            true => Visibility::LeftOut.name().into(),
            false if needs_choice => Visibility::Shown.name().into(),
            false => Json::Null,
        };
        let is_shown_by_choice = choice == Visibility::Shown.name();
        let visibility = if is_hidden { Visibility::LeftOut } else { Visibility::Shown };
        match member {
            // The choice would change nothing now, but it would show the bar when only an app is hidden later.
            "bar" if !is_hidden && !self.titles_that_hide_bar().is_empty() => return None,
            "bar" => (self.bar, self.is_bar_shown_by_choice) = (visibility, is_shown_by_choice),
            "popups" => (self.popups, self.are_popups_shown_by_choice) = (visibility, is_shown_by_choice),
            _ => return None,
        }
        Some(choice)
    }

    /// Forgets that the user has chosen to show the bar or the popups. It is for when something new is hidden, because the
    /// user didn't think of that when they chose. Returns what to change in the setting.
    pub fn drop_shown_choices(&mut self) -> Vec<(&'static str, Json)> {
        let choices =
            [("bar", &mut self.is_bar_shown_by_choice), ("popups", &mut self.are_popups_shown_by_choice)];
        let dropped_choices = choices.into_iter().filter_map(|(member, is_shown_by_choice)| {
            std::mem::take(is_shown_by_choice).then_some((member, Json::Null))
        });
        dropped_choices.collect()
    }

    /// Whether the user gets the switch for showing only chosen apps. If it is on, it can always be turned off.
    pub fn has_switch_for_chosen_apps(&self) -> bool {
        self.can_have_only_chosen_apps || self.has_only_chosen_apps
    }

    /// Turns on or off that captures show only chosen apps. Returns what to write as "onlyChosenApps", or None if it can't be
    /// turned on now.
    pub fn set_only_chosen_apps(&mut self, is_on: bool) -> Option<Json> {
        if is_on && !self.can_have_only_chosen_apps {
            return None;
        }
        self.has_only_chosen_apps = is_on;
        Some(if is_on { true.into() } else { Json::Null })
    }

    /// Adds an app to those that are shown when only chosen apps are, or removes it. Returns what to write as "chosenApps",
    /// or null if none is left.
    pub fn choose_app(&mut self, name: &str, is_chosen: bool) -> Json {
        self.apps.iter_mut().filter(|app| app.name == name).for_each(|app| app.is_chosen = is_chosen);
        let chosen_names: Vec<_> =
            self.apps.iter().filter(|app| app.is_chosen).map(|app| app.name.as_str()).collect();
        if chosen_names.is_empty() { Json::Null } else { chosen_names.into() }
    }

    /// Returns the screens to choose between for the virtual screen, or None if there can't be one now. One that is on can always be
    /// turned off, and its screen is there also when it isn't connected.
    pub fn sharable_screens(&self) -> Option<Vec<&str>> {
        let mut screens: Vec<_> = self.screens.iter().map(String::as_str).collect();
        if !self.shared_screen.is_empty() && !screens.contains(&self.shared_screen.as_str()) {
            screens.push(&self.shared_screen);
        }
        (self.can_share_screen || !self.shared_screen.is_empty()).then_some(screens)
    }

    /// Chooses the screen that the virtual screen shows. Returns what to write as "sharedScreen", or None if it can't be chosen now. An
    /// empty name removes the virtual screen.
    pub fn share_screen(&mut self, name: &str) -> Option<Json> {
        if !name.is_empty() && !self.sharable_screens()?.contains(&name) {
            return None;
        }
        self.shared_screen = name.to_owned();
        Some(if name.is_empty() { Json::Null } else { name.into() })
    }

    /// Returns the apps that can be shown when only chosen apps are: all but those that the user has hidden and the windows that
    /// ask for a password.
    pub fn choosable_apps(&self) -> impl Iterator<Item = &ListedPart> {
        self.apps
            .iter()
            .filter(|app| app.visibility == Visibility::Shown && app.name != PASSWORD_PROMPTS_NAME)
    }

    /// `open_apps` are the window classes of the open windows. `app_title` returns the title of an app that is installed.
    /// `has_plugin` is whether the compositor has the capture plugin. The caller fills in the screens and whether one can be shared.
    pub fn new(
        settings: &CaptureSettings,
        has_plugin: bool,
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
        let installed_pills = folders.pill_names();
        let describe_pill = |name: String| {
            let visibility = visibility_of(&settings.pills, &name);
            let title = InstalledPill::new(folders, &name)
                .ok()
                .and_then(|pill| PillTexts::read_folder(&pill.folder, language).text("pill_name"));
            ListedPart {
                title: title.unwrap_or_else(|| name.clone()),
                visibility,
                is_suggested: pills::read_pill_config(folders, &name).get("private")
                    == Some(&Json::Bool(true)),
                is_open: false,
                is_not_found: visibility != Visibility::Shown && !installed_pills.contains(&name),
                is_chosen: false,
                name,
            }
        };
        let open_apps: BTreeSet<_> = open_apps.into_iter().filter(|name| !name.is_empty()).collect();
        let chosen_apps = || settings.chosen_apps.iter().flatten();
        // An app with several names is listed once, under the name in the setting if there is one.
        let listed_name = |name: &str| {
            let names = names_of_app(name);
            let in_setting = settings.apps.keys().chain(chosen_apps()).find(|key| contains_name(&names, key));
            in_setting.map_or_else(|| names[0].to_owned(), Clone::clone)
        };
        let is_prompt = |name: &String| contains_name(&PASSWORD_PROMPTS, name);
        let installed_managers =
            PASSWORD_MANAGERS.into_iter().filter(|names| names.iter().any(|name| app_title(name).is_some()));
        let mut app_names: BTreeSet<_> =
            open_apps.iter().filter(|name| !is_prompt(name)).map(|name| listed_name(name)).collect();
        app_names.extend(settings.apps.keys().cloned());
        app_names.extend(chosen_apps().map(|name| listed_name(name)));
        app_names.extend(installed_managers.map(|names| listed_name(names[0])));
        app_names.insert(PASSWORD_PROMPTS_NAME.to_owned());
        let describe_app = |name: String| {
            let is_prompts = name == PASSWORD_PROMPTS_NAME;
            let window_names = names_of_app(&name);
            let title = window_names.iter().find_map(|name| app_title(name));
            let visibility = visibility_of(&settings.apps, &name);
            let is_open = open_apps.iter().any(|open_app| contains_name(&window_names, open_app));
            let is_suggested = is_prompts || find_manager(&name).is_some();
            ListedPart {
                is_not_found: visibility != Visibility::Shown && !is_open && !is_suggested && title.is_none(),
                title: if is_prompts { String::new() } else { title.unwrap_or_else(|| name.clone()) },
                visibility,
                is_suggested,
                is_open,
                is_chosen: chosen_apps().any(|chosen_app| contains_name(&window_names, chosen_app)),
                name,
            }
        };
        let shown_if = |is_shown| if is_shown { Visibility::Shown } else { Visibility::LeftOut };
        let by_title = |mut parts: Vec<ListedPart>| {
            parts.sort_by_key(|part| part.title.to_lowercase());
            parts
        };
        let pills: Vec<_> = pill_names.into_iter().map(describe_pill).collect();
        let can_show_rest_of_bar = has_plugin && !pills.iter().any(|pill| pill.is_not_found);
        Self {
            bar: shown_if(
                settings.is_rest_of_bar_shown() && (can_show_rest_of_bar || !settings.is_pill_hidden()),
            ),
            popups: shown_if(settings.are_all_popups_shown()),
            is_bar_shown_by_choice: settings.bar == Some(Visibility::Shown),
            are_popups_shown_by_choice: settings.popups == Some(Visibility::Shown),
            leaves_something_out: settings.leaves_something_out(),
            has_only_chosen_apps: settings.has_only_chosen_apps(),
            can_have_only_chosen_apps: has_plugin,
            can_show_rest_of_bar,
            shared_screen: settings.shared_screen.clone(),
            screens: Vec::new(),
            can_share_screen: false,
            pills: by_title(pills),
            apps: by_title(app_names.into_iter().map(describe_app).collect()),
        }
    }
}
