//! Share: how pills send things to each other and ask each other questions, without knowing about each other.
//! A pill that can receive something registers that. A pill that has something to send asks who can receive
//! it, and sends it there. The bar only passes messages on. It never reads what is sent, and it makes sure
//! that every request gets an answer.
//!
//! A receiver is off until the user turns it on in `"extras"` in config.json. While it is off, it is treated
//! as if it didn't exist.

use ostrobar_protocol::message::{FromPill, Parcel, ParcelState, Receiver, ToPill};
use serde_json::Value as Json;
use std::{
    collections::{BTreeMap, BTreeSet},
    time::{Duration, Instant},
};

/// How long a receiver may take to accept something, and to answer a question. A question gets more time
/// because the receiver may have to ask a service on the internet.
pub const TAKES: Duration = Duration::from_secs(10);
pub const ANSWERS: Duration = Duration::from_secs(30);
/// How long answers are kept for a pill that asks the same question again.
pub const KEPT: Duration = Duration::from_secs(15 * 60);
/// How many requests a pill may have waiting at once, and how many receivers it may have.
const AT_ONCE: usize = 64;
const RECEIVERS: usize = 32;
/// The most bytes that something from outside the bar may have in its data, and in its label.
const OUTSIDE: (usize, usize) = (65_536, 500);
/// The sender's name for things that come from outside the bar.
pub const NOBODY: &str = "outside";

/// Messages to send, each with the name of the pill that gets it.
pub type Out = Vec<(String, ToPill)>;

#[derive(Debug, Default)]
pub struct Broker {
    /// The receivers by id, such as "clock.alarm". Each has the name of its pill, and the receiver itself.
    receivers: BTreeMap<String, (String, Receiver)>,
    /// The ids of the receivers that the user has turned on.
    on: BTreeSet<String>,
    /// The receiver that each pill last sent each type to, by keys such as "calendar|text/calendar". That
    /// receiver is listed first the next time.
    pub last: BTreeMap<String, String>,
    waiting: BTreeMap<u64, Waiting>,
    asked: BTreeMap<u64, Asked>,
    kept: Vec<Kept>,
    next: u64,
}

/// A request that a receiver hasn't answered yet.
#[derive(Debug)]
struct Waiting {
    /// The pill that has to answer.
    on: String,
    until: Instant,
    what: What,
}

#[derive(Debug)]
enum What {
    Parcel { from: String, request: u64, id: String, to: String, kind: String },
    State { from: String, request: u64 },
    Question { asked: u64, by: String },
}

#[derive(Debug)]
struct Asked {
    from: String,
    request: u64,
    /// How many receivers haven't answered yet.
    left: usize,
    key: String,
    answers: Vec<(String, Json)>,
    at: Instant,
}

#[derive(Debug)]
struct Kept {
    key: String,
    at: Instant,
    answers: Vec<(String, Json)>,
}

/// What happens to something that comes from outside the bar.
#[derive(Debug, PartialEq)]
pub enum Outside {
    /// It was sent to the only receiver that just shows such things.
    Shown(Out),
    /// The user has to choose one of these receivers.
    Choose(Vec<Receiver>),
    Nobody,
    Refused(&'static str),
}

impl Broker {
    /// Updates which receivers the user has turned on.
    pub fn set_on(&mut self, extras: Option<&Json>) {
        let all = extras.and_then(Json::as_object).into_iter().flatten();
        self.on = all.filter(|(_, v)| **v == Json::Bool(true)).map(|(id, _)| id.clone()).collect();
        self.kept.clear();
    }

    /// Replaces the list of what a pill can receive and answer. Returns what is wrong in the new list.
    pub fn registered(&mut self, pill: &str, receivers: Vec<Receiver>) -> Vec<String> {
        self.receivers.retain(|_, (whose, _)| whose != pill);
        self.kept.clear();
        let mut wrong = Vec::new();
        for (i, receiver) in receivers.into_iter().enumerate() {
            let own = receiver.id.strip_prefix(pill).and_then(|rest| rest.strip_prefix('.'));
            if own.is_none_or(str::is_empty) {
                wrong.push(format!("the receiver \"{}\" has to be called \"{pill}.…\"", receiver.id));
            } else if i >= RECEIVERS {
                wrong.push(format!("more than {RECEIVERS} receivers"));
                break;
            } else {
                self.receivers.insert(receiver.id.clone(), (pill.into(), receiver));
            }
        }
        wrong
    }

