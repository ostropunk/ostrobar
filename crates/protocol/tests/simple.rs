use ostrobar_protocol::{
    check,
    look::{CardWidth, Color},
    message::{ElementValue, Place, PointerButton, ToPill},
    node::Kind,
    simple::{self, SimpleViews},
    view::Part,
};
use serde_json::{Value as Json, json};

fn read_views(line: Json) -> SimpleViews {
    simple::read_views(&line.to_string(), "disks").expect("read")
}

/// A card with every kind of item, written as the Python library writes them.
#[test]
fn a_whole_card() {
    let views = read_views(
        json!({"text": "42%", "icon": "\u{f0a0}", "color": "warning", "hidden": false, "card": {
        "title": "Disks", "width": "S", "items": [
            {"type": "meter", "label": "/", "value": 0.42, "color": "", "text": "20 GB"},
            {"type": "separator"},
            {"type": "list", "rows": 4, "items": [
                {"type": "row", "label": "/", "value": "open", "icon": "folder", "color": "", "action": "open:/"}]},
            {"type": "toggle", "label": "Free", "on": true, "action": "free", "icon": ""},
            {"type": "slider", "label": "Full at", "value": 85, "action": "warnAt", "min": 50, "max": 100,
             "step": 5, "color": "#83c092", "text": "85%"},
            {"type": "heading", "text": "More"},
            {"type": "text", "text": "Checked", "style": "dim", "color": ""},
            {"type": "buttons", "buttons": [{"label": "Again", "action": "refresh", "icon": "refresh", "accent": false}]},
        ]}}),
    );
    let (tab, peek) = (views.tab.expect("a tab"), views.peek.expect("a card"));
    assert_eq!(check::check_view(&tab), check::Report::default());
    assert_eq!(check::check_view(&peek), check::Report::default());
    assert_eq!((peek.title.as_str(), peek.width), ("Disks", CardWidth::S));
    assert_eq!(tab.root.children().len(), 2);

    let items = peek.root.children();
    assert_eq!(items.len(), 8);
    assert!(matches!(&items[2].kind, Kind::Scroll { rows: 4, child, .. } if child.children().len() == 1));
    assert!(
        matches!(&items[4].kind, Kind::Slider { color: Some(Color::Data { data }), .. } if data == "#83c092")
    );
    assert!(matches!(&items[6].kind, Kind::Text { color: Some(Color::Theme(c)), .. } if c == "textDim"));
}

#[test]
fn nothing_to_show_hides_the_tab() {
    assert!(read_views(json!({})).tab.is_none());
    assert!(read_views(json!(null)).tab.is_none());
    assert!(read_views(json!({"text": "", "icon": ""})).tab.is_none());
    assert!(read_views(json!({"text": "x", "hidden": true})).tab.is_none());
    assert!(read_views(json!({"text": 0})).tab.is_some());
    assert!(simple::read_views("Traceback", "disks").is_err());
    assert!(simple::read_views("[]", "disks").is_err());
}

#[test]
fn the_name_is_its_own_the_cards_or_the_folders() {
    let tab_name = |line| read_views(line).tab.expect("a tab").title;
    assert_eq!(tab_name(json!({"text": "x", "name": "Own", "card": {"title": "Card"}})), "Own");
    assert_eq!(tab_name(json!({"text": "x", "card": {"title": "Card"}})), "Card");
    assert_eq!(tab_name(json!({"text": "x"})), "disks");
}

#[test]
fn a_careless_card_still_shows() {
    let card = read_views(json!({"text": 42, "card": {"width": 320, "items": [
        {"text": 7, "color": "nosuch"},
        {"type": "new", "text": "a newer kind"},
        {"type": "meter", "label": "over", "value": 1.2},
        {"type": "slider", "label": "s", "value": "5", "step": 0, "action": "s"},
        {"type": "buttons", "buttons": [{"label": "Go"}]},
        {"type": "list", "items": [{"label": "no type"}, {"type": "list", "items": []}]},
        "not an item",
    ]}}))
    .peek
    .expect("a card");
    assert!(check::check_view(&card).is_accepted(), "{:?}", check::check_view(&card));
    assert_eq!(card.width, CardWidth::XS);
    assert_eq!(card.root.children().len(), 6);
    assert!(matches!(&card.root.children()[0].kind, Kind::Text { text, color: None, .. } if text == "7"));
    let Kind::Button { action, .. } = &card.root.children()[4].children()[0].kind else {
        panic!("no button")
    };
    assert_eq!(action, "Go");
}

#[test]
fn events_as_before() {
    let place = Place::for_instance("disks");
    let action_message = |value| ToPill::Action { place: place.clone(), action: "a".into(), value };
    let event_json = |message: &ToPill| -> Json {
        serde_json::from_str(&simple::event_line(message).expect("an event")).expect("JSON")
    };
    assert_eq!(
        event_json(&ToPill::Opened { place: place.clone(), part: Part::Peek, rows: 0 }),
        json!({"event": "open"})
    );
    assert_eq!(
        event_json(&ToPill::Click { place: place.clone(), button: PointerButton::Middle }),
        json!({"event": "click", "button": "middle"})
    );
    assert_eq!(event_json(&action_message(None)), json!({"event": "action", "action": "a"}));
    assert_eq!(
        event_json(&action_message(Some(ElementValue::Bool(true)))),
        json!({"event": "action", "action": "a", "value": true})
    );
    // The number is sent as 5, not as 5.0.
    assert_eq!(
        event_json(&action_message(Some(ElementValue::Number(5.0)))),
        json!({"event": "action", "action": "a", "value": 5})
    );
    assert_eq!(
        event_json(&action_message(Some(ElementValue::Number(0.5)))),
        json!({"event": "action", "action": "a", "value": 0.5})
    );
    assert_eq!(simple::event_line(&ToPill::Ping { request: 1 }), None);
}
