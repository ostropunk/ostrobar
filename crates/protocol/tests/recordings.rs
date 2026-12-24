//! Checks the files in recordings/trial. Each has the messages from one of three pills that share a box, just
//! as the pill would print them. The bar's own tests play them back, so they must be valid.

#![allow(clippy::panic)] // the helpers here are test code too

use ostrobar_protocol::{
    API_VERSION, check,
    line::{self, Line},
    message::FromPill,
    node::{Kind, Node},
    view::{Part, Style, View},
};
use std::{collections::HashMap, fs::File, io::BufReader, path::Path};

/// Plays a recording as the bar would, and returns the views as they are at the end.
fn play_recording(pill: &str) -> HashMap<Part, View> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../recordings/trial/{pill}.jsonl"));
    let mut reader = BufReader::new(File::open(path).expect("the recording"));
    let mut views = HashMap::new();
    let mut is_first = true;
    loop {
        let line = match line::read_line(&mut reader, check::MAX_LINE_BYTES).expect("read") {
            Line::Text(line) => line,
            Line::Refused(why) => panic!("{pill}: {why}"),
            Line::End => return views,
        };
        let message = serde_json::from_str(&line).unwrap_or_else(|e| panic!("{pill}: {e}: {line}"));
        assert_eq!(
            is_first,
            matches!(message, FromPill::Hello { api: API_VERSION, .. }),
            "{pill}: hello comes first"
        );
        is_first = false;
        let report = match message {
            FromPill::Hello { .. } => continue,
            FromPill::Show { place, part, view } => {
                assert_eq!(place.instance, pill);
                let report = check::check_view(&view);
                views.insert(part, view);
                report
            }
            FromPill::Update { part, nodes, .. } => {
                check::update_view(views.get_mut(&part).expect("shown before it's updated"), nodes)
            }
            other => panic!("{pill}: {other:?}"),
        };
        assert_eq!(report, check::Report::default(), "{pill}");
    }
}

fn has_kind(node: &Node, is_match: &dyn Fn(&Kind) -> bool) -> bool {
    !matches!(node.kind, Kind::Unknown)
        && (is_match(&node.kind) || node.children().iter().any(|child| has_kind(child, is_match)))
}
fn has_only_known_kinds(node: &Node) -> bool {
    !matches!(node.kind, Kind::Unknown) && node.children().iter().all(has_only_known_kinds)
}

#[test]
fn they_hold_what_the_bar_is_tested_by() {
    let [list, drawing, fields] = ["list", "drawing", "fields"].map(play_recording);
    for views in [&list, &drawing, &fields] {
        assert_eq!(views.len(), 3, "a tab, a peek and a full view");
        assert!(views.values().all(|view| has_only_known_kinds(&view.root)));
    }
    let has_in_full = |views: &HashMap<Part, View>, is_match: &dyn Fn(&Kind) -> bool| {
        has_kind(&views[&Part::Full].root, is_match)
    };
    assert!(has_in_full(&list, &|kind| matches!(kind, Kind::Scroll { .. })));
    assert!(
        has_in_full(&list, &|kind| matches!(kind, Kind::Row { value, .. } if value == "now")),
        "the update took"
    );
    assert!(has_in_full(&drawing, &|kind| matches!(kind, Kind::Drawing { areas, .. } if !areas.is_empty())));
    assert!(has_in_full(&fields, &|kind| matches!(kind, Kind::TextField { .. })));
    assert!(has_in_full(&fields, &|kind| matches!(kind, Kind::SecretField { .. })));
    assert_eq!(list[&Part::Full].style, Style::Card);
    assert_eq!(fields[&Part::Full].style, Style::Panel);
}
