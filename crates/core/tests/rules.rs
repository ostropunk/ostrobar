//! Tests the rules in docs/developing.md that can be checked by reading the files.

#![allow(clippy::unwrap_used)]

use ostrobar_core::json_text;
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

/// The crates of the bar itself, which must not name any pill. The setup program may do that, so it isn't
/// listed.
const CRATES_OF_THE_BAR: [&str; 4] = ["bar", "compositor", "core", "protocol"];
/// The places where the name of a pill is a word for something else. Each has the file and the text in it.
const OTHER_MEANINGS: [(&str, &str); 16] = [
    // A question that pills answer, and a condition for automations.
    ("bar/src/app/automations.rs", r#"has_any(&["weather""#),
    ("bar/src/app/automations.rs", r#"(WEATHER_REQUEST, "weather""#),
    ("core/src/automations.rs", r#"read_weathers("weather")"#),
    // Keys in the config and in the configs of pills.
    ("core/src/pill_settings.rs", r#"get("settings")"#),
    ("core/src/pill_settings.rs", r#"comments(&text, "settings")"#),
    ("core/src/pills.rs", r#"get("settings")"#),
    ("core/src/entries.rs", r#"get("settings")"#),
    ("core/src/catalogue.rs", r#"get("system")"#),
    ("core/src/clock.rs", r#"get("clock")"#),
    ("core/src/formats.rs", r#""clock": clock"#),
    // Something that a pill that manages the bar can ask for.
    ("core/src/manage.rs", r#""settings" =>"#),
    // A mouse button.
    ("protocol/src/simple.rs", r#""button": button_name"#),
    // Hyprland's own words.
    ("compositor/src/binds.rs", r#"text_field(entry, "submap")"#),
    ("compositor/src/hyprland.rs", r#"request_json("workspaces")"#),
    ("compositor/src/hyprland.rs", r#"request("submap")"#),
    ("compositor/src/hyprland.rs", r#""submap" =>"#),
];

/// Names that don't say what they are about. Better words are in docs/developing/names.md.
const VAGUE_NAMES: [&str; 38] = [
    "again", "came", "given", "gone", "got", "had", "held", "here", "hers", "his", "its", "kept", "known",
    "made", "one", "ones", "own", "put", "said", "says", "seen", "soon", "stuff", "taken", "tell", "that",
    "them", "there", "these", "they", "thing", "things", "those", "told", "wanted", "went", "whose", "why",
];

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

fn subfolders(parent: &str) -> Vec<PathBuf> {
    let paths = fs::read_dir(repository().join(parent)).unwrap().flatten().map(|entry| entry.path());
    paths.filter(|path| path.is_dir()).collect()
}

fn package_folders() -> Vec<PathBuf> {
    [subfolders("pills"), subfolders("crates")].concat()
}

/// Returns every Rust file in a folder and its subfolders, without lines that are comments and without the
/// tests at the end.
fn code_files(folder: &Path) -> Vec<(PathBuf, String)> {
    let mut files = Vec::new();
    for path in fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()) {
        if path.is_dir() {
            files.extend(code_files(&path));
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            let text = fs::read_to_string(&path).unwrap();
            let text = text.split("#[cfg(test)]").next().unwrap_or_default();
            let lines = text.lines().filter(|line| !line.trim_start().starts_with("//"));
            files.push((path, lines.collect::<Vec<_>>().join("\n")));
        }
    }
    files
}

#[test]
fn nothing_is_built_on_a_pill() {
    let read_manifest = |folder: &PathBuf| fs::read_to_string(folder.join("Cargo.toml")).ok();
    let package_name = |text: String| Some(text.split_once("name = \"")?.1.split_once('"')?.0.to_owned());
    let pills: Vec<_> =
        subfolders("pills").iter().filter_map(read_manifest).filter_map(package_name).collect();
    assert!(pills.len() > 20, "{pills:?}");
    for folder in package_folders() {
        for line in read_manifest(&folder).iter().flat_map(|text| text.lines()) {
            let dependency = line.split(['=', '.']).next().unwrap_or_default().trim();
            assert!(
                !pills.iter().any(|pill| pill == dependency) && !line.contains("pills/"),
                "{}: {line}: what two pills need goes into the kit",
                folder.display()
            );
        }
    }
}

#[test]
fn the_bar_names_no_pill() {
    let pills = subfolders("pills");
    let mut excused_count = 0;
    for crate_name in CRATES_OF_THE_BAR {
        for (file, mut text) in code_files(&repository().join("crates").join(crate_name).join("src")) {
            for (_, excused_text) in OTHER_MEANINGS.iter().filter(|(path_end, _)| file.ends_with(path_end)) {
                assert!(
                    text.contains(excused_text),
                    "{}: {excused_text} is gone, take it out here",
                    file.display()
                );
                text = text.replace(excused_text, "");
                excused_count += 1;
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
    assert_eq!(excused_count, OTHER_MEANINGS.len(), "a file is gone");
}

/// Returns the keys of all texts that the code uses: those in `t("…")`, those in `.bold("…")` in the setup
/// program, and every "problem.…". In the kit for pills, `bold` takes a text and not a key, but it isn't
/// called with a dot in front.
fn text_keys(code: &str) -> Vec<&str> {
    let is_problem = |word: &&str| word.starts_with("problem.") && !word.contains(char::is_whitespace);
    let mut keys: Vec<_> = code.split('"').filter(is_problem).collect();
    for call in ["t(", ".bold("] {
        for (position, _) in code.match_indices(call) {
            let is_whole_call = call.starts_with('.')
                || !code[..position].ends_with(|c: char| c.is_alphanumeric() || c == '_');
            let argument = code[position + call.len()..].trim_start().strip_prefix('"');
            keys.extend(argument.filter(|_| is_whole_call).and_then(|argument| argument.split('"').next()));
        }
    }
    keys
}

#[test]
fn every_text_has_its_words() {
    let mut key_count = 0;
    for folder in package_folders() {
        let own_texts = folder.join("languages/en.json");
        let texts_path = if own_texts.exists() { own_texts } else { repository().join("languages/en.json") };
        let texts = json_text::read_json(&fs::read_to_string(&texts_path).unwrap()).unwrap();
        for (file, text) in code_files(&folder.join("src")) {
            for key in text_keys(&text) {
                assert!(
                    texts["text"].get(key).is_some(),
                    "{}: \"{key}\" isn't in languages/en.json",
                    file.display()
                );
                key_count += 1;
            }
        }
    }
    assert!(key_count > 500, "only {key_count} were found: are they read right?");
}

#[test]
fn every_language_has_every_text() {
    let read_texts = |path: PathBuf| {
        let file_text =
            fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        json_text::read_json(&file_text).unwrap()["text"].clone()
    };
    let files = fs::read_dir(repository().join("languages")).unwrap().flatten().map(|entry| entry.path());
    let languages: Vec<_> =
        files.filter(|path| path.extension().is_some_and(|extension| extension == "json")).collect();
    assert!(languages.len() > 10, "{languages:?}");
    for folder in subfolders("pills").into_iter().chain([repository()]).map(|folder| folder.join("languages"))
    {
        let english = read_texts(folder.join("en.json"));
        for name in languages.iter().filter_map(|path| path.file_name()) {
            let translation = read_texts(folder.join(name));
            for key in english.as_object().unwrap().keys() {
                let is_translated = translation.get(key).is_some_and(|text| text != "");
                assert!(is_translated, "{}: \"{key}\" is missing", folder.join(name).display());
            }
        }
    }
}

#[test]
fn what_a_pill_says_of_itself_is_translated() {
    for folder in subfolders("pills") {
        let is_config = |path: &PathBuf| path.to_string_lossy().ends_with("Config.json");
        let config = fs::read_dir(&folder).unwrap().flatten().map(|entry| entry.path()).find(is_config);
        let english = fs::read_to_string(folder.join("languages/en.json"));
        let (Some(config), Ok(english)) = (config, english) else { continue };
        let pill_config = json_text::read_json(&fs::read_to_string(config).unwrap()).unwrap();
        let english = json_text::read_json(&english).unwrap();
        let extras = pill_config["extras"].as_object().into_iter().flatten();
        let extras = extras.map(|(id, description)| (format!("config.extra.{id}"), description));
        let description = pill_config.get("serviceText").filter(|service_text| service_text.is_string());
        for (key, description) in
            extras.chain(description.map(|service_text| ("config.serviceText".to_owned(), service_text)))
        {
            assert_eq!(english["text"].get(&key), Some(description), "{}: \"{key}\"", folder.display());
        }
    }
}

#[test]
fn every_crate_is_in_third_party() {
    let mut tree = Command::new(env!("CARGO"));
    tree.args(["tree", "--workspace", "--locked", "--offline", "--prefix", "none", "--format", "{p}"]);
    // Only the crates that end up in the programs count, not those that are only needed to build them.
    let output = tree.args(["--edges", "normal,no-proc-macro"]).current_dir(repository()).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let crate_list = String::from_utf8(output.stdout).unwrap();
    let used_crates: BTreeSet<_> = crate_list
        .lines()
        .filter(|line| !line.contains("(/"))
        .filter_map(|line| line.split_whitespace().next())
        .collect();
    assert!(used_crates.contains("serde"), "{used_crates:?}");
    let third_party_text = fs::read_to_string(repository().join("THIRD-PARTY.md")).unwrap();
    let table = third_party_text.split("\n## ").find(|part| part.starts_with("Crates")).unwrap();
    let cells = table.lines().filter(|line| line.starts_with("| ") && !line.starts_with("| Crate "));
    let mut listed_crates = BTreeSet::new();
    for cell in cells.filter_map(|line| line.split('|').nth(1)) {
        // A cell looks like `[names](address), names`.
        let names = cell.split("](").enumerate().map(|(index, part)| match index {
            0 => part,
            _ => part.split_once(')').unwrap().1,
        });
        for name in names.collect::<String>().split(',') {
            listed_crates.insert(name.trim().trim_start_matches('[').to_owned());
        }
    }
    let crate_names = used_crates.into_iter().map(str::to_owned).collect();
    let differing: Vec<_> = listed_crates.symmetric_difference(&crate_names).collect();
    assert!(differing.is_empty(), "in THIRD-PARTY.md or in the programs, not in both: {differing:?}");
}

/// Returns the names that a line of code gives to something: a function, a type, a constant, a variable or
/// the parameter of a closure.
fn new_names(line: &str) -> Vec<&str> {
    let is_name_character = |c: char| c.is_alphanumeric() || c == '_';
    let words: Vec<_> = line.split(|c| !is_name_character(c)).filter(|word| !word.is_empty()).collect();
    let mut names: Vec<_> = words
        .windows(2)
        .filter(|pair| {
            ["fn", "struct", "enum", "trait", "type", "const", "static", "let", "mut"].contains(&pair[0])
        })
        .map(|pair| pair[1])
        .collect();
    // Between the bars of a closure, as in `|a, (b, c)|`.
    for parameters in line.split('|').skip(1).step_by(2) {
        let is_list = parameters.chars().all(|c| is_name_character(c) || "(), &".contains(c));
        if is_list && !parameters.trim().is_empty() {
            names.extend(parameters.split(|c| !is_name_character(c)));
        }
    }
    names
}

#[test]
fn names_say_what_things_are() {
    let mut vague_places = Vec::new();
    for folder in package_folders() {
        for (file, text) in code_files(&folder.join("src")) {
            for line in text.lines() {
                for name in new_names(line).into_iter().filter(|name| VAGUE_NAMES.contains(name)) {
                    vague_places.push(format!("{}: `{name}` in: {}", file.display(), line.trim()));
                }
            }
        }
    }
    assert!(vague_places.is_empty(), "see docs/developing/names.md:\n{}", vague_places.join("\n"));
}
