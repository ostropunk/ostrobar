//! What the bar makes of your files, without a bar, and without writing anything:
//!
//!     cargo run -p ostrobar-core --example setup -- DP-1 HDMI-A-1
//!
//! `--json` says it for another program.

use ostrobar_core::{folders::Folders, layout::PillBox, setup::Setup};
use std::path::Path;

fn main() {
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let Some(folders) = Folders::new(shipped, |name| std::env::var(name).ok()) else {
        eprintln!("no home folder");
        return;
    };
    let setup = Setup::read(folders);
    let (json, screens): (Vec<_>, Vec<_>) = std::env::args().skip(1).partition(|a| a == "--json");
    if !json.is_empty() {
        println!(
            "{}",
            serde_json::json!({ "colors": setup.theme.hexes(), "bars": format!("{:?}", setup.config.bars("")) })
        );
        return;
    }
    println!("config    {} ({:?})", setup.config.path().display(), setup.config.source());
    println!("language  {} ({})", setup.language.code, setup.language.locale);
    println!("theme     {}{}", setup.theme.name, if setup.theme.light { ", light" } else { "" });
    println!("font      {}, {} px", setup.theme.font, setup.theme.tab_text());
    for problem in &setup.problems {
        let line = problem.line.map(|l| format!(":{l}")).unwrap_or_default();
        println!("problem   {} ({}{line})", setup.language.problem(problem), problem.file.display());
    }
    for screen in screens {
        let bars = setup.config.bars(&screen);
        if bars.is_empty() {
            println!("\n{screen}: no bar");
        }
        for bar in bars {
            println!("\n{screen}, {}", bar.edge.name());
            for (row, boxes) in [("start", &bar.start), ("center", &bar.center), ("end", &bar.end)] {
                println!("  {row:7} {}", boxes.iter().map(show).collect::<Vec<_>>().join("  "));
            }
        }
    }
}

fn show(b: &PillBox) -> String {
    let pills =
        b.pills.iter().map(|p| if p.settings.is_empty() { p.name.clone() } else { format!("{}*", p.name) });
    let middle = if b.anchor { "⌖" } else { "" };
    format!("{middle}[{}]", pills.collect::<Vec<_>>().join(" "))
}
