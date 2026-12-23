//! Tests the user's config on top of the default one, the problems that are reported, and the bars that a
//! screen gets.

use ostrobar_core::{
    config::{Config, Source, Texts},
    layout::{Bar, Edge, PillBox},
};
use serde_json::{Value, json};
use std::path::Path;

const DEFAULTS: &str = r#"{ // shipped
    "theme": "a/dark", "location": { "name": "Stockholm" }, "hoverPeek": true, "barEdge": "top", "barWidth": "compact",
    "look": { "radius": 5, "boxGap": 4 }, "bar": { "left": ["clock"], "right": ["tray"] }
}"#;

fn config(yours: &str) -> Config {
    let mut config = Config::new(Path::new("default.json"), Path::new("config.json"));
    read(&mut config, yours, "");
    config
}

fn read(config: &mut Config, yours: &str, last_good: &str) {
    config.read(Texts { defaults: DEFAULTS, yours, last_good });
}

fn problems(config: &Config) -> Vec<(&str, Option<usize>)> {
    config.problems().iter().map(|p| (p.key, p.line)).collect()
}

/// Returns the rows as "start | center | end". A box is written as its pills with + between them.
fn rows(bar: &Bar) -> String {
    let row = |r: &[PillBox]| {
        let boxed = |b: &PillBox| b.pills.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join("+");
        r.iter().map(boxed).collect::<Vec<_>>().join(" ")
    };
    [&bar.start, &bar.center, &bar.end].map(|r| row(r)).join(" | ")
}

fn bars(yours: &Value) -> Vec<(Edge, String)> {
    config(&yours.to_string()).bars("DP-1").iter().map(|b| (b.edge, rows(b))).collect()
}

