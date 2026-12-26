//! The clipboard history, which `cliphist` keeps. It is read when its tab opens, and the pill never keeps it
//! afterwards.

use gdk_pixbuf::{Pixbuf, gio::Cancellable, gio::MemoryInputStream, glib::Bytes};
use ostrobar_pill::{TemporaryFolder, launch};
use std::{
    collections::HashMap,
    fs,
    io::{self, Write},
    path::PathBuf,
    process::{Command, Stdio},
};

/// How many of the newest pictures are shown as pictures.
const MAX_PICTURES: usize = 24;
/// The largest width and height of such a picture, in pixels.
const MAX_PICTURE_SIZE: (i32, i32) = (184, 104);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clip {
    pub id: String,
    pub text: String,
    /// The entry is a picture.
    pub is_picture: bool,
    /// The entry looks like a password. It is shown as dots and can't be found by searching, because a match
    /// would reveal what it contains.
    pub is_secret: bool,
    /// The whole line from `cliphist`, which is needed to delete the entry.
    list_line: String,
}

#[cfg(test)]
impl Clip {
    pub fn with_text(text: &str) -> Self {
        let list_line = format!("1\t{text}");
        Self { id: "1".into(), text: text.into(), is_picture: false, is_secret: false, list_line }
    }
}

/// Returns the entries, with the newest first. Returns nothing if `cliphist` isn't installed.
pub fn read_history() -> Vec<Clip> {
    match Command::new("cliphist").arg("list").stdin(Stdio::null()).output() {
        // `cliphist` fails if nothing has ever been copied. The output is then empty, so the failure doesn't
        // matter.
        Ok(output) => parse_list(&String::from_utf8_lossy(&output.stdout)),
        Err(e) => {
            eprintln!("cliphist: {e}");
            Vec::new()
        }
    }
}

fn parse_list(list: &str) -> Vec<Clip> {
    let parse_line = |list_line: &str| {
        let (id, content) = list_line.split_once('\t')?;
        let picture_text = describe_picture(content);
        Some(Clip {
            id: id.into(),
            is_secret: picture_text.is_none() && is_probably_secret(content),
            text: picture_text.clone().unwrap_or_else(|| content.into()),
            is_picture: picture_text.is_some(),
            list_line: list_line.into(),
        })
    };
    list.lines().filter_map(parse_line).collect()
}

/// Turns "[[ binary data 12 KiB png 640x480 ]]" into "png 640×480". Returns None if the text doesn't describe
/// a picture.
fn describe_picture(content: &str) -> Option<String> {
    let details = content.strip_prefix("[[ binary data ")?.strip_suffix(" ]]")?;
    let mut words = details.rsplit(' ');
    let (dimensions, file_type) = (words.next()?, words.next()?);
    let is_known_type = ["png", "jpg", "jpeg", "webp", "gif", "bmp"].contains(&file_type);
    (is_known_type && dimensions.contains('x'))
        .then(|| format!("{file_type} {}", dimensions.replace('x', "×")))
}

/// Returns the entries that contain all the typed words.
pub fn find_matches<'a>(clips: &'a [Clip], typed_text: &str) -> Vec<&'a Clip> {
    let words: Vec<String> = typed_text.to_lowercase().split_whitespace().map(Into::into).collect();
    let is_match = |clip: &&Clip| {
        let text = clip.text.to_lowercase();
        words.is_empty() || !clip.is_secret && words.iter().all(|word| text.contains(word))
    };
    clips.iter().filter(is_match).collect()
}

