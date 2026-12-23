//! Tests that python/ostrobar.py writes dates, times and temperatures in the same way as the bar.

use ostrobar_core::{
    Object, clock,
    dates::{Dates, Day},
    formats,
};
use serde_json::{Value as Json, json};
use std::{path::Path, process::Command};

const SAYS: &str = r#"
import datetime, json, os
from ostrobar import Pill
said = []
for formats in json.loads(os.environ["ALL"]):
    os.environ["OSTROBAR_FORMATS"] = json.dumps(formats)
    pill, at = Pill(), datetime.datetime(2026, 11, 5, 0, 7)
    said.append([pill.date(at), pill.time(at), pill.temperature(-0.4), pill.temperature(21)])
print(json.dumps(said))
"#;

#[test]
fn python_says_it_as_the_bar_does() {
    let day = Day { year: 2026, month: 11, day: 5, weekday: 4 };
    let patterns =
        ["", "iso", "dmy", "language", "long", "d 'de' MMMM", "dddd d MMMM yyyy", "LLLL yy", "d''M 'x"];
    let (mut told, mut expected) = (Vec::new(), Vec::new());
    for locale in ["sv_SE", "en_US", "pl_PL"] {
        for pattern in patterns {
            let of = |json: Json| json.as_object().cloned().unwrap();
            let own = of(json!({ "dateTime": { "date": pattern } }));
            let one = formats::told(&own, &Object::new(), &Object::new(), locale);
            let fahrenheit = one["units"]["temperature"] == "fahrenheit";
            let degrees = |celsius| format!("{}°", formats::degrees(celsius, fahrenheit).round() as i64);
            let date = Dates::new(&[own["dateTime"].as_object().unwrap()], locale).said(day);
            expected.push(json!([
                date,
                clock::said(7, clock::is_twelve(&[], locale)),
                degrees(-0.4),
                degrees(21.0)
            ]));
            told.push(one);
        }
    }
    let python = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../python");
    let run = Command::new("python3")
        .args(["-c", SAYS])
        .env("PYTHONPATH", python)
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .env("ALL", json!(told).to_string())
        .output();
    let run = run.expect("python3");
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    assert_eq!(serde_json::from_slice::<Json>(&run.stdout).unwrap(), json!(expected));
}
