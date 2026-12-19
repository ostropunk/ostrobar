//! A mail's HTML as text: paragraphs, lists, where its links go and where its pictures are.
//!
//! Links and pictures are marked in the text with signs nothing else uses: `[picture]` a number between two, and a
//! link's number and text between three.

use mail_parser::decoders::html::add_html_token;

const PICTURE: char = '\u{e000}';
const PICTURES_END: char = '\u{e001}';
const LINK: char = '\u{e002}';
const LINKS_TEXT: char = '\u{e003}';
const LINKS_END: char = '\u{e004}';

/// A new line before and after.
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
/// An empty one before.
const APART: [&str; 5] = ["p", "h1", "h2", "h3", "blockquote"];
/// What's in them isn't for reading.
const HIDDEN: [&str; 4] = ["script", "style", "head", "title"];
/// What a picture that only tells that the mail is read has in its address.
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

/// The mark of a picture.
pub fn picture(number: usize) -> String {
    format!("{PICTURE}{number}{PICTURES_END}")
}

/// A text without the signs that are ours.
pub fn clean(text: &str) -> String {
    text.chars().filter(|c| !(PICTURE..=LINKS_END).contains(c)).collect()
}

/// Links and pictures are marked.
pub fn read(html: &str) -> Read {
    let mut read = Read::default();
    walk(html, Some(&mut read));
    read
}

/// As it's quoted in an answer: a link is "text (address)".
pub fn plain(html: &str) -> String {
    walk(html, None)
}

fn walk(html: &str, mut marked: Option<&mut Read>) -> String {
    let html = clean(html);
    let (mut out, mut hidden, mut link) = (String::new(), 0_u32, None::<(String, usize)>);
    let mut rest = html.as_str();
    while !rest.is_empty() {
        let Some((text, tag, after)) = next_tag(rest) else {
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
                    if let Some((to, from)) = link.take() {
                        end_link(&mut out, &to, from, marked.as_deref_mut());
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
                "a" => link = attribute(tag, "href").map(|to| (to, out.len())),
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

/// What's before the next tag, the tag, and what's after it. A comment is passed by.
fn next_tag(html: &str) -> Option<(&str, &str, &str)> {
    let mut from = 0;
    loop {
        let at = from + html[from..].find('<')?;
        let inside = &html[at + 1..];
        if let Some(comment) = inside.strip_prefix("!--") {
            let end = comment.find("-->").map_or(comment.len(), |end| end + 3);
            return Some((&html[..at], "!", &comment[end..]));
        }
        // ("2 < 3" isn't a tag)
        if inside.starts_with(|c: char| c.is_ascii_alphabetic() || "/!?".contains(c)) {
            let mut quote = None;
            let end = inside.char_indices().find(|(_, c)| match (quote, c) {
                (None, '"' | '\'') => {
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
            // (a quote that never ends: up to the first that would end it)
            let end = end.map(|(end, _)| end).or_else(|| inside.find('>'))?;
            return Some((&html[..at], &inside[..end], &inside[end + 1..]));
        }
        from = at + 1;
    }
}

/// One of a tag's, by its name.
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
            // (one without a value)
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

/// With its "&amp;" and the like as what they stand for.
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
        // (it may stand for one of our own signs)
        out.push_str(&clean(&one));
        rest = &after[end + 1..];
    }
    out + rest
}

/// Its white space is only between words.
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
        // (marks that only hide something in the text)
        if !matches!(c, '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}' | '\u{ad}' | '\u{34f}') {
            out.push(if c == '\u{a0}' { ' ' } else { c });
        }
    }
    if space {
        out.push(' ');
    }
}

fn end_link(out: &mut String, to: &str, from: usize, marked: Option<&mut Read>) {
    let usable = ["http://", "https://", "mailto:"].iter().any(|start| to.starts_with(start));
    let text = out.get(from..).unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ");
    if !usable {
        return;
    }
    match marked {
        // (a text that's itself an address shows where it really goes: it's made a link of its own)
        Some(read) if !text.is_empty() && !text.contains("://") && !is_address(&text) => {
            out.truncate(from);
            out.push_str(&format!("{LINK}{}{LINKS_TEXT}{text}{LINKS_END}", read.links.len()));
            read.links.push(to.to_owned());
        }
        _ => {
            if !text.contains(to.trim_end_matches('/').trim_start_matches("mailto:")) {
                out.push_str(&format!(" ({to})"));
            }
        }
    }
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

/// No space at a line's ends, and at most one empty line.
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

/// A piece of a text to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    Text(String),
    /// What it says, and where it goes.
    Link(String, String),
    /// Its number.
    Picture(usize),
}

/// A part of the text in pieces: the marked links and pictures, and the addresses that are written out in it.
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
}
