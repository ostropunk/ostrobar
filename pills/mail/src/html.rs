//! Turns the HTML of a mail into text with paragraphs and lists, and finds where its links go and where its
//! pictures are.
//!
//! Links and pictures are marked in the text with characters that nothing else uses. A picture is its number
//! between `PICTURE_START` and `PICTURE_END`, as [`add_picture`] writes it. A link is `LINK_START`, its number,
//! `LINK_TEXT_START`, its text and `LINK_END`.

use crate::model::one_line;
use mail_parser::add_html_token;

const PICTURE_START: char = '\u{e000}';
const PICTURE_END: char = '\u{e001}';
const LINK_START: char = '\u{e002}';
const LINK_TEXT_START: char = '\u{e003}';
const LINK_END: char = '\u{e004}';

/// The elements that have a line break before and after them.
const BLOCK_ELEMENTS: [&str; 18] = [
    "p",
    "div",
    "tr",
    "table",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "ul",
    "ol",
    "blockquote",
    "section",
    "article",
    "header",
    "footer",
    "hr",
];
/// The elements that have an empty line before them.
const SPACED_ELEMENTS: [&str; 5] = ["p", "h1", "h2", "h3", "blockquote"];
/// The elements whose content isn't meant to be read.
const HIDDEN_ELEMENTS: [&str; 4] = ["script", "style", "head", "title"];
/// Words in the address of a picture that is only there to tell the sender that the mail has been read.
const TRACKING_WORDS: [&str; 5] = ["track", "pixel", "beacon", "/open", "spacer"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HtmlPicture {
    pub address: String,
    pub description: String,
}

#[derive(Debug, Default)]
pub struct ParsedHtml {
    pub text: String,
    pub links: Vec<String>,
    pub pictures: Vec<HtmlPicture>,
}

/// Returns the mark for a picture.
pub fn picture_mark(number: usize) -> String {
    format!("{PICTURE_START}{number}{PICTURE_END}")
}

/// Removes our own marks from a text that comes from outside.
pub fn remove_marks(text: &str) -> String {
    text.chars().filter(|c| !(PICTURE_START..=LINK_END).contains(c)).collect()
}

/// Reads a mail, with marks for its links and pictures.
pub fn parse_html(html: &str) -> ParsedHtml {
    let mut parsed = ParsedHtml::default();
    convert_html(html, Some(&mut parsed));
    parsed
}

/// Reads a mail as plain text, to quote it in an answer. A link becomes "text (address)".
pub fn html_to_plain_text(html: &str) -> String {
    convert_html(html, None)
}

/// How many tags with a quote that is never closed a mail can have before quotes in tags are no longer looked
/// at. Each such tag means reading the rest of the mail, so a mail with many of them would make the pill hang.
const MAX_UNCLOSED_QUOTES: u32 = 20;

/// A link that has started but not ended yet.
struct StartedLink {
    address: String,
    /// Where the link starts in the text.
    text_start: usize,
    /// How many pictures the mail had before the link.
    picture_count: usize,
}

fn convert_html(html: &str, mut parsed: Option<&mut ParsedHtml>) -> String {
    let html = remove_marks(html);
    let (mut output, mut hidden_depth, mut link) = (String::new(), 0_u32, None::<StartedLink>);
    let (mut rest, mut unclosed_quotes) = (html.as_str(), 0);
    while !rest.is_empty() {
        let Some((text, tag, after)) = next_tag(rest, &mut unclosed_quotes) else {
            if hidden_depth == 0 {
                add_text(&mut output, rest);
            }
            break;
        };
        if hidden_depth == 0 {
            add_text(&mut output, text);
        }
        rest = after;
        let (is_closing, tag) = tag.strip_prefix('/').map_or((false, tag), |tag| (true, tag));
        let name = tag.split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or_default();
        let name = name.to_ascii_lowercase();
        let name = name.as_str();
        if HIDDEN_ELEMENTS.contains(&name) {
            hidden_depth = if is_closing { hidden_depth.saturating_sub(1) } else { hidden_depth + 1 };
        } else if hidden_depth > 0 {
        } else if is_closing {
            match name {
                "a" => {
                    if let Some(link) = link.take() {
                        end_link(&mut output, &link, parsed.as_deref_mut());
                    }
                }
                "li" => output.push('\n'),
                _ if BLOCK_ELEMENTS.contains(&name) => output.push('\n'),
                _ => {}
            }
        } else {
            match name {
                "br" => output.push('\n'),
                "li" => output.push_str("\n• "),
                "td" | "th" => output.push_str("  "),
                "a" => {
                    let picture_count = parsed.as_ref().map_or(0, |parsed| parsed.pictures.len());
                    link = attribute_value(tag, "href").map(|address| StartedLink {
                        address,
                        text_start: output.len(),
                        picture_count,
                    });
                }
                "img" => add_picture(&mut output, tag, parsed.as_deref_mut()),
                _ if SPACED_ELEMENTS.contains(&name) => output.push_str("\n\n"),
                _ if BLOCK_ELEMENTS.contains(&name) => output.push('\n'),
                _ => {}
            }
        }
    }
    let tidied_text = tidy_lines(&output);
    match parsed {
        Some(parsed) => {
            parsed.text = tidied_text;
            String::new()
        }
        None => tidied_text,
    }
}

/// Returns what comes before the next tag, the tag itself, and what comes after it. A comment is skipped, and
/// returned as the tag "!". `unclosed_quotes` counts the tags so far that have a quote that is never closed.
fn next_tag<'a>(html: &'a str, unclosed_quotes: &mut u32) -> Option<(&'a str, &'a str, &'a str)> {
    let mut search_start = 0;
    loop {
        let tag_start = search_start + html[search_start..].find('<')?;
        let after_bracket = &html[tag_start + 1..];
        if let Some(comment) = after_bracket.strip_prefix("!--") {
            let end = comment.find("-->").map_or(comment.len(), |end| end + 3);
            return Some((&html[..tag_start], "!", &comment[end..]));
        }
        // In "2 < 3", the < doesn't start a tag.
        if after_bracket.starts_with(|c: char| c.is_ascii_alphabetic() || "/!?".contains(c)) {
            let mut quote = None;
            let reads_quotes = *unclosed_quotes < MAX_UNCLOSED_QUOTES;
            let end = after_bracket.char_indices().find(|(_, c)| match (quote, c) {
                (None, '"' | '\'') if reads_quotes => {
                    quote = Some(*c);
                    false
                }
                (Some(q), c) if q == *c => {
                    quote = None;
                    false
                }
                (None, '>') => true,
                _ => false,
            });
            // If a quote is never closed, the tag ends at the first >.
            *unclosed_quotes += u32::from(end.is_none());
            let end = end.map(|(end, _)| end).or_else(|| after_bracket.find('>'))?;
            return Some((&html[..tag_start], &after_bracket[..end], &after_bracket[end + 1..]));
        }
        search_start = tag_start + 1;
    }
}

