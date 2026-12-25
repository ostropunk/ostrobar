//! Where the boxes go along a bar: from its start, in its middle and at its end.

/// The lengths of the boxes in the three rows. A box with length 0 isn't shown, and gets no gap either.
#[derive(Debug, Clone, Copy, Default)]
pub struct RowBoxLengths<'a> {
    pub start: &'a [i32],
    pub center: &'a [i32],
    pub end: &'a [i32],
}

#[derive(Debug, Clone, Copy, Default)]
pub struct BarSpace {
    /// The length of the bar.
    pub length: i32,
    /// The space to keep free at the start and at the end of the bar.
    pub space_before: i32,
    pub space_after: i32,
    pub gap: i32,
}

/// The box in the centre row that is kept in the middle of the screen, and the point in it, counted from its
/// start, that is exactly in the middle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CenterAnchor {
    pub index: usize,
    pub middle: i32,
}

/// Returns where each box starts, for each row. The centre row is placed so that its anchor is in the middle
/// of the bar. Without an anchor, the row's middle box is there, or the gap between the two middle boxes if
/// their number is even. If the start or end row reaches into the centre row, the whole centre row moves
/// aside. If it doesn't fit then either, it is centred in the space that is left.
pub fn box_positions(
    rows: RowBoxLengths,
    bar_space: BarSpace,
    anchor: Option<CenterAnchor>,
) -> [Vec<i32>; 3] {
    let BarSpace { length, space_before, space_after, gap } = bar_space;
    let start_positions = positions_in_row(rows.start, space_before, gap);
    let end_length = row_length(rows.end, gap);
    let end_positions = positions_in_row(rows.end, length - space_after - end_length, gap);

    let center_count = rows.center.len();
    let mut center_positions = positions_in_row(rows.center, 0, gap);
    let middle_box_anchor = || {
        let length = rows.center.get(center_count / 2)?;
        (center_count % 2 == 1).then_some(CenterAnchor { index: center_count / 2, middle: length / 2 })
    };
    let anchor = anchor.filter(|anchor| anchor.index < center_count).or_else(middle_box_anchor);
    let middle_of_row = match anchor {
        Some(anchor) => center_positions[anchor.index] + anchor.middle,
        // The middle of the gap before the second half of the boxes.
        None if center_count > 0 => {
            center_positions[center_count / 2]
                - if rows.center[..center_count / 2].iter().any(|length| *length > 0) { gap / 2 } else { 0 }
        }
        None => 0,
    };
    let mut row_start = length / 2 - middle_of_row;
    let center_length = row_length(rows.center, gap);
    if center_length > 0 {
        let length_with_gap = |length: i32| if length > 0 { length + gap } else { 0 };
        let min_start = space_before + length_with_gap(row_length(rows.start, gap));
        let max_end = length - space_after - length_with_gap(end_length);
        row_start = if center_length > max_end - min_start {
            (min_start + max_end - center_length) / 2
        } else {
            row_start.clamp(min_start, max_end - center_length)
        };
    }
    center_positions.iter_mut().for_each(|position| *position += row_start);
    [start_positions, center_positions, end_positions]
}

fn positions_in_row(lengths: &[i32], row_start: i32, gap: i32) -> Vec<i32> {
    let mut next_position = row_start;
    lengths
        .iter()
        .map(|length| {
            let position = next_position;
            next_position += if *length > 0 { length + gap } else { 0 };
            position
        })
        .collect()
}

/// Returns the length of a row, from the start of its first box to the end of its last.
pub fn row_length(lengths: &[i32], gap: i32) -> i32 {
    let visible_lengths = lengths.iter().filter(|length| **length > 0);
    (visible_lengths.clone().sum::<i32>() + gap * (visible_lengths.count() as i32 - 1)).max(0)
}
