//! Text on a side bar, which is only a few characters wide. The text is shown upright in several rows, or
//! left out.

/// Splits a text into rows of at most `width` characters. It is split at spaces and separators. A time gets
/// its hours above its minutes, the parts of a date get a dot between them, and a long number is cut into
/// pieces. Returns None if the text doesn't fit that way, or if it would be more than three rows of words.
pub fn rows(text: &str, width: usize) -> Option<Vec<String>> {
    let text = without_percent(text);
    let text = text.trim();
    if text.chars().count() <= width {
        return Some(if text.is_empty() { Vec::new() } else { vec![text.into()] });
    }
    let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
    let (mut out, mut words) = (Vec::<String>::new(), 0);
    for word in text.split_whitespace() {
        let mut before = None;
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
                '-' | '.' | '/' if digit(before) && digit(after.chars().next()) => out.push("·".into()),
                '-' | '.' | '/' => out.push(part.into()),
                _ if part.bytes().all(|b| b.is_ascii_digit()) => {
                    out.extend(
                        part.as_bytes().chunks(width.max(1)).map(|c| String::from_utf8_lossy(c).into_owned()),
                    );
                }
                _ => {
                    words +=
                        usize::from(part.chars().filter(|c| c.is_alphabetic() && !is_glyph(*c)).count() >= 2);
                    out.push(part.into());
                }
            }
            before = part.chars().last();
        }
    }
    (words <= 3 && out.iter().all(|row| row.chars().count() <= width)).then_some(out)
}

/// Returns the icons in a text, for when its words don't fit.
pub fn glyphs(text: &str) -> String {
    text.chars().filter(|c| is_glyph(*c)).collect()
}

/// Returns the first letter of a pill's name. It is shown when nothing is left of the pill's text.
pub fn letter(name: &str) -> String {
    name.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().collect()).unwrap_or_default()
}

/// Whether a character is one of the icon font's or one of Unicode's symbols.
pub fn is_glyph(c: char) -> bool {
    matches!(u32::from(c), 0xE000..=0xF8FF | 0xF_0000.. | 0x2190..=0x2BFF | 0x1_F000..=0x1_FAFF)
}

/// Turns "45 %" into "45". There is no room for the percent sign, and the number is clear without it.
fn without_percent(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c == '%' && out.trim_end().ends_with(|c: char| c.is_ascii_digit()) {
            out.truncate(out.trim_end().len());
        } else {
            out.push(c);
        }
    }
    out
}
