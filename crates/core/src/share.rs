//! Share: how pills send things to each other and ask each other questions, without knowing about each other.
//! A pill that can receive something registers that. A pill that has something to send asks who can receive
//! it, and sends it there. The bar only passes messages on. It never reads what is sent, and it makes sure
//! that every request gets an answer.
//!
//! A receiver is off until the user turns it on in `"extras"` in config.json. While it is off, it is treated
//! as if it didn't exist, except for what it got while it was on: the sender can still take that back, and ask how it
//! is going.

use ostrobar_protocol::message::{FromPill, Parcel, ParcelState, Receiver, ToPill};
use serde_json::Value as Json;
use std::{
    collections::{BTreeMap, BTreeSet},
    time::{Duration, Instant},
};

/// How long a receiver may take to accept something, and to answer a question. A question gets more time
/// because the receiver may have to ask a service on the internet.
pub const RECEIPT_TIME_LIMIT: Duration = Duration::from_secs(10);
pub const ANSWER_TIME_LIMIT: Duration = Duration::from_secs(30);
/// How long answers are kept for a pill that asks the same question again.
pub const ANSWERS_CACHED_FOR: Duration = Duration::from_secs(15 * 60);
/// How many requests a pill may have waiting at once, and how many receivers it may have.
const MAX_WAITING_REQUESTS: usize = 64;
/// How many withdrawals are kept for each sender. The oldest are forgotten first.
const MAX_KEPT_WITHDRAWALS: usize = 64;
const MAX_RECEIVERS: usize = 32;
/// The most bytes that something from outside the bar may have in its data, and in its label.
const MAX_OUTSIDE_BYTES: (usize, usize) = (65_536, 500);
/// The sender's name for things that come from outside the bar.
pub const OUTSIDE_SENDER: &str = "outside";

/// Messages to send, each with the name of the pill that gets it.
pub type OutgoingMessages = Vec<(String, ToPill)>;

#[derive(Debug, Default)]
pub struct Broker {
    /// The receivers by id, such as "clock.alarm". Each has the name of its pill, and the receiver itself.
    receivers: BTreeMap<String, (String, Receiver)>,
    /// The ids of the receivers that the user has turned on.
    enabled_receivers: BTreeSet<String>,
    /// The receiver that each pill last sent each type to, by keys such as "calendar|text/calendar". That
    /// receiver is listed first the next time.
    pub last_receivers: BTreeMap<String, String>,
    waiting_requests: BTreeMap<u64, WaitingRequest>,
    open_questions: BTreeMap<u64, OpenQuestion>,
    cached_answers: Vec<CachedAnswers>,
    /// What has been taken back while its receiver wasn't there, such as when its pill was starting again: the
    /// receiver's id, and the id of what was sent.
    kept_withdrawals: Vec<(String, String)>,
    last_number: u64,
}

/// A request that a receiver hasn't answered yet.
#[derive(Debug)]
struct WaitingRequest {
    /// The pill that has to answer.
    receiver_pill: String,
    deadline: Instant,
    kind: PendingRequest,
}

#[derive(Debug)]
enum PendingRequest {
    Parcel { from: String, request: u64, id: String, to: String, kind: String },
    State { from: String, request: u64 },
    Question { question_number: u64, receiver_id: String },
}

#[derive(Debug)]
struct OpenQuestion {
    from: String,
    request: u64,
    /// How many receivers haven't answered yet.
    receivers_left: usize,
    cache_key: String,
    answers: Vec<(String, Json)>,
    asked_at: Instant,
}

#[derive(Debug)]
struct CachedAnswers {
    cache_key: String,
    asked_at: Instant,
    answers: Vec<(String, Json)>,
}

