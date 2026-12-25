//! Decides what gives way when the rows need more room than the bar has. The optional pills go first, then
//! the steps in the user's `"giveWay"` in config.json are taken, and then more boxes are moved. What is moved
//! goes to a second row, which ⋯ opens. Everything is calculated from the lengths, so the result is ready at
//! once.

use crate::box_positions::{BarSpace, row_length};

#[derive(Debug, Clone, Default)]
pub struct PillLengths {
    pub name: String,
    /// The length of the pill's tab, in pixels. It is 0 if the pill shows nothing now.
    pub full_length: i32,
    /// The length of the tab in its short form.
    pub short_length: i32,
    /// Whether the pill goes away before anything else does.
    pub hides_first: bool,
}

#[derive(Debug, Clone, Default)]
pub struct BoxLengths {
    pub name: String,
    /// 0 is the start, 1 is the centre and 2 is the end.
    pub row: usize,
    /// Whether the box always stays on the bar, as the ⚠ box does.
    pub stays_on_bar: bool,
    pub pills: Vec<PillLengths>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GiveWayStep {
    /// Hides an optional pill. The numbers are the index of the box, and of the pill in that box.
    HidePill(usize, usize),
    ShortenPills(Vec<(usize, usize)>),
    MoveBoxes(Vec<usize>),
    /// Moves a box as a last resort. This step isn't one of the user's.
    MoveBoxLast(usize),
}

/// How a pill is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PillForm {
    #[default]
    Full,
    Short,
    Hidden,
}

/// How everything fits on the bar.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fit {
    /// How many of the steps are taken.
    pub steps_taken: usize,
    pub forms: Vec<Vec<PillForm>>,
    /// Whether each box is in the second row.
    pub is_moved: Vec<bool>,
    /// The row that has ⋯, if something is moved. It is 0 or 2.
    pub more_row: Option<usize>,
    /// The length of the rows, if they are still too long after every step. The bar then scrolls.
    pub scroll_length: Option<i32>,
}

/// How many pixels must be left over before a step is taken back. Without this, a text that changes length
/// would make things come and go.
const SPARE_PIXELS: i32 = 24;

/// Returns the steps in the order they are taken, and those of the user's steps that can't be read. If
/// `has_second_row` is false, as with `"overflow": "scroll"`, nothing is moved.
pub fn read_steps(
    boxes: &[BoxLengths],
    user_steps: &[String],
    has_second_row: bool,
) -> (Vec<GiveWayStep>, Vec<String>) {
    let all_pills = || {
        boxes
            .iter()
            .enumerate()
            .flat_map(|(b, bar_box)| bar_box.pills.iter().enumerate().map(move |(p, pill)| (b, p, pill)))
    };
    let mut steps: Vec<_> = all_pills()
        .filter(|(.., pill)| pill.hides_first)
        .map(|(b, p, _)| GiveWayStep::HidePill(b, p))
        .collect();
    let mut unreadable = Vec::new();
    for step in user_steps {
        let words: Vec<_> = step.split_whitespace().collect();
        match words[..] {
            ["shrink", name] => {
                let is_named =
                    |(b, _, pill): &(usize, usize, &PillLengths)| boxes[*b].name == name || pill.name == name;
                let pills: Vec<_> = all_pills().filter(is_named).map(|(b, p, _)| (b, p)).collect();
                steps.extend((!pills.is_empty()).then_some(GiveWayStep::ShortenPills(pills)));
            }
            ["move", name] => {
                let is_named = |bar_box: &BoxLengths| {
                    !bar_box.stays_on_bar
                        && (bar_box.name == name || bar_box.pills.iter().any(|p| p.name == name))
                };
                let box_indexes: Vec<_> = boxes
                    .iter()
                    .enumerate()
                    .filter(|(_, bar_box)| is_named(bar_box))
                    .map(|(b, _)| b)
                    .collect();
                steps.extend(
                    (has_second_row && !box_indexes.is_empty())
                        .then_some(GiveWayStep::MoveBoxes(box_indexes)),
                );
            }
            _ => unreadable.push(step.clone()),
        }
    }
    if has_second_row {
        // The remaining boxes are moved one at a time. The end and the start take turns, each from the box
        // closest to the centre and outwards. The centre comes after them, from its ends and inwards. The
        // outermost box at the start and at the end always stays, so that the bar keeps something familiar.
        let boxes_in_row = |row: usize| {
            boxes.iter().enumerate().filter(move |(_, bar_box)| bar_box.row == row).map(|(b, _)| b)
        };
        let start_boxes: Vec<_> = boxes_in_row(0).skip(1).collect();
        let end_boxes: Vec<_> = boxes_in_row(2).collect();
        let end_boxes = &end_boxes[..end_boxes.len().saturating_sub(1)];
        let mut more_boxes = Vec::new();
        for i in 0..start_boxes.len().max(end_boxes.len()) {
            more_boxes.extend(end_boxes.get(i));
            more_boxes.extend(start_boxes.iter().rev().nth(i));
        }
        let mut center_boxes: std::collections::VecDeque<_> = boxes_in_row(1).collect();
        while let Some(first) = center_boxes.pop_front() {
            more_boxes.push(first);
            more_boxes.extend(center_boxes.pop_back());
        }
        let user_boxes: Vec<_> = steps
            .iter()
            .flat_map(|s| if let GiveWayStep::MoveBoxes(m) = s { m.clone() } else { vec![] })
            .collect();
        more_boxes.retain(|b| !user_boxes.contains(b) && !boxes[*b].stays_on_bar);
        steps.extend(more_boxes.into_iter().map(GiveWayStep::MoveBoxLast));
    }
    (steps, unreadable)
}

