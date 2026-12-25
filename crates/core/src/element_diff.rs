//! Which elements of a container are the same as before, when some have come or gone.

use std::collections::HashMap;

/// What to do with the next element of a container to get from the old ones to the new ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffStep {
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
pub fn steps_between(old: &[Option<&str>], new: &[Option<&str>]) -> Vec<DiffStep> {
    let last_index_by_id = |ids: &[Option<&str>]| -> HashMap<String, usize> {
        ids.iter().enumerate().filter_map(|(i, id)| Some(((*id)?.to_owned(), i))).collect()
    };
    let (last_old_indexes, last_new_indexes) = (last_index_by_id(old), last_index_by_id(new));
    let is_later = |id: Option<&str>, last_indexes: &HashMap<String, usize>, index: usize| {
        id.and_then(|id| last_indexes.get(id)).is_some_and(|last_index| *last_index > index)
    };
    let (mut old_index, mut new_index) = (0, 0);
    let mut steps = Vec::with_capacity(old.len().max(new.len()));
    while old_index < old.len() || new_index < new.len() {
        let step = match (old.get(old_index), new.get(new_index)) {
            (None, _) => DiffStep::Insert,
            (_, None) => DiffStep::Remove,
            (Some(old_id), Some(new_id)) if old_id == new_id => DiffStep::Keep,
            (Some(old_id), Some(new_id)) => match (
                is_later(*new_id, &last_old_indexes, old_index),
                is_later(*old_id, &last_new_indexes, new_index),
            ) {
                (true, false) => DiffStep::Remove,
                (false, true) => DiffStep::Insert,
                _ => DiffStep::Keep,
            },
        };
        old_index += usize::from(step != DiffStep::Insert);
        new_index += usize::from(step != DiffStep::Remove);
        steps.push(step);
    }
    steps
}
