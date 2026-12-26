//! What `ostrobar setup` can set up outside the bar. These pages show which of it is set up, and open a
//! terminal where the user can set up the rest.

use crate::{
    BarState,
    aids::Aid,
    captures,
    elements::{button, drop_down, heading, help_text, state_line, toggle, wrapped_label},
    lens,
};
use ostrobar_pill::{
    TerminalWindow, Texts,
    captures::{CaptureSummary, ListedPart, PASSWORD_PROMPTS_NAME, Visibility},
    elements::small_wrapped_text,
    launch_in_terminal,
};
use ostrobar_protocol::node::Node;
use serde::Deserialize;

#[derive(Debug, Default, Deserialize)]
pub struct SetupState {
    /// Every accessibility aid, and whether it is set up.
    accessibility: Vec<(String, bool)>,
    /// Whether the capture plugin is loaded. None if that isn't known.
    capture: Option<bool>,
    command: Vec<String>,
}

impl SetupState {
    /// Whether the bar has told the pill which command starts the set-up.
    pub fn has_command(&self) -> bool {
        !self.command.is_empty()
    }

    /// Runs one step of the set-up in a terminal. Returns false if the bar hasn't told the command yet.
    pub fn start_step(&self, step: &[&str], title: &str, texts: &Texts) -> bool {
        if !self.has_command() {
            return false;
        }
        let end_text = texts.t("done_press_enter_to_close", &[]);
        let mut command: Vec<_> = self.command.iter().map(String::as_str).collect();
        command.extend(step);
        let window = TerminalWindow {
            class: "ostrobar-setup",
            title,
            end_text: &end_text,
            ..TerminalWindow::default()
        };
        launch_in_terminal(&command, &window);
        true
    }

    /// Builds the page with the accessibility aids. The ones that are only settings have a switch each, and
    /// the others are set up in a terminal.
    pub fn accessibility_page(&self, bar_state: &BarState, texts: &Texts) -> Node {
        let t = |key: &str| texts.t(key, &[]);
        let mut parts: Vec<_> = Aid::ALL
            .iter()
            .map(|(aid, aid_name)| {
                toggle(t(&format!("option.{aid_name}")), aid.is_on(bar_state), format!("aid:{aid_name}"))
            })
            .collect();
        parts.push(help_text(t("aids_take_effect_at_once")));
        parts.extend(lens::lens_section(bar_state, texts));
        parts.push(heading(t("more_aids")));
        parts.push(help_text(t("what_the_installer_sets_up_for")));
        parts.push(help_text(t("a_screen_reader_reads_that_terminal")));
        let other_aids = self.accessibility.iter().filter(|(aid_name, _)| Aid::from_name(aid_name).is_none());
        parts.extend(other_aids.map(|(aid_name, is_set_up)| {
            let name = t(&format!("option.{aid_name}"));
            let (sign, state) = if *is_set_up { ("✓", t("is_set_up")) } else { ("–", t("not_set_up")) };
            state_line(wrapped_label(name.clone()), &name, sign, &state, *is_set_up)
                .id(format!("aid {aid_name}"))
        }));
        parts.push(button(t("choose_and_set_up"), "", "setUp:accessibility"));
        parts.push(help_text(t("taking_one_out_again_install_sh")));
        crate::elements::column(1.5, parts)
    }

    /// Builds the page with what captures show. Without a summary, the bar hasn't told yet.
    /// `has_hidden_again` is whether the last change hid the bar or the popups again, although the user had chosen to show
    /// them. `missing_line` is how to add the line without which the compositor doesn't load the bar's files.
    pub fn captures_page(
        &self,
        summary: Option<&CaptureSummary>,
        has_hidden_again: bool,
        missing_line: Vec<Node>,
        texts: &Texts,
    ) -> Node {
        let t = |key: &str| texts.t(key, &[]);
        let mut parts = vec![help_text(t("what_screenshots_recordings_and_screen_sharing"))];
        let Some(summary) = summary else { return crate::elements::column(1.5, parts) };
        if summary.has_switch_for_chosen_apps() {
            let label = t("only_chosen_apps_in_captures");
            parts.push(toggle(label, summary.has_only_chosen_apps, "onlyChosenApps"));
        }
        parts.extend(if summary.has_only_chosen_apps {
            chosen_apps_part(summary, texts)
        } else {
            hidden_parts(summary, has_hidden_again, texts)
        });
        parts.extend(summary.sharable_screens().into_iter().flat_map(|screens| {
            let names = screens.into_iter().map(|name| (name.to_owned(), name.to_owned()));
            let options = std::iter::once((String::new(), t("no_screen_to_share"))).chain(names).collect();
            let choice = drop_down(t("screen_to_share"), options, &summary.shared_screen, "sharedScreen");
            [heading(t("screen_sharing")), choice, help_text(t("what_the_screen_to_share_is"))]
        }));
        if summary.leaves_something_out {
            if !missing_line.is_empty() {
                parts.push(
                    small_wrapped_text(t("hyprland_doesnt_load_what_is_hidden"), "warning").id("notLoaded"),
                );
                parts.extend(missing_line);
            }
            parts.push(help_text(t("screen_recordings_then_go_through_the")));
            parts.push(help_text(t("some_programs_show_everything")));
        }
        match self.capture {
            Some(true) => parts.push(help_text(format!("✓ {}", t("the_capture_plugin_is_loaded_what")))),
            Some(false) => {
                let color = if summary.leaves_something_out { "warning" } else { "textFaint" };
                let warning = small_wrapped_text(t("without_the_capture_plugin_what_s"), color);
                parts.push(warning);
                parts.push(button(t("install_the_capture_plugin"), "", "setUp:capture"));
            }
            None => {}
        }
        crate::elements::column(1.5, parts)
    }
}