    /// Returns every receiver, and whether it is on.
    pub fn receivers(&self) -> impl Iterator<Item = (&Receiver, bool)> {
        self.receivers.values().map(|(_, r)| (r, self.on.contains(&r.id)))
    }

    /// Returns a receiver and the name of its pill, if the receiver is on.
    fn open(&self, id: &str) -> Option<&(String, Receiver)> {
        self.receivers.get(id).filter(|_| self.on.contains(id))
    }

    /// Returns the receivers that accept a type from this pill. The pill's own receivers are never included.
    /// The receiver that the pill last sent that type to comes first.
    pub fn targets(&self, from: &str, kind: &str) -> Vec<Receiver> {
        let takes = |(whose, r): &&(String, Receiver)| {
            whose != from && self.on.contains(&r.id) && r.types.iter().any(|t| t == kind)
        };
        let mut all: Vec<_> = self.receivers.values().filter(takes).map(|(_, r)| r.clone()).collect();
        let last = self.last.get(&format!("{from}|{kind}"));
        all.sort_by_key(|r| Some(&r.id) != last);
        all
    }

    /// Handles a message about Share from a pill.
    pub fn heard(&mut self, pill: &str, message: FromPill, now: Instant) -> Out {
        match message {
            FromPill::Targets { request, kind } => {
                vec![(pill.into(), ToPill::Targets { request, targets: self.targets(pill, &kind) })]
            }
            FromPill::Send { request, to, parcel } => self.send(pill, request, &to, parcel, now),
            FromPill::Withdraw { to, id } => {
                // A pill can only withdraw things that it sent itself.
                let own = id.strip_prefix(pill).is_some_and(|rest| rest.starts_with(':'));
                match self.receivers.get(&to).filter(|_| own) {
                    Some((whose, _)) => vec![(whose.clone(), ToPill::Withdraw { receiver: to, id })],
                    None => Vec::new(),
                }
            }
            FromPill::State { request, to, id } => {
                let unknown =
                    |pill: &str| (pill.to_owned(), ToPill::State { request, state: ParcelState::Unknown });
                let Some(whose) = self.receivers.get(&to).map(|(whose, _)| whose.clone()) else {
                    return vec![unknown(pill)];
                };
                let what = What::State { from: pill.into(), request };
                match self.wait(pill, &whose, now + TAKES, what) {
                    Some(request) => vec![(whose, ToPill::ParcelState { request, receiver: to, id })],
                    None => vec![unknown(pill)],
                }
            }
            FromPill::Ask { request, question, data } => self.ask(pill, request, &question, &data, now),
            FromPill::Receipt { request, info, why } => {
                let what = self.answered(pill, request, |w| matches!(w, What::Parcel { .. }));
                what.map(|what| self.receipt(what, info, why)).unwrap_or_default()
            }
            FromPill::ParcelState { request, state } => {
                match self.answered(pill, request, |w| matches!(w, What::State { .. })) {
                    Some(What::State { from, request }) => vec![(from, ToPill::State { request, state })],
                    _ => Vec::new(),
                }
            }
            FromPill::Answer { request, answer } => {
                match self.answered(pill, request, |w| matches!(w, What::Question { .. })) {
                    Some(What::Question { asked, by }) => self.answer(asked, Some((by, answer)), now),
                    _ => Vec::new(),
                }
            }
            _ => Vec::new(),
        }
    }

    /// Cleans up after a pill that has stopped or was restarted. The requests that it should have answered
    /// fail, and the requests that it made are dropped.
    pub fn gone(&mut self, pill: &str, now: Instant) -> Out {
        self.receivers.retain(|_, (whose, _)| whose != pill);
        self.kept.clear();
        self.waiting.retain(
            |_, w| !matches!(&w.what, What::Parcel { from, .. } | What::State { from, .. } if from == pill),
        );
        self.asked.retain(|_, a| a.from != pill);
        self.fail(|w| w.on == pill, "it stopped", now)
    }

    /// Lets the requests fail that have waited too long for an answer.
    pub fn expire(&mut self, now: Instant) -> Out {
        self.fail(|w| w.until <= now, "it didn't answer", now)
    }

    /// Returns when [`Self::expire`] has to be called next, or None if nothing is waiting.
    pub fn next_deadline(&self) -> Option<Instant> {
        self.waiting.values().map(|w| w.until).min()
    }

