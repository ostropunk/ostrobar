//! What gives way when the rows want more room than the bar has: first the pills that are optional, then the
//! user's steps (config.json's `"giveWay"`), then more boxes by themselves. What moves goes to a second row,
//! behind ⋯. It's all reckoned from how long each thing is, so it's settled at once.

use crate::place::{Room, span};

#[derive(Debug, Clone, Default)]
pub struct Pill {
    pub name: String,
    /// How long its tab is, and in its short form; 0: it shows nothing now.
    pub full: i32,
    pub short: i32,
    /// It gives way first.
    pub optional: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Boxed {
    pub name: String,
    /// 0 the start, 1 the centre, 2 the end.
    pub row: usize,
    /// It never moves (the ⚠ box).
    pub stays: bool,
    pub pills: Vec<Pill>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// An optional pill goes away: its box, and its place in that.
    Yield(usize, usize),
    Shrink(Vec<(usize, usize)>),
    Move(Vec<usize>),
    /// As the last resort, not one of the user's.
    MoveToo(usize),
}

/// How a pill is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Form {
    #[default]
    Full,
    Short,
    Away,
}

/// How it all fits.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fit {
    /// How many steps are taken.
    pub taken: usize,
    pub forms: Vec<Vec<Form>>,
    /// The boxes in the second row.
    pub moved: Vec<bool>,
    /// The row that has ⋯, when something's moved: 0 or 2.
    pub more: Option<usize>,
    /// All is done, and it's still too long: how long.
    pub scrolls: Option<i32>,
}

/// A step is taken back only with this much to spare: else a text that changes would have it come and go.
const SPARE: i32 = 24;

/// The steps there are, in order, and those of the user's that can't be read. `second_row`: false, and
/// nothing moves (`"overflow": "scroll"`).
pub fn steps(boxes: &[Boxed], give: &[String], second_row: bool) -> (Vec<Step>, Vec<String>) {
    let all = || {
        boxes
            .iter()
            .enumerate()
            .flat_map(|(b, one)| one.pills.iter().enumerate().map(move |(p, pill)| (b, p, pill)))
    };
    let mut out: Vec<_> =
        all().filter(|(.., pill)| pill.optional).map(|(b, p, _)| Step::Yield(b, p)).collect();
    let mut wrong = Vec::new();
    for step in give {
        let words: Vec<_> = step.split_whitespace().collect();
        match words[..] {
            ["shrink", name] => {
                let its = |(b, _, pill): &(usize, usize, &Pill)| boxes[*b].name == name || pill.name == name;
                let pills: Vec<_> = all().filter(its).map(|(b, p, _)| (b, p)).collect();
                out.extend((!pills.is_empty()).then_some(Step::Shrink(pills)));
            }
            ["hide", name] => {
                let its = |one: &Boxed| {
                    !one.stays && (one.name == name || one.pills.iter().any(|p| p.name == name))
                };
                let moved: Vec<_> =
                    boxes.iter().enumerate().filter(|(_, one)| its(one)).map(|(b, _)| b).collect();
                out.extend((second_row && !moved.is_empty()).then_some(Step::Move(moved)));
            }
            _ => wrong.push(step.clone()),
        }
    }
    if second_row {
        // The rest, one at a time: from the outer rows' inner ends outwards, in turn, then the centre's from its ends
        // in. A row's outermost box stays: something to hold on to.
        let row = |r: usize| boxes.iter().enumerate().filter(move |(_, one)| one.row == r).map(|(b, _)| b);
        let start: Vec<_> = row(0).skip(1).collect();
        let end: Vec<_> = row(2).collect();
        let end = &end[..end.len().saturating_sub(1)];
        let mut more = Vec::new();
        for i in 0..start.len().max(end.len()) {
            more.extend(end.get(i));
            more.extend(start.iter().rev().nth(i));
        }
        let mut center: std::collections::VecDeque<_> = row(1).collect();
        while let Some(first) = center.pop_front() {
            more.push(first);
            more.extend(center.pop_back());
        }
        let named: Vec<_> =
            out.iter().flat_map(|s| if let Step::Move(m) = s { m.clone() } else { vec![] }).collect();
        more.retain(|b| !named.contains(b) && !boxes[*b].stays);
        out.extend(more.into_iter().map(Step::MoveToo));
    }
    (out, wrong)
}

