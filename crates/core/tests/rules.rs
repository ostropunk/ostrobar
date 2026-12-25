//! Tests the rules in docs/developing.md that can be checked by reading the files.

#![allow(clippy::unwrap_used)]

use ostrobar_core::{json_text, language::plural_form};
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
const OTHER_MEANINGS: [(&str, &str); 17] = [
    // A question that pills answer, and a condition for automations.
    ("bar/src/app/automations.rs", r#"has_any(&["weather""#),
    ("bar/src/app/automations.rs", r#"(WEATHER_REQUEST, "weather""#),
    ("core/src/automations.rs", r#"read_weathers("weather")"#),
    ("core/src/entries.rs", r#""weather","#),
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
const VAGUE_NAMES: [&str; 61] = [
    "about",
    "addr",
    "again",
    "came",
    "done",
    "elsewhere",
    "existing",
    "generation",
    "given",
    "gives",
    "gone",
    "got",
    "had",
    "held",
    "here",
    "hers",
    "his",
    "its",
    "keeps",
    "kept",
    "known",
    "lasts",
    "least",
    "lost",
    "made",
    "most",
    "moved",
    "named",
    "one",
    "ones",
    "own",
    "put",
    "raw",
    "refusal",
    "said",
    "says",
    "seen",
    "selected",
    "several",
    "shown",
    "soon",
    "stuff",
    "taken",
    "tell",
    "that",
    "them",
    "there",
    "these",
    "they",
    "thing",
    "things",
    "those",
    "told",
    "tries",
    "unfinished",
    "wanted",
    "went",
    "what",
    "whose",
    "why",
    "wrong",
];

/// Some of those say enough in a variant, because it is always read together with its type, as in
/// `Mark::Seen`.
const CLEAR_IN_VARIANTS: [&str; 10] =
    ["done", "gone", "lost", "moved", "named", "one", "own", "seen", "selected", "shown"];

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
/// module of tests at the end.
fn code_files(folder: &Path) -> Vec<(PathBuf, String)> {
    let mut files = Vec::new();
    for path in fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()) {
        if path.is_dir() {
            files.extend(code_files(&path));
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            let text = fs::read_to_string(&path).unwrap();
            let tests_start = text.find("\n#[cfg(test)]\nmod tests {").unwrap_or(text.len());
            let text = &text[..tests_start];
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

/// Whether the code uses a text: as a key of its own, or as a key that is put together from a part in the code and a
/// name, as in `format!("setting.{key}")`.
fn uses_text(code: &str, key: &str) -> bool {
    // The name of a shortcut's action, such as "mail.replyAll" for `key_reply_all`.
    if let Some(action) = key.strip_prefix("key_") {
        let mut words = action.split('_');
        let first_word = words.next().unwrap_or_default().to_owned();
        let capitalized_words = words.map(|word| word[..1].to_uppercase() + &word[1..]);
        let action = first_word + &capitalized_words.collect::<String>();
        return [format!(".{action}\""), format!("\"{action}\""), format!("\"{key}\"")]
            .iter()
            .any(|name| code.contains(name));
    }
    // A pill in Python writes its own name first, as in "pythonExample.check_again".
    let is_named = code.contains(&format!("\"{key}\"")) || code.contains(&format!(".{key}\""));
    let mut part_ends = key.match_indices(['.', '_']).map(|(position, separator)| position + separator.len());
    is_named || part_ends.any(|end| code.contains(&format!("\"{}{{", &key[..end])))
}

#[test]
fn every_text_is_used() {
    // Files with settings and descriptions name texts too, such as in "storedData".
    let read_code = |folder: &Path| {
        let mut texts: Vec<_> = code_files(folder).into_iter().map(|(_, code)| code).collect();
        let files = fs::read_dir(folder).unwrap().flatten().map(|entry| entry.path());
        let is_named = |path: &PathBuf| {
            path.extension().is_some_and(|extension| extension == "json" || extension == "py")
        };
        texts.extend(files.filter(is_named).map(|path| fs::read_to_string(path).unwrap()));
        texts.concat()
    };
    let read_keys = |folder: &Path| -> Vec<String> {
        let text = fs::read_to_string(folder.join("languages/en.json")).unwrap_or_default();
        let texts = json_text::read_json(&text).unwrap_or_default();
        texts["text"].as_object().into_iter().flat_map(|texts| texts.keys().cloned()).collect()
    };
    let shared_code = read_code(&repository().join("crates"));
    let bar_folders = [repository()].into_iter();
    for folder in subfolders("pills").into_iter().chain(bar_folders) {
        let own_code = if folder == repository() {
            read_code(&folder.join("pills")) + &read_code(&folder.join("keys"))
        } else {
            read_code(&folder)
        };
        let is_unused = |key: &String| !uses_text(&own_code, key) && !uses_text(&shared_code, key);
        let unused_keys: Vec<_> = read_keys(&folder).into_iter().filter(is_unused).collect();
        assert!(
            unused_keys.is_empty(),
            "{}: nothing uses {unused_keys:?}",
            folder.join("languages").display()
        );
    }
}

#[test]
fn every_setting_has_a_name_in_the_settings_window() {
    for folder in subfolders("pills") {
        let is_config = |path: &PathBuf| path.to_string_lossy().ends_with("Config.json");
        let config = fs::read_dir(&folder).unwrap().flatten().map(|entry| entry.path()).find(is_config);
        let english = fs::read_to_string(folder.join("languages/en.json"));
        let (Some(config), Ok(english)) = (config, english) else { continue };
        let pill_config = json_text::read_json(&fs::read_to_string(config).unwrap()).unwrap();
        let english = json_text::read_json(&english).unwrap();
        for setting in pill_config["settings"].as_object().into_iter().flat_map(|settings| settings.keys()) {
            let key = format!("setting.{setting}");
            assert!(english["text"].get(&key).is_some(), "{}: \"{key}\" is missing", folder.display());
        }
    }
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
            // Each form that a whole number can need is there. Polish has four of them with "other", which is
            // for numbers with decimals.
            let code = Path::new(name).file_stem().unwrap().to_str().unwrap();
            for (key, forms) in translation
                .as_object()
                .unwrap()
                .iter()
                .filter_map(|(key, text)| Some((key, text.as_object()?)))
            {
                for count in 0..=200 {
                    let form = plural_form(code, f64::from(count));
                    assert!(
                        forms.contains_key(form),
                        "{}: \"{key}\" has no \"{form}\"",
                        folder.join(name).display()
                    );
                }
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

/// Splits code into words and signs. Comments, attributes and what stands in quotes are left out.
fn tokens_in(code: &str) -> Vec<&str> {
    const LONG_SIGNS: [&str; 9] = ["::", "->", "=>", "==", "!=", "<=", ">=", "||", ".."];
    let is_word_character = |c: char| c.is_alphanumeric() || c == '_';
    let (mut tokens, mut rest) = (Vec::new(), code);
    while let Some(first) = rest.chars().next() {
        let word_length = rest.find(|c| !is_word_character(c)).unwrap_or(rest.len());
        let (word, after_word) = rest.split_at(word_length);
        let is_raw_text = ["r", "br"].contains(&word) && after_word.trim_start_matches('#').starts_with('"');
        let length = if rest.starts_with("//") {
            rest.find('\n').unwrap_or(rest.len())
        } else if is_raw_text {
            let hashes = "#".repeat(after_word.find('"').unwrap());
            let text_start = word_length + hashes.len() + 1;
            text_start + rest[text_start..].find(&format!("\"{hashes}")).unwrap() + 1 + hashes.len()
        } else if first == '"' {
            quoted_length(rest, '"')
        } else if first == '\'' && (rest[1..].starts_with('\\') || rest.chars().nth(2) == Some('\'')) {
            quoted_length(rest, '\'')
        } else if first == '\'' {
            // The name of a lifetime.
            1 + rest[1..].find(|c| !is_word_character(c)).unwrap()
        } else if rest.starts_with("#[") || rest.starts_with("#![") {
            rest.find(']').unwrap() + 1
        } else if first.is_whitespace() {
            first.len_utf8()
        } else {
            let sign = LONG_SIGNS.into_iter().find(|sign| rest.starts_with(sign));
            let token_length =
                if word.is_empty() { sign.map_or(first.len_utf8(), str::len) } else { word_length };
            tokens.push(&rest[..token_length]);
            token_length
        };
        rest = &rest[length..];
    }
    tokens
}

/// Returns how long a text in quotes is, with both quotes. A quote after a backslash belongs to the text.
fn quoted_length(code: &str, quote: char) -> usize {
    let mut is_escaped = false;
    let end = code[1..].find(|c| {
        let is_end = c == quote && !is_escaped;
        is_escaped = c == '\\' && !is_escaped;
        is_end
    });
    end.unwrap() + 2
}

/// Returns the tokens until the first one that `is_end` accepts and that isn't inside brackets which begin
/// here. It is all of them if there is none.
fn tokens_until<'t, 'c>(tokens: &'t [&'c str], is_end: impl Fn(&str) -> bool) -> &'t [&'c str] {
    let mut depth = 0_i32;
    for (index, token) in tokens.iter().enumerate() {
        if depth == 0 && is_end(token) {
            return &tokens[..index];
        }
        depth += match *token {
            "(" | "[" | "{" | "<" => 1,
            ")" | "]" | "}" | ">" => -1,
            _ => 0,
        };
    }
    tokens
}

/// Returns the parts between the commas of what is inside a bracket. `tokens` start after the bracket.
fn parts_in_bracket<'t, 'c>(tokens: &'t [&'c str]) -> Vec<&'t [&'c str]> {
    let mut rest = tokens_until(tokens, |token| [")", "]", "}"].contains(&token));
    let mut parts = Vec::new();
    while !rest.is_empty() {
        let part = tokens_until(rest, |token| token == ",");
        parts.push(part);
        rest = rest.get(part.len() + 1..).unwrap_or_default();
    }
    parts
}

/// Returns the variables in a pattern, such as `a` and `b` in `Some((a, Person { name: b, .. }))`.
fn variables_in<'c>(pattern: &[&'c str]) -> Vec<&'c str> {
    let is_variable = |index: usize| {
        let (token, next_token) = (pattern[index], pattern.get(index + 1).copied().unwrap_or_default());
        token.starts_with(|c: char| c.is_lowercase())
            && !["mut", "ref", "self"].contains(&token)
            && !["::", "(", "{", ":", "!"].contains(&next_token)
            && (index == 0 || pattern[index - 1] != "::")
    };
    (0..pattern.len()).filter(|index| is_variable(*index)).map(|index| pattern[index]).collect()
}

/// Returns the names of fields in the braces that begin after `tokens` do. There are none in a type without
/// braces.
fn field_names<'c>(tokens: &[&'c str]) -> Vec<&'c str> {
    let start = tokens.iter().position(|token| ["{", ";"].contains(token)).unwrap_or(tokens.len());
    if tokens.get(start) != Some(&"{") {
        return Vec::new();
    }
    let fields = parts_in_bracket(&tokens[start + 1..]);
    fields.into_iter().filter_map(|field| tokens_until(field, |token| token == ":").last().copied()).collect()
}