    fn fail(&mut self, which: impl Fn(&Waiting) -> bool, why: &str, now: Instant) -> Out {
        let failed: Vec<_> = self.waiting.iter().filter(|(_, w)| which(w)).map(|(n, _)| *n).collect();
        let mut out = Vec::new();
        for waiting in failed.iter().filter_map(|n| self.waiting.remove(n)).collect::<Vec<_>>() {
            match waiting.what {
                what @ What::Parcel { .. } => out.extend(self.receipt(what, None, why.into())),
                What::State { from, request } => {
                    out.push((from, ToPill::State { request, state: ParcelState::Unknown }));
                }
                What::Question { asked, .. } => out.extend(self.answer(asked, None, now)),
            }
        }
        out
    }

    /// Remembers a request that needs an answer. Returns the number that the receiver is asked with, or None
    /// if the pill already has too many requests waiting.
    fn wait(&mut self, from: &str, on: &str, until: Instant, what: What) -> Option<u64> {
        let of = |w: &Waiting| match &w.what {
            What::Parcel { from, .. } | What::State { from, .. } => Some(from.clone()),
            What::Question { asked, .. } => self.asked.get(asked).map(|a| a.from.clone()),
        };
        if self.waiting.values().filter(|w| of(w).as_deref() == Some(from)).count() >= AT_ONCE {
            return None;
        }
        self.next += 1;
        self.waiting.insert(self.next, Waiting { on: on.into(), until, what });
        Some(self.next)
    }

    /// Returns the request that an answer belongs to, and removes it. The answer only counts if it is of the
    /// right kind and comes from the pill that was asked.
    fn answered(&mut self, pill: &str, request: u64, is: impl Fn(&What) -> bool) -> Option<What> {
        self.waiting.get(&request).filter(|w| w.on == pill && is(&w.what))?;
        self.waiting.remove(&request).map(|w| w.what)
    }

    // ── parcels ──

    fn send(&mut self, from: &str, request: u64, to: &str, parcel: Parcel, now: Instant) -> Out {
        let not = |why: &str| vec![(from.to_owned(), ToPill::Sent { request, id: None, info: why.into() })];
        let takes = |(_, r): &&(String, Receiver)| r.types.contains(&parcel.kind);
        let Some((whose, _)) = self.open(to).filter(takes).cloned() else {
            return not("there's nobody who takes it");
        };
        self.next += 1;
        let id = match parcel.key.as_deref().filter(|key| !key.is_empty()) {
            Some(key) => format!("{from}:{}", hash(key)),
            None => format!("{from}:{}", self.new_id()),
        };
        let kind = parcel.kind.clone();
        let what = What::Parcel { from: from.into(), request, id: id.clone(), to: to.into(), kind };
        let Some(request) = self.wait(from, &whose, now + TAKES, what) else {
            return not("too much at once");
        };
        // The key may reveal what the thing is, so the receiver only gets the id that is made from it.
        let parcel = Parcel { key: None, ..parcel };
        vec![(whose, ToPill::Parcel { request, receiver: to.into(), id, from: from.into(), parcel })]
    }

    fn receipt(&mut self, what: What, info: Option<String>, why: String) -> Out {
        let What::Parcel { from, request, id, to, kind } = what else { return Vec::new() };
        let sent = match info {
            Some(info) => {
                if from != NOBODY {
                    self.last.insert(format!("{from}|{kind}"), to);
                }
                ToPill::Sent { request, id: Some(id), info }
            }
            None => ToPill::Sent { request, id: None, info: why },
        };
        vec![(from, sent)]
    }

    /// Returns an id that is new each time, also after a restart.
    fn new_id(&self) -> String {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        format!("{}{}", base36(now.as_millis() as u64), base36(self.next))
    }

    /// Handles something from outside the bar, such as from a script or the phone. It is only shown and never
    /// acted on by itself. If exactly one receiver just shows such things, it goes there. Otherwise the user
    /// has to choose where it goes ([`Self::pass_on`]).
    pub fn outside(&mut self, parcel: &Parcel, now: Instant) -> Outside {
        let word =
            |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-.+_".contains(c));
        let parts: Vec<_> = parcel.kind.split('/').collect();
        if parts.len() > 2 || !parts.iter().all(|p| word(p)) {
            return Outside::Refused("that isn't a type");
        }
        if parcel.data.is_empty() || parcel.data.len() > OUTSIDE.0 || parcel.label.len() > OUTSIDE.1 {
            return Outside::Refused("nothing in it, or too much");
        }
        let takers = self.targets(NOBODY, &parcel.kind);
        let mut shows = takers.iter().filter(|r| r.shows);
        match (shows.next(), shows.next()) {
            (Some(one), None) => Outside::Shown(self.pass_on(parcel.clone(), &one.id, now)),
            _ if takers.is_empty() => Outside::Nobody,
            _ => Outside::Choose(takers),
        }
    }

