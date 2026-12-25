//! What `ostrobar setup` can set up outside the bar. These pages show which of it is set up, and open a
//! terminal where the user can set up the rest.

use crate::{
    BarState,
    aids::Aid,
    lens,
    parts::{button, heading, help_text, state_line, toggle, wrapped_label},
};
use ostrobar_pill::{TerminalWindow, Texts, launch_in_terminal, parts::small_wrapped_text};
use ostrobar_protocol::node::Node;
use serde::Deserialize;

#[derive(Debug, Default, Deserialize)]
pub struct SetupState {
    /// Every accessibility aid, and whether it is set up.
    access: Vec<(String, bool)>,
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
                toggle(t(&format!("option.{aid_name}")), aid.is_on(bar_state), &format!("aid:{aid_name}"))
            })
            .collect();
        parts.push(help_text(t("aids_take_effect_at_once")));
        parts.extend(lens::lens_section(bar_state, texts));
        parts.push(heading(t("more_aids")));
        parts.push(help_text(t("what_the_installer_sets_up_for")));
        parts.push(help_text(t("a_screen_reader_reads_that_terminal")));
        let other_aids = self.access.iter().filter(|(aid_name, _)| Aid::from_name(aid_name).is_none());
        parts.extend(other_aids.map(|(aid_name, is_set_up)| {
            let name = t(&format!("option.{aid_name}"));
            let (sign, state) = if *is_set_up { ("✓", t("set_up_2")) } else { ("–", t("not_set_up")) };
            state_line(wrapped_label(name.clone()), &name, sign, &state, *is_set_up)
                .id(format!("aid {aid_name}"))
        }));
        parts.push(button(t("choose_and_set_up"), "", "setUp:access"));
        parts.push(help_text(t("taking_one_out_again_install_sh")));
        crate::parts::column(1.5, parts)
    }

    pub fn captures_page(&self, bar_state: &BarState, texts: &Texts) -> Node {
        let t = |key: &str| texts.t(key, &[]);
        let (is_bar_hidden, are_notifications_hidden) = (
            bar_state.is_nested_setting_on("captures", "noBar"),
            bar_state.is_nested_setting_on("captures", "noNotifications"),
        );
        let mut parts = vec![
            help_text(t("what_screenshots_recordings_and_screen_sharing")),
            toggle(t("no_bar_in_captures"), is_bar_hidden, "set:captures.noBar"),
            toggle(
                t("no_notifications_in_captures"),
                are_notifications_hidden,
                "set:captures.noNotifications",
            ),
        ];
        let is_anything_hidden = is_bar_hidden || are_notifications_hidden;
        if is_anything_hidden {
            parts.push(help_text(t("screen_recordings_then_go_through_the")));
        }
        match self.capture {
            Some(true) => parts.push(help_text(format!("✓ {}", t("the_capture_plugin_is_loaded_what")))),
            Some(false) => {
                let color = if is_anything_hidden { "warning" } else { "textFaint" };
                let warning = small_wrapped_text(t("without_the_capture_plugin_what_s"), color);
                parts.push(warning);
                parts.push(button(t("install_the_capture_plugin"), "", "setUp:capture"));
            }
            None => {}
        }
        crate::parts::column(1.5, parts)
    }
}
