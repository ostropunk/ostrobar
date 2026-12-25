//! Where an arrow key moves the keyboard focus in a card. It follows how the card is built, the way a person
//! reads it: down a list, along a row, between panes that are side by side, and in all four directions in a
//! grid. If only the distance counted, an arrow from a wide row would lead to whatever is above or below the
//! middle of that row.

use crate::card::Rect;

/// How a part of a card arranges what is in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Arrangement {
    /// The children are below each other.
    List,
    /// The children are side by side.
    Row,
    /// The children are side by side, on several lines.
    Flow,
    /// The children are side by side, and each has more than one line in it.
    Panes,
    Grid(usize),
    /// The part has no arrangement of its own. What is in it counts as being in its place.
    #[default]
    Plain,
}

/// A part of a card.
#[derive(Debug, Clone, Default)]
pub struct CardPart {
    pub layout: Arrangement,
    /// The part can have the keyboard focus.
    pub can_focus: bool,
    /// The whole part counts as one stop. The focus enters it at the child that is marked with
    /// [`Self::is_current`].
    pub is_group: bool,
    pub is_current: bool,
    pub rect: Rect,
    pub children: Vec<CardPart>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

impl Direction {
    /// Returns the name that pills are told.
    pub fn name(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Up => "up",
            Self::Down => "down",
        }
    }

    fn is_horizontal(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }

    fn index_change(self) -> isize {
        if matches!(self, Self::Right | Self::Down) { 1 } else { -1 }
    }
}

/// Returns the stop that an arrow leads to from another stop, or None if there is nothing more in that
/// direction. Both stops are given as paths from `root`, with the index of the child at each level.
pub fn next_stop(root: &CardPart, from_path: &[usize], direction: Direction) -> Option<Vec<usize>> {
    let origin_rect = root.part_at(from_path)?.rect;
    for depth in (0..from_path.len()).rev() {
        let container = root.part_at(&from_path[..depth])?;
        let mut index = from_path[depth];
        while let Some(next_index) = sibling_index(container, index, direction) {
            let child = &container.children[next_index];
            if child.has_stop() {
                let mut path = from_path[..depth].to_vec();
                path.push(next_index);
                let old_child = &container.children[from_path[depth]];
                // When the focus moves up or down to another list, it doesn't keep its position from the list
                // before.
                let can_keep_position = direction.is_horizontal() || child.layout != Arrangement::List;
                let same_position = (can_keep_position && is_same_structure(old_child, child))
                    .then(|| child.same_path_to_stop(&from_path[depth + 1..]))
                    .flatten();
                path.extend(match same_position {
                    Some(rest_of_path) => rest_of_path,
                    None if container.layout == Arrangement::Panes => stop_at_same_height(child, origin_rect),
                    None => child.path_to_entry(direction, origin_rect),
                });
                return Some(path);
            }
            index = next_index;
        }
    }
    None
}

/// Returns the stop nearest to where a stop was that no longer exists. It looks in the part that the stop was
/// in, then in the part around that one, and so on. `kept_depth` is how much of the start of the path is still the
/// same. Returns None if none of it is, which means that this is another card.
pub fn nearest_remaining_stop(root: &CardPart, gone_path: &[usize], kept_depth: usize) -> Option<Vec<usize>> {
    for depth in (1..=kept_depth.min(gone_path.len().saturating_sub(1))).rev() {
        let Some(container) = root.part_at(&gone_path[..depth]) else { continue };
        let candidates = container.children.iter().enumerate().filter(|(_, child)| child.has_stop());
        // If two are equally near, the one before is chosen.
        if let Some((index, child)) = candidates.min_by_key(|(index, _)| index.abs_diff(gone_path[depth])) {
            let direction = if index < gone_path[depth] { Direction::Up } else { Direction::Down };
            let mut path = gone_path[..depth].to_vec();
            path.push(index);
            path.extend(child.path_to_entry(direction, child.rect));
            return Some(path);
        }
    }
    None
}

/// Returns the child next to child `i` in that direction, according to the layout of `container`.
fn sibling_index(container: &CardPart, index: usize, direction: Direction) -> Option<usize> {
    let children = &container.children;
    let index_after =
        |change: isize| index.checked_add_signed(change).filter(|new_index| *new_index < children.len());
    match container.layout {
        Arrangement::List if !direction.is_horizontal() => index_after(direction.index_change()),
        Arrangement::Row | Arrangement::Panes | Arrangement::Flow if direction.is_horizontal() => {
            index_after(direction.index_change())
        }
        Arrangement::Flow => index_on_next_line(children, index, direction),
        Arrangement::Grid(columns) if direction.is_horizontal() => {
            index_after(direction.index_change()).filter(|new_index| new_index / columns == index / columns)
        }
        Arrangement::Grid(columns) => index_after(direction.index_change() * columns as isize),
        _ => None,
    }
}

