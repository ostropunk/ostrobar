//! Tests Share: things that pills send to each other, and questions.

#![allow(clippy::unwrap_used, clippy::panic)]

use ostrobar_core::share::{ANSWERS, Broker, KEPT, Out, Outside, TAKES, hash};
use ostrobar_protocol::message::{FromPill, Parcel, ParcelState, Receiver, ToPill};
use serde_json::{Value as Json, json};
use std::time::Instant;

fn receiver(id: &str, types: &[&str], questions: &[&str]) -> Receiver {
    let own = |all: &[&str]| all.iter().map(|s| (*s).to_owned()).collect();
    Receiver {
        id: id.into(),
        types: own(types),
        questions: own(questions),
        label: id.to_uppercase(),
        icon: String::new(),
        shows: false,
    }
}

fn parcel(kind: &str, key: Option<&str>) -> Parcel {
    Parcel { kind: kind.into(), data: "x".into(), label: "X".into(), key: key.map(Into::into) }
}

fn broker() -> Broker {
    let mut broker = Broker::default();
    broker.set_on(Some(&json!({ "clock.alarm": true, "phone.send": true, "map.show": true, "off.one": false, "map.way": true, "bus.way": true })));
    assert!(broker.registered("clock", vec![receiver("clock.alarm", &["text/calendar"], &[])]).is_empty());
    broker.registered("phone", vec![receiver("phone.send", &["text/calendar", "geo"], &[])]);
    broker.registered(
        "map",
        vec![
            Receiver { shows: true, ..receiver("map.show", &["geo"], &[]) },
            receiver("map.way", &[], &["leave-by"]),
        ],
    );
    broker.registered("bus", vec![receiver("bus.way", &[], &["leave-by"])]);
    broker.registered("off", vec![receiver("off.one", &["geo"], &["leave-by"])]);
    broker
}

/// Returns the number of the request that a pill gets.
fn asked(out: &Out, i: usize) -> u64 {
    match &out[i].1 {
        ToPill::Parcel { request, .. }
        | ToPill::ParcelState { request, .. }
        | ToPill::Question { request, .. } => *request,
        other => panic!("{other:?}"),
    }
}

