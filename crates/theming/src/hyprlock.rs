//! hyprlock: its colours, and its texts, date and keyboard layouts in the bar's language. hyprlock reads its
//! config each time the screen is locked.

use crate::{
    desk::{ChangeResult, Desk, read_or_empty, write_if_changed},
    theme_request::ThemeRequest,
};
use serde_json::Value as Json;
use std::{collections::BTreeMap, fs, path::Path};

const CONFIG: &str = "hyprlock.conf";
/// hyprlock's own variable for the keyboard layout, which gives its name in English.
const LAYOUT_VARIABLE: &str = "$LAYOUT";

/// If hyprlock is left out of the theme, the file stays but is empty, because hyprlock would complain if a
/// file that it includes didn't exist.
pub fn update_files(desk: &Desk, theme_request: Option<&ThemeRequest>) -> ChangeResult {
    let path = desk.output.join(CONFIG);
    let Some(theme_request) = theme_request else {
        return if path.exists() {
            write_if_changed(&path, "# hyprlock: left out of the bar's theme\n")
        } else {
            Ok(false)
        };
    };
    let keyboard_layouts = desk
        .command_output(&["hyprctl", "devices", "-j"])
        .map(|output| main_keyboard_layouts(&output))
        .unwrap_or_default();
    let layout_text = if keyboard_layouts.is_empty() {
        LAYOUT_VARIABLE.into()
    } else {
        LayoutNames::read(&theme_request.language).layout_label(&keyboard_layouts)
    };
    let date_text = date_command(&theme_request.long_date, &theme_request.locale);
    let extra_values =
        [("password", theme_request.password_label.as_str()), ("layout", &layout_text), ("date", &date_text)];
    write_if_changed(&path, &desk.fill_template_with(CONFIG, theme_request, &extra_values)?)
}

/// Returns the command that prints the date. hyprlock runs it every minute.
fn date_command(pattern: &str, locale: &str) -> String {
    if pattern.is_empty() {
        return "date +\"%A, %d %B %Y\"".into();
    }
    // The format is put inside quotes, in a file where # starts a comment and $ starts a variable. Characters
    // with a meaning there are removed.
    let format: String =
        date_format(pattern).chars().filter(|character| !"\"#$`\\".contains(*character)).collect();
    let is_locale = locale.split_once('_').is_some_and(|(language, country)| {
        (2..=3).contains(&language.len())
            && language.chars().all(|character| character.is_ascii_lowercase())
            && country.len() == 2
            && country.chars().all(|character| character.is_ascii_uppercase())
    });
    let locale = if is_locale { format!("LC_TIME={locale}.UTF-8 ") } else { String::new() };
    format!("{locale}date +\"{format}\"")
}

/// Turns a pattern such as "dddd d MMMM" into the format of date(1): "%A %-d %B".
fn date_format(pattern: &str) -> String {
    const PATTERN_CODES: [(&str, &str); 10] = [
        ("dddd", "%A"),
        ("ddd", "%a"),
        ("dd", "%d"),
        ("d", "%-d"),
        ("MMMM", "%B"),
        ("MMM", "%b"),
        ("MM", "%m"),
        ("M", "%-m"),
        ("yyyy", "%Y"),
        ("yy", "%y"),
    ];
    let (mut format, mut rest) = (String::new(), pattern);
    while let Some(first) = rest.chars().next() {
        if first == '\'' {
            let (literal, after) = rest[1..].split_once('\'').unwrap_or((&rest[1..], ""));
            format += &if literal.is_empty() { "'".into() } else { literal.replace('%', "%%") };
            rest = after;
        } else if let Some((pattern_code, date_code)) =
            PATTERN_CODES.iter().find(|(pattern_code, _)| rest.starts_with(pattern_code))
        {
            format += date_code;
            rest = &rest[pattern_code.len()..];
        } else {
            if first == '%' {
                format.push('%');
            }
            format.push(first);
            rest = &rest[first.len_utf8()..];
        }
    }
    format
}

