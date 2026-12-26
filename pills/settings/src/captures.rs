//! Changes what captures show of the bar, single pills and apps.

use ostrobar_pill::captures::{CaptureSummary, ListedPart, Visibility};
use serde::Deserialize;
use serde_json::{Map, Value as Json, json};

fn is_unfollowed(part: &ListedPart) -> bool {
    part.is_suggested && part.visibility == Visibility::Shown
}

/// Whether something that should be hidden, as the bar suggests, is shown.
pub fn has_unfollowed_suggestions(summary: &CaptureSummary) -> bool {
    summary.pills.iter().chain(&summary.apps).any(is_unfollowed)
}

/// Carries out an action on the page. It changes the summary, so that another change made before the bar answers starts
/// from it. Returns the settings in `"captures"` to change, each with its new value. Null removes a setting, because
/// "shown" is the default. Returns nothing if it isn't such an action.
///
/// If something new is hidden, and the user has chosen earlier to show the bar or the popups anyway, that choice is removed.
/// It comes first, so that nothing is shown in between.
pub fn change(
    summary: &mut CaptureSummary,
    kind: &str,
    target: &str,
    value: &Json,
) -> Vec<(&'static str, Json)> {
    let hidden_before = hidden_names(summary);
    let mut changes = change_parts(summary, kind, target, value);
    if hidden_names(summary).iter().any(|name| !hidden_before.contains(name)) {
        changes.splice(0..0, summary.drop_shown_choices());
    }
    changes
}

/// Whether the changes hide the bar or the popups again, although the user had chosen to show them.
pub fn hides_again(changes: &[(&str, Json)]) -> bool {
    changes.iter().any(|(member, _)| ["pills", "apps"].contains(member))
        && changes.iter().any(|(member, _)| ["bar", "popups"].contains(member))
}

/// Returns the names of the pills and the apps that are hidden, with "pills" or "apps" before each.
fn hidden_names(summary: &CaptureSummary) -> Vec<(&'static str, String)> {
    let lists = [("pills", &summary.pills), ("apps", &summary.apps)];
    let parts = lists.into_iter().flat_map(|(member, parts)| parts.iter().map(move |part| (member, part)));
    let hidden_parts = parts.filter(|(_, part)| part.visibility != Visibility::Shown);
    hidden_parts.map(|(member, part)| (member, part.name.clone())).collect()
}

fn change_parts(
    summary: &mut CaptureSummary,
    kind: &str,
    target: &str,
    value: &Json,
) -> Vec<(&'static str, Json)> {
    let hidden_if_on = if *value == true { Visibility::LeftOut } else { Visibility::Shown };
    let set_one = |parts: &mut [ListedPart], visibility| {
        parts.iter_mut().filter(|part| part.name == target).for_each(|part| part.visibility = visibility);
    };
    match (kind, target) {
        ("captures", _) => ["bar", "popups"]
            .into_iter()
            .filter(|member| *member == target)
            .filter_map(|member| Some((member, summary.turn_switch(member, *value == true)?)))
            .collect(),
        ("capturedPill", _) => {
            set_one(&mut summary.pills, hidden_if_on);
            vec![("pills", hidden_parts(&summary.pills))]
        }
        ("capturedApp", _) => {
            let Ok(visibility) = Visibility::deserialize(value) else { return Vec::new() };
            set_one(&mut summary.apps, visibility);
            vec![("apps", hidden_parts(&summary.apps))]
        }
        ("onlyChosenApps", _) => {
            let setting = summary.set_only_chosen_apps(*value == true);
            setting.into_iter().map(|setting| ("onlyChosenApps", setting)).collect()
        }
        ("chosenApp", _) => vec![("chosenApps", summary.choose_app(target, *value == true))],
        ("sharedScreen", _) => {
            let setting = value.as_str().and_then(|screen| summary.share_screen(screen));
            setting.into_iter().map(|setting| ("sharedScreen", setting)).collect()
        }
        ("hideSuggested", _) => {
            let lists = [("pills", &mut summary.pills), ("apps", &mut summary.apps)];
            let hide_suggested = |(member, parts): (&'static str, &mut Vec<ListedPart>)| {
                let mut has_changed = false;
                for part in parts.iter_mut().filter(|part| is_unfollowed(part)) {
                    (part.visibility, has_changed) = (Visibility::LeftOut, true);
                }
                has_changed.then(|| (member, hidden_parts(parts)))
            };
            lists.into_iter().filter_map(hide_suggested).collect()
        }
        _ => Vec::new(),
    }
}

