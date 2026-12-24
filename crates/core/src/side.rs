//! Text on a side bar, which is only a few characters wide. The text is shown upright in several rows, or
//! left out.

/// Splits a text into rows of at most `width` characters. It is split at spaces and separators. A time gets
/// its hours above its minutes, the parts of a date get a dot between them, and a long number is cut into
/// pieces. Returns None if the text doesn't fit that way, or if it would be more than three rows of words.
pub fn split_into_rows(text: &str, width: usize) -> Option<Vec<String>> {
    let text = without_percent_signs(text);
    let text = text.trim();
    if text.chars().count() <= width {
        return Some(if text.is_empty() { Vec::new() } else { vec![text.into()] });
    }
    let is_digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
    let (mut rows, mut word_count) = (Vec::<String>::new(), 0);
    for word in text.split_whitespace() {
        let mut character_before = None;
        let mut rest = word;
        while let Some(first) = rest.chars().next() {
            let end = match first {
                ':' | '-' | '.' | '/' => 1,
                _ => rest.find([':', '-', '.', '/']).unwrap_or(rest.len()),
            };
            let (part, after) = rest.split_at(end);
            rest = after;
            match first {
                ':' => {}
                '-' | '.' | '/' if is_digit(character_before) && is_digit(after.chars().next()) => {
                    rows.push("·".into())
                }
                '-' | '.' | '/' => rows.push(part.into()),
                _ if part.bytes().all(|b| b.is_ascii_digit()) => {
                    rows.extend(
                        part.as_bytes()
                            .chunks(width.max(1))
                            .map(|piece| String::from_utf8_lossy(piece).into_owned()),
                    );
                }
                _ => {
                    word_count +=
                        usize::from(part.chars().filter(|c| c.is_alphabetic() && !is_icon(*c)).count() >= 2);
                    rows.push(part.into());
                }
            }
            character_before = part.chars().last();
        }
    }
    (word_count <= 3 && rows.iter().all(|row| row.chars().count() <= width)).then_some(rows)
}

/// Returns the icons in a text, for when its words don't fit.
pub fn icons_in(text: &str) -> String {
    text.chars().filter(|c| is_icon(*c)).collect()
}

/// Returns the first letter of a pill's name. It is shown when nothing is left of the pill's text.
pub fn first_letter(name: &str) -> String {
    name.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().collect()).unwrap_or_default()
}

/// Whether a character is one of the icon font's or one of Unicode's symbols.
pub fn is_icon(c: char) -> bool {
    matches!(u32::from(c), 0xE000..=0xF8FF | 0xF_0000.. | 0x2190..=0x2BFF | 0x1_F000..=0x1_FAFF)
}

/// Turns "45 %" into "45". There is no room for the percent sign, and the number is clear without it.
fn without_percent_signs(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    for c in text.chars() {
        if c == '%' && result.trim_end().ends_with(|c: char| c.is_ascii_digit()) {
            result.truncate(result.trim_end().len());
        } else {
            result.push(c);
        }
    }
    result
}