/// Returns the layouts of the main keyboard, each with its variant.
fn main_keyboard_layouts(devices_json: &str) -> Vec<(String, String)> {
    let devices: Json = serde_json::from_str(devices_json).unwrap_or_default();
    let keyboards = devices["keyboards"].as_array();
    let Some(main) =
        keyboards.and_then(|keyboards| keyboards.iter().find(|keyboard| keyboard["main"] == true))
    else {
        return Vec::new();
    };
    let split_list =
        |key: &str| main[key].as_str().unwrap_or_default().split(',').map(|part| part.trim().to_owned());
    let mut variants = split_list("variant");
    let layouts = split_list("layout").filter(|layout| !layout.is_empty());
    layouts.map(|layout| (layout, variants.next().unwrap_or_default())).collect()
}

/// The names of keyboard layouts, from xkb's own list, and the names of languages.
#[derive(Default)]
struct LayoutNames {
    layouts: BTreeMap<(String, String), LayoutInfo>,
    /// The English names of the languages, by their codes of three letters.
    languages: BTreeMap<String, String>,
    layout_translations: Translations,
    language_translations: Translations,
}

#[derive(Debug, Clone, Default, PartialEq)]
struct LayoutInfo {
    name: String,
    description: String,
    language: String,
}

impl LayoutNames {
    fn read(language: &str) -> Self {
        let layout_rules = read_or_empty(Path::new("/usr/share/X11/xkb/rules/evdev.xml")).unwrap_or_default();
        let language_codes =
            read_or_empty(Path::new("/usr/share/iso-codes/json/iso_639-3.json")).unwrap_or_default();
        Self {
            layouts: parse_layouts(&layout_rules),
            languages: parse_languages(&language_codes),
            layout_translations: Translations::read(language, "xkeyboard-config"),
            language_translations: Translations::read(language, "iso_639-3"),
        }
    }

    /// Returns the text for hyprlock's config with the names to show, one for each layout in the same order.
    fn layout_label(&self, layouts: &[(String, String)]) -> String {
        let names: Option<Vec<_>> =
            layouts.iter().map(|(layout, variant)| self.layout_name(layout, variant)).collect();
        names.map_or(LAYOUT_VARIABLE.into(), |names| format!("{LAYOUT_VARIABLE}[{}]", names.join(",")))
    }

    /// Returns the name of a layout. It is the name of the language, such as "Svenska" where xkb has
    /// "Svensk", followed by what xkb has in brackets after it.
    fn layout_name(&self, layout: &str, variant: &str) -> Option<String> {
        let find_layout = |variant: &str| self.layouts.get(&(layout.to_owned(), variant.to_owned()));
        let layout_info = find_layout(variant).or_else(|| find_layout(""))?;
        let mut layout_name = self.layout_translations.translate(&layout_info.description).to_owned();
        if let Some(language) = self.languages.get(&layout_info.language) {
            let language_name = self.language_translations.translate(language);
            let mut letters = language_name.chars();
            let first_letter: String = letters.next().into_iter().flat_map(char::to_uppercase).collect();
            let note =
                layout_name.find('(').map(|index| format!(" {}", &layout_name[index..])).unwrap_or_default();
            layout_name = format!("{first_letter}{}{note}", letters.as_str());
        }
        // In hyprlock's config, the names are separated by commas and the list ends with a bracket, so a name
        // can't contain those.
        Some(layout_name.replace(',', " ·").replace('[', "(").replace(']', ")").replace('#', ""))
    }
}