/// Returns the value of one of the tag's attributes.
fn attribute_value(tag: &str, wanted_name: &str) -> Option<String> {
    let mut rest = tag.split_once(char::is_whitespace)?.1;
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '/');
        if rest.is_empty() {
            return None;
        }
        let end = rest.find(|c: char| c.is_whitespace() || c == '=').unwrap_or(rest.len());
        let name = &rest[..end];
        rest = rest[end..].trim_start();
        let Some(value) = rest.strip_prefix('=') else {
            // This attribute has no value.
            if end == 0 {
                return None;
            }
            continue;
        };
        let value = value.trim_start();
        let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''));
        let (value, after) = match quote {
            Some(quote) => value[1..].split_once(quote).unwrap_or((&value[1..], "")),
            None => value.split_at(value.find(char::is_whitespace).unwrap_or(value.len())),
        };
        if name.eq_ignore_ascii_case(wanted_name) {
            return Some(decode_entities(value).trim().to_owned());
        }
        rest = after;
    }
}

/// Replaces codes such as "&amp;" with the characters they stand for.
fn decode_entities(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('&') {
        output.push_str(before);
        let end = after.find(|c: char| !c.is_ascii_alphanumeric() && c != '#').unwrap_or(after.len());
        if end == 0 || end > 32 || !after[end..].starts_with(';') {
            output.push('&');
            rest = after;
            continue;
        }
        let mut decoded_text = String::new();
        add_html_token(&mut decoded_text, format!("&{};", &after[..end]).as_bytes(), false);
        // The code may stand for one of the characters that we use as marks.
        output.push_str(&remove_marks(&decoded_text));
        rest = &after[end + 1..];
    }
    output + rest
}