/// Builds the part of the page with captures where the user chooses what to hide. `has_hidden_again` is as in
/// [`SetupState::captures_page`].
fn hidden_parts(summary: &CaptureSummary, has_hidden_again: bool, texts: &Texts) -> Vec<Node> {
    let t = |key: &str| texts.t(key, &[]);
    let mut parts = Vec::new();
    let is_hidden = |visibility| visibility != Visibility::Shown;
    let hidden_titles = summary.titles_that_hide_bar();
    parts.push(if hidden_titles.is_empty() {
        toggle(t("no_bar_in_captures"), is_hidden(summary.bar), "captures:bar")
    } else {
        let names = hidden_titles.join(", ");
        help_text(texts.t("a_hidden_pill_hides_the_bar", &[("names", names.into())])).id("barIsLocked")
    });
    parts.push(toggle(t("no_notifications_in_captures"), is_hidden(summary.popups), "captures:popups"));
    let title_of = |part: &ListedPart| {
        let is_prompts = part.name == PASSWORD_PROMPTS_NAME;
        if is_prompts { t("windows_that_ask_for_a_password") } else { part.title.clone() }
    };
    if has_hidden_again {
        parts.push(help_text(t("the_bar_is_hidden_again")).id("hiddenAgain").announce());
    }
    // What the bar suggests is said with a word in the name, so that a screen reader says it too.
    let name_with_suggestion = |part: &ListedPart| {
        let title = title_of(part);
        if part.is_suggested { texts.t("suggested_name", &[("name", title.into())]) } else { title }
    };
    if captures::has_unfollowed_suggestions(summary) {
        parts.push(help_text(t("what_is_suggested_can_be_private")));
        parts.push(button(t("hide_all_that_is_suggested"), "", "hideSuggested").id("hideSuggested"));
    }
    parts.push(heading(t("pills")));
    parts.push(help_text(t(if summary.can_show_rest_of_bar {
        "hiding_a_pill_leaves_a_gap"
    } else {
        "hiding_a_pill_hides_the_bar"
    })));
    parts.extend(summary.pills.iter().map(|pill| {
        let label = texts.t("hide_name", &[("name", name_with_suggestion(pill).into())]);
        toggle(label, is_hidden(pill.visibility), format!("capturedPill:{}", pill.name))
    }));
    parts.push(heading(t("apps_in_captures")));
    parts.push(help_text(t("hiding_an_app_hides_the_bar")));
    // A wrong name for a window would hide nothing, so the page says which ones the bar recognises.
    let recognised_apps = summary.apps.iter().filter(|app| app.is_suggested && app.is_open);
    let recognised_titles: Vec<_> = recognised_apps.map(title_of).collect();
    parts.push(help_text(if recognised_titles.is_empty() {
        t("nothing_suggested_is_open")
    } else {
        texts.t("the_bar_recognises", &[("names", recognised_titles.join(", ").into())])
    }));
    let not_found: Vec<_> = summary.apps.iter().filter(|app| app.is_not_found).map(title_of).collect();
    if !not_found.is_empty() {
        let names = not_found.join(", ").into();
        let warning = small_wrapped_text(texts.t("hidden_apps_not_found", &[("names", names)]), "warning");
        parts.push(warning.id("notFound"));
    }
    let choices = [
        (Visibility::Shown, "captures_show_it"),
        (Visibility::LeftOut, "captures_leave_it_out"),
        (Visibility::BlackBox, "captures_show_a_black_box"),
    ];
    parts.extend(summary.apps.iter().map(|app| {
        let options = choices.map(|(choice, key)| (choice.name().to_owned(), t(key)));
        let action = format!("capturedApp:{}", app.name);
        drop_down(name_with_suggestion(app), options.into(), app.visibility.name(), &action)
    }));
    if summary.apps.iter().any(|app| is_hidden(app.visibility)) {
        parts.push(help_text(t("menus_and_titles_can_show")).id("menusCanShow"));
    }
    parts
}

