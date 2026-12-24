//! Tests how times of day are written and read.

use ostrobar_core::{
    Object,
    clock::{format_time, is_twelve_hour, read_time},
};
use serde_json::json;

#[test]
fn the_clock_is_the_pills_then_the_configs_then_the_countrys() {
    let date_time = |c: &str| -> Object { json!({ "clock": c }).as_object().cloned().unwrap_or_default() };
    let (unset, twelve_hour, twenty_four_hour) = (date_time(""), date_time("12h"), date_time("24h"));
    assert!(
        is_twelve_hour(&[&twelve_hour, &twenty_four_hour], "sv_SE")
            && !is_twelve_hour(&[&twenty_four_hour, &twelve_hour], "en_US")
    );
    assert!(
        is_twelve_hour(&[&unset, &twelve_hour], "sv_SE")
            && is_twelve_hour(&[&Object::new(), &unset], "en_US")
    );
    assert_eq!(["sv_SE", "en_GB", "ja_JP", "", "xx"].map(|l| is_twelve_hour(&[], l)), [false; 5]);
}

#[test]
fn a_time_follows_the_users_clock() {
    assert_eq!([0, 460, 720, 1439].map(|m| format_time(m, false)), ["00:00", "07:40", "12:00", "23:59"]);
    assert_eq!(
        [0, 460, 720, 1439].map(|m| format_time(m, true)),
        ["12:00 AM", "7:40 AM", "12:00 PM", "11:59 PM"]
    );
}

#[test]
fn typed_times_are_read() {
    let typed_times = ["7:40", "07.40", "740", "0740", " 7 40 ", "7:40 am", "7:40AM"];
    assert!(typed_times.iter().all(|t| read_time(t) == Some(460)), "{:?}", typed_times.map(read_time));
    assert_eq!(
        ["7", "12 am", "12pm", "7:40 pm", "23:59"].map(read_time),
        [420, 0, 720, 1180, 1439].map(Some)
    );
    assert_eq!(
        ["", "24:00", "7:60", "13 pm", "x", "1:2:3", "m", "-7", "åäö", "99999"].map(read_time),
        [None; 10]
    );
    for minutes in 0..1440 {
        assert_eq!(
            (read_time(&format_time(minutes, true)), read_time(&format_time(minutes, false))),
            (Some(minutes), Some(minutes))
        );
    }
}
