//! How pills hand things to each other, and ask each other, without knowing each other. One that can take
//! something says so; one that has something asks who takes it, and sends it there. The bar only
//! routes: it never reads what's sent, and it never leaves anyone waiting.
//!
//! A receiver is off until the user turns it on (config.json's `"extras"`): off, it's as if it weren't there.

use ostrobar_protocol::message::{FromPill, Parcel, ParcelState, Receiver, ToPill};
use serde_json::Value as Json;
use std::{
    collections::{BTreeMap, BTreeSet},
    time::{Duration, Instant},
};

/// How long a receiver has to take something, and to answer a question (it may have to ask a service).
pub const TAKES: Duration = Duration::from_secs(10);
pub const ANSWERS: Duration = Duration::from_secs(30);
/// How long answers are kept, for who asks the same.
pub const KEPT: Duration = Duration::from_secs(15 * 60);
/// What a pill may have going at once, and how many receivers it may be.
const AT_ONCE: usize = 64;
const RECEIVERS: usize = 32;
/// The most that comes from outside, and its label.
const OUTSIDE: (usize, usize) = (65_536, 500);
/// Who's said to have sent what comes from outside.
pub const NOBODY: &str = "outside";

/// Messages to pills, by name.
pub type Out = Vec<(String, ToPill)>;

#[derive(Debug, Default)]
pub struct Broker {
    /// By id, "clock.alarm": whose it is, and itself.
    receivers: BTreeMap<String, (String, Receiver)>,
    on: BTreeSet<String>,
    /// Where each pill sent each type last ("calendar|text/calendar"): that comes first the next time.
    pub last: BTreeMap<String, String>,
    waiting: BTreeMap<u64, Waiting>,
    asked: BTreeMap<u64, Asked>,
    kept: Vec<Kept>,
    next: u64,
}

/// Something a receiver hasn't answered yet.
#[derive(Debug)]
struct Waiting {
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

/// What becomes of something from outside.
#[derive(Debug, PartialEq)]
pub enum Outside {
    /// The one that only shows such a thing has it.
    Shown(Out),
    /// It's for the user to say which.
    Choose(Vec<Receiver>),
    Nobody,
    Refused(&'static str),
}

impl Broker {
    /// The receivers the user has on.
    pub fn set_on(&mut self, extras: Option<&Json>) {
        let all = extras.and_then(Json::as_object).into_iter().flatten();
        self.on = all.filter(|(_, v)| **v == Json::Bool(true)).map(|(id, _)| id.clone()).collect();
        self.kept.clear();
    }

    /// What a pill takes and answers, from now on. What's wrong in it comes back.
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

    /// Every receiver, and whether it's on.
    pub fn receivers(&self) -> impl Iterator<Item = (&Receiver, bool)> {
        self.receivers.values().map(|(_, r)| (r, self.on.contains(&r.id)))
    }

    /// One that's on, and whose it is.
    fn open(&self, id: &str) -> Option<&(String, Receiver)> {
        self.receivers.get(id).filter(|_| self.on.contains(id))
    }

    /// Who takes a type from a pill (never itself): the one it sent that to last comes first.
    pub fn targets(&self, from: &str, kind: &str) -> Vec<Receiver> {
        let takes = |(whose, r): &&(String, Receiver)| {
            whose != from && self.on.contains(&r.id) && r.types.iter().any(|t| t == kind)
        };
        let mut all: Vec<_> = self.receivers.values().filter(takes).map(|(_, r)| r.clone()).collect();
        let last = self.last.get(&format!("{from}|{kind}"));
        all.sort_by_key(|r| Some(&r.id) != last);
        all
    }

    /// A message of these from a pill.
    pub fn heard(&mut self, pill: &str, message: FromPill, now: Instant) -> Out {
        match message {
            FromPill::Targets { request, kind } => {
                vec![(pill.into(), ToPill::Targets { request, targets: self.targets(pill, &kind) })]
            }
            FromPill::Send { request, to, parcel } => self.send(pill, request, &to, parcel, now),
            FromPill::Withdraw { to, id } => {
                // (only what it sent itself)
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

    /// A pill is gone, or started again: what it was to answer fails, and what it asked is nobody's.
    pub fn gone(&mut self, pill: &str, now: Instant) -> Out {
        self.receivers.retain(|_, (whose, _)| whose != pill);
        self.kept.clear();
        self.waiting.retain(
            |_, w| !matches!(&w.what, What::Parcel { from, .. } | What::State { from, .. } if from == pill),
        );
        self.asked.retain(|_, a| a.from != pill);
        self.fail(|w| w.on == pill, "it stopped", now)
    }

    /// Those that took too long.
    pub fn expire(&mut self, now: Instant) -> Out {
        self.fail(|w| w.until <= now, "it didn't answer", now)
    }

    /// When to look for such.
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

    /// Remembers that something's to be answered, by the number it's asked with.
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

    /// What an answer is to: only from the one that was asked, and of that kind.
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
        // (the key may say what the thing is: the receiver gets only the id made of it)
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

    /// Another each time, and after a restart too.
    fn new_id(&self) -> String {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        format!("{}{}", base36(now.as_millis() as u64), base36(self.next))
    }

    /// Something from outside (a script, the phone): shown, never acted on by itself. The only one that just
    /// shows such a thing gets it; else it's for the user to say where it goes ([`Self::pass_on`]).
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

    /// To the one the user chose.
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

    /// One has answered, or won't.
    fn answer(&mut self, asked: u64, answer: Option<(String, Json)>, now: Instant) -> Out {
        let Some(entry) = self.asked.get_mut(&asked) else { return Vec::new() };
        entry.left = entry.left.saturating_sub(1);
        let (from, request, last) = (entry.from.clone(), entry.request, entry.left == 0);
        let given = answer.filter(|(_, a)| !a.is_null());
        entry.answers.extend(given.clone());
        if last && let Some(done) = self.asked.remove(&asked) {
            // (all that came: from when it was asked)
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

/// About 64 bits of a key, the same as the QML bar makes: so the key can't be read back, not a secret.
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
