//! Where a bar's boxes go along it: from its start, in the middle, and to its end.

/// The lengths of the three rows' boxes; 0 for one that isn't shown, which takes no gap either.
#[derive(Debug, Clone, Copy, Default)]
pub struct Rows<'a> {
    pub start: &'a [i32],
    pub center: &'a [i32],
    pub end: &'a [i32],
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Room {
    /// The bar's length.
    pub length: i32,
    /// Kept free at its start and its end.
    pub before: i32,
    pub after: i32,
    pub gap: i32,
}

/// The box that's in the middle of the screen, and the point of it that is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Anchor {
    pub index: usize,
    pub middle: i32,
}

/// Where each box starts, row by row. The centre has its anchor in the middle of the bar (else its
/// middle box; with an even number, the gap between the two in the middle). Where the start or the end
/// reaches into it, all of it moves aside; with no room for that either, it's in the middle of what's left.
pub fn places(rows: Rows, room: Room, anchor: Option<Anchor>) -> [Vec<i32>; 3] {
    let Room { length, before, after, gap } = room;
    let start = chain(rows.start, before, gap);
    let end_length = span(rows.end, gap);
    let end = chain(rows.end, length - after - end_length, gap);

    let n = rows.center.len();
    let mut center = chain(rows.center, 0, gap);
    let anchor = anchor
        .filter(|a| a.index < n)
        .or_else(|| (n % 2 == 1).then(|| Anchor { index: n / 2, middle: rows.center[n / 2] / 2 }));
    let middle = match anchor {
        Some(a) => center[a.index] + a.middle,
        // (the gap before the second half)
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

/// A row's length, from its first box to the end of its last.
pub fn span(lengths: &[i32], gap: i32) -> i32 {
    let shown = lengths.iter().filter(|l| **l > 0);
    (shown.clone().sum::<i32>() + gap * (shown.count() as i32 - 1)).max(0)
}
