//! Prints what the bar makes of the user's files. It doesn't start a bar and doesn't write anything.
//!
//!     cargo run -p ostrobar-core --example loaded_settings -- DP-1 HDMI-A-1

use ostrobar_core::{entries, folders::Folders, layout::PillBox, loaded_settings::LoadedSettings};
use std::path::{Path, PathBuf};

fn main() {
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let Some(folders) = Folders::new(shipped, PathBuf::new(), |name| std::env::var(name).ok()) else {
        eprintln!("no home folder");
        return;
    };
    let loaded_settings = LoadedSettings::read(folders);
    let screens: Vec<_> = std::env::args().skip(1).collect();
    println!(
        "config    {} ({:?})",
        loaded_settings.config.user_path().display(),
        loaded_settings.config.source()
    );
    println!("language  {} ({})", loaded_settings.language.code, loaded_settings.language.locale);
    println!(
        "theme     {}{}",
        loaded_settings.theme.name,
        if loaded_settings.theme.is_light { ", light" } else { "" }
    );
    println!("font      {}, {} px", loaded_settings.theme.font, loaded_settings.theme.tab_text_size());
    for problem in &entries::problems(&loaded_settings) {
        let line = problem.line.map(|l| format!(":{l}")).unwrap_or_default();
        println!(
            "problem   {} ({}{line})",
            loaded_settings.language.describe_problem(problem),
            problem.file.display()
        );
    }
    for screen in screens {
        let bars = loaded_settings.config.bars(&screen);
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
    let middle = if b.is_anchor { "⌖" } else { "" };
    format!("{middle}[{}]", pills.collect::<Vec<_>>().join(" "))
}
