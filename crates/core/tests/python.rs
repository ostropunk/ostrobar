//! Tests that python/ostrobar.py writes dates, times and temperatures in the same way as the bar.

use ostrobar_core::{
    Object, clock,
    dates::{DateFormat, Day},
    formats,
};
use serde_json::{Value as Json, json};
use std::{path::Path, process::Command};

const SCRIPT: &str = r#"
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
    let (mut formats_given, mut expected) = (Vec::new(), Vec::new());
    for locale in ["sv_SE", "en_US", "pl_PL"] {
        for pattern in patterns {
            let to_object = |json: Json| json.as_object().cloned().unwrap();
            let config = to_object(json!({ "dateTime": { "date": pattern } }));
            let formats = formats::formats_for_pill(&config, &Object::new(), &Object::new(), locale);
            let fahrenheit = formats["units"]["temperature"] == "fahrenheit";
            let degrees_text =
                |celsius| format!("{}°", formats::convert_celsius(celsius, fahrenheit).round() as i64);
            let date = DateFormat::new(&[config["dateTime"].as_object().unwrap()], locale).format(day);
            expected.push(json!([
                date,
                clock::format_time(7, clock::is_twelve_hour(&[], locale)),
                degrees_text(-0.4),
                degrees_text(21.0)
            ]));
            formats_given.push(formats);
        }
    }
    let python = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../python");
    let command_output = Command::new("python3")
        .args(["-c", SCRIPT])
        .env("PYTHONPATH", python)
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .env("ALL", json!(formats_given).to_string())
        .output();
    let command_output = command_output.expect("python3");
    assert!(command_output.status.success(), "{}", String::from_utf8_lossy(&command_output.stderr));
    assert_eq!(serde_json::from_slice::<Json>(&command_output.stdout).unwrap(), json!(expected));
}
