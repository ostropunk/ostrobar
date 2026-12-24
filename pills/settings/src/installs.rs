//! What `ostrobar setup` can set up outside the bar. These pages show which of it is set up, and open a
//! terminal where the user can set up the rest.

use crate::{
    Got,
    aids::Aid,
    lens,
    parts::{button, faint, heading, named_in_full, stated, toggle},
};
use ostrobar_pill::{TerminalWindow, Texts, launch_in_terminal, parts::small_text};
use ostrobar_protocol::node::Node;
use serde::Deserialize;

#[derive(Debug, Default, Deserialize)]
pub struct Installs {
    /// Every accessibility aid, and whether it is set up.
    access: Vec<(String, bool)>,
    /// Whether the capture plugin is loaded. None if that isn't known.
    capture: Option<bool>,
    command: Vec<String>,
}

impl Installs {
    /// Whether the bar has told the pill which command starts the set-up.
    pub fn is_told(&self) -> bool {
        !self.command.is_empty()
    }

    /// Runs one step of the set-up in a terminal. Returns false if the bar hasn't told the command yet.
    pub fn start(&self, step: &[&str], title: &str, words: &Texts) -> bool {
        if !self.is_told() {
            return false;
        }
        let done = words.t("done_press_enter_to_close", &[]);
        let mut command: Vec<_> = self.command.iter().map(String::as_str).collect();
        command.extend(step);
        let window =
            TerminalWindow { class: "ostrobar-setup", title, end_text: &done, ..TerminalWindow::default() };
        launch_in_terminal(&command, &window);
        true
    }

    /// Builds the page with the accessibility aids. The ones that are only settings have a switch each, and
    /// the others are set up in a terminal.
    pub fn access(&self, got: &Got, words: &Texts) -> Node {
        let t = |key: &str| words.t(key, &[]);
        let mut parts: Vec<_> = Aid::ALL
            .iter()
            .map(|(aid, name)| toggle(t(&format!("option.{name}")), aid.is_on(got), &format!("aid:{name}")))
            .collect();
        parts.push(faint(t("aids_take_effect_at_once")));
        parts.extend(lens::section(got, words));
        parts.push(heading(t("more_aids")));
        parts.push(faint(t("what_the_installer_sets_up_for")));
        parts.push(faint(t("a_screen_reader_reads_that_terminal")));
        let others = self.access.iter().filter(|(need, _)| Aid::named(need).is_none());
        parts.extend(others.map(|(need, on)| {
            let name = t(&format!("option.{need}"));
            let (sign, said) = if *on { ("✓", t("set_up_2")) } else { ("–", t("not_set_up")) };
            stated(named_in_full(name.clone()), &name, sign, &said, *on).id(format!("aid {need}"))
        }));
        parts.push(button(t("choose_and_set_up"), "", "setUp:access"));
        parts.push(faint(t("taking_one_out_again_install_sh")));
        crate::parts::column(1.5, parts)
    }

    pub fn captures(&self, got: &Got, words: &Texts) -> Node {
        let t = |key: &str| words.t(key, &[]);
        let (no_bar, no_notifications) =
            (got.has("captures", "noBar"), got.has("captures", "noNotifications"));
        let mut parts = vec![
            faint(t("what_screenshots_recordings_and_screen_sharing")),
            toggle(t("no_bar_in_captures"), no_bar, "set:captures.noBar"),
            toggle(t("no_notifications_in_captures"), no_notifications, "set:captures.noNotifications"),
        ];
        let leaves_out = no_bar || no_notifications;
        if leaves_out {
            parts.push(faint(t("screen_recordings_then_go_through_the")));
        }
        match self.capture {
            Some(true) => parts.push(faint(format!("✓ {}", t("the_capture_plugin_is_loaded_what")))),
            Some(false) => {
                let color = if leaves_out { "warning" } else { "textFaint" };
                let says = small_text(t("without_the_capture_plugin_what_s"), color);
                parts.push(says);
                parts.push(button(t("install_the_capture_plugin"), "", "setUp:capture"));
            }
            None => {}
        }
        crate::parts::column(1.5, parts)
    }
}
