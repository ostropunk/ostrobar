//! Tests the rules in docs/developing.md that can be checked by reading the files.

#![allow(clippy::unwrap_used)]

use ostrobar_core::text;
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

/// The crates of the bar itself, which must not name any pill. The setup program may do that, so it isn't
/// listed.
const THE_BARS: [&str; 4] = ["bar", "compositor", "core", "protocol"];
/// The places where the name of a pill is a word for something else. Each has the file and the text in it.
const OTHER_MEANINGS: [(&str, &str); 16] = [
    // A question that pills answer, and a condition for automations.
    ("bar/src/app/automations.rs", r#"has(&["weather""#),
    ("bar/src/app/automations.rs", r#"(WEATHER, "weather""#),
    ("core/src/automations.rs", r#"asked("weather")"#),
    // Keys in the config and in the configs of pills.
    ("core/src/about.rs", r#"get("settings")"#),
    ("core/src/about.rs", r#"comments(&text, "settings")"#),
    ("core/src/pills.rs", r#"get("settings")"#),
    ("core/src/entries.rs", r#"get("settings")"#),
    ("core/src/catalogue.rs", r#"get("system")"#),
    ("core/src/clock.rs", r#"get("clock")"#),
    ("core/src/formats.rs", r#""clock": clock"#),
    // Something that a pill that manages the bar can ask for.
    ("core/src/manage.rs", r#""settings" =>"#),
    // A mouse button.
    ("protocol/src/simple.rs", r#""button": button"#),
    // Hyprland's own words.
    ("compositor/src/binds.rs", r#"text(one, "submap")"#),
    ("compositor/src/hyprland.rs", r#"json("workspaces")"#),
    ("compositor/src/hyprland.rs", r#"ask("submap")"#),
    ("compositor/src/hyprland.rs", r#""submap" =>"#),
];

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

fn folders(of: &str) -> Vec<PathBuf> {
    let all = fs::read_dir(repo().join(of)).unwrap().flatten().map(|one| one.path());
    all.filter(|path| path.is_dir()).collect()
}

fn packages() -> Vec<PathBuf> {
    [folders("pills"), folders("crates")].concat()
}

/// Returns every Rust file in a folder and its subfolders, without lines that are comments and without the
/// tests at the end.
fn code(folder: &Path) -> Vec<(PathBuf, String)> {
    let mut all = Vec::new();
    for path in fs::read_dir(folder).into_iter().flatten().flatten().map(|one| one.path()) {
        if path.is_dir() {
            all.extend(code(&path));
        } else if path.extension().is_some_and(|end| end == "rs") {
            let text = fs::read_to_string(&path).unwrap();
            let text = text.split("#[cfg(test)]").next().unwrap_or_default();
            let lines = text.lines().filter(|line| !line.trim_start().starts_with("//"));
            all.push((path, lines.collect::<Vec<_>>().join("\n")));
        }
    }
    all
}

#[test]
fn nothing_is_built_on_a_pill() {
    let manifest = |folder: &PathBuf| fs::read_to_string(folder.join("Cargo.toml")).ok();
    let package = |text: String| Some(text.split_once("name = \"")?.1.split_once('"')?.0.to_owned());
    let pills: Vec<_> = folders("pills").iter().filter_map(manifest).filter_map(package).collect();
    assert!(pills.len() > 20, "{pills:?}");
    for folder in packages() {
        for line in manifest(&folder).iter().flat_map(|text| text.lines()) {
            let needs = line.split(['=', '.']).next().unwrap_or_default().trim();
            assert!(
                !pills.iter().any(|pill| pill == needs) && !line.contains("pills/"),
                "{}: {line}: what two pills need goes into the kit",
                folder.display()
            );
        }
    }
}

#[test]
fn the_bar_names_no_pill() {
    let pills = folders("pills");
    let mut excused = 0;
    for part in THE_BARS {
        for (file, mut text) in code(&repo().join("crates").join(part).join("src")) {
            for (_, meant) in OTHER_MEANINGS.iter().filter(|(place, _)| file.ends_with(place)) {
                assert!(text.contains(meant), "{}: {meant} is gone, take it out here", file.display());
                text = text.replace(meant, "");
                excused += 1;
            }
            for pill in pills.iter().map(|pill| pill.file_name().unwrap().to_str().unwrap()) {
                assert!(
                    !text.contains(&format!("\"{pill}\"")),
                    "{} names \"{pill}\": the bar goes by what a pill says of itself",
                    file.display()
                );
            }
        }
    }
    assert_eq!(excused, OTHER_MEANINGS.len(), "a file is gone");
}

/// Returns the keys of all texts that the code uses: those in `t("…")`, those in `.bold("…")` in the setup
/// program, and every "problem.…". In the kit for pills, `bold` takes a text and not a key, but it isn't
/// called with a dot in front.
fn keys(code: &str) -> Vec<&str> {
    let is_problem = |word: &&str| word.starts_with("problem.") && !word.contains(char::is_whitespace);
    let mut all: Vec<_> = code.split('"').filter(is_problem).collect();
    for call in ["t(", ".bold("] {
        for (at, _) in code.match_indices(call) {
            let is_whole =
                call.starts_with('.') || !code[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_');
            let given = code[at + call.len()..].trim_start().strip_prefix('"');
            all.extend(given.filter(|_| is_whole).and_then(|given| given.split('"').next()));
        }
    }
    all
}

#[test]
fn every_text_has_its_words() {
    let mut found = 0;
    for folder in packages() {
        let own = folder.join("languages/en.json");
        let words = if own.exists() { own } else { repo().join("languages/en.json") };
        let words = text::read(&fs::read_to_string(&words).unwrap()).unwrap();
        for (file, text) in code(&folder.join("src")) {
            for key in keys(&text) {
                assert!(
                    words["text"].get(key).is_some(),
                    "{}: \"{key}\" isn't in languages/en.json",
                    file.display()
                );
                found += 1;
            }
        }
    }
    assert!(found > 500, "only {found} were found: are they read right?");
}

#[test]
fn every_language_has_every_text() {
    let read = |path: PathBuf| {
        let words = fs::read_to_string(&path).unwrap_or_else(|why| panic!("{}: {why}", path.display()));
        text::read(&words).unwrap()["text"].clone()
    };
    let files = fs::read_dir(repo().join("languages")).unwrap().flatten().map(|one| one.path());
    let languages: Vec<_> = files.filter(|path| path.extension().is_some_and(|end| end == "json")).collect();
    assert!(languages.len() > 10, "{languages:?}");
    for folder in folders("pills").into_iter().chain([repo()]).map(|one| one.join("languages")) {
        let english = read(folder.join("en.json"));
        for name in languages.iter().filter_map(|path| path.file_name()) {
            let its = read(folder.join(name));
            for key in english.as_object().unwrap().keys() {
                let said = its.get(key).is_some_and(|text| text != "");
                assert!(said, "{}: \"{key}\" is missing", folder.join(name).display());
            }
        }
    }
}

#[test]
fn what_a_pill_says_of_itself_is_translated() {
    for folder in folders("pills") {
        let name = |path: &PathBuf| path.to_string_lossy().ends_with("Config.json");
        let config = fs::read_dir(&folder).unwrap().flatten().map(|one| one.path()).find(name);
        let english = fs::read_to_string(folder.join("languages/en.json"));
        let (Some(config), Ok(english)) = (config, english) else { continue };
        let about = text::read(&fs::read_to_string(config).unwrap()).unwrap();
        let english = text::read(&english).unwrap();
        let extras = about["extras"].as_object().into_iter().flatten();
        let extras = extras.map(|(id, says)| (format!("config.extra.{id}"), says));
        let gives = about.get("service").filter(|gives| gives.is_string());
        for (key, says) in extras.chain(gives.map(|gives| ("config.gives".to_owned(), gives))) {
            assert_eq!(english["text"].get(&key), Some(says), "{}: \"{key}\"", folder.display());
        }
    }
}

#[test]
fn every_crate_is_in_the_notices() {
    let mut tree = Command::new(env!("CARGO"));
    tree.args(["tree", "--workspace", "--locked", "--offline", "--prefix", "none", "--format", "{p}"]);
    // Only the crates that end up in the programs count, not those that are only needed to build them.
    let said = tree.args(["--edges", "normal,no-proc-macro"]).current_dir(repo()).output().unwrap();
    assert!(said.status.success(), "{}", String::from_utf8_lossy(&said.stderr));
    let said = String::from_utf8(said.stdout).unwrap();
    let crates: BTreeSet<_> = said
        .lines()
        .filter(|line| !line.contains("(/"))
        .filter_map(|line| line.split_whitespace().next())
        .collect();
    assert!(crates.contains("serde"), "{crates:?}");
    let notices = fs::read_to_string(repo().join("THIRD-PARTY.md")).unwrap();
    let table = notices.split("\n## ").find(|part| part.starts_with("Crates")).unwrap();
    let cells = table.lines().filter(|line| line.starts_with("| ") && !line.starts_with("| Crate "));
    let mut named = BTreeSet::new();
    for cell in cells.filter_map(|line| line.split('|').nth(1)) {
        // A cell looks like `[names](address), names`.
        let names = cell.split("](").enumerate().map(|(at, part)| match at {
            0 => part,
            _ => part.split_once(')').unwrap().1,
        });
        for name in names.collect::<String>().split(',') {
            named.insert(name.trim().trim_start_matches('[').to_owned());
        }
    }
    let crates = crates.into_iter().map(str::to_owned).collect();
    let differing: Vec<_> = named.symmetric_difference(&crates).collect();
    assert!(differing.is_empty(), "in THIRD-PARTY.md or in the programs, not in both: {differing:?}");
}
