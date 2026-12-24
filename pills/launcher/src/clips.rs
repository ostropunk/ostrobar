//! The clipboard history, which `cliphist` keeps. It is read when its tab opens, and the pill never keeps it
//! afterwards.

use gdk_pixbuf::{Pixbuf, gio::Cancellable, gio::MemoryInputStream, glib::Bytes};
use ostrobar_pill::{RuntimeFolder, launch};
use std::{
    collections::HashMap,
    fs,
    io::{self, Write},
    path::PathBuf,
    process::{Command, Stdio},
};

/// How many of the newest pictures are shown as pictures.
const PICTURES: usize = 24;
/// The largest width and height of such a picture, in pixels.
const PICTURE: (i32, i32) = (184, 104);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clip {
    pub id: String,
    pub text: String,
    /// The entry is a picture.
    pub picture: bool,
    /// The entry looks like a password. It is shown as dots and can't be found by searching, because a match
    /// would reveal what it contains.
    pub secret: bool,
    /// The whole line from `cliphist`, which is needed to delete the entry.
    line: String,
}

/// Returns the entries, with the newest first. Returns nothing if `cliphist` isn't installed.
pub fn all() -> Vec<Clip> {
    match Command::new("cliphist").arg("list").stdin(Stdio::null()).output() {
        // `cliphist` fails if nothing has ever been copied. The output is then empty, so the failure doesn't
        // matter.
        Ok(out) => read(&String::from_utf8_lossy(&out.stdout)),
        Err(e) => {
            eprintln!("cliphist: {e}");
            Vec::new()
        }
    }
}

fn read(list: &str) -> Vec<Clip> {
    let one = |line: &str| {
        let (id, body) = line.split_once('\t')?;
        let picture = picture(body);
        Some(Clip {
            id: id.into(),
            secret: picture.is_none() && looks_secret(body),
            text: picture.clone().unwrap_or_else(|| body.into()),
            picture: picture.is_some(),
            line: line.into(),
        })
    };
    list.lines().filter_map(one).collect()
}

/// Turns "[[ binary data 12 KiB png 640x480 ]]" into "png 640×480". Returns None if the text doesn't describe
/// a picture.
fn picture(body: &str) -> Option<String> {
    let inside = body.strip_prefix("[[ binary data ")?.strip_suffix(" ]]")?;
    let mut words = inside.rsplit(' ');
    let (size, kind) = (words.next()?, words.next()?);
    let known = ["png", "jpg", "jpeg", "webp", "gif", "bmp"].contains(&kind);
    (known && size.contains('x')).then(|| format!("{kind} {}", size.replace('x', "×")))
}

/// Returns the entries that contain all the typed words.
pub fn find<'a>(all: &'a [Clip], typed: &str) -> Vec<&'a Clip> {
    let words: Vec<String> = typed.to_lowercase().split_whitespace().map(Into::into).collect();
    let fits = |clip: &&Clip| {
        let text = clip.text.to_lowercase();
        words.is_empty() || !clip.secret && words.iter().all(|word| text.contains(word))
    };
    all.iter().filter(fits).collect()
}

/// Whether a text looks like a password, a key or a token.
///
/// It does if it has one of the known beginnings. It also does if it is a single word of 10 to 128 characters
/// that looks generated: it has digits and at least three kinds of characters, and the kind changes at least
/// at every other character. Web and mail addresses, paths, version numbers and hashes don't count.
fn looks_secret(text: &str) -> bool {
    let text = text.trim();
    let count = text.chars().count();
    if !(8..=4096).contains(&count) {
        return false;
    }
    if text.split("-----BEGIN ").skip(1).any(|after| {
        let name = after.split("-----").next().unwrap_or_default();
        name.ends_with("PRIVATE KEY") && name.chars().all(|c| c.is_ascii_uppercase() || c == ' ')
    }) {
        return true;
    }
    if text.contains(char::is_whitespace) || count > 128 {
        return false;
    }
    let amazon =
        |rest: &str| rest.chars().take_while(|c| c.is_ascii_digit() || c.is_ascii_uppercase()).count() >= 12;
    let token = ["ghp_", "gho_", "github_pat_", "glpat-", "sk-", "xoxa-", "xoxb-", "xoxp-", "xoxr-"];
    let web_token = text.starts_with("eyJ") && text.matches('.').count() >= 2;
    if token.iter().any(|start| text.starts_with(start))
        || text.strip_prefix("AKIA").is_some_and(amazon)
        || web_token
    {
        return true;
    }
    let low = text.to_lowercase();
    let mail = text.split_once('@').is_some_and(|(_, host)| !host.contains('@') && host.contains('.'));
    if low.contains("://") || low.starts_with(['~', '/', '.']) || low.starts_with("www.") || mail {
        return false;
    }
    let hash = text.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
    let mut numbers = low.strip_prefix('v').unwrap_or(&low).split('.');
    let version = numbers.next().is_some_and(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()))
        && numbers.next().is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit()));
    if hash || version {
        return false;
    }
    let kind = |c: char| match c {
        _ if c.is_lowercase() => 0,
        _ if c.is_uppercase() => 1,
        _ if c.is_ascii_digit() => 2,
        _ => 3,
    };
    let kinds: Vec<usize> = text.chars().map(kind).collect();
    let changes = kinds.windows(2).filter(|two| two[0] != two[1]).count();
    let different = (0..4).filter(|kind| kinds.contains(kind)).count();
    count >= 10 && kinds.contains(&2) && different >= 3 && changes * 2 >= count
}

