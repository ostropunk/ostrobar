use ostrobar_protocol::{
    check::{self, DEPTH, NODES, SHAPES},
    message::FromPill,
    node::{Kind, Node},
    view::View,
};
use serde_json::{Value as Json, json};

fn view(root: Json) -> View {
    serde_json::from_value(json!({"name": "Test", "root": root})).expect("a view")
}
fn refused(root: Json) -> String {
    check::view(&view(root)).refused.join("; ")
}
/// Returns the problems that are only reported, and checks that the view would still be shown.
fn reported(root: Json) -> String {
    let report = check::view(&view(root));
    assert!(report.ok(), "{report:?}");
    report.reported.join("; ")
}
fn column(children: Vec<Json>) -> Json {
    json!({"type": "column", "children": children})
}

#[test]
fn a_good_view_has_no_problems() {
    let report = check::view(&view(column(vec![
        json!({"type": "heading", "text": "Disks"}),
        json!({"type": "text", "text": "x", "color": {"data": "#1c6bba"}}),
        json!({"type": "button", "icon": "bell", "action": "ring", "spoken": "Ring"}),
        json!({"type": "textField", "id": "q", "label": "Search", "action": "search"}),
        json!({"type": "scroll", "id": "s", "rows": 4, "child": {"type": "separator"}}),
        json!({"type": "drawing", "width": 10, "height": 10, "spoken": "",
               "shapes": [{"shape": "circle", "x": 1, "y": 1, "radius": 1, "fill": "accent"}]}),
    ])));
    assert_eq!(report, check::Report::default());
}

#[test]
fn a_pictures_ratio_and_one_only_for_show() {
    let picture = |ratio: f64| json!({"type": "picture", "path": "", "spoken": "", "ratio": ratio});
    assert_eq!(reported(picture(1.6)), "");
    assert!(refused(picture(0.0)).contains("ratio"));
}

#[test]
fn looks_come_from_the_theme() {
    assert!(refused(json!({"type": "text", "text": "x", "color": "#ff0000"})).contains("theme colour"));
    assert!(refused(json!({"type": "text", "text": "x", "color": {"data": "red"}})).contains("#rrggbb"));
    assert!(refused(json!({"type": "column", "gap": 2.5, "children": []})).contains("steps"));
    // The colour may come from a newer theme.
    assert!(reported(json!({"type": "text", "text": "x", "color": "teal"})).contains("teal"));
}

#[test]
fn what_a_screen_reader_would_miss_is_reported_not_refused() {
    for node in [
        json!({"type": "button", "icon": "bell", "action": "a"}),
        json!({"type": "picture", "path": "/x.png"}),
        json!({"type": "surface", "rows": 9, "action": "map"}),
        json!({"type": "press", "action": "a", "child": {"type": "separator"}}),
        json!({"type": "drawing", "width": 1, "height": 1, "shapes": []}),
        json!({"type": "secretField", "id": "p", "label": "", "action": "a"}),
    ] {
        assert!(reported(node.clone()).contains("spoken"), "{node}");
    }
}

#[test]
fn fields_and_scrolls_need_an_id_and_ids_are_unique() {
    for node in [
        json!({"type": "textField", "label": "a", "action": "a"}),
        json!({"type": "secretField", "label": "a", "action": "a"}),
        json!({"type": "timeField", "label": "a", "minutes": 0, "action": "a"}),
        json!({"type": "scroll", "rows": 1, "child": {"type": "separator"}}),
    ] {
        assert!(refused(node.clone()).contains("needs an id"), "{node}");
    }
    let twice = json!({"type": "separator", "id": "a"});
    assert!(refused(column(vec![twice.clone(), twice])).contains("twice"));
}

#[test]
fn numbers_that_cant_be_drawn() {
    for node in [
        json!({"type": "slider", "label": "a", "value": 1, "min": 5, "max": 5, "action": "a"}),
        json!({"type": "slider", "label": "a", "value": 1, "step": 0, "action": "a"}),
        json!({"type": "meter", "label": "a", "value": 1.1}),
        json!({"type": "timeField", "id": "t", "label": "a", "minutes": 1440, "action": "a"}),
        json!({"type": "grid", "columns": 0, "children": []}),
        json!({"type": "drawing", "spoken": "", "width": 0, "height": 1, "shapes": []}),
        json!({"type": "drawing", "spoken": "", "width": 1, "height": 1,
               "shapes": [{"shape": "circle", "x": 1e300, "y": 0, "radius": 1}]}),
    ] {
        assert!(!refused(node.clone()).is_empty(), "{node}");
    }
}

