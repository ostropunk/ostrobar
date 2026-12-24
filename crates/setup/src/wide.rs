//! Measures and cuts text by the width it has in a terminal.

/// Returns how many columns a text takes. Japanese, Chinese and Korean characters and emoji take two.
pub fn column_count(text: &str) -> usize {
    text.chars().map(|character| if is_wide(character) { 2 } else { 1 }).sum()
}

fn is_wide(character: char) -> bool {
    matches!(u32::from(character), 0x1100..=0x115f | 0x2e80..=0xa4cf | 0xac00..=0xd7a3 | 0xf900..=0xfaff | 0xfe30..=0xfe6f | 0xff00..=0xff60 | 0xffe0..=0xffe6 | 0x1f300..=0x1faff)
}

/// Cuts a text to a width, between two words if possible, and adds "…".
pub fn cut_to_width(text: &str, width: usize) -> String {
    if column_count(text) <= width {
        return text.into();
    }
    let (mut cut_index, mut columns_left) = (0, width.saturating_sub(2));
    for (index, character) in text.char_indices() {
        let Some(remaining) = columns_left.checked_sub(if is_wide(character) { 2 } else { 1 }) else { break };
        (cut_index, columns_left) = (index + character.len_utf8(), remaining);
    }
    let cut_text = &text[..cut_index];
    let whole_words = cut_text
        .rsplit_once(' ')
        .map(|(text_before, _)| text_before)
        .filter(|text_before| text_before.len() > cut_text.len() / 2);
    format!("{} …", whole_words.unwrap_or(cut_text).trim_end())
}

pub fn pad_to_width(text: &str, width: usize) -> String {
    format!("{text}{}", " ".repeat(width.saturating_sub(column_count(text))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_text_is_cut_at_a_word() {
        assert_eq!(cut_to_width("a short one", 20), "a short one");
        assert_eq!(cut_to_width("a text that's too long for it", 20), "a text that's too …");
        assert_eq!(cut_to_width("abcdefghijklmnop", 10), "abcdefgh …");
        assert_eq!(cut_to_width("時計とタイマーとアラーム", 12), "時計とタイ …");
        assert_eq!((column_count("時計 a"), pad_to_width("時計", 6)), (6, "時計  ".into()));
    }
}
