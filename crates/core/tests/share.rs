//! Tests Share: things that pills send to each other, and questions.

#![allow(clippy::unwrap_used, clippy::panic)]

use ostrobar_core::share::{
    ANSWER_TIME_LIMIT, ANSWERS_CACHED_FOR, Broker, OutgoingMessages, OutsideResult, RECEIPT_TIME_LIMIT,
    hash_key,
};
use ostrobar_fuzz::explore;
use ostrobar_protocol::message::{FromPill, Parcel, ParcelState, Receiver, ToPill};
use serde_json::{Value as Json, json};
use std::time::{Duration, Instant};

fn receiver(id: &str, types: &[&str], questions: &[&str]) -> Receiver {
    let to_strings = |texts: &[&str]| texts.iter().map(|text| (*text).to_owned()).collect();
    Receiver {
        id: id.into(),
        types: to_strings(types),
        questions: to_strings(questions),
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
    broker.set_enabled_receivers(Some(&json!({ "clock.alarm": true, "phone.send": true, "map.show": true, "off.one": false, "map.way": true, "bus.way": true })));
    assert!(
        broker.register_receivers("clock", vec![receiver("clock.alarm", &["text/calendar"], &[])]).is_empty()
    );
    broker.register_receivers("phone", vec![receiver("phone.send", &["text/calendar", "geo"], &[])]);
    broker.register_receivers(
        "map",
        vec![
            Receiver { shows: true, ..receiver("map.show", &["geo"], &[]) },
            receiver("map.way", &[], &["leave-by"]),
        ],
    );
    broker.register_receivers("bus", vec![receiver("bus.way", &[], &["leave-by"])]);
    broker.register_receivers("off", vec![receiver("off.one", &["geo"], &["leave-by"])]);
    broker
}

/// Returns the number of the request that a pill gets.
fn request_number(messages: &OutgoingMessages, index: usize) -> u64 {
    match &messages[index].1 {
        ToPill::Parcel { request, .. }
        | ToPill::ParcelState { request, .. }
        | ToPill::Question { request, .. } => *request,
        other => panic!("{other:?}"),
    }
}

fn sent_result(messages: &OutgoingMessages) -> (&str, Option<&str>, &str) {
    match &messages[..] {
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
    let messages = broker.handle_message("calendar", send.clone(), now);
    let ToPill::Parcel { request, receiver, id, from, parcel } = &messages[0].1 else {
        panic!("{messages:?}")
    };
    assert_eq!(
        (messages[0].0.as_str(), receiver.as_str(), from.as_str(), &parcel.key),
        ("clock", "clock.alarm", "calendar", &None)
    );
    assert_eq!(*id, format!("calendar:{}", hash_key("uid-1")));

    let receipt =
        FromPill::Receipt { request: *request, info: Some("Alarm 07:40".into()), reason: String::new() };
    assert!(broker.handle_message("phone", receipt.clone(), now).is_empty(), "not from another");
    let answer_messages = broker.handle_message("clock", receipt.clone(), now);
    assert_eq!(sent_result(&answer_messages), ("calendar", Some(id.as_str()), "Alarm 07:40"));
    assert!(broker.handle_message("clock", receipt, now).is_empty(), "nor twice");

    // If the same thing is sent again, it has the same id. The receiver that was used last comes first.
    let messages_again = broker.handle_message("calendar", send, now);
    assert!(matches!(&messages_again[0].1, ToPill::Parcel { id: new_id, .. } if new_id == id));
    broker.last_receivers.insert("calendar|text/calendar".into(), "phone.send".into());
    let order: Vec<_> =
        broker.receivers_for("calendar", "text/calendar").into_iter().map(|receiver| receiver.id).collect();
    assert_eq!(order, ["phone.send", "clock.alarm"]);
    assert_eq!(broker.receivers_for("phone", "text/calendar").len(), 1, "never itself");
}

#[test]
fn nobody_is_left_waiting() {
    let (mut broker, now) = (broker(), Instant::now());
    let send_message =
        |to: &str, kind: &str| FromPill::Send { request: 1, to: to.into(), parcel: parcel(kind, None) };
    for (to, kind) in [("no.one", "geo"), ("off.one", "geo"), ("clock.alarm", "geo")] {
        assert_eq!(
            sent_result(&broker.handle_message("calendar", send_message(to, kind), now)).1,
            None,
            "{to}"
        );
    }
    // The receiver doesn't answer.
    broker.handle_message("calendar", send_message("phone.send", "geo"), now);
    assert_eq!(broker.next_deadline(), Some(now + RECEIPT_TIME_LIMIT));
    assert!(broker.expire_requests(now + RECEIPT_TIME_LIMIT / 2).is_empty());
    assert_eq!(
        sent_result(&broker.expire_requests(now + RECEIPT_TIME_LIMIT)),
        ("calendar", None, "it didn't answer")
    );
    // If the receiver stops, the sender is told. A sender that has stopped itself in the meantime gets
    // nothing.
    broker.handle_message("calendar", send_message("phone.send", "geo"), now);
    broker.handle_message("bus", send_message("phone.send", "geo"), now);
    assert!(broker.remove_pill("bus", now).is_empty());
    assert_eq!(sent_result(&broker.remove_pill("phone", now)), ("calendar", None, "it stopped"));
    assert_eq!((broker.next_deadline(), broker.receivers_for("calendar", "geo").len()), (None, 1));
    // There is a limit to how many requests can be waiting.
    let failed_sends = (0..100).filter(|_| {
        matches!(
            broker.handle_message("calendar", send_message("map.show", "geo"), now)[0].1,
            ToPill::Sent { .. }
        )
    });
    assert_eq!(failed_sends.count(), 36);
}

#[test]
fn only_its_own_is_taken_back_and_asked_after() {
    let (mut broker, now) = (broker(), Instant::now());
    let withdraw_message = |id: &str| FromPill::Withdraw { to: "clock.alarm".into(), id: id.into() };
    assert_eq!(broker.handle_message("calendar", withdraw_message("calendar:1"), now).len(), 1);
    assert!(broker.handle_message("calendar", withdraw_message("bus:1"), now).is_empty());
    assert!(broker.handle_message("cal", withdraw_message("calendar:1"), now).is_empty());
    // A receiver that has been turned off since still has what it got, such as an alarm.
    broker.set_enabled_receivers(None);
    assert_eq!(broker.handle_message("calendar", withdraw_message("calendar:1"), now).len(), 1);

    let state = FromPill::State { request: 5, to: "clock.alarm".into(), id: "calendar:1".into() };
    let question_messages = broker.handle_message("calendar", state, now);
    let answer =
        FromPill::ParcelState { request: request_number(&question_messages, 0), state: ParcelState::Done };
    let answer_messages = broker.handle_message("clock", answer, now);
    assert_eq!(
        answer_messages,
        [("calendar".to_owned(), ToPill::State { request: 5, state: ParcelState::Done })]
    );
}

#[test]
fn what_is_taken_back_while_the_receiver_restarts_reaches_it_afterwards() {
    let (mut broker, now) = (broker(), Instant::now());
    let withdraw_message =
        |number: usize| FromPill::Withdraw { to: "clock.alarm".into(), id: format!("calendar:{number}") };
    let register_clock = |broker: &mut Broker| {
        broker.register_receivers("clock", vec![receiver("clock.alarm", &["text/calendar"], &[])]);
        broker.take_kept_withdrawals("clock")
    };
    broker.remove_pill("clock", now);
    for number in [1, 1, 2] {
        assert!(broker.handle_message("calendar", withdraw_message(number), now).is_empty());
    }
    assert!(broker.handle_message("bus", withdraw_message(3), now).is_empty(), "it isn't the bus's");
    assert!(broker.take_kept_withdrawals("phone").is_empty(), "another pill's");
    let withdraw = |number: usize| {
        let (receiver, id) = ("clock.alarm".to_owned(), format!("calendar:{number}"));
        ("clock".to_owned(), ToPill::Withdraw { receiver, id })
    };
    assert_eq!(register_clock(&mut broker), [withdraw(1), withdraw(2)]);
    assert!(register_clock(&mut broker).is_empty(), "it is only told once");
    // There is a limit, and then the newest are kept.
    broker.remove_pill("clock", now);
    (0..100).for_each(|number| _ = broker.handle_message("calendar", withdraw_message(number), now));
    let kept = register_clock(&mut broker);
    assert_eq!((kept.len(), kept.last()), (64, Some(&withdraw(99))));
}

#[test]
fn an_id_says_nothing_of_the_key_and_is_as_the_qml_bars() {
    let hashes = ["", "uid-1", "åäö 日本 🚆", "trip|9001|2026-12-16"].map(hash_key);
    assert_eq!(hashes, ["ztntfp1efc4f", "merbr7nght9k", "1yzbwoula8p42", "1bv44b61afzofi"]);
}

#[test]
fn a_receiver_is_called_after_its_pill() {
    let mut broker = broker();
    let problems = broker.register_receivers(
        "bad",
        vec![receiver("clock.alarm", &[], &[]), receiver("bad.", &[], &[]), receiver("bad.ok", &[], &[])],
    );
    assert_eq!((problems.len(), broker.receivers().count()), (2, 7));
    assert_eq!(
        broker.receivers_for("calendar", "text/calendar").len(),
        2,
        "the clock's is still the clock's"
    );
}

fn ask_leave_by(broker: &mut Broker, request: u64, now: Instant) -> OutgoingMessages {
    broker.handle_message(
        "calendar",
        FromPill::Ask { request, question: "leave-by".into(), data: json!({ "to": 1 }) },
        now,
    )
}

fn answers_in(messages: &OutgoingMessages) -> Vec<(u64, Option<&str>, &Json, bool)> {
    let mut answers = Vec::new();
    for (to, message) in messages {
        let ToPill::Answer { request, by, answer, last } = message else { panic!("{message:?}") };
        assert_eq!(to, "calendar");
        answers.push((*request, by.as_ref().map(|receiver| receiver.id.as_str()), answer, *last));
    }
    answers
}

#[test]
fn a_question_goes_to_all_who_answer_it() {
    let (mut broker, now) = (broker(), Instant::now());
    let messages = ask_leave_by(&mut broker, 3, now);
    let asked_pills: Vec<_> = messages.iter().map(|(pill, _)| pill.as_str()).collect();
    assert_eq!(asked_pills, ["bus", "map"], "not the one that's off");
    let (bus, map) = (request_number(&messages, 0), request_number(&messages, 1));
    let answer_messages =
        broker.handle_message("map", FromPill::Answer { request: map, answer: json!(["walk"]) }, now);
    assert_eq!(answers_in(&answer_messages), [(3, Some("map.way"), &json!(["walk"]), false)]);
    let empty_answer_messages =
        broker.handle_message("bus", FromPill::Answer { request: bus, answer: Json::Null }, now);
    assert_eq!(answers_in(&empty_answer_messages), [(3, None, &Json::Null, true)], "no answer is one too");

    // The same question again is answered with the kept answers, for a while.
    assert_eq!(
        answers_in(&ask_leave_by(&mut broker, 4, now + ANSWERS_CACHED_FOR / 2)),
        [(4, Some("map.way"), &json!(["walk"]), true)]
    );
    assert_eq!(ask_leave_by(&mut broker, 5, now + ANSWERS_CACHED_FOR).len(), 2);
    let expired_messages = broker.expire_requests(now + ANSWERS_CACHED_FOR + ANSWER_TIME_LIMIT);
    assert_eq!(answers_in(&expired_messages), [(5, None, &Json::Null, true)], "nobody did");

    let unanswerable_question = FromPill::Ask { request: 6, question: "what".into(), data: Json::Null };
    assert_eq!(
        answers_in(&broker.handle_message("calendar", unanswerable_question, now)),
        [(6, None, &Json::Null, true)]
    );
}

#[test]
fn from_outside_its_shown_and_never_acted_on() {
    let (mut broker, now) = (broker(), Instant::now());
    let OutsideResult::SendNow(messages) = broker.handle_outside_parcel(&parcel("geo", Some("k")), now)
    else {
        panic!()
    };
    assert!(
        matches!(&messages[0], (to, ToPill::Parcel { from, id, .. }) if to == "map" && from == "outside" && id.starts_with("outside:"))
    );
    let OutsideResult::Choose(receivers) = broker.handle_outside_parcel(&parcel("text/calendar", None), now)
    else {
        panic!()
    };
    assert_eq!(receivers.len(), 2);
    assert_eq!(broker.handle_outside_parcel(&parcel("text/plain", None), now), OutsideResult::NoReceiver);
    for invalid_type in ["", "a/b/c", "a b", "<b>"] {
        assert!(
            matches!(
                broker.handle_outside_parcel(&parcel(invalid_type, None), now),
                OutsideResult::Refused(_)
            ),
            "{invalid_type}"
        );
    }
    let too_large = Parcel { data: "x".repeat(70_000), ..parcel("geo", None) };
    assert!(matches!(broker.handle_outside_parcel(&too_large, now), OutsideResult::Refused(_)));
}

/// What a pill can ask of another through the broker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Request {
    Send,
    State,
    Ask,
}

#[derive(Debug, Clone, Copy)]
enum ShareEvent {
    /// The calendar asks for something, if it isn't waiting for an answer to the same thing.
    Asks(Request),
    /// The clock answers the oldest request that it hasn't answered.
    Answers(Request),
    CalendarWithdraws,
    CalendarStops,
    ClockStops,
    ClockStarts,
    ReceiverTurned(bool),
    TimePasses(Duration),
}

/// A calendar that sends things to a clock, and what each of them knows.
struct Share {
    broker: Broker,
    now: Instant,
    last_request: u64,
    /// The calendar's requests that have no answer yet, and when they were made.
    unanswered: Vec<(Request, u64, Instant)>,
    /// What the clock has been asked. At most two of each, so that there is an end to the states.
    questions_to_clock: Vec<(Request, u64)>,
    is_clock_running: bool,
    is_receiver_on: bool,
    /// The id of what the clock has accepted, and what the calendar thinks that it has there.
    held_id: Option<String>,
    known_id: Option<String>,
}

impl Share {
    fn after(events: &[ShareEvent]) -> Self {
        let mut share = Self {
            broker: Broker::default(),
            now: Instant::now(),
            last_request: 0,
            unanswered: Vec::new(),
            questions_to_clock: Vec::new(),
            is_clock_running: false,
            is_receiver_on: false,
            held_id: None,
            known_id: None,
        };
        share.handle(ShareEvent::ReceiverTurned(true));
        share.handle(ShareEvent::ClockStarts);
        events.iter().for_each(|event| share.handle(*event));
        share
    }

    fn handle(&mut self, event: ShareEvent) {
        let to = || "clock.alarm".to_owned();
        let messages = match event {
            ShareEvent::Asks(kind) if self.unanswered.iter().any(|(waiting, ..)| *waiting == kind) => return,
            ShareEvent::Asks(kind) => {
                self.last_request += 1;
                let request = self.last_request;
                self.unanswered.push((kind, request, self.now));
                let message = match kind {
                    Request::Send => FromPill::Send { request, to: to(), parcel: parcel("geo", Some("key")) },
                    Request::State => FromPill::State { request, to: to(), id: "calendar:x".into() },
                    Request::Ask => FromPill::Ask { request, question: "when".into(), data: Json::Null },
                };
                self.broker.handle_message("calendar", message, self.now)
            }
            ShareEvent::Answers(kind) => {
                let index = self.questions_to_clock.iter().position(|(asked, _)| *asked == kind);
                let Some(index) = index else { return };
                let (_, request) = self.questions_to_clock.remove(index);
                let message = match kind {
                    Request::Send => {
                        self.held_id = Some(format!("calendar:{}", hash_key("key")));
                        FromPill::Receipt { request, info: Some(String::new()), reason: String::new() }
                    }
                    Request::State => FromPill::ParcelState { request, state: ParcelState::Active },
                    Request::Ask => FromPill::Answer { request, answer: json!(1) },
                };
                self.broker.handle_message("clock", message, self.now)
            }
            ShareEvent::CalendarWithdraws => {
                let Some(id) = self.known_id.take() else { return };
                self.broker.handle_message("calendar", FromPill::Withdraw { to: to(), id }, self.now)
            }
            ShareEvent::CalendarStops => {
                self.unanswered.clear();
                self.broker.remove_pill("calendar", self.now)
            }
            ShareEvent::ClockStops => {
                self.is_clock_running = false;
                self.questions_to_clock.clear();
                self.broker.remove_pill("clock", self.now)
            }
            ShareEvent::ClockStarts => {
                self.is_clock_running = true;
                self.broker.register_receivers("clock", vec![receiver("clock.alarm", &["geo"], &["when"])]);
                self.broker.take_kept_withdrawals("clock")
            }
            ShareEvent::ReceiverTurned(is_on) => {
                self.is_receiver_on = is_on;
                self.broker.set_enabled_receivers(Some(&json!({ "clock.alarm": is_on })));
                Vec::new()
            }
            ShareEvent::TimePasses(time) => {
                self.now += time;
                self.broker.expire_requests(self.now)
            }
        };
        messages.into_iter().for_each(|(pill, message)| self.receive(&pill, message));
    }

    fn receive(&mut self, pill: &str, message: ToPill) {
        let (kind, request) = match message {
            ToPill::Parcel { request, .. } => (Request::Send, request),
            ToPill::ParcelState { request, .. } => (Request::State, request),
            ToPill::Question { request, .. } => (Request::Ask, request),
            ToPill::Withdraw { .. } => {
                self.held_id = None;
                return;
            }
            ToPill::Sent { request, id, .. } => {
                self.known_id = id.or(self.known_id.take());
                (Request::Send, request)
            }
            ToPill::State { request, .. } => (Request::State, request),
            ToPill::Answer { request, last: true, .. } => (Request::Ask, request),
            other => panic!("{other:?}"),
        };
        if pill == "clock" {
            assert!(self.is_clock_running);
            self.questions_to_clock.push((kind, request));
            let same_kind = |(asked, _): &(Request, u64)| *asked == kind;
            if self.questions_to_clock.iter().filter(|asked| same_kind(asked)).count() > 2 {
                let oldest = self.questions_to_clock.iter().position(same_kind).expect("one");
                self.questions_to_clock.remove(oldest);
            }
        } else {
            let index = self.unanswered.iter().position(|(_, waiting, _)| *waiting == request);
            self.unanswered.remove(index.expect("a request that hasn't been answered before"));
        }
    }
}

#[test]
fn every_request_gets_one_answer_whatever_happens() {
    // `Share` panics if a request is answered twice, or if an answer comes to a pill that didn't ask.
    for kind in [Request::Send, Request::State, Request::Ask] {
        let events = [
            ShareEvent::Asks(kind),
            ShareEvent::Answers(kind),
            ShareEvent::CalendarWithdraws,
            ShareEvent::CalendarStops,
            ShareEvent::ClockStops,
            ShareEvent::ClockStarts,
            ShareEvent::ReceiverTurned(false),
            ShareEvent::ReceiverTurned(true),
            ShareEvent::TimePasses(RECEIPT_TIME_LIMIT),
            ShareEvent::TimePasses(ANSWERS_CACHED_FOR),
        ];
        let states = explore(&events, |events| {
            let mut share = Share::after(events);
            let now = share.now;
            let waiting_time = share.unanswered.first().map(|(_, _, asked_at)| now.duration_since(*asked_at));
            let next_deadline = share.broker.next_deadline().map(|deadline| deadline.duration_since(now));
            let has_clock = (share.is_clock_running, share.is_receiver_on);
            // What the clock has, and whether the calendar knows.
            let sent = (share.held_id.is_some(), share.known_id.is_some());
            // Which of the clock's answers would still reach the calendar.
            let mut answers_that_count = Vec::new();
            while !share.questions_to_clock.is_empty() {
                let waiting_count = share.unanswered.len();
                share.handle(ShareEvent::Answers(kind));
                answers_that_count.push(share.unanswered.len() < waiting_count);
            }
            // Whether the broker answers the question itself, with the clock's answer from before.
            let mut share = Share::after(events);
            let questions_count = share.questions_to_clock.len();
            share.handle(ShareEvent::Asks(kind));
            let is_cached = kind == Request::Ask
                && waiting_time.is_none()
                && has_clock == (true, true)
                && share.unanswered.is_empty()
                && share.questions_to_clock.len() == questions_count;
            (waiting_time, next_deadline, has_clock, sent, answers_that_count, is_cached)
        });
        assert!(states.len() > 10);
        for (waiting_time, next_deadline, ..) in states.into_keys() {
            let is_waiting = waiting_time.is_some();
            assert!(!is_waiting || next_deadline.is_some_and(|time| time <= ANSWER_TIME_LIMIT));
        }
    }
}
