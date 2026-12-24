//! The privacy page: the user's places, the pills that are told about them, and what is stored about the
//! user.

use crate::{
    Got,
    parts::{button, choice, column, faint, heading, line, row, small_text},
};
use ostrobar_pill::Texts;
use ostrobar_protocol::node::Node;
use serde::Deserialize;

/// Where the user's places are stored. Each is "keyring", "config" if it is written there as text, or empty
/// if there is none.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Places {
    bar: String,
    home: String,
    at_home: bool,
}

/// The results of a request from this page, as the keys of their texts.
pub const LOCKED: &str = "the_keyring_wasn_t_unlocked";
pub const NOT_PLACES: &str = "your_places_are_still_there";
pub const FORGOTTEN: &str = "it_s_forgotten";

#[derive(Debug, Default)]
pub struct Privacy {
    /// Whether "Forget everything" has been pressed once, so that the user is asked before anything is
    /// deleted.
    pub asking: bool,
    pub said: Option<&'static str>,
}

impl Privacy {
    pub fn page(&self, got: &Got, words: &Texts) -> Node {
        let t = |key: &str| words.t(key, &[]);
        let Places { bar, home, at_home } = &got.places;
        let two = |label: &str, on: String, off: String, now: bool, action: &str| {
            choice(t(label), vec![("false".into(), off), ("true".into(), on)], &now.to_string(), action)
        };

        let rounded = got.is_on("roundHome");
        let metres = got.settings.get("roundHomeTo").and_then(|m| m.as_f64()).unwrap_or_default();
        let metres = [("metres", (metres as i64).to_string().into())];
        let mut places = vec![
            two(
                "your_home_sent_to_a_service",
                words.t("to_about", &metres),
                t("exactly"),
                rounded,
                "set:roundHome",
            ),
            faint(words.t("routes_and_place_searches_from_your", &metres)),
        ];
        if !home.is_empty() || *at_home {
            places.push(two("the_bar_s_place", t("your_home"), t("a_place_of_its_own"), *at_home, "atHome"));
            if !at_home && !has_battery() {
                places.push(faint(t("this_computer_has_no_battery_so")));
            }
        }
        let mut told: Vec<_> = got.pills.iter().filter(|p| p.told).map(|p| p.title.as_str()).collect();
        told.dedup();
        if !told.is_empty() {
            places.push(row(&t("told_where_the_bar_is"), told.join(", "), "mapMarker", String::new()));
        }
        if [bar, home].iter().any(|kept| *kept == "config") {
            places.push(faint(t("your_places_are_kept_in_config")));
            let into = button(t("move_them_into_the_keyring"), "locked", "intoKeyring").id("intoKeyring");
            places.push(line(1.0, vec![into]));
        } else if [bar, home].iter().any(|kept| *kept == "keyring") {
            places.push(faint(t("your_places_are_kept_in_the")));
        }

        if let Some(said) = self.said.filter(|said| *said == LOCKED) {
            places.push(small_text(t(said), "text").id("said").announce());
        }

        let mut keeps = vec![t("your_places_and_where_things_were_sent")];
        keeps.extend(got.pills.iter().map(|p| p.keeps.clone()).filter(|keeps| !keeps.is_empty()));
        keeps.dedup();
        let mut kept = vec![heading(t("what_the_bar_keeps_about_you"))];
        kept.extend(keeps.into_iter().map(|what| small_text(format!("•  {what}"), "textSoft").spoken(what)));
        kept.push(faint(t("your_settings_alarms_accounts_and_passwords")));
        kept.push(if self.asking {
            // The button that changes nothing takes the place of the one that was pressed, so that pressing
            // it twice deletes nothing. The keyboard focus is then on it, so a screen reader says the question
            // with it.
            let yes = button(t("yes_forget_it"), "trash", "forget").id("yes");
            let no = button(t("keep_it"), "", "keepIt").id("forget");
            let no = no.spoken(format!("{} {}", t("forget_everything_asks"), t("keep_it")));
            line(1.0, vec![no, yes.spoken(t("yes_forget_everything_it_can_t"))])
        } else {
            let forget = button(t("forget_everything"), "trash", "askForget").id("forget");
            line(1.0, vec![forget.spoken(t("forget_everything_the_bar_keeps_about"))])
        });
        if self.asking {
            kept.push(faint(t("it_can_t_be_undone")));
        } else if let Some(said) = self.said.filter(|said| *said != LOCKED) {
            kept.push(small_text(t(said), "text").id("said").announce());
        }

        let read = button(t("read_the_privacy_page"), "", "privacy").id("privacy");
        let more = vec![faint(t("what_the_bar_sends_and_to")), line(1.0, vec![read])];
        column(3.0, vec![column(1.0, places), column(1.0, kept), column(1.0, more)])
    }
}

/// Whether the computer has a battery. A computer without one probably stays in the same place. The battery
/// of a mouse or a headset doesn't count.
fn has_battery() -> bool {
    let all = std::fs::read_dir("/sys/class/power_supply").into_iter().flatten().flatten();
    all.map(|supply| supply.path()).any(|supply| {
        let says = |what: &str| std::fs::read_to_string(supply.join(what)).unwrap_or_default();
        says("type").trim() == "Battery" && says("scope").trim() != "Device"
    })
}
