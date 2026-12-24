//! Which elements of a container are the same as before, when some have come or gone.

use std::collections::HashMap;

/// What to do with the next element of a container to get from the old ones to the new ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// The next old element becomes the next new one.
    Keep,
    /// The next new element is put before the next old one.
    Insert,
    /// The next old element is taken away.
    Remove,
}

/// Returns the steps from the old elements to the new ones, which are given by their ids. Elements around one
/// that has come or gone are kept, so that a text field doesn't lose what is typed in it. Elements without an
/// id, and those that have changed places, are matched by where they are.
pub fn steps(old: &[Option<&str>], new: &[Option<&str>]) -> Vec<Step> {
    let last = |all: &[Option<&str>]| -> HashMap<String, usize> {
        all.iter().enumerate().filter_map(|(i, id)| Some(((*id)?.to_owned(), i))).collect()
    };
    let (last_old, last_new) = (last(old), last(new));
    let comes = |id: Option<&str>, all: &HashMap<String, usize>, after: usize| {
        id.and_then(|id| all.get(id)).is_some_and(|i| *i > after)
    };
    let (mut i, mut j) = (0, 0);
    let mut steps = Vec::with_capacity(old.len().max(new.len()));
    while i < old.len() || j < new.len() {
        let step = match (old.get(i), new.get(j)) {
            (None, _) => Step::Insert,
            (_, None) => Step::Remove,
            (Some(was), Some(is)) if was == is => Step::Keep,
            (Some(was), Some(is)) => match (comes(*is, &last_old, i), comes(*was, &last_new, j)) {
                (true, false) => Step::Remove,
                (false, true) => Step::Insert,
                _ => Step::Keep,
            },
        };
        i += usize::from(step != Step::Insert);
        j += usize::from(step != Step::Remove);
        steps.push(step);
    }
    steps
}