/// Builds the part of the page with captures where the user chooses the only apps that others see.
fn chosen_apps_part(summary: &CaptureSummary, texts: &Texts) -> Vec<Node> {
    let t = |key: &str| texts.t(key, &[]);
    let mut parts = vec![help_text(t("others_see_only_chosen_apps"))];
    if !summary.can_have_only_chosen_apps {
        parts.push(small_wrapped_text(t("chosen_apps_need_the_plugin"), "warning").id("noPlugin"));
    }
    parts.push(heading(t("apps_in_captures")));
    parts.extend(summary.choosable_apps().map(|app| {
        let label = texts.t("show_name", &[("name", app.title.as_str().into())]);
        toggle(label, app.is_chosen, format!("chosenApp:{}", app.name))
    }));
    if summary.choosable_apps().next().is_none() {
        parts.push(help_text(t("open_an_app_to_choose_it")).id("noApps"));
    }
    let hidden_apps = summary.apps.iter().filter(|app| app.visibility != Visibility::Shown);
    let hidden_titles: Vec<_> =
        hidden_apps.filter(|app| !app.title.is_empty()).map(|app| app.title.as_str()).collect();
    if !hidden_titles.is_empty() {
        let names = hidden_titles.join(", ").into();
        parts.push(help_text(texts.t("hidden_apps_stay_hidden", &[("names", names)])).id("stayHidden"));
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;
    use ostrobar_pill::load_texts;
    use ostrobar_protocol::{
        check,
        look::CardWidth,
        message::Surroundings,
        node::Kind,
        view::{Style, View},
    };
    use serde_json::json;

    #[test]
    fn a_missing_line_only_matters_when_something_is_hidden() {
        let texts = load_texts(&Surroundings { language: "en".into(), ..Surroundings::default() });
        let page = |leaves_something_out, missing_line: &[&str]| {
            let summary = CaptureSummary { leaves_something_out, ..CaptureSummary::default() };
            let missing_line = missing_line.iter().map(|text| help_text((*text).into())).collect();
            SetupState::default().captures_page(Some(&summary), false, missing_line, &texts)
        };
        assert!(page(true, &["a line"]).find("notLoaded").is_some());
        assert!(page(false, &["a line"]).find("notLoaded").is_none());
        assert!(page(true, &[]).find("notLoaded").is_none());
    }

    #[test]
    fn only_chosen_apps_have_a_list_of_their_own() {
        let texts = load_texts(&Surroundings { language: "en".into(), ..Surroundings::default() });
        let page = |has_plugin: bool, is_on: bool| {
            let app = |name: &str, title: &str, visibility: &str, is_chosen: bool| json!({ "name": name, "title": title, "visibility": visibility, "isSuggested": false, "isChosen": is_chosen });
            let summary = json!({ "bar": "leftOut", "popups": "leftOut", "leavesSomethingOut": true, "pills": [],
                "hasOnlyChosenApps": is_on, "canHaveOnlyChosenApps": has_plugin,
                "apps": [app("passwordPrompts", "", "shown", false), app("org.example.App", "App", "shown", true),
                    app("org.example.Notes", "Notes", "leftOut", true)] });
            let summary = serde_json::from_value(summary).unwrap();
            let root = SetupState::default().captures_page(Some(&summary), false, Vec::new(), &texts);
            let view =
                View { root, title: "Captures".into(), width: CardWidth::M, style: Style::Card, focus: None };
            assert_eq!(check::check_view(&view), check::Report::default());
            view.root
        };
        let has = |root: &Node, id: &str| root.find(id).is_some();
        assert!(!has(&page(false, false), "onlyChosenApps"), "it isn't offered without the plugin");
        let root = page(true, false);
        assert!(
            has(&root, "onlyChosenApps")
                && has(&root, "captures:bar")
                && !has(&root, "chosenApp:org.example.App")
        );
        let root = page(true, true);
        assert!(has(&root, "chosenApp:org.example.App") && !has(&root, "captures:bar"));
        // A hidden app can't be chosen, and a window that asks for a password isn't offered.
        assert!(!has(&root, "chosenApp:org.example.Notes") && has(&root, "stayHidden"));
        assert!(!has(&root, "chosenApp:passwordPrompts") && !has(&root, "noPlugin"));
        // The plugin has gone, and the list can still be turned off.
        let root = page(false, true);
        assert!(has(&root, "onlyChosenApps") && has(&root, "noPlugin"));
    }

    #[test]
    fn a_screen_to_share_is_offered_when_there_can_be_one() {
        let texts = load_texts(&Surroundings { language: "en".into(), ..Surroundings::default() });
        let offered_screens = |can_share_screen, shared_screen: &str| {
            let screens = vec!["DP-1".into(), "DP-2".into()];
            let shared_screen = shared_screen.into();
            let summary =
                CaptureSummary { can_share_screen, shared_screen, screens, ..CaptureSummary::default() };
            let root = SetupState::default().captures_page(Some(&summary), false, Vec::new(), &texts);
            let Kind::DropDown { options, .. } = &root.find("sharedScreen")?.kind else { return None };
            Some(options.iter().map(|option| option.value.clone()).collect::<Vec<_>>().join(","))
        };
        assert_eq!(offered_screens(false, ""), None);
        assert_eq!(offered_screens(true, "").as_deref(), Some(",DP-1,DP-2"));
        assert_eq!(
            offered_screens(false, "DP-9").as_deref(),
            Some(",DP-1,DP-2,DP-9"),
            "it can be turned off"
        );
    }

    #[test]
    fn the_page_says_in_words_what_is_hidden_and_suggested() {
        let texts = load_texts(&Surroundings { language: "en".into(), ..Surroundings::default() });
        let page = |mail: &str, app: &str| {
            let summary = json!({
                "bar": "shown", "popups": "shown", "leavesSomethingOut": false,
                "pills": [{ "name": "mail", "title": "Mail", "visibility": mail, "isSuggested": true },
                    { "name": "clock", "title": "Clock", "visibility": "shown", "isSuggested": false }],
                "apps": [{ "name": "passwordPrompts", "title": "", "visibility": app, "isSuggested": true, "isOpen": app == "leftOut" },
                    { "name": "org.exmple.Notes", "title": "org.exmple.Notes", "visibility": app, "isSuggested": false, "isNotFound": app == "blackBox" },
                    { "name": "org.example.App", "title": "App", "visibility": "shown", "isSuggested": false, "isOpen": true }],
            });
            let summary = serde_json::from_value(summary).unwrap();
            let root =
                SetupState::default().captures_page(Some(&summary), mail == "leftOut", Vec::new(), &texts);
            let view =
                View { root, title: "Captures".into(), width: CardWidth::M, style: Style::Card, focus: None };
            assert_eq!(check::check_view(&view), check::Report::default());
            view.root
        };
        let root = page("shown", "leftOut");
        let toggle_of = |root: &Node, id: &str| match &root.find(id).unwrap().kind {
            ostrobar_protocol::node::Kind::Toggle { label, on, .. } => (label.clone(), *on),
            other => panic!("{other:?}"),
        };
        assert_eq!(toggle_of(&root, "capturedPill:mail"), ("Hide: Mail (best hidden)".into(), false));
        assert_eq!(toggle_of(&root, "capturedPill:clock"), ("Hide: Clock".into(), false));
        let ostrobar_protocol::node::Kind::DropDown { label, value, options, .. } =
            &root.find("capturedApp:passwordPrompts").unwrap().kind
        else {
            panic!("no drop-down list");
        };
        assert_eq!(
            (label.as_str(), value.as_str(), options.len()),
            ("Windows that ask for a password (best hidden)", "leftOut", 3)
        );
        assert!(root.find("hideSuggested").is_some() && root.find("hiddenAgain").is_none());
        assert!(root.find("captures:bar").is_some() && root.find("barIsLocked").is_none());
        let says = |root: &Node, text: &str| serde_json::to_string(root).unwrap().contains(text);
        assert!(root.find("notFound").is_none() && root.find("menusCanShow").is_some());
        assert!(page("shown", "shown").find("menusCanShow").is_none());
        assert!(says(&root, "among the windows open now: Windows that ask for a password."));
        let root = page("leftOut", "blackBox");
        assert!(says(&root, "installed app called org.exmple.Notes, so"));
        assert!(says(&root, "The bar recognises none of the windows open now."));
        // The switch for the bar can't be used while a pill is hidden, and the reason stands in its place.
        assert!(root.find("captures:bar").is_none() && says(&root, "because you have hidden: Mail."));
        assert!(root.find("hiddenAgain").is_some());
        assert!(toggle_of(&root, "capturedPill:mail").1 && root.find("hideSuggested").is_none());
    }
}
