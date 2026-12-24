//! Where the boxes go along a bar: from its start, in its middle and at its end.

/// The lengths of the boxes in the three rows. A box with length 0 isn't shown, and gets no gap either.
#[derive(Debug, Clone, Copy, Default)]
pub struct Rows<'a> {
    pub start: &'a [i32],
    pub center: &'a [i32],
    pub end: &'a [i32],
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Room {
    /// The length of the bar.
    pub length: i32,
    /// The space to keep free at the start and at the end of the bar.
    pub before: i32,
    pub after: i32,
    pub gap: i32,
}

/// The box in the centre row that is kept in the middle of the screen, and the point in it, counted from its
/// start, that is exactly in the middle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Anchor {
    pub index: usize,
    pub middle: i32,
}

/// Returns where each box starts, for each row. The centre row is placed so that its anchor is in the middle
/// of the bar. Without an anchor, the row's middle box is there, or the gap between the two middle boxes if
/// their number is even. If the start or end row reaches into the centre row, the whole centre row moves
/// aside. If it doesn't fit then either, it is centred in the space that is left.
pub fn places(rows: Rows, room: Room, anchor: Option<Anchor>) -> [Vec<i32>; 3] {
    let Room { length, before, after, gap } = room;
    let start = chain(rows.start, before, gap);
    let end_length = span(rows.end, gap);
    let end = chain(rows.end, length - after - end_length, gap);

    let n = rows.center.len();
    let mut center = chain(rows.center, 0, gap);
    let middle_box = || {
        let length = rows.center.get(n / 2)?;
        (n % 2 == 1).then_some(Anchor { index: n / 2, middle: length / 2 })
    };
    let anchor = anchor.filter(|a| a.index < n).or_else(middle_box);
    let middle = match anchor {
        Some(a) => center[a.index] + a.middle,
        // The middle of the gap before the second half of the boxes.
        None if n > 0 => {
            center[n / 2] - if rows.center[..n / 2].iter().any(|l| *l > 0) { gap / 2 } else { 0 }
        }
        None => 0,
    };
    let mut from = length / 2 - middle;
    let center_length = span(rows.center, gap);
    if center_length > 0 {
        let room_after = |length: i32| if length > 0 { length + gap } else { 0 };
        let low = before + room_after(span(rows.start, gap));
        let high = length - after - room_after(end_length);
        from = if center_length > high - low {
            (low + high - center_length) / 2
        } else {
            from.clamp(low, high - center_length)
        };
    }
    center.iter_mut().for_each(|x| *x += from);
    [start, center, end]
}

fn chain(lengths: &[i32], from: i32, gap: i32) -> Vec<i32> {
    let mut at = from;
    lengths
        .iter()
        .map(|length| {
            let here = at;
            at += if *length > 0 { length + gap } else { 0 };
            here
        })
        .collect()
}

/// Returns the length of a row, from the start of its first box to the end of its last.
pub fn span(lengths: &[i32], gap: i32) -> i32 {
    let shown = lengths.iter().filter(|l| **l > 0);
    (shown.clone().sum::<i32>() + gap * (shown.count() as i32 - 1)).max(0)
}