impl Clip {
    /// Copies the entry to the clipboard again, exactly as it was.
    pub fn copy(&self) {
        launch(&["sh", "-c", "cliphist decode \"$1\" | wl-copy", "sh", &self.id]);
    }

    pub fn delete(&self) {
        let delete = || -> io::Result<()> {
            let mut child = Command::new("cliphist").arg("delete").stdin(Stdio::piped()).spawn()?;
            if let Some(mut to) = child.stdin.take() {
                writeln!(to, "{}", self.line)?;
            }
            child.wait().map(drop)
        };
        delete().unwrap_or_else(|e| eprintln!("cliphist: {e}"));
    }

    /// Returns the picture as a small PNG. Large pictures would slow down the bar.
    fn small(&self) -> io::Result<Vec<u8>> {
        let out = Command::new("cliphist").args(["decode", &self.id]).stdin(Stdio::null()).output()?;
        let from = MemoryInputStream::from_bytes(&Bytes::from_owned(out.stdout));
        let (width, height) = PICTURE;
        let small = Pixbuf::from_stream_at_scale(&from, width, height, true, Cancellable::NONE);
        small.and_then(|small| small.save_to_bufferv("png", &[])).map_err(io::Error::other)
    }
}

/// Makes small files of the newest pictures. Returns the files by the ids of their entries. `opening` is the
/// number of times that the card has been opened, and makes the file names unique.
pub fn pictures(clips: &[Clip], shelf: &RuntimeFolder, opening: u64) -> HashMap<String, PathBuf> {
    let newest = clips.iter().filter(|clip| clip.picture).take(PICTURES);
    let made = newest.filter_map(|clip| {
        let name = format!("{opening}-{}.png", clip.id);
        let made = clip.small().and_then(|small| shelf.save(&name, |path| fs::write(path, small)));
        let made = made.inspect_err(|e| eprintln!("a picture of the clipboard's: {e}")).ok()?;
        Some((clip.id.clone(), made))
    });
    made.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_looks_like_a_password() {
        for hidden in [
            "Tr0ub4dor&3xyz",
            "aX9!kd83Lm2q",
            "k7#Pq2vX9mL!",
            "8fG2kL9pQ3rT",
            "x7$Mn4@pZ1&w",
            "ghp_abcdefghijklmnopqrstuvwxyz0123456789",
            "sk-proj-abc123DEF456",
            "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.abc",
            "-----BEGIN OPENSSH PRIVATE KEY-----\nabc",
        ] {
            assert!(looks_secret(hidden), "{hidden}");
        }
        for shown in [
            "https://example.com/Path?x=1&Y=2",
            "~/Bilder/Wall-2026.png",
            "someone@example.com",
            "Hej! Ses kl 18.",
            "ostrobar",
            "Kommendören",
            "Señortime!",
            "2026-11-26",
            "123456",
            "+46701234567",
            "QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1",
            "git commit -m Fix",
            "MyVariableName2",
            "Base64Encoder",
            "0a0445e7-0ddc-44d0-8311-8e898d22d26e",
            "1ceb7cb",
            "Python3.14",
            "v0.1.0-rc2",
            "AB-123-CD",
            "SE4550000000058398257466",
        ] {
            assert!(!looks_secret(shown), "{shown}");
        }
    }

    #[test]
    fn the_list() {
        let all = read("3\t[[ binary data 12 KiB png 640x480 ]]\n2\taX9!kd83Lm2q\n1\tHello there world\nbad");
        assert_eq!(
            all.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(),
            ["png 640×480", "aX9!kd83Lm2q", "Hello there world"]
        );
        assert!(all[0].picture && all[1].secret && !all[2].secret);
        let ids = |typed: &str| find(&all, typed).iter().map(|c| c.id.as_str()).collect::<String>();
        assert_eq!((ids(""), ids("world hello"), ids("kd83")), ("321".into(), "1".into(), String::new()));
    }
}
