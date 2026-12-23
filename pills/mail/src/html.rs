//! Turns the HTML of a mail into text with paragraphs and lists, and finds where its links go and where its
//! pictures are.
//!
//! Links and pictures are marked in the text with characters that nothing else uses. A picture is its number
//! between `PICTURE` and `PICTURES_END`, as [`picture`] writes it. A link is `LINK`, its number,
//! `LINKS_TEXT`, its text and `LINKS_END`.

use crate::model::one_line;
use mail_parser::decoders::html::add_html_token;

const PICTURE: char = '\u{e000}';
const PICTURES_END: char = '\u{e001}';
const LINK: char = '\u{e002}';
const LINKS_TEXT: char = '\u{e003}';
const LINKS_END: char = '\u{e004}';

/// The elements that have a line break before and after them.
const BLOCKS: [&str; 18] = [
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
const APART: [&str; 5] = ["p", "h1", "h2", "h3", "blockquote"];
/// The elements whose content isn't meant to be read.
const HIDDEN: [&str; 4] = ["script", "style", "head", "title"];
/// Words in the address of a picture that is only there to tell the sender that the mail has been read.
const TRACKS: [&str; 5] = ["track", "pixel", "beacon", "/open", "spacer"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub address: String,
    pub says: String,
}

#[derive(Debug, Default)]
pub struct Read {
    pub text: String,
    pub links: Vec<String>,
    pub pictures: Vec<Shown>,
}

/// Returns the mark for a picture.
pub fn picture(number: usize) -> String {
    format!("{PICTURE}{number}{PICTURES_END}")
}

/// Removes our own marks from a text that comes from outside.
pub fn clean(text: &str) -> String {
    text.chars().filter(|c| !(PICTURE..=LINKS_END).contains(c)).collect()
}

/// Reads a mail, with marks for its links and pictures.
pub fn read(html: &str) -> Read {
    let mut read = Read::default();
    walk(html, Some(&mut read));
    read
}

/// Reads a mail as plain text, to quote it in an answer. A link becomes "text (address)".
pub fn plain(html: &str) -> String {
    walk(html, None)
}

/// How many tags with a quote that is never closed a mail can have before quotes in tags are no longer looked
/// at. Each such tag means reading the rest of the mail, so a mail with many of them would make the pill hang.
const MOST_UNCLOSED: u32 = 20;

/// A link that has started but not ended yet.
struct Link {
    to: String,
    /// Where the link starts in the text.
    from: usize,
    /// How many pictures the mail had before the link.
    pictures: usize,
}

fn walk(html: &str, mut marked: Option<&mut Read>) -> String {
    let html = clean(html);
    let (mut out, mut hidden, mut link) = (String::new(), 0_u32, None::<Link>);
    let (mut rest, mut unclosed) = (html.as_str(), 0);
    while !rest.is_empty() {
        let Some((text, tag, after)) = next_tag(rest, &mut unclosed) else {
            if hidden == 0 {
                add_text(&mut out, rest);
            }
            break;
        };
        if hidden == 0 {
            add_text(&mut out, text);
        }
        rest = after;
        let (closes, tag) = tag.strip_prefix('/').map_or((false, tag), |tag| (true, tag));
        let name = tag.split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or_default();
        let name = name.to_ascii_lowercase();
        let name = name.as_str();
        if HIDDEN.contains(&name) {
            hidden = if closes { hidden.saturating_sub(1) } else { hidden + 1 };
        } else if hidden > 0 {
        } else if closes {
            match name {
                "a" => {
                    if let Some(link) = link.take() {
                        end_link(&mut out, &link, marked.as_deref_mut());
                    }
                }
                "li" => out.push('\n'),
                _ if BLOCKS.contains(&name) => out.push('\n'),
                _ => {}
            }
        } else {
            match name {
                "br" => out.push('\n'),
                "li" => out.push_str("\n• "),
                "td" | "th" => out.push_str("  "),
                "a" => {
                    let pictures = marked.as_ref().map_or(0, |read| read.pictures.len());
                    link = attribute(tag, "href").map(|to| Link { to, from: out.len(), pictures });
                }
                "img" => add_picture(&mut out, tag, marked.as_deref_mut()),
                _ if APART.contains(&name) => out.push_str("\n\n"),
                _ if BLOCKS.contains(&name) => out.push('\n'),
                _ => {}
            }
        }
    }
    let text = tidy(&out);
    match marked {
        Some(read) => {
            read.text = text;
            String::new()
        }
        None => text,
    }
}

/// Returns what comes before the next tag, the tag itself, and what comes after it. A comment is skipped, and
/// returned as the tag "!". `unclosed` counts the tags so far that have a quote that is never closed.
fn next_tag<'a>(html: &'a str, unclosed: &mut u32) -> Option<(&'a str, &'a str, &'a str)> {
    let mut from = 0;
    loop {
        let at = from + html[from..].find('<')?;
        let inside = &html[at + 1..];
        if let Some(comment) = inside.strip_prefix("!--") {
            let end = comment.find("-->").map_or(comment.len(), |end| end + 3);
            return Some((&html[..at], "!", &comment[end..]));
        }
        // In "2 < 3", the < doesn't start a tag.
        if inside.starts_with(|c: char| c.is_ascii_alphabetic() || "/!?".contains(c)) {
            let mut quote = None;
            let quotes_count = *unclosed < MOST_UNCLOSED;
            let end = inside.char_indices().find(|(_, c)| match (quote, c) {
                (None, '"' | '\'') if quotes_count => {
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
            *unclosed += u32::from(end.is_none());
            let end = end.map(|(end, _)| end).or_else(|| inside.find('>'))?;
            return Some((&html[..at], &inside[..end], &inside[end + 1..]));
        }
        from = at + 1;
    }
}

/// Returns the value of one of the tag's attributes.
fn attribute(tag: &str, wanted: &str) -> Option<String> {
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
        if name.eq_ignore_ascii_case(wanted) {
            return Some(decoded(value).trim().to_owned());
        }
        rest = after;
    }
}

/// Replaces codes such as "&amp;" with the characters they stand for.
fn decoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('&') {
        out.push_str(before);
        let end = after.find(|c: char| !c.is_ascii_alphanumeric() && c != '#').unwrap_or(after.len());
        if end == 0 || end > 32 || !after[end..].starts_with(';') {
            out.push('&');
            rest = after;
            continue;
        }
        let mut one = String::new();
        add_html_token(&mut one, format!("&{};", &after[..end]).as_bytes(), false);
        // The code may stand for one of the characters that we use as marks.
        out.push_str(&clean(&one));
        rest = &after[end + 1..];
    }
    out + rest
}

/// Adds a text. All white space in a row becomes a single space, as in HTML.
fn add_text(out: &mut String, text: &str) {
    let mut space = false;
    for c in decoded(text).chars() {
        if c.is_whitespace() && c != '\u{a0}' {
            space = true;
            continue;
        }
        if std::mem::take(&mut space) {
            out.push(' ');
        }
        // These characters can't be seen, and are only used to hide something in the text.
        if !matches!(c, '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}' | '\u{ad}' | '\u{34f}') {
            out.push(if c == '\u{a0}' { ' ' } else { c });
        }
    }
    if space {
        out.push(' ');
    }
}

/// Ends a link. Pictures in the link are put after it, so that they are shown as pictures. If the link has no
/// text of its own, it says what the pictures show, or which website it goes to.
fn end_link(out: &mut String, link: &Link, marked: Option<&mut Read>) {
    let to = link.to.as_str();
    let usable = ["http://", "https://", "mailto:"].iter().any(|start| to.starts_with(start));
    if !usable {
        return;
    }
    let text = without_pictures(out.get(link.from..).unwrap_or_default());
    let Some(read) = marked else { return add_address(out, &text, to) };
    let shown = read.pictures.get(link.pictures..).unwrap_or_default();
    let said = pictures_say(shown, to);
    let says = if text.is_empty() { &said } else { &text };
    // If the text of the link looks like an address, the real address is written after it, so that the user sees
    // where it goes. That address then becomes a link of its own.
    if says.is_empty() || says.contains("://") || is_address(says) {
        return add_address(out, &text, to);
    }
    out.truncate(link.from);
    out.push_str(&format!("{LINK}{}{LINKS_TEXT}{says}{LINKS_END}", read.links.len()));
    (link.pictures..read.pictures.len()).for_each(|number| out.push_str(&picture(number)));
    read.links.push(to.to_owned());
}

/// Writes the address of a link after its text, unless the text already has it.
fn add_address(out: &mut String, text: &str, to: &str) {
    if !text.contains(to.trim_end_matches('/').trim_start_matches("mailto:")) {
        out.push_str(&format!(" ({to})"));
    }
}

/// Returns a text on a single line, without the marks for pictures.
fn without_pictures(text: &str) -> String {
    let parts = text.split(PICTURE);
    let plain: String =
        parts.map(|part| part.split_once(PICTURES_END).map_or(part, |(_, after)| after)).collect();
    one_line(&plain)
}

/// Returns what a link with only pictures in it says: their descriptions, or else the website that it goes to.
/// It is empty if there are no pictures.
fn pictures_say(pictures: &[Shown], to: &str) -> String {
    if pictures.is_empty() {
        return String::new();
    }
    let says: Vec<_> = pictures.iter().map(|one| one.says.as_str()).collect();
    let says = one_line(&says.join(" "));
    if !says.is_empty() {
        return says;
    }
    // Something before an @ isn't part of the website's name, and could be there to deceive.
    let site =
        to.split_once("://").map_or("", |(_, rest)| rest.split(['/', '?', '#']).next().unwrap_or_default());
    site.rsplit('@').next().unwrap_or_default().to_owned()
}

fn add_picture(out: &mut String, tag: &str, marked: Option<&mut Read>) {
    let get = |name| attribute(tag, name).unwrap_or_default();
    let (address, says) = (get("src"), get("alt"));
    let tiny = |name| get(name).trim_end_matches("px").parse::<u32>().is_ok_and(|size| size <= 2);
    let low = address.to_ascii_lowercase();
    if tiny("width") || tiny("height") || TRACKS.iter().any(|one| low.contains(one)) {
        return;
    }
    match marked {
        Some(read) if ["http", "cid:", "data:image/"].iter().any(|start| low.starts_with(start)) => {
            out.push_str(&picture(read.pictures.len()));
            read.pictures.push(Shown { address, says });
        }
        _ if !says.is_empty() => out.push_str(&format!("[{says}]")),
        _ => {}
    }
}

/// Removes spaces at the start and end of each line, and leaves at most one empty line in a row.
fn tidy(text: &str) -> String {
    let (mut out, mut empty) = (String::with_capacity(text.len()), 0);
    for line in text.lines().map(str::trim) {
        if line.is_empty() {
            empty += 1;
            continue;
        }
        if !out.is_empty() {
            out.push_str(if empty > 0 { "\n\n" } else { "\n" });
        }
        empty = 0;
        out.push_str(line);
    }
    out
}

fn is_address(text: &str) -> bool {
    text.split_once('@').is_some_and(|(name, host)| {
        let sign = |c: char| c.is_alphanumeric() || "._+-".contains(c);
        !name.is_empty() && host.contains('.') && name.chars().all(sign) && host.chars().all(sign)
    })
}

/// A piece of a text that is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    Text(String),
    /// The text of the link, and where it goes.
    Link(String, String),
    /// The number of the picture.
    Picture(usize),
}