/// Adds a text. All white space in a row becomes a single space, as in HTML.
fn add_text(output: &mut String, text: &str) {
    let mut has_space = false;
    for c in decode_entities(text).chars() {
        if c.is_whitespace() && c != '\u{a0}' {
            has_space = true;
            continue;
        }
        if std::mem::take(&mut has_space) {
            output.push(' ');
        }
        // These characters can't be seen, and are only used to hide something in the text.
        if !matches!(c, '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}' | '\u{ad}' | '\u{34f}') {
            output.push(if c == '\u{a0}' { ' ' } else { c });
        }
    }
    if has_space {
        output.push(' ');
    }
}

/// Ends a link. Pictures in the link are put after it, so that they are shown as pictures. If the link has no
/// text of its own, it says what the pictures show, or which website it goes to.
fn end_link(output: &mut String, link: &StartedLink, parsed: Option<&mut ParsedHtml>) {
    let address = link.address.as_str();
    let is_usable = ["http://", "https://", "mailto:"].iter().any(|prefix| address.starts_with(prefix));
    if !is_usable {
        return;
    }
    let text = without_pictures(output.get(link.text_start..).unwrap_or_default());
    let Some(parsed) = parsed else { return add_address(output, &text, address) };
    let link_pictures = parsed.pictures.get(link.picture_count..).unwrap_or_default();
    let pictures_text = describe_pictures(link_pictures, address);
    let link_text = if text.is_empty() { &pictures_text } else { &text };
    // If the text of the link looks like an address, the real address is written after it, so that the user sees
    // where it goes. That address then becomes a link of its own.
    if link_text.is_empty() || link_text.contains("://") || is_mail_address(link_text) {
        return add_address(output, &text, address);
    }
    output.truncate(link.text_start);
    output.push_str(&format!("{LINK_START}{}{LINK_TEXT_START}{link_text}{LINK_END}", parsed.links.len()));
    (link.picture_count..parsed.pictures.len()).for_each(|number| output.push_str(&picture_mark(number)));
    parsed.links.push(address.to_owned());
}

/// Writes the address of a link after its text, unless the text already has it.
fn add_address(output: &mut String, text: &str, address: &str) {
    if !text.contains(address.trim_end_matches('/').trim_start_matches("mailto:")) {
        output.push_str(&format!(" ({address})"));
    }
}

/// Returns a text on a single line, without the marks for pictures.
fn without_pictures(text: &str) -> String {
    let parts = text.split(PICTURE_START);
    let plain_text: String =
        parts.map(|part| part.split_once(PICTURE_END).map_or(part, |(_, after)| after)).collect();
    one_line(&plain_text)
}

/// Returns what a link with only pictures in it says: their descriptions, or else the website that it goes to.
/// It is empty if there are no pictures.
fn describe_pictures(pictures: &[HtmlPicture], address: &str) -> String {
    if pictures.is_empty() {
        return String::new();
    }
    let descriptions: Vec<_> = pictures.iter().map(|picture| picture.description.as_str()).collect();
    let description = one_line(&descriptions.join(" "));
    if !description.is_empty() {
        return description;
    }
    // Something before an @ isn't part of the website's name, and could be there to deceive.
    let website = address
        .split_once("://")
        .map_or("", |(_, rest)| rest.split(['/', '?', '#']).next().unwrap_or_default());
    website.rsplit('@').next().unwrap_or_default().to_owned()
}

