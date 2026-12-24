//! Tests that dates are written the way the user wants.

use ostrobar_core::{
    Object,
    dates::{DateFormat, Day, week_start},
};
use serde_json::json;

const DAY: Day = Day { year: 2026, month: 11, day: 5, weekday: 4 };

fn date_format(date: &str, locale: &str) -> DateFormat {
    let date_time: Object = json!({ "date": date }).as_object().cloned().unwrap_or_default();
    DateFormat::new(&[&Object::new(), &date_time], locale)
}

#[test]
fn a_date_follows_its_preset() {
    let dates = ["", "iso", "dmy", "mdy", "dots", "long"].map(|d| date_format(d, "en_GB").format(DAY));
    assert_eq!(dates, ["2026-11-05", "2026-11-05", "05/11/2026", "11/05/2026", "05.11.2026", "5 Nov 2026"]);
    let short_dates = ["", "dmy", "mdy", "dots", "long"].map(|d| date_format(d, "en_GB").format_short(DAY));
    assert_eq!(short_dates, ["11-05", "05/11", "11/05", "05.11", "5 Nov"]);
}

#[test]
fn a_date_follows_the_language() {
    let dates = ["sv_SE", "en_US", "de_DE", "ja_JP", "nope"].map(|l| date_format("language", l).format(DAY));
    assert_eq!(dates, ["2026-11-05", "11/05/2026", "05.11.2026", "2026年11月05日", "05/11/26"]);
    assert_eq!(date_format("language", "ja_JP").format_short(DAY), "11月05日");
}

#[test]
fn a_pattern_of_ones_own_is_read_as_qt_does() {
    assert_eq!(date_format("dddd d MMMM yy", "sv_SE").format(DAY), "torsdag 5 november 26");
    assert_eq!(date_format("ddd d MMM", "sv_SE").format_short(DAY), "tor 5 nov");
    assert_eq!(date_format("d 'de' MMMM 'de' yyyy", "es_ES").format(DAY), "5 de noviembre de 2026");
    assert_eq!(date_format("då ''M 'x", "sv_SE").format(DAY), "5å '11 x");
}

#[test]
fn a_week_start_follows_the_choice_or_the_country() {
    let no_choice = Object::new();
    let first_weekdays =
        ["sv_SE", "en_GB", "en_US", "de_DE", "ja_JP", "pt_BR", "ar_EG"].map(|l| week_start(&[&no_choice], l));
    assert_eq!(first_weekdays, [1, 1, 0, 1, 0, 0, 6]);
    let starting_on = |day: &str| json!({ "weekStart": day }).as_object().cloned().unwrap_or_default();
    assert_eq!(week_start(&[&starting_on(""), &starting_on("saturday")], "sv_SE"), 6);
    assert_eq!(week_start(&[&starting_on("someday")], "sv_SE"), 1);
    assert_eq!(date_format("", "sv_SE").weekday_name(0), "söndag");
}
