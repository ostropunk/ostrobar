//! The user's own providers of data, in folders made for the test.

use ostrobar_core::{
    folders::Folders,
    providers::{list_providers, read_provider},
};
use std::{fs, path::PathBuf};

#[test]
fn the_users_providers() {
    let home = std::env::temp_dir().join(format!("ostrobar-providers-{}", std::process::id()));
    let providers_folder = home.join(".config/ostrobar/providers");
    let write = |file: &str, text: &str| {
        let file = providers_folder.join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    };
    let folders = Folders::new(PathBuf::new(), PathBuf::new(), |name| {
        (name == "HOME").then(|| home.display().to_string())
    });
    let folders = folders.unwrap();
    assert!(list_providers(&folders, "sky").is_empty());

    write(
        "roof/Provider.json",
        r#"{ "api": 1, "pill": "sky", "name": "My roof", // a comment
            "credits": [{ "text": "Me", "link": "javascript:x" }, { "text": "You", "link": "https://example.org" }, {}] }"#,
    );
    write("roof/provider.py", "");
    write("later/Provider.json", r#"{ "api": 2, "pill": "sky" }"#);
    write("later/provider", "");
    write("empty/Provider.json", r#"{ "api": 1, "pill": "sky" }"#);
    write("bus/Provider.json", r#"{ "api": 1, "pill": "board", "trips": true }"#);
    write("bus/provider", "");
    write("broken/Provider.json", "{");
    let providers = list_providers(&folders, "sky");
    let [roof] = providers.as_slice() else { panic!("{providers:?}") };
    assert_eq!((roof.id.as_str(), roof.name.as_str()), ("roof", "My roof"));
    let credits = [("Me", ""), ("You", "https://example.org")]
        .map(|(source, address)| (source.to_owned(), address.to_owned()));
    assert_eq!(roof.credits, credits, "a link must be to a page");
    assert_eq!(roof.program, [PathBuf::from("python3"), providers_folder.join("roof/provider.py")]);
    let bus = read_provider(&folders, "board", "bus").unwrap();
    assert_eq!((bus.name.as_str(), bus.plans_trips, bus.program.len()), ("bus", true, 1));
    for (id, expected_problem) in [
        ("later", "isn't 1"),
        ("empty", "has no"),
        ("bus", "is for \"board\""),
        ("broken", "line"),
        ("gone", "isn't there"),
        ("../roof", "can't be the name"),
    ] {
        let problem = read_provider(&folders, "sky", id).unwrap_err();
        assert!(problem.contains(expected_problem), "{id}: {problem}");
    }
    fs::remove_dir_all(home).unwrap();
}