/// What happens to something that comes from outside the bar.
#[derive(Debug, PartialEq)]
pub enum OutsideResult {
    /// It was sent to the only receiver that just shows such things.
    SendNow(OutgoingMessages),
    /// The user has to choose one of these receivers.
    Choose(Vec<Receiver>),
    NoReceiver,
    Refused(&'static str),
}

/// Whether this is the id of something that the pill has sent.
fn is_sent_by(id: &str, pill: &str) -> bool {
    id.strip_prefix(pill).is_some_and(|rest| rest.starts_with(':'))
}

impl Broker {
    /// Updates which receivers the user has turned on.
    pub fn set_enabled_receivers(&mut self, extras: Option<&Json>) {
        let extra_settings = extras.and_then(Json::as_object).into_iter().flatten();
        self.enabled_receivers = extra_settings
            .filter(|(_, value)| **value == Json::Bool(true))
            .map(|(id, _)| id.clone())
            .collect();
        self.cached_answers.clear();
    }

    /// Replaces the list of what a pill can receive and answer. Returns what is wrong in the new list.
    pub fn register_receivers(&mut self, pill: &str, receivers: Vec<Receiver>) -> Vec<String> {
        self.receivers.retain(|_, (owner, _)| owner != pill);
        self.cached_answers.clear();
        let mut problems = Vec::new();
        for (i, receiver) in receivers.into_iter().enumerate() {
            let name_after_pill = receiver.id.strip_prefix(pill).and_then(|rest| rest.strip_prefix('.'));
            if name_after_pill.is_none_or(str::is_empty) {
                problems.push(format!("the receiver \"{}\" has to be called \"{pill}.…\"", receiver.id));
            } else if i >= MAX_RECEIVERS {
                problems.push(format!("more than {MAX_RECEIVERS} receivers"));
                break;
            } else {
                self.receivers.insert(receiver.id.clone(), (pill.into(), receiver));
            }
        }
        problems
    }

    /// Returns what was taken back from a pill's receivers while they weren't there. It is called when the pill has
    /// registered them.
    pub fn take_kept_withdrawals(&mut self, pill: &str) -> OutgoingMessages {
        let receivers = &self.receivers;
        let is_for_pill = |(receiver, _): &mut (String, String)| {
            receivers.get(receiver).is_some_and(|(owner, _)| owner == pill)
        };
        let withdrawals = self.kept_withdrawals.extract_if(.., is_for_pill);
        withdrawals.map(|(receiver, id)| (pill.into(), ToPill::Withdraw { receiver, id })).collect()
    }

    fn keep_withdrawal(&mut self, sender: &str, receiver: String, id: String) {
        let new_withdrawal = (receiver, id);
        if self.kept_withdrawals.contains(&new_withdrawal) {
            return;
        }
        let is_from_sender = |(_, id): &(String, String)| is_sent_by(id, sender);
        if self.kept_withdrawals.iter().filter(|withdrawal| is_from_sender(withdrawal)).count()
            >= MAX_KEPT_WITHDRAWALS
            && let Some(oldest) = self.kept_withdrawals.iter().position(is_from_sender)
        {
            self.kept_withdrawals.remove(oldest);
        }
        self.kept_withdrawals.push(new_withdrawal);
    }

    /// Returns every receiver, and whether it is on.
    pub fn receivers(&self) -> impl Iterator<Item = (&Receiver, bool)> {
        self.receivers.values().map(|(_, receiver)| (receiver, self.enabled_receivers.contains(&receiver.id)))
    }

    /// Returns a receiver and the name of its pill, if the receiver is on.
    fn enabled_receiver(&self, id: &str) -> Option<&(String, Receiver)> {
        self.receivers.get(id).filter(|_| self.enabled_receivers.contains(id))
    }

    /// Returns the receivers that accept a type from this pill. The pill's own receivers are never included.
    /// The receiver that the pill last sent that type to comes first.
    pub fn receivers_for(&self, sender: &str, kind: &str) -> Vec<Receiver> {
        let is_accepting = |(owner, receiver): &&(String, Receiver)| {
            owner != sender
                && self.enabled_receivers.contains(&receiver.id)
                && receiver.types.iter().any(|accepted_type| accepted_type == kind)
        };
        let mut receivers: Vec<_> =
            self.receivers.values().filter(is_accepting).map(|(_, receiver)| receiver.clone()).collect();
        let last_receiver = self.last_receivers.get(&format!("{sender}|{kind}"));
        receivers.sort_by_key(|receiver| Some(&receiver.id) != last_receiver);
        receivers
    }