/// Whether a text looks like a password, a key or a token.
///
/// It does if it has one of the known beginnings. It also does if it is a single word of 10 to 128 characters
/// that looks generated: it has digits and at least three kinds of characters, and the kind changes at least
/// at every other character. Web and mail addresses, paths, version numbers and hashes don't count.
fn is_probably_secret(text: &str) -> bool {
    let text = text.trim();
    let character_count = text.chars().count();
    if !(8..=4096).contains(&character_count) {
        return false;
    }
    if text.split("-----BEGIN ").skip(1).any(|rest| {
        let key_name = rest.split("-----").next().unwrap_or_default();
        key_name.ends_with("PRIVATE KEY") && key_name.chars().all(|c| c.is_ascii_uppercase() || c == ' ')
    }) {
        return true;
    }
    if text.contains(char::is_whitespace) || character_count > 128 {
        return false;
    }
    let is_amazon_key =
        |rest: &str| rest.chars().take_while(|c| c.is_ascii_digit() || c.is_ascii_uppercase()).count() >= 12;
    let token_prefixes = ["ghp_", "gho_", "github_pat_", "glpat-", "sk-", "xoxa-", "xoxb-", "xoxp-", "xoxr-"];
    let is_web_token = text.starts_with("eyJ") && text.matches('.').count() >= 2;
    if token_prefixes.iter().any(|prefix| text.starts_with(prefix))
        || text.strip_prefix("AKIA").is_some_and(is_amazon_key)
        || is_web_token
    {
        return true;
    }
    let lowercase = text.to_lowercase();
    let is_mail_address =
        text.split_once('@').is_some_and(|(_, host)| !host.contains('@') && host.contains('.'));
    if lowercase.contains("://")
        || lowercase.starts_with(['~', '/', '.'])
        || lowercase.starts_with("www.")
        || is_mail_address
    {
        return false;
    }
    let is_hash = text.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
    let mut version_parts = lowercase.strip_prefix('v').unwrap_or(&lowercase).split('.');
    let is_version =
        version_parts.next().is_some_and(|part| !part.is_empty() && part.bytes().all(|c| c.is_ascii_digit()))
            && version_parts.next().is_some_and(|part| part.starts_with(|c: char| c.is_ascii_digit()));
    if is_hash || is_version {
        return false;
    }
    let character_kind = |c: char| match c {
        _ if c.is_lowercase() => 0,
        _ if c.is_uppercase() => 1,
        _ if c.is_ascii_digit() => 2,
        _ => 3,
    };
    let character_kinds: Vec<usize> = text.chars().map(character_kind).collect();
    let change_count = character_kinds.windows(2).filter(|pair| pair[0] != pair[1]).count();
    let different_kinds = (0..4).filter(|kind| character_kinds.contains(kind)).count();
    character_count >= 10
        && character_kinds.contains(&2)
        && different_kinds >= 3
        && change_count * 2 >= character_count
}

impl Clip {
    /// Copies the entry to the clipboard again, exactly as it was.
    pub fn copy(&self) {
        launch(&["sh", "-c", "cliphist decode \"$1\" | wl-copy", "sh", &self.id]);
    }

    pub fn delete(&self) {
        let run_delete = || -> io::Result<()> {
            let mut child = Command::new("cliphist").arg("delete").stdin(Stdio::piped()).spawn()?;
            if let Some(mut input) = child.stdin.take() {
                writeln!(input, "{}", self.list_line)?;
            }
            child.wait().map(drop)
        };
        run_delete().unwrap_or_else(|e| eprintln!("cliphist: {e}"));
    }

    /// Returns the picture as a small PNG. Large pictures would slow down the bar.
    fn small_picture(&self) -> io::Result<Vec<u8>> {
        let output = Command::new("cliphist").args(["decode", &self.id]).stdin(Stdio::null()).output()?;
        let stream = MemoryInputStream::from_bytes(&Bytes::from_owned(output.stdout));
        let (width, height) = MAX_PICTURE_SIZE;
        let pixbuf = Pixbuf::from_stream_at_scale(&stream, width, height, true, Cancellable::NONE);
        pixbuf.and_then(|pixbuf| pixbuf.save_to_bufferv("png", &[])).map_err(io::Error::other)
    }
}

/// Makes small files of the newest pictures. Returns the files by the ids of their entries. `opening_count` is the
/// number of times that the card has been opened, and makes the file names unique.
pub fn save_pictures(
    clips: &[Clip],
    runtime_folder: &TemporaryFolder,
    opening_count: u64,
) -> HashMap<String, PathBuf> {
    let newest = clips.iter().filter(|clip| clip.is_picture).take(MAX_PICTURES);
    let saved_files = newest.filter_map(|clip| {
        let file_name = format!("{opening_count}-{}.png", clip.id);
        let result =
            clip.small_picture().and_then(|png| runtime_folder.save(&file_name, |path| fs::write(path, png)));
        let file = result.inspect_err(|e| eprintln!("a picture of the clipboard's: {e}")).ok()?;
        Some((clip.id.clone(), file))
    });
    saved_files.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passwords_are_recognized() {
        for secret in [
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
            assert!(is_probably_secret(secret), "{secret}");
        }
        for text in [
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
            assert!(!is_probably_secret(text), "{text}");
        }
    }

    #[test]
    fn the_history_is_read_and_searched() {
        let clips =
            parse_list("3\t[[ binary data 12 KiB png 640x480 ]]\n2\taX9!kd83Lm2q\n1\tHello there world\nbad");
        assert_eq!(
            clips.iter().map(|clip| clip.text.as_str()).collect::<Vec<_>>(),
            ["png 640×480", "aX9!kd83Lm2q", "Hello there world"]
        );
        assert!(clips[0].is_picture && clips[1].is_secret && !clips[2].is_secret);
        let find_ids = |typed_text: &str| {
            find_matches(&clips, typed_text).iter().map(|clip| clip.id.as_str()).collect::<String>()
        };
        assert_eq!(
            (find_ids(""), find_ids("world hello"), find_ids("kd83")),
            ("321".into(), "1".into(), String::new())
        );
    }
}