/// Returns the child on the line above or below that is nearest sideways.
fn index_on_next_line(children: &[CardPart], index: usize, direction: Direction) -> Option<usize> {
    let middle_of = |part: &CardPart| (part.rect.x + part.rect.w / 2.0, part.rect.y + part.rect.h / 2.0);
    let (x, y) = middle_of(&children[index]);
    let is_ahead = |part: &&CardPart| (middle_of(part).1 - y) * direction.index_change() as f32 > 4.0;
    let line_y = children
        .iter()
        .filter(is_ahead)
        .map(|part| middle_of(part).1)
        .min_by(|a, b| (a - y).abs().total_cmp(&(b - y).abs()))?;
    let on_line = children.iter().enumerate().filter(|(_, part)| (middle_of(part).1 - line_y).abs() <= 4.0);
    on_line
        .min_by(|(_, a), (_, b)| (middle_of(a).0 - x).abs().total_cmp(&(middle_of(b).0 - x).abs()))
        .map(|(index, _)| index)
}

/// Whether two parts are built the same way, such as two rows of a table.
fn is_same_structure(a: &CardPart, b: &CardPart) -> bool {
    !a.children.is_empty()
        && a.layout == b.layout
        && a.children.len() == b.children.len()
        && !b.can_focus
        && !b.is_group
}

/// Returns the path to the stop in the pane whose height on the screen is closest to where the focus came
/// from.
fn stop_at_same_height(pane: &CardPart, origin_rect: Rect) -> Vec<usize> {
    let middle_y = |rect: Rect| rect.y + rect.h / 2.0;
    let mut stops = Vec::new();
    pane.collect_stops(&mut Vec::new(), &mut stops);
    let distance = |rect: &Rect| (middle_y(*rect) - middle_y(origin_rect)).abs();
    let nearest = stops.into_iter().min_by(|(_, a), (_, b)| distance(a).total_cmp(&distance(b)));
    nearest.map(|(path, _)| path).unwrap_or_default()
}

impl CardPart {
    pub fn part_at(&self, path: &[usize]) -> Option<&Self> {
        path.iter().try_fold(self, |part, i| part.children.get(*i))
    }

    fn has_stop(&self) -> bool {
        self.can_focus || self.children.iter().any(Self::has_stop)
    }

    /// Returns the same path if it leads to a stop in this part as well. The path comes from a part that is
    /// built the same way.
    fn same_path_to_stop(&self, path: &[usize]) -> Option<Vec<usize>> {
        self.part_at(path).filter(|part| part.can_focus).map(|_| path.to_vec())
    }

    /// Collects every stop in the part, with its position. A group counts as one stop.
    fn collect_stops(&self, path: &mut Vec<usize>, stops: &mut Vec<(Vec<usize>, Rect)>) {
        if self.is_group {
            let mut stop_path = path.clone();
            stop_path.extend(self.current_stop().unwrap_or_default());
            return stops.push((stop_path, self.rect));
        }
        if self.can_focus {
            return stops.push((path.clone(), self.rect));
        }
        for (i, child) in self.children.iter().enumerate() {
            path.push(i);
            child.collect_stops(path, stops);
            path.pop();
        }
    }

    /// Returns the path to the current stop of a group, or to its first stop if none is current.
    fn current_stop(&self) -> Option<Vec<usize>> {
        self.path_to_match(&|part| part.can_focus && part.is_current)
            .or_else(|| self.path_to_match(&|part| part.can_focus))
    }

    fn path_to_match(&self, is_match: &impl Fn(&Self) -> bool) -> Option<Vec<usize>> {
        if is_match(self) {
            return Some(Vec::new());
        }
        self.children.iter().enumerate().find_map(|(i, child)| {
            let mut path = vec![i];
            path.extend(child.path_to_match(is_match)?);
            Some(path)
        })
    }

    /// Returns the path to the stop where the focus enters the part. From below, that is in the last row, and
    /// otherwise at the start.
    fn path_to_entry(&self, direction: Direction, origin_rect: Rect) -> Vec<usize> {
        if self.can_focus {
            return Vec::new();
        }
        if self.is_group {
            return self.current_stop().unwrap_or_default();
        }
        let children: Vec<_> =
            self.children.iter().enumerate().filter(|(_, child)| child.has_stop()).collect();
        let (Some(first), Some(last)) = (children.first(), children.last()) else { return Vec::new() };
        let is_moving_up = direction == Direction::Up;
        let (index, child) = match self.layout {
            Arrangement::List | Arrangement::Plain if is_moving_up => last,
            Arrangement::Grid(columns) if is_moving_up => children
                .iter()
                .find(|(child_index, _)| child_index / columns == last.0 / columns)
                .unwrap_or(last),
            Arrangement::Flow if is_moving_up => {
                children.iter().find(|(_, child)| child.rect.bottom() > last.1.rect.y).unwrap_or(last)
            }
            Arrangement::Panes => {
                // The pane that is right above or below where the focus came from.
                let distance = |child: &CardPart| {
                    (child.rect.x - origin_rect.x).max(origin_rect.x - child.rect.right()).max(0.0)
                };
                children.iter().min_by(|(_, a), (_, b)| distance(a).total_cmp(&distance(b))).unwrap_or(first)
            }
            _ => first,
        };
        let mut path = vec![*index];
        path.extend(child.path_to_entry(direction, origin_rect));
        path
    }
}