fn sent(out: &Out) -> (&str, Option<&str>, &str) {
    match &out[..] {
        [(to, ToPill::Sent { id, info, .. })] => (to, id.as_deref(), info),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_parcel_goes_there_and_a_receipt_back() {
    let (mut broker, now) = (broker(), Instant::now());
    let send = FromPill::Send {
        request: 7,
        to: "clock.alarm".into(),
        parcel: parcel("text/calendar", Some("uid-1")),
    };
    let out = broker.heard("calendar", send.clone(), now);
    let ToPill::Parcel { request, receiver, id, from, parcel } = &out[0].1 else { panic!("{out:?}") };
    assert_eq!(
        (out[0].0.as_str(), receiver.as_str(), from.as_str(), &parcel.key),
        ("clock", "clock.alarm", "calendar", &None)
    );
    assert_eq!(*id, format!("calendar:{}", hash("uid-1")));

    let receipt =
        FromPill::Receipt { request: *request, info: Some("Alarm 07:40".into()), why: String::new() };
    assert!(broker.heard("phone", receipt.clone(), now).is_empty(), "not from another");
    let back = broker.heard("clock", receipt.clone(), now);
    assert_eq!(sent(&back), ("calendar", Some(id.as_str()), "Alarm 07:40"));
    assert!(broker.heard("clock", receipt, now).is_empty(), "nor twice");

    // If the same thing is sent again, it has the same id. The receiver that was used last comes first.
    let again = broker.heard("calendar", send, now);
    assert!(matches!(&again[0].1, ToPill::Parcel { id: i, .. } if i == id));
    broker.last.insert("calendar|text/calendar".into(), "phone.send".into());
    let order: Vec<_> = broker.targets("calendar", "text/calendar").into_iter().map(|r| r.id).collect();
    assert_eq!(order, ["phone.send", "clock.alarm"]);
    assert_eq!(broker.targets("phone", "text/calendar").len(), 1, "never itself");
}

#[test]
fn nobody_is_left_waiting() {
    let (mut broker, now) = (broker(), Instant::now());
    let send =
        |to: &str, kind: &str| FromPill::Send { request: 1, to: to.into(), parcel: parcel(kind, None) };
    for (to, kind) in [("no.one", "geo"), ("off.one", "geo"), ("clock.alarm", "geo")] {
        assert_eq!(sent(&broker.heard("calendar", send(to, kind), now)).1, None, "{to}");
    }
    // The receiver doesn't answer.
    broker.heard("calendar", send("phone.send", "geo"), now);
    assert_eq!(broker.next_deadline(), Some(now + TAKES));
    assert!(broker.expire(now + TAKES / 2).is_empty());
    assert_eq!(sent(&broker.expire(now + TAKES)), ("calendar", None, "it didn't answer"));
    // If the receiver stops, the sender is told. A sender that has stopped itself in the meantime gets
    // nothing.
    broker.heard("calendar", send("phone.send", "geo"), now);
    broker.heard("bus", send("phone.send", "geo"), now);
    assert!(broker.gone("bus", now).is_empty());
    assert_eq!(sent(&broker.gone("phone", now)), ("calendar", None, "it stopped"));
    assert_eq!((broker.next_deadline(), broker.targets("calendar", "geo").len()), (None, 1));
    // There is a limit to how many requests can be waiting.
    let failed = (0..100).filter(|_| {
        matches!(broker.heard("calendar", send("map.show", "geo"), now)[0].1, ToPill::Sent { .. })
    });
    assert_eq!(failed.count(), 36);
}

#[test]
fn only_its_own_is_taken_back_and_asked_after() {
    let (mut broker, now) = (broker(), Instant::now());
    let back = |id: &str| FromPill::Withdraw { to: "clock.alarm".into(), id: id.into() };
    assert_eq!(broker.heard("calendar", back("calendar:1"), now).len(), 1);
    assert!(broker.heard("calendar", back("bus:1"), now).is_empty());
    assert!(broker.heard("cal", back("calendar:1"), now).is_empty());

    let state = FromPill::State { request: 5, to: "clock.alarm".into(), id: "calendar:1".into() };
    let out = broker.heard("calendar", state, now);
    let answer = FromPill::ParcelState { request: asked(&out, 0), state: ParcelState::Done };
    let out = broker.heard("clock", answer, now);
    assert_eq!(out, [("calendar".to_owned(), ToPill::State { request: 5, state: ParcelState::Done })]);
}

#[test]
fn an_id_says_nothing_of_the_key_and_is_as_the_qml_bars() {
    let all = ["", "uid-1", "åäö 日本 🚆", "trip|9001|2026-12-16"].map(hash);
    assert_eq!(all, ["ztntfp1efc4f", "merbr7nght9k", "1yzbwoula8p42", "1bv44b61afzofi"]);
}

#[test]
fn a_receiver_is_called_after_its_pill() {
    let mut broker = broker();
    let wrong = broker.registered(
        "bad",
        vec![receiver("clock.alarm", &[], &[]), receiver("bad.", &[], &[]), receiver("bad.ok", &[], &[])],
    );
    assert_eq!((wrong.len(), broker.receivers().count()), (2, 7));
    assert_eq!(broker.targets("calendar", "text/calendar").len(), 2, "the clock's is still the clock's");
}

fn ask(broker: &mut Broker, request: u64, now: Instant) -> Out {
    broker.heard(
        "calendar",
        FromPill::Ask { request, question: "leave-by".into(), data: json!({ "to": 1 }) },
        now,
    )
}

fn answers(out: &Out) -> Vec<(u64, Option<&str>, &Json, bool)> {
    let mut all = Vec::new();
    for (to, message) in out {
        let ToPill::Answer { request, by, answer, last } = message else { panic!("{message:?}") };
        assert_eq!(to, "calendar");
        all.push((*request, by.as_ref().map(|r| r.id.as_str()), answer, *last));
    }
    all
}

#[test]
fn a_question_goes_to_all_who_answer_it() {
    let (mut broker, now) = (broker(), Instant::now());
    let out = ask(&mut broker, 3, now);
    let to: Vec<_> = out.iter().map(|(pill, _)| pill.as_str()).collect();
    assert_eq!(to, ["bus", "map"], "not the one that's off");
    let (bus, map) = (asked(&out, 0), asked(&out, 1));
    let got = broker.heard("map", FromPill::Answer { request: map, answer: json!(["walk"]) }, now);
    assert_eq!(answers(&got), [(3, Some("map.way"), &json!(["walk"]), false)]);
    let got = broker.heard("bus", FromPill::Answer { request: bus, answer: Json::Null }, now);
    assert_eq!(answers(&got), [(3, None, &Json::Null, true)], "no answer is one too");

    // The same question again is answered with the kept answers, for a while.
    assert_eq!(answers(&ask(&mut broker, 4, now + KEPT / 2)), [(4, Some("map.way"), &json!(["walk"]), true)]);
    assert_eq!(ask(&mut broker, 5, now + KEPT).len(), 2);
    let out = broker.expire(now + KEPT + ANSWERS);
    assert_eq!(answers(&out), [(5, None, &Json::Null, true)], "nobody did");

    let nobody = FromPill::Ask { request: 6, question: "what".into(), data: Json::Null };
    assert_eq!(answers(&broker.heard("calendar", nobody, now)), [(6, None, &Json::Null, true)]);
}

#[test]
fn from_outside_its_shown_and_never_acted_on() {
    let (mut broker, now) = (broker(), Instant::now());
    let Outside::Shown(out) = broker.outside(&parcel("geo", Some("k")), now) else { panic!() };
    assert!(
        matches!(&out[0], (to, ToPill::Parcel { from, id, .. }) if to == "map" && from == "outside" && id.starts_with("outside:"))
    );
    let Outside::Choose(who) = broker.outside(&parcel("text/calendar", None), now) else { panic!() };
    assert_eq!(who.len(), 2);
    assert_eq!(broker.outside(&parcel("text/plain", None), now), Outside::Nobody);
    for bad in ["", "a/b/c", "a b", "<b>"] {
        assert!(matches!(broker.outside(&parcel(bad, None), now), Outside::Refused(_)), "{bad}");
    }
    let big = Parcel { data: "x".repeat(70_000), ..parcel("geo", None) };
    assert!(matches!(broker.outside(&big, now), Outside::Refused(_)));
}
