//! A list that's on an open card: nothing in it changes places by itself. Who hears the card, or goes by where things are, would lose
//! their place. What's new and worth knowing is for the pill to `announce`.

/// What's in it now, each where it was before. One that's gone stays there, and `gone` marks it (greyed, and said to be gone); new ones
/// come last. When the card closes the pill drops those that are gone, and sorts it.
pub fn steady<T, K: PartialEq>(
    before: Vec<T>,
    mut now: Vec<T>,
    key: impl Fn(&T) -> K,
    gone: impl Fn(&mut T),
) -> Vec<T> {
    let mut all = Vec::with_capacity(before.len().max(now.len()));
    for mut one in before {
        // (several may have the same key: each has its own)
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
