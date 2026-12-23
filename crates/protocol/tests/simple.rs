use ostrobar_protocol::{
    check,
    look::{CardWidth, Color},
    message::{Place, PointerButton, ToPill, Value},
    node::Kind,
    simple::{self, Simple},
    view::Part,
};
use serde_json::{Value as Json, json};

fn read(line: Json) -> Simple {
    simple::read(&line.to_string(), "disks").expect("read")
}

/// A card with every kind of item, written as the Python library writes them.
#[test]
fn a_whole_card() {
    let shown = read(
        json!({"text": "42%", "icon": "\u{f0a0}", "color": "warning", "hidden": false, "card": {
        "title": "Disks", "width": "S", "items": [
            {"type": "bar", "label": "/", "value": 0.42, "color": "", "text": "20 GB"},
            {"type": "separator"},
            {"type": "list", "show": 4, "items": [
                {"type": "row", "label": "/", "value": "open", "icon": "folder", "color": "", "action": "open:/"}]},
            {"type": "toggle", "label": "Free", "on": true, "action": "free", "icon": ""},
            {"type": "slider", "label": "Full at", "value": 85, "action": "warnAt", "min": 50, "max": 100,
             "step": 5, "color": "#83c092", "text": "85%"},
            {"type": "heading", "text": "More"},
            {"type": "text", "text": "Checked", "style": "dim", "color": ""},
            {"type": "buttons", "buttons": [{"label": "Again", "action": "refresh", "icon": "refresh", "accent": false}]},
        ]}}),
    );
    let (tab, peek) = (shown.tab.expect("a tab"), shown.peek.expect("a card"));
    assert_eq!(check::view(&tab), check::Report::default());
    assert_eq!(check::view(&peek), check::Report::default());
    assert_eq!((peek.name.as_str(), peek.width), ("Disks", CardWidth::S));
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
    assert!(read(json!({})).tab.is_none());
    assert!(read(json!(null)).tab.is_none());
    assert!(read(json!({"text": "", "icon": ""})).tab.is_none());
    assert!(read(json!({"text": "x", "hidden": true})).tab.is_none());
    assert!(read(json!({"text": 0})).tab.is_some());
    assert!(simple::read("Traceback", "disks").is_err());
    assert!(simple::read("[]", "disks").is_err());
}

#[test]
fn the_name_is_its_own_the_cards_or_the_folders() {
    let name = |line| read(line).tab.expect("a tab").name;
    assert_eq!(name(json!({"text": "x", "name": "Own", "card": {"title": "Card"}})), "Own");
    assert_eq!(name(json!({"text": "x", "card": {"title": "Card"}})), "Card");
    assert_eq!(name(json!({"text": "x"})), "disks");
}

#[test]
fn a_careless_card_still_shows() {
    let card = read(json!({"text": 42, "card": {"width": 320, "items": [
        {"text": 7, "color": "nosuch"},
        {"type": "new", "text": "a newer kind"},
        {"type": "bar", "label": "over", "value": 1.2},
        {"type": "slider", "label": "s", "value": "5", "step": 0, "action": "s"},
        {"type": "buttons", "buttons": [{"label": "Go"}]},
        {"type": "list", "items": [{"label": "no type"}, {"type": "list", "items": []}]},
        "not an item",
    ]}}))
    .peek
    .expect("a card");
    assert!(check::view(&card).ok(), "{:?}", check::view(&card));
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
    let place = Place::of("disks");
    let action = |value| ToPill::Action { place: place.clone(), action: "a".into(), value };
    let said = |message: &ToPill| -> Json {
        serde_json::from_str(&simple::event(message).expect("an event")).expect("JSON")
    };
    assert_eq!(
        said(&ToPill::Opened { place: place.clone(), part: Part::Peek, rows: 0 }),
        json!({"event": "open"})
    );
    assert_eq!(
        said(&ToPill::Click { place: place.clone(), button: PointerButton::Middle }),
        json!({"event": "click", "button": "middle"})
    );
    assert_eq!(said(&action(None)), json!({"event": "action", "action": "a"}));
    assert_eq!(
        said(&action(Some(Value::Bool(true)))),
        json!({"event": "action", "action": "a", "value": true})
    );
    // The number is sent as 5, not as 5.0.
    assert_eq!(
        said(&action(Some(Value::Number(5.0)))),
        json!({"event": "action", "action": "a", "value": 5})
    );
    assert_eq!(
        said(&action(Some(Value::Number(0.5)))),
        json!({"event": "action", "action": "a", "value": 0.5})
    );
    assert_eq!(simple::event(&ToPill::Ping { request: 1 }), None);
}
