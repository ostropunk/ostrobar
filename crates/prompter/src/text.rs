//! The text to read: its words, and where its parts begin.

/// The longest text, in bytes. That is many hours of speech.
pub const MAX_TEXT_BYTES: usize = 1_000_000;
/// In Chinese and Japanese, words aren't separated by spaces. About this many characters take as long to say as a word.
const CHARACTERS_PER_WORD: f64 = 2.5;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Text {
    pub shown_text: String,
    pub word_count: f64,
    /// Where each part begins, as the index of a byte in `shown_text`. There is an empty line between two parts.
    pub part_starts: Vec<usize>,
}

impl Text {
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_TEXT_BYTES {
            return Err(format!("the text is longer than {MAX_TEXT_BYTES} bytes"));
        }
        std::str::from_utf8(bytes).map(Self::new).map_err(|_| "it isn't a text in UTF-8".into())
    }

    pub fn new(raw_text: &str) -> Self {
        let raw_text = raw_text.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
        let is_kept = |c: &char| *c == '\n' || *c == '\t' || !c.is_control();
        let shown_text: String = raw_text.chars().filter(is_kept).collect::<String>().trim().to_owned();
        let mut part_starts = Vec::new();
        let (mut line_start, mut is_after_empty_line) = (0, true);
        for line in shown_text.split('\n') {
            let is_empty = line.trim().is_empty();
            if !is_empty && is_after_empty_line {
                part_starts.push(line_start);
            }
            is_after_empty_line = is_empty;
            line_start += line.len() + 1;
        }
        Self { word_count: count_words(&shown_text), shown_text, part_starts }
    }
}

fn count_words(text: &str) -> f64 {
    let is_wordless = |c: char| matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}');
    let character_count = text.chars().filter(|c| is_wordless(*c)).count();
    let words = text.split(|c: char| c.is_whitespace() || is_wordless(c));
    let word_count = words.filter(|word| word.contains(char::is_alphanumeric)).count();
    word_count as f64 + character_count as f64 / CHARACTERS_PER_WORD
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_are_separated_by_empty_lines() {
        let text = Text::new("\u{feff}Hello – everyone.\r\nMore\r\n\r\n \r\nThe åäö part\n\nEnd\u{7}\n\n");
        assert_eq!(text.shown_text, "Hello – everyone.\nMore\n\n \nThe åäö part\n\nEnd");
        let parts: Vec<_> = text.part_starts.iter().map(|start| &text.shown_text[*start..][..3]).collect();
        assert_eq!(parts, ["Hel", "The", "End"]);
        assert_eq!(text.word_count, 7.0, "a dash isn't a word");
    }

    #[test]
    fn a_text_without_spaces_has_a_length_too() {
        assert_eq!(Text::new("これはテキスト").word_count, 2.8);
    }

    #[test]
    fn what_isnt_a_text_is_refused() {
        assert!(Text::read(&[0xff, 0xfe, 0]).is_err());
        assert!(Text::read(&vec![b'a'; MAX_TEXT_BYTES + 1]).is_err());
        assert_eq!(Text::read(b" \n").unwrap(), Text::default());
    }

    #[test]
    fn fuzz_text() {
        let words = ["\r", "\n", "\u{feff}", "\u{0}", "ö", "テ", " ", "a", "\u{2028}"];
        ostrobar_fuzz::fuzz("prompter", &["One two\n\nThree"], &words, |input| {
            let Ok(text) = Text::read(input) else { return };
            assert!(text.part_starts.iter().all(|start| text.shown_text.is_char_boundary(*start)));
            assert!(text.part_starts.is_sorted() && text.word_count.is_finite());
        });
    }
}
