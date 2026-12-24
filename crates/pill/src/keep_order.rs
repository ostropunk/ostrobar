//! Keeps a list in the same order while its card is open. If things moved by themselves, someone who listens
//! to the card or remembers where things are would lose their place. The pill can use `announce` for news
//! that the user should hear about.

/// Returns the new list with everything in the same place as before. Things that are gone stay in the list,
/// and `mark_gone` marks them, for example by making them grey. New things come last. When the card closes, the
/// pill should remove what is gone and sort the list again.
pub fn keep_order<T, K: PartialEq>(
    old_items: Vec<T>,
    mut new_items: Vec<T>,
    key: impl Fn(&T) -> K,
    mark_gone: impl Fn(&mut T),
) -> Vec<T> {
    let mut items = Vec::with_capacity(old_items.len().max(new_items.len()));
    for mut old in old_items {
        // Several things can have the same key. Each one is then matched with one of its own.
        match new_items.iter().position(|new| key(new) == key(&old)) {
            Some(i) => items.push(new_items.remove(i)),
            None => {
                mark_gone(&mut old);
                items.push(old);
            }
        }
    }
    items.extend(new_items);
    items
}

#[cfg(test)]
mod tests {
    use super::keep_order;

    #[test]
    fn each_stays_where_it_was() {
        let old_items = vec![("a", 1), ("b", 1), ("b", 2), ("c", 1)];
        let new_items = vec![("new", 5), ("c", 5), ("b", 5)];
        let items = keep_order(old_items, new_items, |item| item.0, |item| item.1 = 0);
        assert_eq!(items, [("a", 0), ("b", 5), ("b", 0), ("c", 5), ("new", 5)]);
    }
}
