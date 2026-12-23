//! Measures and cuts text by the width it has in a terminal.

/// Returns how many columns a text takes. Japanese, Chinese and Korean characters and emoji take two.
pub fn columns(text: &str) -> usize {
    text.chars().map(|c| if is_wide(c) { 2 } else { 1 }).sum()
}

fn is_wide(c: char) -> bool {
    matches!(u32::from(c), 0x1100..=0x115f | 0x2e80..=0xa4cf | 0xac00..=0xd7a3 | 0xf900..=0xfaff | 0xfe30..=0xfe6f | 0xff00..=0xff60 | 0xffe0..=0xffe6 | 0x1f300..=0x1faff)
}

/// Cuts a text to a width, between two words if possible, and adds "…".
pub fn fit(text: &str, width: usize) -> String {
    if columns(text) <= width {
        return text.into();
    }
    let (mut cut, mut room) = (0, width.saturating_sub(2));
    for (at, c) in text.char_indices() {
        let Some(left) = room.checked_sub(if is_wide(c) { 2 } else { 1 }) else { break };
        (cut, room) = (at + c.len_utf8(), left);
    }
    let cut = &text[..cut];
    let whole = cut.rsplit_once(' ').map(|(before, _)| before).filter(|before| before.len() > cut.len() / 2);
    format!("{} …", whole.unwrap_or(cut).trim_end())
}

pub fn padded(text: &str, width: usize) -> String {
    format!("{text}{}", " ".repeat(width.saturating_sub(columns(text))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_text_is_cut_at_a_word() {
        assert_eq!(fit("a short one", 20), "a short one");
        assert_eq!(fit("a text that's too long for it", 20), "a text that's too …");
        assert_eq!(fit("abcdefghijklmnop", 10), "abcdefgh …");
        assert_eq!(fit("時計とタイマーとアラーム", 12), "時計とタイ …");
        assert_eq!((columns("時計 a"), padded("時計", 6)), (6, "時計  ".into()));
    }
}