/// Reads xkb's list of layouts by name and variant. The layout itself has "" as its variant.
fn parse_layouts(rules: &str) -> BTreeMap<(String, String), LayoutInfo> {
    let mut layouts = BTreeMap::new();
    let (mut layout, mut variant): (Option<LayoutInfo>, Option<LayoutInfo>) = (None, None);
    for part in rules.split('<') {
        let Some((tag, text)) = part.split_once('>') else { continue };
        let text = || text.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&");
        match tag {
            "layout" => layout = Some(LayoutInfo::default()),
            "variant" => variant = Some(LayoutInfo::default()),
            "/variant" => {
                if let (Some(parent), Some(mut finished_variant)) = (&layout, variant.take()) {
                    if finished_variant.language.is_empty() {
                        finished_variant.language.clone_from(&parent.language);
                    }
                    layouts.insert((parent.name.clone(), finished_variant.name.clone()), finished_variant);
                }
            }
            "/layout" => {
                if let Some(finished_layout) = layout.take() {
                    layouts.insert((finished_layout.name.clone(), String::new()), finished_layout);
                }
            }
            _ => {
                let Some(current) = variant.as_mut().or(layout.as_mut()) else { continue };
                match tag {
                    "name" => current.name = text(),
                    "description" => current.description = text(),
                    "iso639Id" if current.language.is_empty() => current.language = text(),
                    _ => {}
                }
            }
        }
    }
    layouts
}

fn parse_languages(codes_json: &str) -> BTreeMap<String, String> {
    let codes: Json = serde_json::from_str(codes_json).unwrap_or_default();
    let entries = codes["639-3"].as_array().into_iter().flatten();
    entries
        .filter_map(|entry| Some((entry["alpha_3"].as_str()?.to_owned(), entry["name"].as_str()?.to_owned())))
        .collect()
}

/// The translated texts of a program, from its gettext file.
#[derive(Default)]
struct Translations(BTreeMap<String, String>);

impl Translations {
    fn read(language: &str, program: &str) -> Self {
        // The language becomes the name of a folder in a path, so nothing else is allowed in it.
        if !language.chars().all(|character| character.is_ascii_alphabetic() || character == '_') {
            return Self::default();
        }
        let file = fs::read(format!("/usr/share/locale/{language}/LC_MESSAGES/{program}.mo"));
        Self(file.ok().and_then(|file| parse_gettext(&file)).unwrap_or_default())
    }

    fn translate<'a>(&'a self, english: &'a str) -> &'a str {
        self.0.get(english).filter(|translation| !translation.is_empty()).map_or(english, String::as_str)
    }
}

