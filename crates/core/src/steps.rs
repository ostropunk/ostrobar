//! Where an arrow goes in a card: by how it's built, as it's read. Down a list, along a row, between panes side by
//! side, all four ways in a grid. Going by distance alone, a wide row would lead to whatever's over its middle.

use crate::card::Rect;

/// How a part lays out what's in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Layout {
    /// One under the other.
    List,
    /// Side by side.
    Row,
    /// Side by side, over several lines.
    Flow,
    /// Side by side, each with more in it than one line.
    Panes,
    Grid(usize),
    /// Nothing of its own: what's in it is in its place.
    #[default]
    Plain,
}

/// A part of a card.
#[derive(Debug, Clone, Default)]
pub struct Spot {
    pub layout: Layout,
    /// The keyboard can be on it.
    pub stop: bool,
    /// One stop for all that's in it, come to at the one that's marked [`Self::here`].
    pub group: bool,
    pub here: bool,
    pub at: Rect,
    pub children: Vec<Spot>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    Left,
    Right,
    Up,
    Down,
}

impl Way {
    /// As a pill is told it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Up => "up",
            Self::Down => "down",
        }
    }

    fn is_across(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }

    fn step(self) -> isize {
        if matches!(self, Self::Right | Self::Down) { 1 } else { -1 }
    }
}

/// The stop an arrow leads to from another, each by its way down from `root`. None: nothing more that way.
pub fn step(root: &Spot, from: &[usize], way: Way) -> Option<Vec<usize>> {
    let origin = root.down(from)?.at;
    for depth in (0..from.len()).rev() {
        let holder = root.down(&from[..depth])?;
        let mut i = from[depth];
        while let Some(next) = beside(holder, i, way) {
            let cell = &holder.children[next];
            if cell.has_stop() {
                let mut path = from[..depth].to_vec();
                path.push(next);
                let old = &holder.children[from[depth]];
                // (one list under another is read from its start)
                let table = way.is_across() || cell.layout != Layout::List;
                let same_place =
                    (table && alike(old, cell)).then(|| cell.follow(&from[depth + 1..])).flatten();
                path.extend(match same_place {
                    Some(rest) => rest,
                    None if holder.layout == Layout::Panes => level_with(cell, origin),
                    None => cell.enter(way, origin),
                });
                return Some(path);
            }
            i = next;
        }
    }
    None
}

/// The stop nearest to where one was that's gone: in what it was in, else in what that was in. `there`: how much of
/// its way down is still the same. None: nothing of it is, and it's another card.
pub fn left(root: &Spot, gone: &[usize], there: usize) -> Option<Vec<usize>> {
    for depth in (1..=there.min(gone.len().saturating_sub(1))).rev() {
        let Some(holder) = root.down(&gone[..depth]) else { continue };
        let cells = holder.children.iter().enumerate().filter(|(_, cell)| cell.has_stop());
        // (as near: the one before it)
        if let Some((i, cell)) = cells.min_by_key(|(i, _)| i.abs_diff(gone[depth])) {
            let way = if i < gone[depth] { Way::Up } else { Way::Down };
            let mut path = gone[..depth].to_vec();
            path.push(i);
            path.extend(cell.enter(way, cell.at));
            return Some(path);
        }
    }
    None
}

/// The cell next to one that way, in its holder's own terms.
fn beside(holder: &Spot, i: usize, way: Way) -> Option<usize> {
    let cells = &holder.children;
    let by = |n: isize| i.checked_add_signed(n).filter(|j| *j < cells.len());
    match holder.layout {
        Layout::List if !way.is_across() => by(way.step()),
        Layout::Row | Layout::Panes | Layout::Flow if way.is_across() => by(way.step()),
        Layout::Flow => line_beside(cells, i, way),
        Layout::Grid(columns) if way.is_across() => by(way.step()).filter(|j| j / columns == i / columns),
        Layout::Grid(columns) => by(way.step() * columns as isize),
        _ => None,
    }
}

