//! What's new in a changelog, against the one that was read before: its entries are the lines that begin with "- ", with those indented
//! under them.

use std::collections::HashSet;

/// The entries that `before` hadn't, new or changed since, as they're written.
pub fn news(before: &str, now: &str) -> Vec<String> {
    let known: HashSet<_> = entries(before).iter().map(|entry| flat(entry)).collect();
    entries(now).into_iter().filter(|entry| !known.contains(&flat(entry))).collect()
}

/// What an entry is about: what's bold in it, else its first sentence.
pub fn headline(entry: &str) -> String {
    let entry = flat(entry);
    if let Some((bold, _)) = entry.split_once("**").and_then(|(_, rest)| rest.split_once("**")) {
        return bold.trim_end_matches([':', '.']).to_owned();
    }
    let text = entry.trim_start_matches("- ");
    let end = [". ", ": "].iter().filter_map(|stop| text.find(stop)).min().unwrap_or(text.len());
    text[..end].trim_end_matches('.').to_owned()
}

fn entries(changelog: &str) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    let mut is_in_one = false;
    for line in changelog.lines() {
        if line.starts_with("- ") {
            all.push(line.to_owned());
            is_in_one = true;
        } else if is_in_one && line.starts_with("  ") && !line.trim().is_empty() {
            if let Some(entry) = all.last_mut() {
                entry.push('\n');
                entry.push_str(line);
            }
        } else {
            is_in_one = false;
        }
    }
    all
}

/// On one line: where it's broken says nothing.
fn flat(entry: &str) -> String {
    entry.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_came_since() {
        let before = "# Changelog\n\n- One thing\n  on two lines.\n- Another.\n";
        let now = "# Changelog\n\n## 2\n\n- **The map**: new colours.\n\n  Not part of it.\n\n## 1\n\n- One thing on\n  two lines.\n- Another, changed.\n";
        assert_eq!(news(before, now), ["- **The map**: new colours.", "- Another, changed."]);
        assert!(news(now, now).is_empty());
    }

    #[test]
    fn what_an_entry_is_about() {
        assert_eq!(headline("- The **colour\n  picker** is a square."), "colour picker");
        assert_eq!(headline("- The bar starts\n  faster. It took a second."), "The bar starts faster");
        assert_eq!(headline("- Sliders are the same."), "Sliders are the same");
    }
}
