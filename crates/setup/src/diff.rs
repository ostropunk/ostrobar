//! Compares two texts: which lines were removed and which were added.

/// The most lines to compare, not counting the lines that are the same at the start and at the end. In a
/// longer text, all the lines between those are shown as changed.
const MAX_COMPARED_LINES: usize = 4000;

/// Returns the changed lines in order. A removed line begins with "- ", an added line with "+ ".
pub fn changed_lines(old_text: &str, new_text: &str) -> Vec<String> {
    let (old_lines, new_lines): (Vec<_>, Vec<_>) = (old_text.lines().collect(), new_text.lines().collect());
    let same_at_start =
        old_lines.iter().zip(&new_lines).take_while(|(old_line, new_line)| old_line == new_line).count();
    let (old_lines, new_lines) = (&old_lines[same_at_start..], &new_lines[same_at_start..]);
    let same_at_end = old_lines
        .iter()
        .rev()
        .zip(new_lines.iter().rev())
        .take_while(|(old_line, new_line)| old_line == new_line)
        .count();
    let (old_lines, new_lines) =
        (&old_lines[..old_lines.len() - same_at_end], &new_lines[..new_lines.len() - same_at_end]);
    let (removed_line, added_line) = (|line: &&str| format!("- {line}"), |line: &&str| format!("+ {line}"));
    if old_lines.len().max(new_lines.len()) > MAX_COMPARED_LINES {
        return old_lines.iter().map(removed_line).chain(new_lines.iter().map(added_line)).collect();
    }
    // How many lines the two texts have in common from line `i` of the old one and line `j` of the new one to
    // the end.
    let width = new_lines.len() + 1;
    let mut common_counts = vec![0_u32; (old_lines.len() + 1) * width];
    for i in (0..old_lines.len()).rev() {
        for j in (0..new_lines.len()).rev() {
            common_counts[i * width + j] = if old_lines[i] == new_lines[j] {
                common_counts[(i + 1) * width + j + 1] + 1
            } else {
                common_counts[(i + 1) * width + j].max(common_counts[i * width + j + 1])
            };
        }
    }
    let (mut i, mut j, mut changes) = (0, 0, Vec::new());
    while i < old_lines.len() || j < new_lines.len() {
        if i < old_lines.len() && j < new_lines.len() && old_lines[i] == new_lines[j] {
            (i, j) = (i + 1, j + 1);
        } else if j == new_lines.len()
            || i < old_lines.len() && common_counts[(i + 1) * width + j] >= common_counts[i * width + j + 1]
        {
            changes.push(removed_line(&old_lines[i]));
            i += 1;
        } else {
            changes.push(added_line(&new_lines[j]));
            j += 1;
        }
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_changed_lines_are_shown() {
        assert!(changed_lines("a\nb\n", "a\nb\n").is_empty());
        assert_eq!(changed_lines("a\nb\nc\nd\n", "a\nx\nc\ny\nd\n"), ["- b", "+ x", "+ y"]);
        assert_eq!(changed_lines("", "a\n"), ["+ a"]);
        assert_eq!(changed_lines("a\nb", ""), ["- a", "- b"]);
    }
}
