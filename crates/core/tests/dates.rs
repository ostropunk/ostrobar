//! Dates, said the user's way.

use ostrobar_core::{
    Object,
    dates::{Dates, Day},
};
use serde_json::json;

const DAY: Day = Day { year: 2026, month: 11, day: 5, weekday: 4 };

fn dates(date: &str, locale: &str) -> Dates {
    let own: Object = json!({ "date": date }).as_object().cloned().unwrap_or_default();
    Dates::new(&[&Object::new(), &own], locale)
}

#[test]
fn a_date_is_said_by_its_preset() {
    let said = ["", "iso", "dmy", "mdy", "dots", "long"].map(|d| dates(d, "en_GB").said(DAY));
    assert_eq!(said, ["2026-11-05", "2026-11-05", "05/11/2026", "11/05/2026", "05.11.2026", "5 Nov 2026"]);
    let short = ["", "dmy", "mdy", "dots", "long"].map(|d| dates(d, "en_GB").short(DAY));
    assert_eq!(short, ["11-05", "05/11", "11/05", "05.11", "5 Nov"]);
}

#[test]
fn a_date_is_said_the_languages_way() {
    let said = ["sv_SE", "en_US", "de_DE", "ja_JP", "nope"].map(|l| dates("language", l).said(DAY));
    assert_eq!(said, ["2026-11-05", "11/05/2026", "05.11.2026", "2026年11月05日", "05/11/26"]);
    assert_eq!(dates("language", "ja_JP").short(DAY), "11月05日");
}

#[test]
fn a_pattern_of_ones_own_is_read_as_qt_does() {
    assert_eq!(dates("dddd d MMMM yy", "sv_SE").said(DAY), "torsdag 5 november 26");
    assert_eq!(dates("ddd d MMM", "sv_SE").short(DAY), "tor 5 nov");
    assert_eq!(dates("d 'de' MMMM 'de' yyyy", "es_ES").said(DAY), "5 de noviembre de 2026");
    assert_eq!(dates("då ''M 'x", "sv_SE").said(DAY), "5å '11 x");
}