/// Splits a part of the text into pieces. Links are both those that are marked and the addresses that are
/// written out in the text.
pub fn pieces(text: &str, links: &[String]) -> Vec<Piece> {
    let mut all = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find([PICTURE, LINK]) {
        addresses(&rest[..at], &mut all);
        let marked = &rest[at + PICTURE.len_utf8()..];
        if rest[at..].starts_with(PICTURE) {
            let (number, after) = marked.split_once(PICTURES_END).unwrap_or(("", marked));
            all.extend(number.parse().ok().map(Piece::Picture));
            rest = after;
        } else {
            let (number, after) = marked.split_once(LINKS_TEXT).unwrap_or(("", marked));
            let (says, after) = after.split_once(LINKS_END).unwrap_or((after, ""));
            let says = clean(says);
            all.push(match number.parse::<usize>().ok().and_then(|number| links.get(number)) {
                Some(to) => Piece::Link(says, to.clone()),
                None => Piece::Text(says),
            });
            rest = after;
        }
    }
    addresses(rest, &mut all);
    all
}

fn addresses(text: &str, all: &mut Vec<Piece>) {
    let mut plain = String::new();
    let mut add = |plain: &mut String, piece: Option<Piece>| {
        if !plain.is_empty() {
            all.push(Piece::Text(std::mem::take(plain)));
        }
        all.extend(piece);
    };
    for word in text.split_inclusive([' ', '\n', '\t', '(', ')', '<', '>', '"']) {
        let end = word.trim_end_matches([' ', '\n', '\t', '(', ')', '<', '>', '"']);
        let bare = end.trim_end_matches(['.', ',', ';', ':', '!', '?', '\'']);
        let to = if (bare.starts_with("http://") || bare.starts_with("https://")) && bare.len() > 10 {
            Some(bare.to_owned())
        } else {
            let name = bare.strip_prefix("mailto:").unwrap_or(bare);
            is_address(name).then(|| format!("mailto:{name}"))
        };
        match to {
            Some(to) => {
                add(&mut plain, Some(Piece::Link(bare.into(), to)));
                plain.push_str(&word[bare.len()..]);
            }
            None => plain.push_str(word),
        }
    }
    add(&mut plain, None);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mail_in_html() {
        let html = "<html><head><title>No</title><style>p { a: b }</style></head><body><!-- <p>no</p> --><h1>Hi  there</h1>\
            <p>One &amp; two &#228;<br>2 < 3</p><ul><li>a<li>b</ul><a href='https://example.org/?a=1&amp;b=2'>Read <b>more</b></a></body>";
        let read = read(html);
        let text =
            format!("Hi there\n\nOne & two ä\n2 < 3\n\n• a\n• b\n{LINK}0{LINKS_TEXT}Read more{LINKS_END}");
        assert_eq!(read.text, text);
        assert_eq!(read.links, ["https://example.org/?a=1&b=2"]);
        assert!(plain(html).ends_with("Read more (https://example.org/?a=1&b=2)"));
    }

    #[test]
    fn pictures_but_for_those_that_track() {
        let html = "a<img src=cid:1 alt=\"One > two\"><img src='https://x.example/pixel.gif'><img src='https://x.example/b.png' width=1>\
            <img src='https://x.example/c.png' alt=See>";
        let read = read(html);
        assert_eq!(read.pictures.iter().map(|p| p.says.as_str()).collect::<Vec<_>>(), ["One > two", "See"]);
        assert_eq!(read.text, format!("a{}{}", picture(0), picture(1)));
        assert_eq!(plain(html), "a[One > two][See]");
    }

    #[test]
    fn a_picture_in_a_link_is_a_picture_and_a_link() {
        let shown = |html: &str| {
            let read = read(html);
            pieces(&read.text, &read.links)
        };
        let link = |says: &str, to: &str| Piece::Link(says.into(), to.into());
        let shop = "https://shop.example/a?b";
        let says = shown(&format!("<a href='{shop}'>\n <img src=cid:1 alt='New\nshoes'></a>"));
        assert_eq!(says, [link("New shoes", shop), Piece::Picture(0)]);
        let text = shown(&format!("<a href='{shop}'><img src=cid:1 alt=Shoe> Buy <b>now</b></a>"));
        assert_eq!(text, [link("Buy now", shop), Piece::Picture(0)]);
        let nothing = shown(&format!("<a href='{shop}'><img src=cid:1><img src=cid:2></a>"));
        assert_eq!(nothing, [link("shop.example", shop), Piece::Picture(0), Piece::Picture(1)]);
        let bank = shown("<a href='https://bank.example@bad.example/x'><img src=cid:1></a>");
        assert_eq!(bank[0], link("bad.example", "https://bank.example@bad.example/x"));
        // A picture's description can't make the link look as if it went somewhere else.
        let lies = shown("<a href='https://bad.example/'><img src=cid:1 alt='https://bank.example/'></a>");
        assert!(lies.contains(&link("https://bad.example/", "https://bad.example/")), "{lies:?}");
        assert!(lies.contains(&Piece::Picture(0)));
    }

    #[test]
    fn a_link_never_says_another_address_than_its_own() {
        let read = read("<a href='https://bad.example/'>https://bank.example/</a>");
        assert!(read.links.is_empty());
        let pieces = pieces(&read.text, &read.links);
        assert!(pieces.contains(&Piece::Link("https://bad.example/".into(), "https://bad.example/".into())));
    }

    #[test]
    fn signs_of_our_own_in_a_mail_are_nothing() {
        let read = read(&format!(
            "{LINK}0{LINKS_TEXT}x{LINKS_END}&#xe000;0&#xe001;<a href='https://a.example'>b</a>"
        ));
        assert_eq!(read.text, format!("0x0{LINK}0{LINKS_TEXT}b{LINKS_END}"));
    }

    #[test]
    fn addresses_in_a_text() {
        let pieces = pieces("See https://example.org/a. Or ada@example.org, (b)", &[]);
        let link = |says: &str, to: &str| Piece::Link(says.into(), to.into());
        assert_eq!(
            pieces,
            [
                Piece::Text("See ".into()),
                link("https://example.org/a", "https://example.org/a"),
                Piece::Text(". Or ".into()),
                link("ada@example.org", "mailto:ada@example.org"),
                Piece::Text(", (b)".into()),
            ]
        );
    }

    #[test]
    fn what_never_ends_is_read_too() {
        for html in ["<a href=\"x", "<p", "<!-- a", "a &amp", "<img src=", "<a =", "< >", "&;&#;"] {
            read(html);
            plain(html);
        }
    }

    #[test]
    fn many_unclosed_quotes_dont_make_it_hang() {
        let began = std::time::Instant::now();
        let text = plain(&format!("{}The end", "<a href='>'".repeat(20_000)));
        assert!(text.ends_with("The end"), "{}", &text[..100]);
        assert!(began.elapsed() < std::time::Duration::from_secs(4), "{:?}", began.elapsed());
    }

    #[test]
    fn fuzz_a_mail_in_html() {
        let one = "<html><head><style>p { a: b }</style></head><body><!-- no --><h1>Hi  there</h1><p>One &amp; two &#228;<br>2 < 3\
            </p><ul><li>a<li>b</ul><a href='https://example.org/?a=1&amp;b=2'>Read <img src=\"https://example.org/a.png\" alt='it'></a>\
            <img src=cid:1 width=1px> bo@example.org, https://example.org/b.</body></html>";
        let (mark, end) = (picture(7), LINKS_END.to_string());
        let words = [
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
            &mark,
            &end,
        ];
        ostrobar_fuzz::fuzz("html", &[one], &words, |input| {
            let html = String::from_utf8_lossy(input);
            let read = read(&html);
            for piece in pieces(&read.text, &read.links) {
                match piece {
                    Piece::Picture(number) => {
                        assert!(number < read.pictures.len(), "there is such a picture")
                    }
                    Piece::Link(says, _) => assert_eq!(clean(&says), says, "no marks are shown"),
                    Piece::Text(text) => assert_eq!(clean(&text), text, "no marks are shown"),
                }
            }
            assert_eq!(clean(&plain(&html)), plain(&html));
        });
    }
}