    /// Handles a message about Share from a pill.
    pub fn handle_message(&mut self, pill: &str, message: FromPill, now: Instant) -> OutgoingMessages {
        match message {
            FromPill::Receivers { request, kind } => {
                vec![(pill.into(), ToPill::Receivers { request, receivers: self.receivers_for(pill, &kind) })]
            }
            FromPill::Send { request, to, parcel } => self.send_parcel(pill, request, &to, parcel, now),
            FromPill::Withdraw { to, id } => {
                // A pill can only withdraw things that it sent itself.
                if !is_sent_by(&id, pill) {
                    return Vec::new();
                }
                if let Some((owner, _)) = self.receivers.get(&to) {
                    return vec![(owner.clone(), ToPill::Withdraw { receiver: to, id })];
                }
                self.keep_withdrawal(pill, to, id);
                Vec::new()
            }
            FromPill::State { request, to, id } => {
                let unknown_state =
                    |pill: &str| (pill.to_owned(), ToPill::State { request, state: ParcelState::Unknown });
                let Some(owner) = self.receivers.get(&to).map(|(owner, _)| owner.clone()) else {
                    return vec![unknown_state(pill)];
                };
                let kind = PendingRequest::State { from: pill.into(), request };
                match self.add_waiting_request(pill, &owner, now + RECEIPT_TIME_LIMIT, kind) {
                    Some(request) => vec![(owner, ToPill::ParcelState { request, receiver: to, id })],
                    None => vec![unknown_state(pill)],
                }
            }
            FromPill::Ask { request, question, data } => {
                self.ask_question(pill, request, &question, &data, now)
            }
            FromPill::Receipt { request, info, reason: why } => {
                let request_kind = self.take_answered_request(pill, request, |kind| {
                    matches!(kind, PendingRequest::Parcel { .. })
                });
                request_kind
                    .map(|request_kind| self.handle_receipt(request_kind, info, why))
                    .unwrap_or_default()
            }
            FromPill::ParcelState { request, state } => {
                match self
                    .take_answered_request(pill, request, |kind| matches!(kind, PendingRequest::State { .. }))
                {
                    Some(PendingRequest::State { from, request }) => {
                        vec![(from, ToPill::State { request, state })]
                    }
                    _ => Vec::new(),
                }
            }
            FromPill::Answer { request, answer } => {
                match self.take_answered_request(pill, request, |kind| {
                    matches!(kind, PendingRequest::Question { .. })
                }) {
                    Some(PendingRequest::Question { question_number, receiver_id }) => {
                        self.handle_answer(question_number, Some((receiver_id, answer)), now)
                    }
                    _ => Vec::new(),
                }
            }
            _ => Vec::new(),
        }
    }

    /// Cleans up after a pill that has stopped or was restarted. The requests that it should have answered
    /// fail, and the requests that it made are dropped.
    pub fn remove_pill(&mut self, pill: &str, now: Instant) -> OutgoingMessages {
        self.receivers.retain(|_, (owner, _)| owner != pill);
        self.cached_answers.clear();
        self.waiting_requests.retain(
            |_, waiting| !matches!(&waiting.kind, PendingRequest::Parcel { from, .. } | PendingRequest::State { from, .. } if from == pill),
        );
        self.open_questions.retain(|_, question| question.from != pill);
        self.fail_requests(|waiting| waiting.receiver_pill == pill, "it stopped", now)
    }

    /// Lets the requests fail that have waited too long for an answer.
    pub fn expire_requests(&mut self, now: Instant) -> OutgoingMessages {
        self.fail_requests(|waiting| waiting.deadline <= now, "it didn't answer", now)
    }

    /// Returns when [`Self::expire_requests`] has to be called next, or None if nothing is waiting.
    pub fn next_deadline(&self) -> Option<Instant> {
        self.waiting_requests.values().map(|waiting| waiting.deadline).min()
    }

