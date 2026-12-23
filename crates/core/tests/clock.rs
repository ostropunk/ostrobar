//! Tests how times of day are written and read.

use ostrobar_core::{
    Object,
    clock::{is_twelve, read, said},
};
use serde_json::json;

#[test]
fn the_clock_is_the_pills_then_the_configs_then_the_countrys() {
    let clock = |c: &str| -> Object { json!({ "clock": c }).as_object().cloned().unwrap_or_default() };
    let (none, twelve, all) = (clock(""), clock("12h"), clock("24h"));
    assert!(is_twelve(&[&twelve, &all], "sv_SE") && !is_twelve(&[&all, &twelve], "en_US"));
    assert!(is_twelve(&[&none, &twelve], "sv_SE") && is_twelve(&[&Object::new(), &none], "en_US"));
    assert_eq!(["sv_SE", "en_GB", "ja_JP", "", "xx"].map(|l| is_twelve(&[], l)), [false; 5]);
}

#[test]
fn a_time_is_said_as_the_users_clock_has_it() {
    assert_eq!([0, 460, 720, 1439].map(|m| said(m, false)), ["00:00", "07:40", "12:00", "23:59"]);
    assert_eq!([0, 460, 720, 1439].map(|m| said(m, true)), ["12:00 AM", "7:40 AM", "12:00 PM", "11:59 PM"]);
}

#[test]
fn what_is_typed_is_read() {
    let all = ["7:40", "07.40", "740", "0740", " 7 40 ", "7:40 am", "7:40AM"];
    assert!(all.iter().all(|t| read(t) == Some(460)), "{:?}", all.map(read));
    assert_eq!(["7", "12 am", "12pm", "7:40 pm", "23:59"].map(read), [420, 0, 720, 1180, 1439].map(Some));
    assert_eq!(["", "24:00", "7:60", "13 pm", "x", "1:2:3", "m", "-7", "åäö", "99999"].map(read), [None; 10]);
    for minutes in 0..1440 {
        assert_eq!((read(&said(minutes, true)), read(&said(minutes, false))), (Some(minutes), Some(minutes)));
    }
}