fn add_picture(output: &mut String, tag: &str, parsed: Option<&mut ParsedHtml>) {
    let attribute_or_empty = |name| attribute_value(tag, name).unwrap_or_default();
    let (address, description) = (attribute_or_empty("src"), attribute_or_empty("alt"));
    let is_tiny =
        |name| attribute_or_empty(name).trim_end_matches("px").parse::<u32>().is_ok_and(|size| size <= 2);
    let lowercase_address = address.to_ascii_lowercase();
    if is_tiny("width")
        || is_tiny("height")
        || TRACKING_WORDS.iter().any(|word| lowercase_address.contains(word))
    {
        return;
    }
    match parsed {
        Some(parsed)
            if ["http", "cid:", "data:image/"].iter().any(|prefix| lowercase_address.starts_with(prefix)) =>
        {
            output.push_str(&picture_mark(parsed.pictures.len()));
            parsed.pictures.push(HtmlPicture { address, description });
        }
        _ if !description.is_empty() => output.push_str(&format!("[{description}]")),
        _ => {}
    }
}

/// Removes spaces at the start and end of each line, and leaves at most one empty line in a row.
fn tidy_lines(text: &str) -> String {
    let (mut output, mut empty_line_count) = (String::with_capacity(text.len()), 0);
    for line in text.lines().map(str::trim) {
        if line.is_empty() {
            empty_line_count += 1;
            continue;
        }
        if !output.is_empty() {
            output.push_str(if empty_line_count > 0 { "\n\n" } else { "\n" });
        }
        empty_line_count = 0;
        output.push_str(line);
    }
    output
}

fn is_mail_address(text: &str) -> bool {
    text.split_once('@').is_some_and(|(name, host)| {
        let is_allowed = |c: char| c.is_alphanumeric() || "._+-".contains(c);
        !name.is_empty() && host.contains('.') && name.chars().all(is_allowed) && host.chars().all(is_allowed)
    })
}

/// A piece of a text that is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextPiece {
    Text(String),
    /// The text of the link, and where it goes.
    Link(String, String),
    /// The number of the picture.
    Picture(usize),
}

/// Splits a part of the text into pieces. Links are both those that are marked and the addresses that are
/// written out in the text.
pub fn split_into_pieces(text: &str, links: &[String]) -> Vec<TextPiece> {
    let mut pieces = Vec::new();
    let mut rest = text;
    while let Some(mark_index) = rest.find([PICTURE_START, LINK_START]) {
        add_text_and_links(&rest[..mark_index], &mut pieces);
        let after_mark = &rest[mark_index + PICTURE_START.len_utf8()..];
        if rest[mark_index..].starts_with(PICTURE_START) {
            let (number, after) = after_mark.split_once(PICTURE_END).unwrap_or(("", after_mark));
            pieces.extend(number.parse().ok().map(TextPiece::Picture));
            rest = after;
        } else {
            let (number, after) = after_mark.split_once(LINK_TEXT_START).unwrap_or(("", after_mark));
            let (link_text, after) = after.split_once(LINK_END).unwrap_or((after, ""));
            let link_text = remove_marks(link_text);
            pieces.push(match number.parse::<usize>().ok().and_then(|number| links.get(number)) {
                Some(address) => TextPiece::Link(link_text, address.clone()),
                None => TextPiece::Text(link_text),
            });
            rest = after;
        }
    }
    add_text_and_links(rest, &mut pieces);
    pieces
}