    fn fail_requests(
        &mut self,
        should_fail: impl Fn(&WaitingRequest) -> bool,
        reason: &str,
        now: Instant,
    ) -> OutgoingMessages {
        let failed_requests: Vec<_> = self
            .waiting_requests
            .iter()
            .filter(|(_, waiting)| should_fail(waiting))
            .map(|(number, _)| *number)
            .collect();
        let mut messages = Vec::new();
        for waiting in failed_requests
            .iter()
            .filter_map(|number| self.waiting_requests.remove(number))
            .collect::<Vec<_>>()
        {
            match waiting.kind {
                kind @ PendingRequest::Parcel { .. } => {
                    messages.extend(self.handle_receipt(kind, None, reason.into()))
                }
                PendingRequest::State { from, request } => {
                    messages.push((from, ToPill::State { request, state: ParcelState::Unknown }));
                }
                PendingRequest::Question { question_number, .. } => {
                    messages.extend(self.handle_answer(question_number, None, now))
                }
            }
        }
        messages
    }

    /// Remembers a request that needs an answer. Returns the number that the receiver is asked with, or None
    /// if the pill already has too many requests waiting.
    fn add_waiting_request(
        &mut self,
        sender: &str,
        receiver_pill: &str,
        deadline: Instant,
        kind: PendingRequest,
    ) -> Option<u64> {
        let sender_of = |waiting: &WaitingRequest| match &waiting.kind {
            PendingRequest::Parcel { from, .. } | PendingRequest::State { from, .. } => Some(from.clone()),
            PendingRequest::Question { question_number, .. } => {
                self.open_questions.get(question_number).map(|question| question.from.clone())
            }
        };
        if self
            .waiting_requests
            .values()
            .filter(|waiting| sender_of(waiting).as_deref() == Some(sender))
            .count()
            >= MAX_WAITING_REQUESTS
        {
            return None;
        }
        self.last_number += 1;
        self.waiting_requests
            .insert(self.last_number, WaitingRequest { receiver_pill: receiver_pill.into(), deadline, kind });
        Some(self.last_number)
    }

    /// Returns the request that an answer belongs to, and removes it. The answer only counts if it is of the
    /// right kind and comes from the pill that was asked.
    fn take_answered_request(
        &mut self,
        pill: &str,
        request: u64,
        is_right_kind: impl Fn(&PendingRequest) -> bool,
    ) -> Option<PendingRequest> {
        self.waiting_requests
            .get(&request)
            .filter(|waiting| waiting.receiver_pill == pill && is_right_kind(&waiting.kind))?;
        self.waiting_requests.remove(&request).map(|waiting| waiting.kind)
    }

    // ── parcels ──

    fn send_parcel(
        &mut self,
        sender: &str,
        request: u64,
        receiver_id: &str,
        parcel: Parcel,
        now: Instant,
    ) -> OutgoingMessages {
        let failure =
            |reason: &str| vec![(sender.to_owned(), ToPill::Sent { request, id: None, info: reason.into() })];
        let is_accepting = |(_, receiver): &&(String, Receiver)| receiver.types.contains(&parcel.kind);
        let Some((owner, _)) = self.enabled_receiver(receiver_id).filter(is_accepting).cloned() else {
            return failure("there's nobody who takes it");
        };
        self.last_number += 1;
        let id = match parcel.key.as_deref().filter(|key| !key.is_empty()) {
            Some(key) => format!("{sender}:{}", hash_key(key)),
            None => format!("{sender}:{}", self.new_id()),
        };
        let kind = parcel.kind.clone();
        let request_kind = PendingRequest::Parcel {
            from: sender.into(),
            request,
            id: id.clone(),
            to: receiver_id.into(),
            kind,
        };
        let Some(receiver_request) =
            self.add_waiting_request(sender, &owner, now + RECEIPT_TIME_LIMIT, request_kind)
        else {
            return failure("too much at once");
        };
        // The key may reveal what the thing is, so the receiver only gets the id that is made from it.
        let parcel = Parcel { key: None, ..parcel };
        vec![(
            owner,
            ToPill::Parcel {
                request: receiver_request,
                receiver: receiver_id.into(),
                id,
                from: sender.into(),
                parcel,
            },
        )]
    }

