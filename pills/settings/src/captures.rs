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
pub fn change(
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
        ("captures", "bar") => {
            summary.bar = hidden_if_on;
            vec![("bar", summary.choice_for_switch(*value == true))]
        }
        ("captures", "popups") => {
            summary.popups = hidden_if_on;
            vec![("popups", summary.choice_for_switch(*value == true))]
        }
        ("capturedPill", _) => {
            set_one(&mut summary.pills, hidden_if_on);
            vec![("pills", hidden_parts(&summary.pills))]
        }
        ("capturedApp", _) => {
            let Ok(visibility) = Visibility::deserialize(value) else { return Vec::new() };
            set_one(&mut summary.apps, visibility);
            vec![("apps", hidden_parts(&summary.apps))]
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
        ListedPart { name: name.into(), title: name.into(), visibility, is_suggested, is_open: false }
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
        assert_eq!(change("capturedPill", "phone", json!(true)), [("pills", both_pills)]);
        assert_eq!(change("capturedPill", "mail", json!(false)), [("pills", json!({ "phone": "leftOut" }))]);
        let both_apps = json!({ "a": "blackBox", "b:c": "leftOut" });
        assert_eq!(change("capturedApp", "b:c", json!("leftOut")), [("apps", both_apps)]);
        assert_eq!(change("capturedApp", "a", json!("hidden")), []);
        assert_eq!(change("capturedApp", "b:c", json!("shown")), [("apps", json!({ "a": "blackBox" }))]);
        assert_eq!(change("capturedApp", "a", json!("shown")), [("apps", Json::Null)]);
        change("capturedPill", "phone", json!(false));
        assert_eq!(change("captures", "popups", json!(false)), [("popups", Json::Null)]);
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
        // What the user has already chosen for a suggested app stays.
        assert_eq!(
            change(&mut summary, "hideSuggested", "", &Json::Null),
            [("pills", json!({ "mail": "leftOut", "phone": "leftOut" }))]
        );
        assert!(!has_unfollowed_suggestions(&summary));
    }
}