    /// Sends something from outside to the receiver that the user chose.
    pub fn pass_on(&mut self, parcel: Parcel, to: &str, now: Instant) -> Out {
        self.send(NOBODY, 0, to, Parcel { key: None, ..parcel }, now)
    }

    // ── questions ──

    fn ask(&mut self, from: &str, request: u64, question: &str, data: &Json, now: Instant) -> Out {
        let key = format!("{from}|{question}|{data}");
        self.kept.retain(|k| now.saturating_duration_since(k.at) < KEPT);
        if let Some(kept) = self.kept.iter().find(|k| k.key == key) {
            let answers = kept.answers.clone();
            return self.all_at_once(from, request, &answers);
        }
        let answers = |(whose, r): &&(String, Receiver)| {
            whose != from && self.on.contains(&r.id) && r.questions.iter().any(|q| q == question)
        };
        let all: Vec<_> =
            self.receivers.values().filter(answers).map(|(p, r)| (p.clone(), r.id.clone())).collect();
        self.next += 1;
        let asked = self.next;
        let entry = Asked { from: from.into(), request, left: all.len(), key, answers: Vec::new(), at: now };
        self.asked.insert(asked, entry);
        let mut out = Vec::new();
        for (whose, by) in all {
            let what = What::Question { asked, by: by.clone() };
            match self.wait(from, &whose, now + ANSWERS, what) {
                Some(request) => {
                    let (question, data) = (question.into(), data.clone());
                    out.push((whose, ToPill::Question { request, receiver: by, question, data }));
                }
                None => out.extend(self.answer(asked, None, now)),
            }
        }
        if self.asked.get(&asked).is_some_and(|a| a.left == 0) {
            self.asked.remove(&asked);
            out.push((from.into(), nothing_more(request)));
        }
        out
    }

    /// Handles an answer to a question, or None if one of those asked won't answer.
    fn answer(&mut self, asked: u64, answer: Option<(String, Json)>, now: Instant) -> Out {
        let Some(entry) = self.asked.get_mut(&asked) else { return Vec::new() };
        entry.left = entry.left.saturating_sub(1);
        let (from, request, last) = (entry.from.clone(), entry.request, entry.left == 0);
        let given = answer.filter(|(_, a)| !a.is_null());
        entry.answers.extend(given.clone());
        if last && let Some(done) = self.asked.remove(&asked) {
            // All answers are in. Their age is counted from when the question was asked.
            let at = done.at.min(now);
            if !done.answers.is_empty() {
                self.kept.push(Kept { key: done.key, at, answers: done.answers });
            }
        }
        match given {
            Some((by, answer)) => {
                let by = self.receivers.get(&by).map(|(_, r)| r.clone());
                vec![(from, ToPill::Answer { request, by, answer, last })]
            }
            None if last => vec![(from, nothing_more(request))],
            None => Vec::new(),
        }
    }

    fn all_at_once(&self, from: &str, request: u64, answers: &[(String, Json)]) -> Out {
        let count = answers.len();
        let one = |(i, (by, answer)): (usize, &(String, Json))| {
            let by = self.receivers.get(by).map(|(_, r)| r.clone());
            (from.to_owned(), ToPill::Answer { request, by, answer: answer.clone(), last: i + 1 == count })
        };
        answers.iter().enumerate().map(one).collect()
    }
}

fn nothing_more(request: u64) -> ToPill {
    ToPill::Answer { request, by: None, answer: Json::Null, last: true }
}

/// Returns about 64 bits made from a key, so that the key can't be read directly. This isn't strong enough to
/// protect a secret.
pub fn hash(key: &str) -> String {
    let (mut a, mut b) = (0x811c_9dc5_u32, 0x050c_5d1f_u32);
    for unit in key.encode_utf16().map(u32::from) {
        a = (a ^ unit).wrapping_mul(0x0100_0193);
        b = (b ^ unit).wrapping_mul(0x0100_0193);
        b ^= b >> 13;
    }
    base36(a.into()) + &base36(b.into())
}

fn base36(mut n: u64) -> String {
    let mut out = Vec::new();
    loop {
        out.push(char::from_digit((n % 36) as u32, 36).unwrap_or('0'));
        n /= 36;
        if n == 0 {
            return out.iter().rev().collect();
        }
    }
}