    fn handle_receipt(
        &mut self,
        request_kind: PendingRequest,
        info: Option<String>,
        reason: String,
    ) -> OutgoingMessages {
        let PendingRequest::Parcel { from, request, id, to, kind } = request_kind else { return Vec::new() };
        let message = match info {
            Some(info) => {
                if from != OUTSIDE_SENDER {
                    self.last_receivers.insert(format!("{from}|{kind}"), to);
                }
                ToPill::Sent { request, id: Some(id), info }
            }
            None => ToPill::Sent { request, id: None, info: reason },
        };
        vec![(from, message)]
    }

    /// Returns an id that is new each time, also after a restart.
    fn new_id(&self) -> String {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        format!("{}{}", base36(now.as_millis() as u64), base36(self.last_number))
    }

    /// Handles something from outside the bar, such as from a script or the phone. It is only shown and never
    /// acted on by itself. If exactly one receiver just shows such things, it goes there. Otherwise the user
    /// has to choose where it goes ([`Self::send_outside_parcel`]).
    pub fn handle_outside_parcel(&mut self, parcel: &Parcel, now: Instant) -> OutsideResult {
        let is_valid_part = |part: &str| {
            !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || "-.+_".contains(c))
        };
        let parts: Vec<_> = parcel.kind.split('/').collect();
        if parts.len() > 2 || !parts.iter().all(|part| is_valid_part(part)) {
            return OutsideResult::Refused("that isn't a type");
        }
        if parcel.data.is_empty()
            || parcel.data.len() > MAX_OUTSIDE_BYTES.0
            || parcel.label.len() > MAX_OUTSIDE_BYTES.1
        {
            return OutsideResult::Refused("nothing in it, or too much");
        }
        let receivers = self.receivers_for(OUTSIDE_SENDER, &parcel.kind);
        let mut showing_receivers = receivers.iter().filter(|receiver| receiver.shows);
        match (showing_receivers.next(), showing_receivers.next()) {
            (Some(receiver), None) => {
                OutsideResult::SendNow(self.send_outside_parcel(parcel.clone(), &receiver.id, now))
            }
            _ if receivers.is_empty() => OutsideResult::NoReceiver,
            _ => OutsideResult::Choose(receivers),
        }
    }

    /// Sends something from outside to the receiver that the user chose.
    pub fn send_outside_parcel(
        &mut self,
        parcel: Parcel,
        receiver_id: &str,
        now: Instant,
    ) -> OutgoingMessages {
        self.send_parcel(OUTSIDE_SENDER, 0, receiver_id, Parcel { key: None, ..parcel }, now)
    }

    // ── questions ──

    fn ask_question(
        &mut self,
        sender: &str,
        request: u64,
        question: &str,
        data: &Json,
        now: Instant,
    ) -> OutgoingMessages {
        let cache_key = format!("{sender}|{question}|{data}");
        self.cached_answers
            .retain(|cached| now.saturating_duration_since(cached.asked_at) < ANSWERS_CACHED_FOR);
        if let Some(cached) = self.cached_answers.iter().find(|cached| cached.cache_key == cache_key) {
            let answers = cached.answers.clone();
            return self.cached_answer_messages(sender, request, &answers);
        }
        let can_answer = |(owner, receiver): &&(String, Receiver)| {
            owner != sender
                && self.enabled_receivers.contains(&receiver.id)
                && receiver.questions.iter().any(|supported_question| supported_question == question)
        };
        let receivers: Vec<_> = self
            .receivers
            .values()
            .filter(can_answer)
            .map(|(owner, receiver)| (owner.clone(), receiver.id.clone()))
            .collect();
        self.last_number += 1;
        let question_number = self.last_number;
        let open_question = OpenQuestion {
            from: sender.into(),
            request,
            receivers_left: receivers.len(),
            cache_key,
            answers: Vec::new(),
            asked_at: now,
        };
        self.open_questions.insert(question_number, open_question);
        let mut messages = Vec::new();
        for (owner, receiver_id) in receivers {
            let kind = PendingRequest::Question { question_number, receiver_id: receiver_id.clone() };
            match self.add_waiting_request(sender, &owner, now + ANSWER_TIME_LIMIT, kind) {
                Some(receiver_request) => {
                    let (question, data) = (question.into(), data.clone());
                    messages.push((
                        owner,
                        ToPill::Question { request: receiver_request, receiver: receiver_id, question, data },
                    ));
                }
                None => messages.extend(self.handle_answer(question_number, None, now)),
            }
        }
        if self
            .open_questions
            .get(&question_number)
            .is_some_and(|open_question| open_question.receivers_left == 0)
        {
            self.open_questions.remove(&question_number);
            messages.push((sender.into(), last_empty_answer(request)));
        }
        messages
    }