#[test]
fn a_view_can_only_hold_so_much() {
    let many = |n| column(vec![json!({"type": "separator"}); n]);
    assert_eq!(refused(many(NODES - 1)), "");
    assert!(refused(many(NODES)).contains("parts"));

    let deep = |n| (1..n).fold(json!({"type": "separator"}), |child, _| column(vec![child]));
    assert_eq!(refused(deep(DEPTH)), "");
    assert!(refused(deep(DEPTH + 1)).contains("inside"));

    let circle = json!({"shape": "circle", "x": 0, "y": 0, "radius": 1});
    let drawing = |n| json!({"type": "drawing", "spoken": "", "width": 1, "height": 1, "shapes": vec![circle.clone(); n]});
    assert_eq!(refused(drawing(SHAPES)), "");
    assert!(refused(column(vec![drawing(SHAPES), drawing(1)])).contains("shapes"));
}

#[test]
fn the_deepest_view_allowed_can_be_read_as_a_message() {
    let root = (1..DEPTH).fold(json!({"type": "separator"}), |child, _| column(vec![child]));
    let line = json!({"msg": "show", "place": {"instance": "a"}, "part": "peek",
                      "view": {"name": "Deep", "root": root}});
    assert!(serde_json::from_str::<FromPill>(&line.to_string()).is_ok());
}

#[test]
fn an_update_is_all_or_nothing() {
    let text = |id: &str, text: &str| -> Node {
        serde_json::from_value(json!({"type": "text", "id": id, "text": text})).expect("a node")
    };
    let mut shown = view(column(vec![
        json!({"type": "text", "id": "a", "text": "1"}),
        json!({"type": "text", "id": "b", "text": "2"}),
    ]));
    let before = shown.clone();
    assert!(!check::update(&mut shown, vec![text("a", "new"), text("gone", "x")]).ok());
    assert_eq!(shown, before);

    // The new node is fine by itself, but the view then has two with the id "b".
    let doubled: Node = serde_json::from_value(
        json!({"type": "column", "id": "a", "children": [{"type": "separator", "id": "b"}]}),
    )
    .expect("a node");
    assert!(!check::update(&mut shown, vec![doubled]).ok());
    assert_eq!(shown, before);

    assert!(check::update(&mut shown, vec![text("a", "new")]).ok());
    assert!(matches!(&shown.root.children()[0].kind, Kind::Text { text, .. } if text == "new"));
}

#[test]
fn a_container_that_says_what_it_is_is_one_thing_unless_somethings_used_in_it() {
    let node = |json: &str| serde_json::from_str::<ostrobar_protocol::node::Node>(json).unwrap();
    let line =
        |spoken: &str, child: &str| node(&format!(r#"{{"type": "line", {spoken} "children": [{child}]}}"#));
    let (said, text) = (r#""spoken": "Noon, 12 degrees","#, r#"{"type": "text", "text": "12"}"#);
    assert!(line(said, text).is_whole());
    assert!(!line("", text).is_whole());
    assert!(!line(r#""spoken": "","#, text).is_whole());
    let button = r#"{"type": "column", "children": [{"type": "button", "label": "x", "action": "x"}]}"#;
    assert!(!line(said, button).is_whole());
    assert!(!node(r#"{"type": "text", "text": "12", "spoken": "twelve"}"#).is_whole());
}

#[test]
fn choices_are_counted_and_each_is_there_once() {
    let choices = |items: Vec<Json>, current: &str| json!({"type": "choices", "id": "found", "action": "take", "rows": 4, "current": current, "items": items});
    let item = |id: &str| json!({"id": id, "label": id});
    assert_eq!(reported(choices(vec![item("a"), item("b")], "a")), "");
    assert_eq!(reported(choices(vec![], "")), "");
    assert!(refused(choices(vec![item("a"), item("a")], "a")).contains("twice"));
    assert!(reported(choices(vec![item("a")], "b")).contains("no \"b\""));
    let many = (0..NODES).map(|i| item(&i.to_string())).collect();
    assert!(refused(choices(many, "0")).contains("parts"));
    let field = |picks: &str| json!({"type": "textField", "id": "q", "label": "Search", "action": "a", "picks": picks});
    let both = |picks| column(vec![field(picks), choices(vec![item("a")], "a")]);
    assert_eq!(reported(both("found")), "");
    assert!(reported(both("lost")).contains("picks"));
}