/// Reads a gettext file. It has two tables with the length and position of each text: one for the English
/// texts, and one for the translations.
fn parse_gettext(file: &[u8]) -> Option<BTreeMap<String, String>> {
    const LITTLE_ENDIAN_START: [u8; 4] = [0xde, 0x12, 0x04, 0x95];
    let is_little = file.starts_with(&LITTLE_ENDIAN_START);
    let number_at = |offset: usize| {
        let four_bytes: [u8; 4] = file.get(offset..offset.checked_add(4)?)?.try_into().ok()?;
        usize::try_from(if is_little {
            u32::from_le_bytes(four_bytes)
        } else {
            u32::from_be_bytes(four_bytes)
        })
        .ok()
    };
    if number_at(0)? != 0x9504_12de {
        return None;
    }
    let text_at = |offset: usize| {
        let (length, start) = (number_at(offset)?, number_at(offset.checked_add(4)?)?);
        Some(String::from_utf8_lossy(file.get(start..start.checked_add(length)?)?).into_owned())
    };
    let (text_count, english_table, translated_table) = (number_at(8)?, number_at(12)?, number_at(16)?);
    let text_pair = |i: usize| {
        Some((text_at(english_table.checked_add(i * 8)?)?, text_at(translated_table.checked_add(i * 8)?)?))
    };
    (0..text_count).map(text_pair).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_become_date_commands() {
        assert_eq!(date_format("dddd d MMMM yyyy"), "%A %-d %B %Y");
        assert_eq!(date_format("dddd, d. MMMM yyyy 'um' dd/MM/yy"), "%A, %-d. %B %Y um %d/%m/%y");
        assert_eq!(date_format("yyyy年M月d日dddd 5% ''"), "%Y年%-m月%-d日%A 5%% '");
        assert_eq!(date_command("dddd d MMMM yyyy", "sv_SE"), "LC_TIME=sv_SE.UTF-8 date +\"%A %-d %B %Y\"");
        assert_eq!(date_command("d MMMM", "sv; rm -rf"), "date +\"%-d %B\"");
        assert_eq!(
            date_command("d '\"; $(rm) `rm`' M", "sv_SE"),
            "LC_TIME=sv_SE.UTF-8 date +\"%-d ; (rm) rm %-m\""
        );
        assert_eq!(date_command("", "sv_SE"), "date +\"%A, %d %B %Y\"");
    }

    #[test]
    fn layouts_are_named_by_language() {
        let rules = "<layoutList><layout><configItem><name>se</name><!-- x --><description>Swedish</description><languageList>\
            <iso639Id>swe</iso639Id></languageList></configItem><variantList><variant><configItem><name>nodeadkeys</name>\
            <description>Swedish (no dead keys)</description></configItem></variant></variantList></layout>\
            <layout><configItem><name>us</name><description>English (US, intl.)</description><languageList>\
            <iso639Id>eng</iso639Id></languageList></configItem></layout>\
            <layout><configItem><name>xx</name><description>Some &amp; layout</description></configItem></layout></layoutList>";
        let translations = |pairs: &[(&str, &str)]| {
            Translations(pairs.iter().map(|(first, second)| ((*first).into(), (*second).into())).collect())
        };
        let mut names = LayoutNames {
            layouts: parse_layouts(rules),
            languages: parse_languages(
                r#"{"639-3":[{"alpha_3":"swe","name":"Swedish"},{"alpha_3":"eng","name":"English"}]}"#,
            ),
            ..LayoutNames::default()
        };
        let label_of = |names: &LayoutNames, pairs: &[(&str, &str)]| {
            names.layout_label(
                &pairs.iter().map(|(first, second)| ((*first).into(), (*second).into())).collect::<Vec<_>>(),
            )
        };
        assert_eq!(label_of(&names, &[("se", ""), ("us", "")]), "$LAYOUT[Swedish,English (US · intl.)]");
        assert_eq!(label_of(&names, &[("se", "nodeadkeys")]), "$LAYOUT[Swedish (no dead keys)]");
        assert_eq!(label_of(&names, &[("se", "unknown"), ("xx", "")]), "$LAYOUT[Swedish,Some & layout]");
        assert_eq!(label_of(&names, &[("se", ""), ("zz", "")]), "$LAYOUT");
        names.language_translations = translations(&[("Swedish", "svenska")]);
        names.layout_translations =
            translations(&[("Swedish (no dead keys)", "Svensk (utan stumma tangenter)")]);
        assert_eq!(label_of(&names, &[("se", "nodeadkeys")]), "$LAYOUT[Svenska (utan stumma tangenter)]");
    }

    #[test]
    fn main_keyboard_layouts_are_found() {
        let devices = r#"{"keyboards":[{"main":false,"layout":"de"},{"main":true,"layout":"se, us","variant":",intl"}]}"#;
        assert_eq!(
            main_keyboard_layouts(devices),
            [("se".into(), String::new()), ("us".into(), "intl".into())]
        );
        assert!(
            main_keyboard_layouts("").is_empty()
                && main_keyboard_layouts(r#"{"keyboards":[{"main":true,"layout":""}]}"#).is_empty()
        );
    }

    #[test]
    fn a_gettext_file_is_parsed() {
        let mut file = Vec::new();
        // First the header with its numbers, then the two tables, and then the texts.
        for number in [0x9504_12de_u32, 0, 1, 20, 28, 1, 36, 3, 37] {
            file.extend(number.to_le_bytes());
        }
        file.extend(b"aABC");
        assert_eq!(parse_gettext(&file).map(|translations| translations["a"].clone()), Some("ABC".into()));
        assert!(
            parse_gettext(&file[..39]).is_none()
                && parse_gettext(b"nothing").is_none()
                && parse_gettext(b"").is_none()
        );
    }
}
