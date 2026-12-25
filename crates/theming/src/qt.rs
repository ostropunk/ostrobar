//! Qt 5 and 6, through qt5ct and qt6ct. Each of them gets a colour scheme, and the fonts and icons in its
//! config, which it watches for changes.

use crate::{
    desk::{ChangeResult, Desk, read_or_empty, write_always, write_if_changed},
    theme_request::ThemeRequest,
};

struct QtTool {
    config_file: &'static str,
    template: &'static str,
    /// The names of the colour scheme's file. A KDE app remembers a scheme by its path and doesn't read it
    /// again. With two names that take turns, each change has a new path.
    scheme_files: &'static [&'static str],
    /// The rest of a font in Qt's format, after its family and size.
    font_suffix: &'static str,
}

const TOOLS: [QtTool; 2] = [
    QtTool {
        config_file: "qt6ct/qt6ct.conf",
        template: "qt.colors",
        scheme_files: &["qt-1.colors", "qt-2.colors"],
        font_suffix: "-1,5,400,0,0,0,0,0,0,0,0,0,0,1",
    },
    QtTool {
        config_file: "qt5ct/qt5ct.conf",
        template: "qt5ct.conf",
        scheme_files: &["qt5ct-colors.conf"],
        font_suffix: "-1,5,50,0,0,0,0,0",
    },
];

type Sections<'a> = [(&'a str, Vec<(&'a str, String)>)];

pub fn update_files(desk: &Desk, theme_request: Option<&ThemeRequest>) -> ChangeResult {
    TOOLS
        .iter()
        .try_fold(false, |has_changed, tool| Ok(has_changed | update_tool(tool, desk, theme_request)?))
}

fn update_tool(tool: &QtTool, desk: &Desk, theme_request: Option<&ThemeRequest>) -> ChangeResult {
    let config = desk.config.join(tool.config_file);
    let text = read_or_empty(&config)?;
    let Some(theme_request) = theme_request else {
        let is_removed = desk.remove_files(tool.scheme_files)?;
        if is_removed && !text.is_empty() {
            write_if_changed(
                &config,
                &set_values(&text, &[("Appearance", vec![("custom_palette", "false".into())])]),
            )?;
        }
        return Ok(is_removed);
    };
    let scheme_path = |name: &str| desk.output.join(name).display().to_string();
    let current_index = tool
        .scheme_files
        .iter()
        .position(|name| text.lines().any(|line| line == format!("color_scheme_path={}", scheme_path(name))));
    let colors = desk.fill_template(tool.template, theme_request)?;
    let next_index = match current_index {
        Some(index) if read_or_empty(&desk.output.join(tool.scheme_files[index]))? == colors => index,
        Some(index) => (index + 1) % tool.scheme_files.len(),
        None => 0,
    };
    let name = tool.scheme_files[next_index];
    let is_colors_changed = write_if_changed(&desk.output.join(name), &colors)?;
    let font = |family: &str| format!("\"{family},{},{}\"", theme_request.font_size(), tool.font_suffix);
    let appearance = vec![
        ("custom_palette", "true".into()),
        ("color_scheme_path", scheme_path(name)),
        ("icon_theme", theme_request.icons().into()),
    ];
    let fonts = vec![("general", font(theme_request.font())), ("fixed", font(theme_request.mono_font()))];
    let sections = [("Appearance", appearance), ("Fonts", fonts)];
    let is_already_set =
        |(key, value): &(&str, String)| text.lines().any(|line| line == format!("{key}={value}"));
    if !is_colors_changed && sections.iter().flat_map(|(_, values)| values).all(is_already_set) {
        return Ok(false);
    }
    // The tool only notices when its config changes, not when the colour scheme does. That is why the config
    // is written even if its text is the same.
    write_always(&config, &set_values(&text, &sections)).map(|()| true)
}

/// Returns the file with these values set, and everything else as it was.
fn set_values(text: &str, sections: &Sections) -> String {
    let text = if text.is_empty() { "[Appearance]\nstyle=Fusion" } else { text };
    let mut lines: Vec<String> = text.lines().map(Into::into).collect();
    for (name, values) in sections {
        let header = format!("[{name}]");
        let start = lines.iter().position(|line| *line == header).unwrap_or_else(|| {
            lines.extend([String::new(), header]);
            lines.len() - 1
        }) + 1;
        let end = lines[start..]
            .iter()
            .position(|line| line.starts_with('['))
            .map_or(lines.len(), |offset| start + offset);
        let is_replaced = |line: &str| values.iter().any(|(key, _)| line.split('=').next() == Some(key));
        let mut section: Vec<_> =
            lines[start..end].iter().filter(|line| !is_replaced(line)).cloned().collect();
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
    use crate::{desk::tests::TestHome, theme_request::tests::sample_theme_request};

    #[test]
    fn the_rest_of_the_file_stays() {
        let text = "[Appearance]\nstyle=Breeze\nicon_theme=old\n\n[Interface]\nx=1\n";
        let sections = [
            ("Appearance", vec![("icon_theme", "new".to_owned())]),
            ("Fonts", vec![("fixed", "f".to_owned())]),
        ];
        let expected = "[Appearance]\nstyle=Breeze\nicon_theme=new\n\n[Interface]\nx=1\n\n[Fonts]\nfixed=f\n";
        assert_eq!(set_values(text, &sections), expected);
        assert_eq!(set_values(expected, &sections), expected);
    }

    #[test]
    fn each_change_is_a_new_path_for_qt_6() {
        let home = TestHome::new("qt");
        let scheme_after = |color| {
            update_files(&home.desk, Some(&sample_theme_request("nord/dark", false, color))).unwrap();
            let text = read_or_empty(&home.desk.config.join("qt6ct/qt6ct.conf")).unwrap();
            text.lines()
                .find(|line| line.starts_with("color_scheme_path="))
                .unwrap()
                .rsplit('/')
                .next()
                .unwrap()
                .to_owned()
        };
        let schemes = ["#ff8000", "#ff8000", "#0080ff", "#ff8000"].map(scheme_after);
        assert_eq!(schemes, ["qt-1.colors", "qt-1.colors", "qt-2.colors", "qt-1.colors"]);
    }
}
