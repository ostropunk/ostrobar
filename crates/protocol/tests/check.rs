use ostrobar_protocol::{
    check::{self, MAX_DEPTH, MAX_NODES, MAX_SHAPES},
    message::FromPill,
    node::{Kind, Node},
    view::View,
};
use serde_json::{Value as Json, json};

fn view_with_root(root: Json) -> View {
    serde_json::from_value(json!({"title": "Test", "root": root})).expect("a view")
}
fn errors_in(root: Json) -> String {
    check::check_view(&view_with_root(root)).errors.join("; ")
}
/// Returns the problems that are only reported, and checks that the view would still be shown.
fn warnings_in(root: Json) -> String {
    let report = check::check_view(&view_with_root(root));
    assert!(report.is_accepted(), "{report:?}");
    report.warnings.join("; ")
}
fn column(children: Vec<Json>) -> Json {
    json!({"type": "column", "children": children})
}

#[test]
fn a_good_view_has_no_problems() {
    let report = check::check_view(&view_with_root(column(vec![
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
    assert_eq!(warnings_in(picture(1.6)), "");
    assert!(errors_in(picture(0.0)).contains("ratio"));
}

#[test]
fn looks_come_from_the_theme() {
    assert!(errors_in(json!({"type": "text", "text": "x", "color": "#ff0000"})).contains("theme colour"));
    assert!(errors_in(json!({"type": "text", "text": "x", "color": {"data": "red"}})).contains("#rrggbb"));
    assert!(errors_in(json!({"type": "column", "gap": 2.5, "children": []})).contains("steps"));
    // The colour may come from a newer theme.
    assert!(warnings_in(json!({"type": "text", "text": "x", "color": "teal"})).contains("teal"));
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
        assert!(warnings_in(node.clone()).contains("spoken"), "{node}");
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
        assert!(errors_in(node.clone()).contains("needs an id"), "{node}");
    }
    let separator = json!({"type": "separator", "id": "a"});
    assert!(errors_in(column(vec![separator.clone(), separator])).contains("twice"));
}

#[test]
fn numbers_that_cant_be_drawn() {
    for node in [
        json!({"type": "slider", "label": "a", "value": 1, "min": 5, "max": 5, "action": "a"}),
        json!({"type": "slider", "label": "a", "value": 1, "step": 0, "action": "a"}),
        json!({"type": "meter", "label": "a", "value": 1.1}),
        json!({"type": "timeField", "id": "t", "label": "a", "minutes": 1440, "action": "a"}),
        json!({"type": "grid", "columns": 0, "children": []}),
        json!({"type": "surface", "spoken": "", "rows": 0, "action": "a"}),
        json!({"type": "drawing", "spoken": "", "width": 0, "height": 1, "shapes": []}),
        json!({"type": "drawing", "spoken": "", "width": 1, "height": 1,
               "shapes": [{"shape": "circle", "x": 1e300, "y": 0, "radius": 1}]}),
    ] {
        assert!(!errors_in(node.clone()).is_empty(), "{node}");
    }
}

#[test]
fn a_view_can_only_hold_so_much() {
    let column_of = |count| column(vec![json!({"type": "separator"}); count]);
    assert_eq!(errors_in(column_of(MAX_NODES - 1)), "");
    assert!(errors_in(column_of(MAX_NODES)).contains("elements"));

    let nested = |depth| (1..depth).fold(json!({"type": "separator"}), |child, _| column(vec![child]));
    assert_eq!(errors_in(nested(MAX_DEPTH)), "");
    assert!(errors_in(nested(MAX_DEPTH + 1)).contains("inside"));

    let circle = json!({"shape": "circle", "x": 0, "y": 0, "radius": 1});
    let drawing_with = |count| json!({"type": "drawing", "spoken": "", "width": 1, "height": 1, "shapes": vec![circle.clone(); count]});
    assert_eq!(errors_in(drawing_with(MAX_SHAPES)), "");
    assert!(errors_in(column(vec![drawing_with(MAX_SHAPES), drawing_with(1)])).contains("shapes"));
}

#[test]
fn the_deepest_view_allowed_can_be_read_as_a_message() {
    let deepest_root = (1..MAX_DEPTH).fold(json!({"type": "separator"}), |child, _| column(vec![child]));
    let line = json!({"msg": "show", "place": {"instance": "a"}, "part": "peek",
                      "view": {"title": "Deep", "root": deepest_root}});
    assert!(serde_json::from_str::<FromPill>(&line.to_string()).is_ok());
}

#[test]
fn an_update_is_all_or_nothing() {
    let text_node = |id: &str, text: &str| -> Node {
        serde_json::from_value(json!({"type": "text", "id": id, "text": text})).expect("a node")
    };
    let mut view = view_with_root(column(vec![
        json!({"type": "text", "id": "a", "text": "1"}),
        json!({"type": "text", "id": "b", "text": "2"}),
    ]));
    let before = view.clone();
    assert!(
        !check::update_view(&mut view, vec![text_node("a", "new"), text_node("gone", "x")]).is_accepted()
    );
    assert_eq!(view, before);

    // The new node is fine by itself, but the view then has two with the id "b".
    let node_with_taken_id: Node = serde_json::from_value(
        json!({"type": "column", "id": "a", "children": [{"type": "separator", "id": "b"}]}),
    )
    .expect("a node");
    assert!(!check::update_view(&mut view, vec![node_with_taken_id]).is_accepted());
    assert_eq!(view, before);

    assert!(check::update_view(&mut view, vec![text_node("a", "new")]).is_accepted());
    assert!(matches!(&view.root.children()[0].kind, Kind::Text { text, .. } if text == "new"));
}

#[test]
fn a_container_that_says_what_it_is_is_one_thing_unless_somethings_used_in_it() {
    let read_node = |json: &str| serde_json::from_str::<ostrobar_protocol::node::Node>(json).unwrap();
    let line_with = |spoken: &str, child: &str| {
        read_node(&format!(r#"{{"type": "line", {spoken} "children": [{child}]}}"#))
    };
    let (spoken, text) = (r#""spoken": "Noon, 12 degrees","#, r#"{"type": "text", "text": "12"}"#);
    assert!(line_with(spoken, text).is_read_as_one());
    assert!(!line_with("", text).is_read_as_one());
    assert!(!line_with(r#""spoken": "","#, text).is_read_as_one());
    let button = r#"{"type": "column", "children": [{"type": "button", "label": "x", "action": "x"}]}"#;
    assert!(!line_with(spoken, button).is_read_as_one());
    assert!(!read_node(r#"{"type": "text", "text": "12", "spoken": "twelve"}"#).is_read_as_one());
}

#[test]
fn choices_are_counted_and_each_is_there_once() {
    let choices_with = |items: Vec<Json>, marked: &str| json!({"type": "choices", "id": "found", "action": "take", "rows": 4, "marked": marked, "items": items});
    let item = |id: &str| json!({"id": id, "label": id});
    assert_eq!(warnings_in(choices_with(vec![item("a"), item("b")], "a")), "");
    assert_eq!(warnings_in(choices_with(vec![], "")), "");
    assert!(errors_in(choices_with(vec![item("a"), item("a")], "a")).contains("twice"));
    assert!(warnings_in(choices_with(vec![item("a")], "b")).contains("no \"b\""));
    let many_items = (0..MAX_NODES).map(|i| item(&i.to_string())).collect();
    assert!(errors_in(choices_with(many_items, "0")).contains("elements"));
    let field_that_picks = |picks: &str| json!({"type": "textField", "id": "q", "label": "Search", "action": "a", "picks": picks});
    let field_and_choices = |picks| column(vec![field_that_picks(picks), choices_with(vec![item("a")], "a")]);
    assert_eq!(warnings_in(field_and_choices("found")), "");
    assert!(warnings_in(field_and_choices("lost")).contains("picks"));
}