/// Returns the value of "pills" or "apps" in the setting: everything that isn't shown.
fn hidden_parts(parts: &[ListedPart]) -> Json {
    let hidden_parts: Map<String, Json> = parts
        .iter()
        .filter(|part| part.visibility != Visibility::Shown)
        .map(|part| (part.name.clone(), json!(part.visibility)))
        .collect();
    if hidden_parts.is_empty() { Json::Null } else { Json::Object(hidden_parts) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(name: &str, visibility: Visibility, is_suggested: bool) -> ListedPart {
        ListedPart {
            name: name.into(),
            title: name.into(),
            visibility,
            is_suggested,
            is_open: false,
            is_not_found: false,
            is_chosen: false,
        }
    }

    #[test]
    fn apps_are_chosen_one_at_a_time() {
        let mut summary = CaptureSummary {
            apps: vec![part("a", Visibility::Shown, false), part("b", Visibility::Shown, false)],
            ..CaptureSummary::default()
        };
        assert_eq!(change(&mut summary, "onlyChosenApps", "", &json!(true)), [], "there is no plugin");
        summary.can_have_only_chosen_apps = true;
        let mut change = |kind, target, value| change(&mut summary, kind, target, &json!(value));
        assert_eq!(change("onlyChosenApps", "", true), [("onlyChosenApps", json!(true))]);
        assert_eq!(change("chosenApp", "b", true), [("chosenApps", json!(["b"]))]);
        assert_eq!(change("chosenApp", "a", true), [("chosenApps", json!(["a", "b"]))]);
        assert_eq!(change("chosenApp", "b", false), [("chosenApps", json!(["a"]))]);
        assert_eq!(
            change("chosenApp", "a", false),
            [("chosenApps", Json::Null)],
            "none is the same as no setting"
        );
        // It can always be turned off, and the choice of apps stays.
        assert_eq!(change("onlyChosenApps", "", false), [("onlyChosenApps", Json::Null)]);
    }

    #[test]
    fn a_screen_to_share_can_always_be_turned_off() {
        let mut summary = CaptureSummary { screens: vec!["DP-1".into()], ..CaptureSummary::default() };
        assert_eq!(change(&mut summary, "sharedScreen", "", &json!("DP-1")), [], "the plugin can't do it");
        summary.can_share_screen = true;
        assert_eq!(change(&mut summary, "sharedScreen", "", &json!("DP-9")), [], "there is no such screen");
        assert_eq!(
            change(&mut summary, "sharedScreen", "", &json!("DP-1")),
            [("sharedScreen", json!("DP-1"))]
        );
        summary.can_share_screen = false;
        assert_eq!(change(&mut summary, "sharedScreen", "", &json!("")), [("sharedScreen", Json::Null)]);
    }

    #[test]
    fn one_choice_leaves_the_others_as_they_are() {
        let mut summary = CaptureSummary {
            pills: vec![part("mail", Visibility::LeftOut, true), part("phone", Visibility::Shown, true)],
            apps: vec![part("a", Visibility::BlackBox, false), part("b:c", Visibility::Shown, false)],
            ..CaptureSummary::default()
        };
        let mut change = |kind, target, value| change(&mut summary, kind, target, &value);
        assert_eq!(change("captures", "bar", json!(true)), [("bar", json!("leftOut"))]);
        // Something is hidden, so the popups are only shown if the user says so.
        assert_eq!(change("captures", "popups", json!(false)), [("popups", json!("shown"))]);
        assert_eq!(change("captures", "sound", json!(true)), []);
        // Two changes before the bar has answered.
        let both_pills = json!({ "mail": "leftOut", "phone": "leftOut" });
        assert_eq!(
            change("capturedPill", "phone", json!(true)),
            [("popups", Json::Null), ("pills", both_pills)]
        );
        assert_eq!(change("capturedPill", "mail", json!(false)), [("pills", json!({ "phone": "leftOut" }))]);
        let both_apps = json!({ "a": "blackBox", "b:c": "leftOut" });
        assert_eq!(change("capturedApp", "b:c", json!("leftOut")), [("apps", both_apps)]);
        assert_eq!(change("capturedApp", "a", json!("hidden")), []);
        assert_eq!(change("capturedApp", "b:c", json!("shown")), [("apps", json!({ "a": "blackBox" }))]);
        assert_eq!(change("capturedApp", "a", json!("shown")), [("apps", Json::Null)]);
        change("capturedPill", "phone", json!(false));
        assert_eq!(change("captures", "popups", json!(false)), [("popups", Json::Null)]);
    }

    /// The user showed the popups while only mail was hidden, and hides the phone months later.
    #[test]
    fn popups_that_were_shown_are_hidden_again_with_something_new() {
        let mut summary = CaptureSummary {
            pills: vec![part("mail", Visibility::LeftOut, true), part("phone", Visibility::Shown, true)],
            apps: vec![part("a", Visibility::Shown, false)],
            ..CaptureSummary::default()
        };
        let mut change = |kind, target, value| change(&mut summary, kind, target, &value);
        assert_eq!(change("captures", "popups", json!(false)), [("popups", json!("shown"))]);
        let changes = change("capturedPill", "phone", json!(true));
        let both_pills = json!({ "mail": "leftOut", "phone": "leftOut" });
        assert_eq!(changes, [("popups", Json::Null), ("pills", both_pills)]);
        assert!(hides_again(&changes));
        // To show something, or to hide it in another way, changes nothing else.
        assert_eq!(change("captures", "popups", json!(false)), [("popups", json!("shown"))]);
        let changes = change("capturedPill", "phone", json!(false));
        assert!(changes.len() == 1 && !hides_again(&changes), "{changes:?}");
        assert_eq!(change("capturedApp", "a", json!("leftOut")).len(), 2);
        change("captures", "popups", json!(false));
        assert_eq!(change("capturedApp", "a", json!("blackBox")).len(), 1);
    }

    /// The bar can't be shown while a pill is hidden. If the choice were saved, a hidden app would show in the bar later.
    #[test]
    fn the_bar_cant_be_shown_while_a_pill_is_hidden() {
        let mut summary = CaptureSummary {
            bar: Visibility::LeftOut,
            pills: vec![part("mail", Visibility::LeftOut, true)],
            apps: vec![part("a", Visibility::Shown, false), part("b", Visibility::Shown, false)],
            ..CaptureSummary::default()
        };
        assert_eq!(change(&mut summary, "captures", "bar", &json!(false)), []);
        assert!(summary.bar == Visibility::LeftOut && !summary.is_bar_shown_by_choice);
        // Unless captures can show the rest of it.
        let mut summary_with_rest = CaptureSummary { can_show_rest_of_bar: true, ..summary.clone() };
        assert_eq!(
            change(&mut summary_with_rest, "captures", "bar", &json!(false)),
            [("bar", Json::Null)],
            "a choice would show the bar if an app is hidden later"
        );
        change(&mut summary, "capturedPill", "mail", &json!(false));
        change(&mut summary, "capturedApp", "a", &json!("leftOut"));
        assert_eq!(change(&mut summary, "captures", "bar", &json!(false)), [("bar", json!("shown"))]);
        assert_eq!(change(&mut summary, "capturedApp", "b", &json!("leftOut"))[0], ("bar", Json::Null));
    }

    #[test]
    fn all_suggestions_are_followed_at_once() {
        let mut summary = CaptureSummary {
            pills: vec![
                part("clock", Visibility::Shown, false),
                part("mail", Visibility::Shown, true),
                part("phone", Visibility::LeftOut, false),
            ],
            apps: vec![part("a", Visibility::BlackBox, true)],
            ..CaptureSummary::default()
        };
        assert!(has_unfollowed_suggestions(&summary));
        summary.are_popups_shown_by_choice = true;
        // What the user has already chosen for a suggested app stays.
        assert_eq!(
            change(&mut summary, "hideSuggested", "", &Json::Null),
            [("popups", Json::Null), ("pills", json!({ "mail": "leftOut", "phone": "leftOut" }))]
        );
        assert!(!has_unfollowed_suggestions(&summary));
    }
}