/// On the line over or under: the one nearest sideways.
fn line_beside(cells: &[Spot], i: usize, way: Way) -> Option<usize> {
    let middle = |s: &Spot| (s.at.x + s.at.w / 2.0, s.at.y + s.at.h / 2.0);
    let (x, y) = middle(&cells[i]);
    let ahead = |s: &&Spot| (middle(s).1 - y) * way.step() as f32 > 4.0;
    let line = cells
        .iter()
        .filter(ahead)
        .map(|s| middle(s).1)
        .min_by(|a, b| (a - y).abs().total_cmp(&(b - y).abs()))?;
    let on_it = cells.iter().enumerate().filter(|(_, s)| (middle(s).1 - line).abs() <= 4.0);
    on_it.min_by(|(_, a), (_, b)| (middle(a).0 - x).abs().total_cmp(&(middle(b).0 - x).abs())).map(|(j, _)| j)
}

/// Built the same way: a row of a table and the next.
fn alike(a: &Spot, b: &Spot) -> bool {
    !a.children.is_empty()
        && a.layout == b.layout
        && a.children.len() == b.children.len()
        && !b.stop
        && !b.group
}

/// The pane's stop that's most nearly level with where it came from.
fn level_with(pane: &Spot, origin: Rect) -> Vec<usize> {
    let middle = |r: Rect| r.y + r.h / 2.0;
    let mut all = Vec::new();
    pane.stops(&mut Vec::new(), &mut all);
    let off = |r: &Rect| (middle(*r) - middle(origin)).abs();
    let nearest = all.into_iter().min_by(|(_, a), (_, b)| off(a).total_cmp(&off(b)));
    nearest.map(|(path, _)| path).unwrap_or_default()
}

impl Spot {
    pub fn down(&self, path: &[usize]) -> Option<&Self> {
        path.iter().try_fold(self, |spot, i| spot.children.get(*i))
    }

    fn has_stop(&self) -> bool {
        self.stop || self.children.iter().any(Self::has_stop)
    }

    /// The same way down as in one that's like it, if that's a stop.
    fn follow(&self, path: &[usize]) -> Option<Vec<usize>> {
        self.down(path).filter(|s| s.stop).map(|_| path.to_vec())
    }

    /// Every stop in it as come to from outside, and where.
    fn stops(&self, path: &mut Vec<usize>, into: &mut Vec<(Vec<usize>, Rect)>) {
        if self.group {
            let mut found = path.clone();
            found.extend(self.current().unwrap_or_default());
            return into.push((found, self.at));
        }
        if self.stop {
            return into.push((path.clone(), self.at));
        }
        for (i, child) in self.children.iter().enumerate() {
            path.push(i);
            child.stops(path, into);
            path.pop();
        }
    }

    /// The way to the one a group stands at, else to its first.
    fn current(&self) -> Option<Vec<usize>> {
        self.way_to(&|s| s.stop && s.here).or_else(|| self.way_to(&|s| s.stop))
    }

    fn way_to(&self, is: &impl Fn(&Self) -> bool) -> Option<Vec<usize>> {
        if is(self) {
            return Some(Vec::new());
        }
        self.children.iter().enumerate().find_map(|(i, child)| {
            let mut path = vec![i];
            path.extend(child.way_to(is)?);
            Some(path)
        })
    }

    /// The way to the stop it's come to at: from below its last row, else its start.
    fn enter(&self, way: Way, origin: Rect) -> Vec<usize> {
        if self.stop {
            return Vec::new();
        }
        if self.group {
            return self.current().unwrap_or_default();
        }
        let cells: Vec<_> = self.children.iter().enumerate().filter(|(_, c)| c.has_stop()).collect();
        let (Some(first), Some(last)) = (cells.first(), cells.last()) else { return Vec::new() };
        let up = way == Way::Up;
        let (i, cell) = match self.layout {
            Layout::List | Layout::Plain if up => last,
            Layout::Grid(columns) if up => {
                cells.iter().find(|(i, _)| i / columns == last.0 / columns).unwrap_or(last)
            }
            Layout::Flow if up => cells.iter().find(|(_, c)| c.at.bottom() > last.1.at.y).unwrap_or(last),
            Layout::Panes => {
                // (the one it's over or under)
                let off = |c: &Spot| (c.at.x - origin.x).max(origin.x - c.at.right()).max(0.0);
                cells.iter().min_by(|(_, a), (_, b)| off(a).total_cmp(&off(b))).unwrap_or(first)
            }
            _ => first,
        };
        let mut path = vec![*i];
        path.extend(cell.enter(way, origin));
        path
    }
}