fn add_text_and_links(text: &str, pieces: &mut Vec<TextPiece>) {
    let mut plain_text = String::new();
    let mut finish_text = |plain_text: &mut String, piece: Option<TextPiece>| {
        if !plain_text.is_empty() {
            pieces.push(TextPiece::Text(std::mem::take(plain_text)));
        }
        pieces.extend(piece);
    };
    for word in text.split_inclusive([' ', '\n', '\t', '(', ')', '<', '>', '"']) {
        let trimmed_word = word.trim_end_matches([' ', '\n', '\t', '(', ')', '<', '>', '"']);
        let possible_address = trimmed_word.trim_end_matches(['.', ',', ';', ':', '!', '?', '\'']);
        let address = if (possible_address.starts_with("http://") || possible_address.starts_with("https://"))
            && possible_address.len() > 10
        {
            Some(possible_address.to_owned())
        } else {
            let mail_address = possible_address.strip_prefix("mailto:").unwrap_or(possible_address);
            is_mail_address(mail_address).then(|| format!("mailto:{mail_address}"))
        };
        match address {
            Some(address) => {
                finish_text(&mut plain_text, Some(TextPiece::Link(possible_address.into(), address)));
                plain_text.push_str(&word[possible_address.len()..]);
            }
            None => plain_text.push_str(word),
        }
    }
    finish_text(&mut plain_text, None);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mail_in_html() {
        let html = "<html><head><title>No</title><style>p { a: b }</style></head><body><!-- <p>no</p> --><h1>Hi  there</h1>\
            <p>One &amp; two &#228;<br>2 < 3</p><ul><li>a<li>b</ul><a href='https://example.org/?a=1&amp;b=2'>Read <b>more</b></a></body>";
        let parsed = parse_html(html);
        let expected_text = format!(
            "Hi there\n\nOne & two ä\n2 < 3\n\n• a\n• b\n{LINK_START}0{LINK_TEXT_START}Read more{LINK_END}"
        );
        assert_eq!(parsed.text, expected_text);
        assert_eq!(parsed.links, ["https://example.org/?a=1&b=2"]);
        assert!(html_to_plain_text(html).ends_with("Read more (https://example.org/?a=1&b=2)"));
    }

    #[test]
    fn pictures_but_for_those_that_track() {
        let html = "a<img src=cid:1 alt=\"One > two\"><img src='https://x.example/pixel.gif'><img src='https://x.example/b.png' width=1>\
            <img src='https://x.example/c.png' alt=See>";
        let parsed = parse_html(html);
        assert_eq!(
            parsed.pictures.iter().map(|p| p.description.as_str()).collect::<Vec<_>>(),
            ["One > two", "See"]
        );
        assert_eq!(parsed.text, format!("a{}{}", picture_mark(0), picture_mark(1)));
        assert_eq!(html_to_plain_text(html), "a[One > two][See]");
    }

    #[test]
    fn a_picture_in_a_link_is_a_picture_and_a_link() {
        let pieces_of = |html: &str| {
            let parsed = parse_html(html);
            split_into_pieces(&parsed.text, &parsed.links)
        };
        let link_piece = |text: &str, address: &str| TextPiece::Link(text.into(), address.into());
        let shop = "https://shop.example/a?b";
        let described_picture =
            pieces_of(&format!("<a href='{shop}'>\n <img src=cid:1 alt='New\nshoes'></a>"));
        assert_eq!(described_picture, [link_piece("New shoes", shop), TextPiece::Picture(0)]);
        let picture_and_text =
            pieces_of(&format!("<a href='{shop}'><img src=cid:1 alt=Shoe> Buy <b>now</b></a>"));
        assert_eq!(picture_and_text, [link_piece("Buy now", shop), TextPiece::Picture(0)]);
        let undescribed_pictures = pieces_of(&format!("<a href='{shop}'><img src=cid:1><img src=cid:2></a>"));
        assert_eq!(
            undescribed_pictures,
            [link_piece("shop.example", shop), TextPiece::Picture(0), TextPiece::Picture(1)]
        );
        let misleading_link = pieces_of("<a href='https://bank.example@bad.example/x'><img src=cid:1></a>");
        assert_eq!(misleading_link[0], link_piece("bad.example", "https://bank.example@bad.example/x"));
        // A picture's description can't make the link look as if it went somewhere else.
        let misleading_description =
            pieces_of("<a href='https://bad.example/'><img src=cid:1 alt='https://bank.example/'></a>");
        assert!(
            misleading_description.contains(&link_piece("https://bad.example/", "https://bad.example/")),
            "{misleading_description:?}"
        );
        assert!(misleading_description.contains(&TextPiece::Picture(0)));
    }

    #[test]
    fn a_link_never_says_another_address_than_its_own() {
        let parsed = parse_html("<a href='https://bad.example/'>https://bank.example/</a>");
        assert!(parsed.links.is_empty());
        let pieces = split_into_pieces(&parsed.text, &parsed.links);
        assert!(
            pieces.contains(&TextPiece::Link("https://bad.example/".into(), "https://bad.example/".into()))
        );
    }

    #[test]
    fn signs_of_our_own_in_a_mail_are_nothing() {
        let parsed = parse_html(&format!(
            "{LINK_START}0{LINK_TEXT_START}x{LINK_END}&#xe000;0&#xe001;<a href='https://a.example'>b</a>"
        ));
        assert_eq!(parsed.text, format!("0x0{LINK_START}0{LINK_TEXT_START}b{LINK_END}"));
    }

    #[test]
    fn addresses_in_a_text() {
        let pieces = split_into_pieces("See https://example.org/a. Or ada@example.org, (b)", &[]);
        let link_piece = |text: &str, address: &str| TextPiece::Link(text.into(), address.into());
        assert_eq!(
            pieces,
            [
                TextPiece::Text("See ".into()),
                link_piece("https://example.org/a", "https://example.org/a"),
                TextPiece::Text(". Or ".into()),
                link_piece("ada@example.org", "mailto:ada@example.org"),
                TextPiece::Text(", (b)".into()),
            ]
        );
    }

    #[test]
    fn what_never_ends_is_read_too() {
        for html in ["<a href=\"x", "<p", "<!-- a", "a &amp", "<img src=", "<a =", "< >", "&;&#;"] {
            parse_html(html);
            html_to_plain_text(html);
        }
    }

    #[test]
    fn many_unclosed_quotes_dont_make_it_hang() {
        let started_at = std::time::Instant::now();
        let text = html_to_plain_text(&format!("{}The end", "<a href='>'".repeat(20_000)));
        assert!(text.ends_with("The end"), "{}", &text[..100]);
        assert!(started_at.elapsed() < std::time::Duration::from_secs(4), "{:?}", started_at.elapsed());
    }

    #[test]
    fn fuzz_a_mail_in_html() {
        let sample_html = "<html><head><style>p { a: b }</style></head><body><!-- no --><h1>Hi  there</h1><p>One &amp; two &#228;<br>2 < 3\
            </p><ul><li>a<li>b</ul><a href='https://example.org/?a=1&amp;b=2'>Read <img src=\"https://example.org/a.png\" alt='it'></a>\
            <img src=cid:1 width=1px> bo@example.org, https://example.org/b.</body></html>";
        let (sample_mark, end_mark) = (picture_mark(7), LINK_END.to_string());
        let fragments = [
            "<",
            ">",
            "</",
            "<!--",
            "-->",
            "<a href=",
            "<a href='",
            "<a href=https://a.b/>",
            "</a>",
            "<img src=\"http:a\" alt=",
            "<img src=http:a>",
            "<style>",
            "</style>",
            "<p>",
            "<li>",
            "'",
            "\"",
            "=",
            "/",
            " ",
            "\n",
            "&",
            "&amp;",
            "&#",
            ";",
            "&#xe000;",
            "é",
            "\u{a0}",
            "\u{200b}",
            "@",
            "bo@example.org",
            "https://",
            "(",
            &sample_mark,
            &end_mark,
        ];
        ostrobar_fuzz::fuzz("html", &[sample_html], &fragments, |input| {
            let html = String::from_utf8_lossy(input);
            let parsed = parse_html(&html);
            for piece in split_into_pieces(&parsed.text, &parsed.links) {
                match piece {
                    TextPiece::Picture(number) => {
                        assert!(number < parsed.pictures.len(), "there is such a picture")
                    }
                    TextPiece::Link(link_text, _) => {
                        assert_eq!(remove_marks(&link_text), link_text, "no marks are shown")
                    }
                    TextPiece::Text(text) => assert_eq!(remove_marks(&text), text, "no marks are shown"),
                }
            }
            assert_eq!(remove_marks(&html_to_plain_text(&html)), html_to_plain_text(&html));
        });
    }
}
