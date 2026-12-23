//! Decides what gives way when the rows need more room than the bar has. The optional pills go first, then
//! the steps in the user's `"giveWay"` in config.json are taken, and then more boxes are moved. What is moved
//! goes to a second row, which ⋯ opens. Everything is calculated from the lengths, so the result is ready at
//! once.

use crate::place::{Room, span};

#[derive(Debug, Clone, Default)]
pub struct Pill {
    pub name: String,
    /// The length of the pill's tab, in pixels. It is 0 if the pill shows nothing now.
    pub full: i32,
    /// The length of the tab in its short form.
    pub short: i32,
    /// Whether the pill goes away before anything else does.
    pub optional: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Boxed {
    pub name: String,
    /// 0 is the start, 1 is the centre and 2 is the end.
    pub row: usize,
    /// Whether the box always stays on the bar, as the ⚠ box does.
    pub stays: bool,
    pub pills: Vec<Pill>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Hides an optional pill. The numbers are the index of the box, and of the pill in that box.
    Yield(usize, usize),
    Shrink(Vec<(usize, usize)>),
    Move(Vec<usize>),
    /// Moves a box as a last resort. This step isn't one of the user's.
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

/// How everything fits on the bar.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fit {
    /// How many of the steps are taken.
    pub taken: usize,
    pub forms: Vec<Vec<Form>>,
    /// Whether each box is in the second row.
    pub moved: Vec<bool>,
    /// The row that has ⋯, if something is moved. It is 0 or 2.
    pub more: Option<usize>,
    /// The length of the rows, if they are still too long after every step. The bar then scrolls.
    pub scrolls: Option<i32>,
}

/// How many pixels must be left over before a step is taken back. Without this, a text that changes length
/// would make things come and go.
const SPARE: i32 = 24;

/// Returns the steps in the order they are taken, and those of the user's steps that can't be read. If
/// `second_row` is false, as with `"overflow": "scroll"`, nothing is moved.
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
        // The remaining boxes are moved one at a time. The end and the start take turns, each from the box
        // closest to the centre and outwards. The centre comes after them, from its ends and inwards. The
        // outermost box at the start and at the end always stays, so that the bar keeps something familiar.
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

/// Takes as few steps as possible to make room. `gap` is the space between the tabs in a box, `more` is the
/// length of ⋯, and `before` is how many steps were taken until now.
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

/// Returns how the pills and boxes are shown after the first `n` steps.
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
        // ⋯ is placed in the row that the first visible box was moved from. For a box from the centre, that
        // is the end.
        let shows = |b: &usize| fit.moved[*b] && boxes[*b].pills.iter().any(|p| p.full > 0);
        let first = (0..boxes.len()).find(shows);
        fit.more = fit.more.or(first.map(|b| if boxes[b].row == 0 { 0 } else { 2 }));
    }
    for step in &steps[..n] {
        // An optional pill stays visible if its box is moved, because there is room for it in the second row.
        if let Step::Yield(b, p) = step
            && !fit.moved[*b]
        {
            fit.forms[*b][*p] = Form::Away;
        }
    }
    fit
}

/// Returns the length of a pill in a certain form.
pub fn pill_length(pill: &Pill, form: Form) -> i32 {
    match form {
        Form::Full => pill.full,
        Form::Short => pill.short.min(pill.full),
        Form::Away => 0,
    }
}

/// Returns the length of the bar's own rows, including the space around them.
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

/// Places the boxes in the second row, which gets several lines if they don't fit in one. Returns the line of
/// each box, and where in the line it starts.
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