/// Returns the names of the parameters of a function. `tokens` start with its name.
fn parameter_names<'c>(tokens: &[&'c str]) -> Vec<&'c str> {
    let start = tokens_until(tokens, |token| token == "(").len();
    let parameters = parts_in_bracket(tokens.get(start + 1..).unwrap_or_default());
    // A type such as `fn(&str)` has no names.
    let named_parameters = parameters.into_iter().filter(|parameter| parameter.contains(&":"));
    named_parameters
        .flat_map(|parameter| variables_in(tokens_until(parameter, |token| token == ":")))
        .collect()
}

/// Returns the names that some code gives to something: first those of functions, types, constants,
/// variables, parameters and fields, and then those of variants. The variables in the arms of a `match`
/// aren't among them.
fn new_names_and_variants(code: &str) -> (Vec<&str>, Vec<&str>) {
    let tokens = tokens_in(code);
    let (mut names, mut variants) = (Vec::new(), Vec::new());
    for (index, token) in tokens.iter().enumerate() {
        let (earlier_token, rest) = (index.checked_sub(1).map_or(";", |i| tokens[i]), &tokens[index + 1..]);
        if ["fn", "struct", "enum", "trait", "type", "const", "static", "mod"].contains(token) {
            // A type such as `fn(&str)` has no name.
            names.extend(rest.first().filter(|name| **name != "("));
        }
        match *token {
            "fn" => names.extend(parameter_names(rest)),
            "struct" => names.extend(field_names(rest)),
            "enum" => {
                let start = tokens_until(rest, |token| token == "{").len();
                for variant in parts_in_bracket(rest.get(start + 1..).unwrap_or_default()) {
                    variants.extend(variant.first());
                    names.extend(field_names(variant));
                }
            }
            "let" => {
                names.extend(variables_in(tokens_until(rest, |token| ["=", ":", ";"].contains(&token))));
            }
            // This isn't the one in `impl Display for Problem`.
            "for" if ["{", "}", ";", ":", "=>"].contains(&earlier_token) => {
                names.extend(variables_in(tokens_until(rest, |token| token == "in")));
            }
            // A closure, and not a choice between two patterns.
            "|" if ["(", ",", "=", "{", "}", ";", "=>", "&", "move", "async"].contains(&earlier_token) => {
                let mut parameters = tokens_until(rest, |token| token == "|");
                while !parameters.is_empty() {
                    let parameter = tokens_until(parameters, |token| token == ",");
                    names.extend(variables_in(tokens_until(parameter, |token| token == ":")));
                    parameters = parameters.get(parameter.len() + 1..).unwrap_or_default();
                }
            }
            _ => {}
        }
    }
    (names, variants)
}

