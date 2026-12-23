//! Checks the files in recordings/trial. Each has the messages from one of three pills that share a box, just
//! as the pill would print them. The bar's own tests play them back, so they must be valid.

#![allow(clippy::panic)] // the helpers here are test code too

use ostrobar_protocol::{
    API, check,
    line::{self, Line},
    message::FromPill,
    node::{Kind, Node},
    view::{Part, Style, View},
};
use std::{collections::HashMap, fs::File, io::BufReader, path::Path};

/// Plays a recording as the bar would, and returns the views as they are at the end.
fn play(pill: &str) -> HashMap<Part, View> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../recordings/trial/{pill}.jsonl"));
    let mut from = BufReader::new(File::open(path).expect("the recording"));
    let mut views = HashMap::new();
    let mut first = true;
    loop {
        let line = match line::read(&mut from, check::LINE).expect("read") {
            Line::Text(line) => line,
            Line::Refused(why) => panic!("{pill}: {why}"),
            Line::End => return views,
        };
        let message = serde_json::from_str(&line).unwrap_or_else(|e| panic!("{pill}: {e}: {line}"));
        assert_eq!(first, matches!(message, FromPill::Hello { api: API, .. }), "{pill}: hello comes first");
        first = false;
        let report = match message {
            FromPill::Hello { .. } => continue,
            FromPill::Show { place, part, view } => {
                assert_eq!(place.instance, pill);
                let report = check::view(&view);
                views.insert(part, view);
                report
            }
            FromPill::Update { part, nodes, .. } => {
                check::update(views.get_mut(&part).expect("shown before it's updated"), nodes)
            }
            other => panic!("{pill}: {other:?}"),
        };
        assert_eq!(report, check::Report::default(), "{pill}");
    }
}

fn any(node: &Node, is: &dyn Fn(&Kind) -> bool) -> bool {
    !matches!(node.kind, Kind::Unknown) && (is(&node.kind) || node.children().iter().any(|n| any(n, is)))
}
fn known(node: &Node) -> bool {
    !matches!(node.kind, Kind::Unknown) && node.children().iter().all(known)
}

#[test]
fn they_hold_what_the_bar_is_tested_by() {
    let [list, drawing, fields] = ["list", "drawing", "fields"].map(play);
    for views in [&list, &drawing, &fields] {
        assert_eq!(views.len(), 3, "a tab, a peek and a full view");
        assert!(views.values().all(|view| known(&view.root)));
    }
    let has = |views: &HashMap<Part, View>, is: &dyn Fn(&Kind) -> bool| any(&views[&Part::Full].root, is);
    assert!(has(&list, &|k| matches!(k, Kind::Scroll { .. })));
    assert!(has(&list, &|k| matches!(k, Kind::Row { value, .. } if value == "now")), "the update took");
    assert!(has(&drawing, &|k| matches!(k, Kind::Drawing { areas, .. } if !areas.is_empty())));
    assert!(has(&fields, &|k| matches!(k, Kind::TextField { .. })));
    assert!(has(&fields, &|k| matches!(k, Kind::SecretField { .. })));
    assert_eq!(list[&Part::Full].style, Style::Card);
    assert_eq!(fields[&Part::Full].style, Style::Panel);
}