#[test]
fn objects_merge_and_rows_are_taken_whole() {
    let config = config(r#"{ "look": { "radius": 8 }, "bar": { "left": ["mail"] } }"#);
    assert_eq!(config.get("look", "radius"), Some(&json!(8)));
    assert_eq!(config.get("look", "boxGap"), Some(&json!(4)));
    assert_eq!(config.data().get("bar"), Some(&json!({ "left": ["mail"] })));
    assert_eq!((config.source(), config.text("theme")), (Source::Yours, "a/dark"));
    assert!(config.is_on("hoverPeek") && config.problems().is_empty());
}

#[test]
fn what_is_wrong_is_pointed_out() {
    let yours = "{\n \"hoverPeek\": \"no\",\n \"fooBar\": 1,\n \"bar\": {\n  \"left\": \"clock\" },\n \"monitors\": {} }";
    let config = config(yours);
    assert_eq!(
        sorted(problems(&config)),
        [
            ("problem.row_not_a_list", Some(5)),
            ("problem.unknown_setting", Some(3)),
            ("problem.wrong_kind", Some(2))
        ]
    );
    assert!(config.is_on("hoverPeek"), "the wrong kind is left out, so the default holds");
}

fn sorted(mut v: Vec<(&str, Option<usize>)>) -> Vec<(&str, Option<usize>)> {
    v.sort_unstable();
    v
}

#[test]
fn a_place_may_say_where_it_is_kept() {
    assert!(config(r#"{ "location": "home", "home": "keyring" }"#).problems().is_empty());
    assert_eq!(problems(&config(r#"{ "home": "home" }"#)), [("problem.wrong_kind", Some(1))]);
}

#[test]
fn a_broken_edit_keeps_what_was_there() {
    let mut config = config(r#"{ "theme": "b/light" }"#);
    read(&mut config, "{\n \"theme\": \"c/dark\"\n \"hoverPeek\": false }", "");
    assert_eq!((config.text("theme"), config.is_stale()), ("b/light", true));
    assert_eq!(problems(&config), [("problem.config_unreadable", Some(2))]);
    read(&mut config, r#"{ "theme": "c/dark" }"#, "");
    assert_eq!((config.text("theme"), config.is_stale(), config.problems().len()), ("c/dark", false, 0));
}

#[test]
fn broken_at_start_it_runs_on_the_last_that_worked() {
    let mut config = Config::new(Path::new("d"), Path::new("y"));
    read(&mut config, "{ oops", r#"{ "theme": "b/light" }"#);
    assert_eq!((config.source(), config.text("theme")), (Source::LastGood, "b/light"));
    assert_eq!(problems(&config), [("problem.config_unreadable", Some(1))]);

    let mut config = Config::new(Path::new("d"), Path::new("y"));
    read(&mut config, "[1]", "{ this too");
    assert_eq!((config.source(), config.text("theme")), (Source::Defaults, "a/dark"));
}

#[test]
fn damaged_defaults_leave_the_users() {
    let mut config = Config::new(Path::new("d"), Path::new("y"));
    config.read(Texts { defaults: "{", yours: r#"{ "theme": "b/light" }"#, last_good: "" });
    assert_eq!(config.text("theme"), "b/light");
    assert_eq!(config.problems()[0].file, Path::new("d"));
}

#[test]
fn each_way_to_write_a_box() {
    let config = config(
        &json!({ "bar": { "center": [
            "weather",
            { "lockKey": { "key": "num", "yields": true, "grow": "left" } },
            { "time": ["calendar", { "clock": { "anchor": true } }], "grow": "center" },
            { "mid": ["tray"], "anchor": true },
            5, "", { "two": {}, "pills": {} }
        ] } })
        .to_string(),
    );
    let center = &config.bars("DP-1")[0].center;
    let names: Vec<_> = center.iter().map(|b| (b.name.as_str(), b.grow.as_deref(), b.anchor)).collect();
    assert_eq!(
        names,
        [
            ("weather", None, false),
            ("lockKey", Some("left"), false),
            ("time", Some("center"), true),
            ("mid", None, true)
        ]
    );
    let lock = &center[1].pills[0];
    assert_eq!(
        (json!(lock.settings), lock.yields),
        (json!({ "key": "num" }), true),
        "what's the bar's isn't passed on"
    );
    assert!(!center[2].pills[0].anchor && center[2].pills[1].anchor);
}

#[test]
fn which_bars_a_screen_has() {
    assert_eq!(bars(&json!({})), [(Edge::Top, "clock |  | tray".into())]);
    assert_eq!(bars(&json!({ "barEdge": "left" })), [(Edge::Left, "clock |  | tray".into())]);
    assert_eq!(bars(&json!({ "monitors": { "DP-1": false } })), []);
    assert_eq!(
        bars(&json!({ "monitors": { "DP-1": { "barEdge": "bottom" } } })),
        [(Edge::Bottom, "clock |  | tray".into())]
    );
    assert_eq!(
        bars(&json!({ "monitors": { "DP-1": { "left": ["mail"] } } })),
        [(Edge::Top, "mail |  | ".into())]
    );
    assert_eq!(bars(&json!({ "bar": {} })), [(Edge::Top, " |  | ".into())], "an empty bar is still one");
    // Rows for one edge and for a side bar, together with rows that are given without an edge.
    let several = json!({ "bar": {
        "left": ["clock"], "bottom": { "right": ["mail"] },
        "side": { "right": { "top": ["music"], "middle": ["tray"], "width": "wide" } }
    } });
    assert_eq!(
        bars(&several),
        [
            (Edge::Top, "clock |  | ".into()),
            (Edge::Bottom, " |  | mail".into()),
            (Edge::Right, "music | tray | ".into())
        ]
    );
    assert!(config(&several.to_string()).bars("DP-1")[2].wide);
    // Rows for an edge replace the rows that are given without an edge.
    let both = json!({ "bar": { "left": ["clock"], "top": { "left": ["mail"] } } });
    assert_eq!(bars(&both), [(Edge::Top, "mail |  | ".into())]);
}