/// The fewest steps that make room. `gap`: between a box's tabs; `more`: how long ⋯ is; `before`: how many were
/// taken until now.
pub fn fit(boxes: &[Boxed], steps: &[Step], room: Room, gap: i32, more: i32, before: usize) -> Fit {
    let need = |n: usize| {
        let fit = taken(boxes, steps, n);
        (length(boxes, &fit, room, gap, more), fit)
    };
    let fewest =
        |spare: i32| (0..steps.len()).find(|n| need(*n).0 + spare <= room.length).unwrap_or(steps.len());
    let mut n = fewest(0);
    if n < before {
        n = fewest(SPARE).min(before.min(steps.len()));
    }
    let (length, mut fit) = need(n);
    fit.scrolls = (length > room.length).then_some(length);
    fit
}

/// After so many steps.
fn taken(boxes: &[Boxed], steps: &[Step], n: usize) -> Fit {
    let mut fit = Fit {
        taken: n,
        forms: boxes.iter().map(|b| vec![Form::Full; b.pills.len()]).collect(),
        moved: vec![false; boxes.len()],
        ..Fit::default()
    };
    for step in &steps[..n] {
        match step {
            Step::Yield(..) => {}
            Step::Shrink(pills) => pills.iter().for_each(|(b, p)| fit.forms[*b][*p] = Form::Short),
            Step::Move(all) => all.iter().for_each(|b| fit.moved[*b] = true),
            Step::MoveToo(b) => fit.moved[*b] = true,
        }
        // (⋯ is where the first that shows anything went from)
        let shows = |b: &usize| fit.moved[*b] && boxes[*b].pills.iter().any(|p| p.full > 0);
        let first = (0..boxes.len()).find(shows);
        fit.more = fit.more.or(first.map(|b| if boxes[b].row == 0 { 0 } else { 2 }));
    }
    for step in &steps[..n] {
        // (one in a moved box isn't held back: there's room there)
        if let Step::Yield(b, p) = step
            && !fit.moved[*b]
        {
            fit.forms[*b][*p] = Form::Away;
        }
    }
    fit
}

/// How long a pill is in a form.
pub fn pill_length(pill: &Pill, form: Form) -> i32 {
    match form {
        Form::Full => pill.full,
        Form::Short => pill.short.min(pill.full),
        Form::Away => 0,
    }
}

/// How long the bar's own rows are then, with the room round them.
fn length(boxes: &[Boxed], fit: &Fit, room: Room, gap: i32, more: i32) -> i32 {
    let mut all: Vec<i32> = boxes
        .iter()
        .enumerate()
        .filter(|(b, _)| !fit.moved[*b])
        .map(|(b, one)| {
            let each: Vec<_> = one.pills.iter().zip(&fit.forms[b]).map(|(p, f)| pill_length(p, *f)).collect();
            span(&each, gap)
        })
        .collect();
    all.extend(fit.more.map(|_| more));
    room.before + span(&all, room.gap) + room.after
}

/// The second row's boxes, when they don't fit in one line: each one's line, and where it starts in it.
pub fn lines(lengths: &[i32], room: Room) -> Vec<(i32, i32)> {
    let (mut line, mut along) = (0, room.before);
    let mut out = Vec::new();
    for length in lengths {
        if along > room.before && along + length > room.length - room.after {
            (line, along) = (line + 1, room.before);
        }
        out.push((line, along));
        along += if *length > 0 { length + room.gap } else { 0 };
    }
    out
}