#[test]
fn every_kind_of_name_is_found() {
    let code = r##"
        //! no1
        #[derive(no2)]
        pub struct A<T: no3> { pub(crate) b: HashMap<no4, Vec<T>>, #[serde(no5)] c: fn(no6) -> no7 }
        struct D(no8, no9);
        enum E { F, G(no10), H { i: no11 } }
        impl no12 for A { const J: &'static str = "no13 let no14 \" fn no15"; }
        fn k<L>(&mut self, m: &no16, (n, mut o): (no17, no18)) -> no19 where L: Fn(no20) -> no21 {
            let (p, Q { r: s, t, .. }) = (no22 { no23: 1 }, r#"no24 " let no25"#);
            if let Some(u) = no26::no27 && let Ok(v) | Err(v) = no28 { let w: no29 = '"'; let _x = '\''; }
            for (y, z) in no30 {}
            no31.map(|(ab, ac), ad: &no32| ab | no33).for_each(async move |ae| no34 || no35);
        }
        type Af = no36; static Ag: no37 = 1; trait Ah {} mod ai {}
    "##;
    let expected_names = "A b c D E i J k m n o p s t u v v w y z ab ac ad ae Af Ag Ah ai";
    let (names, variants) = new_names_and_variants(code);
    assert_eq!((names.join(" ").as_str(), variants.join(" ").as_str()), (expected_names, "F G H"));
}

#[test]
fn names_say_what_things_are() {
    let mut vague_places = Vec::new();
    for (file, code) in package_folders().iter().flat_map(|folder| code_files(&folder.join("src"))) {
        let (names, mut variants) = new_names_and_variants(&code);
        variants.retain(|variant| !CLEAR_IN_VARIANTS.contains(&variant.to_lowercase().as_str()));
        for name in names.into_iter().chain(variants).collect::<BTreeSet<_>>() {
            if VAGUE_NAMES.contains(&name.to_lowercase().as_str()) {
                // A line may have only one end of a text in quotes, so it can't be split like the whole code.
                let has_name = |line: &&str| {
                    line.split(|c: char| !c.is_alphanumeric() && c != '_').any(|word| word == name)
                };
                let lines: Vec<_> = code.lines().filter(has_name).map(str::trim).collect();
                vague_places.push(format!("{}: `{name}` in:\n    {}", file.display(), lines.join("\n    ")));
            }
        }
    }
    assert!(vague_places.is_empty(), "see docs/developing/names.md:\n{}", vague_places.join("\n"));
}
