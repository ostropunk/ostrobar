//! The privacy page: the user's places, the pills that are told about them, and what is stored about the
//! user.

use crate::{
    BarState,
    elements::{button, column, drop_down, heading, help_text, line, row, small_wrapped_text},
};
use ostrobar_pill::Texts;
use ostrobar_protocol::node::Node;
use serde::Deserialize;

/// Where the user's places are stored. Each is "keyring", "config" if it is written there as text, or empty
/// if there is none.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LocationStorage {
    bar: String,
    home: String,
    at_home: bool,
}

/// The results of a request from this page, as the keys of their texts.
pub const KEYRING_LOCKED: &str = "the_keyring_wasn_t_unlocked";
pub const PLACES_NOT_FORGOTTEN: &str = "your_places_are_still_there";
pub const FORGOTTEN: &str = "it_s_forgotten";

#[derive(Debug, Default)]
pub struct Privacy {
    /// Whether "Forget everything" has been pressed once, so that the user is asked before anything is
    /// deleted.
    pub is_confirming: bool,
    pub result_text_key: Option<&'static str>,
}

impl Privacy {
    pub fn page(&self, bar_state: &BarState, texts: &Texts) -> Node {
        let t = |key: &str| texts.t(key, &[]);
        let LocationStorage { bar, home, at_home } = &bar_state.location_storage;
        let yes_no_choice = |label: &str, yes_text: String, no_text: String, is_yes: bool, action: &str| {
            drop_down(
                t(label),
                vec![("false".into(), no_text), ("true".into(), yes_text)],
                &is_yes.to_string(),
                action,
            )
        };

        let is_rounded = bar_state.is_setting_on("roundHome");
        let metres = bar_state
            .settings
            .get("roundHomeToMetres")
            .and_then(|metres| metres.as_f64())
            .unwrap_or_default();
        let text_values = [("metres", (metres as i64).to_string().into())];
        let mut place_nodes = vec![
            yes_no_choice(
                "your_home_sent_to_a_service",
                texts.t("to_about", &text_values),
                t("exactly"),
                is_rounded,
                "set:roundHome",
            ),
            help_text(texts.t("routes_and_place_searches_from_your", &text_values)),
        ];
        if !home.is_empty() || *at_home {
            place_nodes.push(yes_no_choice(
                "the_bar_s_place",
                t("your_home"),
                t("a_place_of_its_own"),
                *at_home,
                "atHome",
            ));
            if !at_home && !has_battery() {
                place_nodes.push(help_text(t("this_computer_has_no_battery_so")));
            }
        }
        let mut told_pills: Vec<_> = bar_state
            .pills
            .iter()
            .filter(|pill| pill.knows_location)
            .map(|pill| pill.title.as_str())
            .collect();
        told_pills.dedup();
        if !told_pills.is_empty() {
            place_nodes.push(row(
                &t("told_where_the_bar_is"),
                told_pills.join(", "),
                "mapMarker",
                String::new(),
            ));
        }
        if [bar, home].iter().any(|storage| *storage == "config") {
            place_nodes.push(help_text(t("your_places_are_kept_in_config")));
            let move_button =
                button(t("move_them_into_the_keyring"), "locked", "intoKeyring").id("intoKeyring");
            place_nodes.push(line(1.0, vec![move_button]));
        } else if [bar, home].iter().any(|storage| *storage == "keyring") {
            place_nodes.push(help_text(t("your_places_are_kept_in_the")));
        }

        if let Some(result_text_key) = self.result_text_key.filter(|text_key| *text_key == KEYRING_LOCKED) {
            place_nodes.push(small_wrapped_text(t(result_text_key), "text").id("said").announce());
        }

        let mut stored_things = vec![t("your_places_and_where_things_were_sent")];
        stored_things.extend(
            bar_state.pills.iter().map(|pill| pill.stored_data.clone()).filter(|text| !text.is_empty()),
        );
        stored_things.dedup();
        let mut stored_nodes = vec![heading(t("what_the_bar_keeps_about_you"))];
        stored_nodes.extend(
            stored_things
                .into_iter()
                .map(|text| small_wrapped_text(format!("•  {text}"), "textSoft").spoken(text)),
        );
        stored_nodes.push(help_text(t("your_settings_alarms_accounts_and_passwords")));
        stored_nodes.push(if self.is_confirming {
            // The button that changes nothing takes the place of the one that was pressed, so that pressing
            // it twice deletes nothing. The keyboard focus is then on it, so a screen reader says the question
            // with it.
            let forget_button = button(t("yes_forget_it"), "trash", "forget").id("yes");
            let keep_button = button(t("keep_it"), "", "keepIt").id("forget");
            let keep_button = keep_button.spoken(format!("{} {}", t("forget_everything_asks"), t("keep_it")));
            line(1.0, vec![keep_button, forget_button.spoken(t("yes_forget_everything_it_can_t"))])
        } else {
            let forget_button = button(t("forget_everything"), "trash", "askForget").id("forget");
            line(1.0, vec![forget_button.spoken(t("forget_everything_the_bar_keeps_about"))])
        });
        if self.is_confirming {
            stored_nodes.push(help_text(t("it_can_t_be_undone")));
        } else if let Some(result_text_key) =
            self.result_text_key.filter(|text_key| *text_key != KEYRING_LOCKED)
        {
            stored_nodes.push(small_wrapped_text(t(result_text_key), "text").id("said").announce());
        }

        let privacy_page_button = button(t("read_the_privacy_page"), "", "privacy").id("privacy");
        let more_nodes =
            vec![help_text(t("what_the_bar_sends_and_to")), line(1.0, vec![privacy_page_button])];
        column(3.0, vec![column(1.0, place_nodes), column(1.0, stored_nodes), column(1.0, more_nodes)])
    }
}

/// Whether the computer has a battery. A computer without one probably stays in the same place. The battery
/// of a mouse or a headset doesn't count.
fn has_battery() -> bool {
    let power_supplies = std::fs::read_dir("/sys/class/power_supply").into_iter().flatten().flatten();
    power_supplies.map(|supply| supply.path()).any(|supply| {
        let read_file = |file_name: &str| std::fs::read_to_string(supply.join(file_name)).unwrap_or_default();
        read_file("type").trim() == "Battery" && read_file("scope").trim() != "Device"
    })
}
