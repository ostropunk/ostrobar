//! Qt 5 and 6, through qt5ct and qt6ct. Each of them gets a colour scheme, and the fonts and icons in its
//! config, which it watches for changes.

use crate::{
    desk::{Desk, Done, read, write, write_anew},
    order::Order,
};

struct Tool {
    config: &'static str,
    template: &'static str,
    /// The names of the colour scheme's file. A KDE app remembers a scheme by its path and doesn't read it
    /// again. With two names that take turns, each change has a new path.
    names: &'static [&'static str],
    /// The rest of a font in Qt's format, after its family and size.
    font: &'static str,
}

const TOOLS: [Tool; 2] = [
    Tool {
        config: "qt6ct/qt6ct.conf",
        template: "qt.colors",
        names: &["qt-1.colors", "qt-2.colors"],
        font: "-1,5,400,0,0,0,0,0,0,0,0,0,0,1",
    },
    Tool {
        config: "qt5ct/qt5ct.conf",
        template: "qt5ct.conf",
        names: &["qt5ct-colors.conf"],
        font: "-1,5,50,0,0,0,0,0",
    },
];

type Sections<'a> = [(&'a str, Vec<(&'a str, String)>)];

pub fn files(desk: &Desk, order: Option<&Order>) -> Done {
    TOOLS.iter().try_fold(false, |changed, tool| Ok(changed | of(tool, desk, order)?))
}

fn of(tool: &Tool, desk: &Desk, order: Option<&Order>) -> Done {
    let config = desk.config.join(tool.config);
    let text = read(&config)?;
    let Some(order) = order else {
        let gone = desk.unmake(tool.names)?;
        if gone && !text.is_empty() {
            write(&config, &with(&text, &[("Appearance", vec![("custom_palette", "false".into())])]))?;
        }
        return Ok(gone);
    };
    let path = |name: &str| desk.out.join(name).display().to_string();
    let now = tool
        .names
        .iter()
        .position(|name| text.lines().any(|l| l == format!("color_scheme_path={}", path(name))));
    let colors = desk.fill(tool.template, order)?;
    let next = match now {
        Some(i) if read(&desk.out.join(tool.names[i]))? == colors => i,
        Some(i) => (i + 1) % tool.names.len(),
        None => 0,
    };
    let name = tool.names[next];
    let made = write(&desk.out.join(name), &colors)?;
    let font = |family: &str| format!("\"{family},{},{}\"", order.font_size(), tool.font);
    let look = vec![
        ("custom_palette", "true".into()),
        ("color_scheme_path", path(name)),
        ("icon_theme", order.icons().into()),
    ];
    let fonts = vec![("general", font(order.font())), ("fixed", font(order.mono_font()))];
    let sections = [("Appearance", look), ("Fonts", fonts)];
    let is_there = |(key, value): &(&str, String)| text.lines().any(|line| line == format!("{key}={value}"));
    if !made && sections.iter().flat_map(|(_, values)| values).all(is_there) {
        return Ok(false);
    }
    // The tool only notices when its config changes, not when the colour scheme does. That is why the config
    // is written even if its text is the same.
    write_anew(&config, &with(&text, &sections)).map(|()| true)
}

/// Returns the file with these values set, and everything else as it was.
fn with(text: &str, sections: &Sections) -> String {
    let text = if text.is_empty() { "[Appearance]\nstyle=Fusion" } else { text };
    let mut lines: Vec<String> = text.lines().map(Into::into).collect();
    for (name, values) in sections {
        let head = format!("[{name}]");
        let start = lines.iter().position(|line| *line == head).unwrap_or_else(|| {
            lines.extend([String::new(), head]);
            lines.len() - 1
        }) + 1;
        let end =
            lines[start..].iter().position(|line| line.starts_with('[')).map_or(lines.len(), |n| start + n);
        let is_set = |line: &str| values.iter().any(|(key, _)| line.split('=').next() == Some(key));
        let mut section: Vec<_> = lines[start..end].iter().filter(|line| !is_set(line)).cloned().collect();
        while section.last().is_some_and(String::is_empty) {
            section.pop();
        }
        section.extend(values.iter().map(|(key, value)| format!("{key}={value}")));
        if end < lines.len() {
            section.push(String::new());
        }
        lines.splice(start..end, section);
    }
    lines.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::{desk::tests::Home, order::tests::order};

    #[test]
    fn the_rest_of_the_file_stays() {
        let text = "[Appearance]\nstyle=Breeze\nicon_theme=old\n\n[Interface]\nx=1\n";
        let set = [
            ("Appearance", vec![("icon_theme", "new".to_owned())]),
            ("Fonts", vec![("fixed", "f".to_owned())]),
        ];
        let new = "[Appearance]\nstyle=Breeze\nicon_theme=new\n\n[Interface]\nx=1\n\n[Fonts]\nfixed=f\n";
        assert_eq!(with(text, &set), new);
        assert_eq!(with(new, &set), new);
    }

    #[test]
    fn each_change_is_a_new_path_for_qt_6() {
        let home = Home::new("qt");
        let scheme = |color| {
            files(&home.0, Some(&order("nord/dark", false, color))).unwrap();
            let text = read(&home.0.config.join("qt6ct/qt6ct.conf")).unwrap();
            text.lines()
                .find(|line| line.starts_with("color_scheme_path="))
                .unwrap()
                .rsplit('/')
                .next()
                .unwrap()
                .to_owned()
        };
        let all = ["#ff8000", "#ff8000", "#0080ff", "#ff8000"].map(scheme);
        assert_eq!(all, ["qt-1.colors", "qt-1.colors", "qt-2.colors", "qt-1.colors"]);
    }
}
