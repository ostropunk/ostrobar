//! Compares two texts: which lines were removed and which were added.

/// The most lines to compare, not counting the lines that are the same at the start and at the end. In a
/// longer text, all the lines between those are shown as changed.
const MOST: usize = 4000;

/// Returns the changed lines in order. A removed line begins with "- ", an added line with "+ ".
pub fn changed(old: &str, new: &str) -> Vec<String> {
    let (old, new): (Vec<_>, Vec<_>) = (old.lines().collect(), new.lines().collect());
    let start = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let (old, new) = (&old[start..], &new[start..]);
    let end = old.iter().rev().zip(new.iter().rev()).take_while(|(a, b)| a == b).count();
    let (old, new) = (&old[..old.len() - end], &new[..new.len() - end]);
    let (gone, come) = (|line: &&str| format!("- {line}"), |line: &&str| format!("+ {line}"));
    if old.len().max(new.len()) > MOST {
        return old.iter().map(gone).chain(new.iter().map(come)).collect();
    }
    // How many lines the two texts have in common from line `i` of the old one and line `j` of the new one to
    // the end.
    let width = new.len() + 1;
    let mut same = vec![0_u32; (old.len() + 1) * width];
    for i in (0..old.len()).rev() {
        for j in (0..new.len()).rev() {
            same[i * width + j] = if old[i] == new[j] {
                same[(i + 1) * width + j + 1] + 1
            } else {
                same[(i + 1) * width + j].max(same[i * width + j + 1])
            };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < old.len() || j < new.len() {
        if i < old.len() && j < new.len() && old[i] == new[j] {
            (i, j) = (i + 1, j + 1);
        } else if j == new.len() || i < old.len() && same[(i + 1) * width + j] >= same[i * width + j + 1] {
            out.push(gone(&old[i]));
            i += 1;
        } else {
            out.push(come(&new[j]));
            j += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_changed() {
        assert!(changed("a\nb\n", "a\nb\n").is_empty());
        assert_eq!(changed("a\nb\nc\nd\n", "a\nx\nc\ny\nd\n"), ["- b", "+ x", "+ y"]);
        assert_eq!(changed("", "a\n"), ["+ a"]);
        assert_eq!(changed("a\nb", ""), ["- a", "- b"]);
    }
}