/// Takes as few steps as possible to make room. `tab_gap` is the space between the tabs in a box, `more_length` is the
/// length of ⋯, and `steps_before` is how many steps were taken until now.
pub fn fit_boxes(
    boxes: &[BoxLengths],
    steps: &[GiveWayStep],
    room: BarSpace,
    tab_gap: i32,
    more_length: i32,
    steps_before: usize,
) -> Fit {
    let length_after = |step_count: usize| {
        let fit = fit_after(boxes, steps, step_count);
        (bar_length(boxes, &fit, room, tab_gap, more_length), fit)
    };
    let fewest_steps = |spare_pixels: i32| {
        (0..steps.len()).find(|n| length_after(*n).0 + spare_pixels <= room.length).unwrap_or(steps.len())
    };
    let mut step_count = fewest_steps(0);
    if step_count < steps_before {
        step_count = fewest_steps(SPARE_PIXELS).min(steps_before.min(steps.len()));
    }
    let (length, mut fit) = length_after(step_count);
    fit.scroll_length = (length > room.length).then_some(length);
    fit
}

/// Returns how the pills and boxes are shown after the first `step_count` steps.
fn fit_after(boxes: &[BoxLengths], steps: &[GiveWayStep], step_count: usize) -> Fit {
    let mut fit = Fit {
        steps_taken: step_count,
        forms: boxes.iter().map(|b| vec![PillForm::Full; b.pills.len()]).collect(),
        is_moved: vec![false; boxes.len()],
        ..Fit::default()
    };
    for step in &steps[..step_count] {
        match step {
            GiveWayStep::HidePill(..) => {}
            GiveWayStep::ShortenPills(pills) => {
                pills.iter().for_each(|(b, p)| fit.forms[*b][*p] = PillForm::Short)
            }
            GiveWayStep::MoveBoxes(box_indexes) => box_indexes.iter().for_each(|b| fit.is_moved[*b] = true),
            GiveWayStep::MoveBoxLast(b) => fit.is_moved[*b] = true,
        }
        // ⋯ is placed in the row that the first visible box was moved from. For a box from the centre, that
        // is the end.
        let is_visible_in_second_row =
            |b: &usize| fit.is_moved[*b] && boxes[*b].pills.iter().any(|p| p.full_length > 0);
        let first_moved = (0..boxes.len()).find(is_visible_in_second_row);
        fit.more_row = fit.more_row.or(first_moved.map(|b| if boxes[b].row == 0 { 0 } else { 2 }));
    }
    for step in &steps[..step_count] {
        // An optional pill stays visible if its box is moved, because there is room for it in the second row.
        if let GiveWayStep::HidePill(b, p) = step
            && !fit.is_moved[*b]
        {
            fit.forms[*b][*p] = PillForm::Hidden;
        }
    }
    fit
}

/// Returns the length of a pill in a certain form.
pub fn pill_length(pill: &PillLengths, form: PillForm) -> i32 {
    match form {
        PillForm::Full => pill.full_length,
        PillForm::Short => pill.short_length.min(pill.full_length),
        PillForm::Hidden => 0,
    }
}

/// Returns the length of the bar's own rows, including the space around them.
fn bar_length(boxes: &[BoxLengths], fit: &Fit, room: BarSpace, tab_gap: i32, more_length: i32) -> i32 {
    let mut lengths: Vec<i32> = boxes
        .iter()
        .enumerate()
        .filter(|(b, _)| !fit.is_moved[*b])
        .map(|(b, bar_box)| {
            let pill_lengths: Vec<_> =
                bar_box.pills.iter().zip(&fit.forms[b]).map(|(p, f)| pill_length(p, *f)).collect();
            row_length(&pill_lengths, tab_gap)
        })
        .collect();
    lengths.extend(fit.more_row.map(|_| more_length));
    room.space_before + row_length(&lengths, room.gap) + room.space_after
}

/// Places the boxes in the second row, which gets several lines if they don't fit in one. Returns the line of
/// each box, and where in the line it starts.
pub fn second_row_places(lengths: &[i32], room: BarSpace) -> Vec<(i32, i32)> {
    let (mut line, mut position) = (0, room.space_before);
    let mut places = Vec::new();
    for length in lengths {
        if position > room.space_before && position + length > room.length - room.space_after {
            (line, position) = (line + 1, room.space_before);
        }
        places.push((line, position));
        position += if *length > 0 { length + room.gap } else { 0 };
    }
    places
}