    /// Handles an answer to a question, or None if one of those asked won't answer.
    fn handle_answer(
        &mut self,
        question_number: u64,
        answer: Option<(String, Json)>,
        now: Instant,
    ) -> OutgoingMessages {
        let Some(open_question) = self.open_questions.get_mut(&question_number) else { return Vec::new() };
        open_question.receivers_left = open_question.receivers_left.saturating_sub(1);
        let (from, request, is_last) =
            (open_question.from.clone(), open_question.request, open_question.receivers_left == 0);
        let given_answer = answer.filter(|(_, answer)| !answer.is_null());
        open_question.answers.extend(given_answer.clone());
        if is_last && let Some(finished_question) = self.open_questions.remove(&question_number) {
            // All answers are in. Their age is counted from when the question was asked.
            let asked_at = finished_question.asked_at.min(now);
            if !finished_question.answers.is_empty() {
                self.cached_answers.push(CachedAnswers {
                    cache_key: finished_question.cache_key,
                    asked_at,
                    answers: finished_question.answers,
                });
            }
        }
        match given_answer {
            Some((receiver_id, answer)) => {
                let receiver = self.receivers.get(&receiver_id).map(|(_, receiver)| receiver.clone());
                vec![(from, ToPill::Answer { request, by: receiver, answer, last: is_last })]
            }
            None if is_last => vec![(from, last_empty_answer(request))],
            None => Vec::new(),
        }
    }

    fn cached_answer_messages(
        &self,
        sender: &str,
        request: u64,
        answers: &[(String, Json)],
    ) -> OutgoingMessages {
        let count = answers.len();
        let answer_message = |(i, (receiver_id, answer)): (usize, &(String, Json))| {
            let receiver = self.receivers.get(receiver_id).map(|(_, receiver)| receiver.clone());
            (
                sender.to_owned(),
                ToPill::Answer { request, by: receiver, answer: answer.clone(), last: i + 1 == count },
            )
        };
        answers.iter().enumerate().map(answer_message).collect()
    }
}

fn last_empty_answer(request: u64) -> ToPill {
    ToPill::Answer { request, by: None, answer: Json::Null, last: true }
}

/// Returns about 64 bits made from a key, so that the key can't be read directly. This isn't strong enough to
/// protect a secret.
pub fn hash_key(key: &str) -> String {
    let (mut first_hash, mut second_hash) = (0x811c_9dc5_u32, 0x050c_5d1f_u32);
    for unit in key.encode_utf16().map(u32::from) {
        first_hash = (first_hash ^ unit).wrapping_mul(0x0100_0193);
        second_hash = (second_hash ^ unit).wrapping_mul(0x0100_0193);
        second_hash ^= second_hash >> 13;
    }
    base36(first_hash.into()) + &base36(second_hash.into())
}

fn base36(mut number: u64) -> String {
    let mut digits = Vec::new();
    loop {
        digits.push(char::from_digit((number % 36) as u32, 36).unwrap_or('0'));
        number /= 36;
        if number == 0 {
            return digits.iter().rev().collect();
        }
    }
}
