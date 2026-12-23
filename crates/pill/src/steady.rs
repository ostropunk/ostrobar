//! Keeps a list in the same order while its card is open. If things moved by themselves, someone who listens
//! to the card or remembers where things are would lose their place. The pill can use `announce` for news
//! that the user should hear about.

/// Returns the new list with everything in the same place as before. Things that are gone stay in the list,
/// and `gone` marks them, for example by making them grey. New things come last. When the card closes, the
/// pill should remove what is gone and sort the list again.
pub fn steady<T, K: PartialEq>(
    before: Vec<T>,
    mut now: Vec<T>,
    key: impl Fn(&T) -> K,
    gone: impl Fn(&mut T),
) -> Vec<T> {
    let mut all = Vec::with_capacity(before.len().max(now.len()));
    for mut one in before {
        // Several things can have the same key. Each one is then matched with one of its own.
        match now.iter().position(|new| key(new) == key(&one)) {
            Some(i) => all.push(now.remove(i)),
            None => {
                gone(&mut one);
                all.push(one);
            }
        }
    }
    all.extend(now);
    all
}

#[cfg(test)]
mod tests {
    use super::steady;

    #[test]
    fn each_stays_where_it_was() {
        let before = vec![("a", 1), ("b", 1), ("b", 2), ("c", 1)];
        let now = vec![("new", 5), ("c", 5), ("b", 5)];
        let all = steady(before, now, |one| one.0, |one| one.1 = 0);
        assert_eq!(all, [("a", 0), ("b", 5), ("b", 0), ("c", 5), ("new", 5)]);
    }
}
