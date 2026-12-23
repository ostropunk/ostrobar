//! hyprlock: its colours, and its texts, date and keyboard layouts in the bar's language. hyprlock reads its
//! config each time the screen is locked.

use crate::{
    desk::{Desk, Done, read, write},
    order::Order,
};
use serde_json::Value as Json;
use std::{collections::BTreeMap, fs, path::Path};

const CONFIG: &str = "hyprlock.conf";
/// hyprlock's own variable for the keyboard layout, which gives its name in English.
const ITS_OWN: &str = "$LAYOUT";

/// If hyprlock is left out of the theme, the file stays but is empty, because hyprlock would complain if a
/// file that it includes didn't exist.
pub fn files(desk: &Desk, order: Option<&Order>) -> Done {
    let path = desk.out.join(CONFIG);
    let Some(order) = order else {
        return if path.exists() {
            write(&path, "# hyprlock: left out of the bar's theme\n")
        } else {
            Ok(false)
        };
    };
    let layouts = desk.ask(&["hyprctl", "devices", "-j"]).map(|said| layouts(&said)).unwrap_or_default();
    let layout =
        if layouts.is_empty() { ITS_OWN.into() } else { Names::read(&order.language).label(&layouts) };
    let date = date(&order.long_date, &order.locale);
    let more = [("password", order.password.as_str()), ("layout", &layout), ("date", &date)];
    write(&path, &desk.fill_with(CONFIG, order, &more)?)
}

/// Returns the command that prints the date. hyprlock runs it every minute.
fn date(pattern: &str, locale: &str) -> String {
    if pattern.is_empty() {
        return "date +\"%A, %d %B %Y\"".into();
    }
    // The format is put inside quotes, in a file where # starts a comment and $ starts a variable. Characters
    // with a meaning there are removed.
    let format: String = for_date(pattern).chars().filter(|c| !"\"#$`\\".contains(*c)).collect();
    let is_locale = locale.split_once('_').is_some_and(|(language, country)| {
        (2..=3).contains(&language.len())
            && language.chars().all(|c| c.is_ascii_lowercase())
            && country.len() == 2
            && country.chars().all(|c| c.is_ascii_uppercase())
    });
    let locale = if is_locale { format!("LC_TIME={locale}.UTF-8 ") } else { String::new() };
    format!("{locale}date +\"{format}\"")
}

/// Turns a pattern such as "dddd d MMMM" into the format of date(1): "%A %-d %B".
fn for_date(pattern: &str) -> String {
    const SIGNS: [(&str, &str); 10] = [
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
    let (mut out, mut rest) = (String::new(), pattern);
    while let Some(first) = rest.chars().next() {
        if first == '\'' {
            let (said, after) = rest[1..].split_once('\'').unwrap_or((&rest[1..], ""));
            out += &if said.is_empty() { "'".into() } else { said.replace('%', "%%") };
            rest = after;
        } else if let Some((sign, its)) = SIGNS.iter().find(|(sign, _)| rest.starts_with(sign)) {
            out += its;
            rest = &rest[sign.len()..];
        } else {
            if first == '%' {
                out.push('%');
            }
            out.push(first);
            rest = &rest[first.len_utf8()..];
        }
    }
    out
}

/// Returns the layouts of the main keyboard, each with its variant.
fn layouts(devices: &str) -> Vec<(String, String)> {
    let devices: Json = serde_json::from_str(devices).unwrap_or_default();
    let all = devices["keyboards"].as_array();
    let Some(main) = all.and_then(|all| all.iter().find(|one| one["main"] == true)) else {
        return Vec::new();
    };
    let parts = |key: &str| main[key].as_str().unwrap_or_default().split(',').map(|s| s.trim().to_owned());
    let mut variants = parts("variant");
    let layouts = parts("layout").filter(|layout| !layout.is_empty());
    layouts.map(|layout| (layout, variants.next().unwrap_or_default())).collect()
}

/// The names of keyboard layouts, from xkb's own list, and the names of languages.
#[derive(Default)]
struct Names {
    layouts: BTreeMap<(String, String), Item>,
    /// The English names of the languages, by their codes of three letters.
    languages: BTreeMap<String, String>,
    layout_words: Catalog,
    language_words: Catalog,
}

#[derive(Debug, Clone, Default, PartialEq)]
struct Item {
    name: String,
    description: String,
    language: String,
}

impl Names {
    fn read(language: &str) -> Self {
        let rules = read(Path::new("/usr/share/X11/xkb/rules/evdev.xml")).unwrap_or_default();
        let codes = read(Path::new("/usr/share/iso-codes/json/iso_639-3.json")).unwrap_or_default();
        Self {
            layouts: listed(&rules),
            languages: languages(&codes),
            layout_words: Catalog::read(language, "xkeyboard-config"),
            language_words: Catalog::read(language, "iso_639-3"),
        }
    }

    /// Returns the text for hyprlock's config with the names to show, one for each layout in the same order.
    fn label(&self, layouts: &[(String, String)]) -> String {
        let names: Option<Vec<_>> =
            layouts.iter().map(|(layout, variant)| self.name(layout, variant)).collect();
        names.map_or(ITS_OWN.into(), |names| format!("{ITS_OWN}[{}]", names.join(",")))
    }

    /// Returns the name of a layout. It is the name of the language, such as "Svenska" where xkb has
    /// "Svensk", followed by what xkb has in brackets after it.
    fn name(&self, layout: &str, variant: &str) -> Option<String> {
        let found = |variant: &str| self.layouts.get(&(layout.to_owned(), variant.to_owned()));
        let item = found(variant).or_else(|| found(""))?;
        let mut said = self.layout_words.said(&item.description).to_owned();
        if let Some(language) = self.languages.get(&item.language) {
            let name = self.language_words.said(language);
            let mut letters = name.chars();
            let first: String = letters.next().into_iter().flat_map(char::to_uppercase).collect();
            let more = said.find('(').map(|at| format!(" {}", &said[at..])).unwrap_or_default();
            said = format!("{first}{}{more}", letters.as_str());
        }
        // In hyprlock's config, the names are separated by commas and the list ends with a bracket, so a name
        // can't contain those.
        Some(said.replace(',', " ·").replace('[', "(").replace(']', ")").replace('#', ""))
    }
}

/// Reads xkb's list of layouts by name and variant. The layout itself has "" as its variant.
fn listed(rules: &str) -> BTreeMap<(String, String), Item> {
    let mut all = BTreeMap::new();
    let (mut layout, mut variant): (Option<Item>, Option<Item>) = (None, None);
    for part in rules.split('<') {
        let Some((tag, text)) = part.split_once('>') else { continue };
        let text = || text.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&");
        match tag {
            "layout" => layout = Some(Item::default()),
            "variant" => variant = Some(Item::default()),
            "/variant" => {
                if let (Some(of), Some(mut one)) = (&layout, variant.take()) {
                    if one.language.is_empty() {
                        one.language.clone_from(&of.language);
                    }
                    all.insert((of.name.clone(), one.name.clone()), one);
                }
            }
            "/layout" => {
                if let Some(one) = layout.take() {
                    all.insert((one.name.clone(), String::new()), one);
                }
            }
            _ => {
                let Some(one) = variant.as_mut().or(layout.as_mut()) else { continue };
                match tag {
                    "name" => one.name = text(),
                    "description" => one.description = text(),
                    "iso639Id" if one.language.is_empty() => one.language = text(),
                    _ => {}
                }
            }
        }
    }
    all
}

fn languages(codes: &str) -> BTreeMap<String, String> {
    let codes: Json = serde_json::from_str(codes).unwrap_or_default();
    let all = codes["639-3"].as_array().into_iter().flatten();
    all.filter_map(|one| Some((one["alpha_3"].as_str()?.to_owned(), one["name"].as_str()?.to_owned())))
        .collect()
}

/// The translated texts of a program, from its gettext file.
#[derive(Default)]
struct Catalog(BTreeMap<String, String>);

impl Catalog {
    fn read(language: &str, program: &str) -> Self {
        // The language becomes the name of a folder in a path, so nothing else is allowed in it.
        if !language.chars().all(|c| c.is_ascii_alphabetic() || c == '_') {
            return Self::default();
        }
        let file = fs::read(format!("/usr/share/locale/{language}/LC_MESSAGES/{program}.mo"));
        Self(file.ok().and_then(|file| parsed(&file)).unwrap_or_default())
    }

    fn said<'a>(&'a self, english: &'a str) -> &'a str {
        self.0.get(english).filter(|said| !said.is_empty()).map_or(english, String::as_str)
    }
}

/// Reads a gettext file. It has two tables with the length and position of each text: one for the English
/// texts, and one for the translations.
fn parsed(file: &[u8]) -> Option<BTreeMap<String, String>> {
    const LITTLE: [u8; 4] = [0xde, 0x12, 0x04, 0x95];
    let is_little = file.starts_with(&LITTLE);
    let number = |at: usize| {
        let four: [u8; 4] = file.get(at..at.checked_add(4)?)?.try_into().ok()?;
        usize::try_from(if is_little { u32::from_le_bytes(four) } else { u32::from_be_bytes(four) }).ok()
    };
    if number(0)? != 0x9504_12de {
        return None;
    }
    let text = |at: usize| {
        let (long, from) = (number(at)?, number(at.checked_add(4)?)?);
        Some(String::from_utf8_lossy(file.get(from..from.checked_add(long)?)?).into_owned())
    };
    let (count, english, translated) = (number(8)?, number(12)?, number(16)?);
    let pair = |i: usize| Some((text(english.checked_add(i * 8)?)?, text(translated.checked_add(i * 8)?)?));
    (0..count).map(pair).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_date_as_the_command_has_it() {
        assert_eq!(for_date("dddd d MMMM yyyy"), "%A %-d %B %Y");
        assert_eq!(for_date("dddd, d. MMMM yyyy 'um' dd/MM/yy"), "%A, %-d. %B %Y um %d/%m/%y");
        assert_eq!(for_date("yyyy年M月d日dddd 5% ''"), "%Y年%-m月%-d日%A 5%% '");
        assert_eq!(date("dddd d MMMM yyyy", "sv_SE"), "LC_TIME=sv_SE.UTF-8 date +\"%A %-d %B %Y\"");
        assert_eq!(date("d MMMM", "sv; rm -rf"), "date +\"%-d %B\"");
        assert_eq!(date("d '\"; $(rm) `rm`' M", "sv_SE"), "LC_TIME=sv_SE.UTF-8 date +\"%-d ; (rm) rm %-m\"");
        assert_eq!(date("", "sv_SE"), "date +\"%A, %d %B %Y\"");
    }

    #[test]
    fn the_layouts_by_their_language() {
        let rules = "<layoutList><layout><configItem><name>se</name><!-- x --><description>Swedish</description><languageList>\
            <iso639Id>swe</iso639Id></languageList></configItem><variantList><variant><configItem><name>nodeadkeys</name>\
            <description>Swedish (no dead keys)</description></configItem></variant></variantList></layout>\
            <layout><configItem><name>us</name><description>English (US, intl.)</description><languageList>\
            <iso639Id>eng</iso639Id></languageList></configItem></layout>\
            <layout><configItem><name>xx</name><description>Some &amp; layout</description></configItem></layout></layoutList>";
        let words =
            |all: &[(&str, &str)]| Catalog(all.iter().map(|(a, b)| ((*a).into(), (*b).into())).collect());
        let mut names = Names {
            layouts: listed(rules),
            languages: languages(
                r#"{"639-3":[{"alpha_3":"swe","name":"Swedish"},{"alpha_3":"eng","name":"English"}]}"#,
            ),
            ..Names::default()
        };
        let label = |names: &Names, all: &[(&str, &str)]| {
            names.label(&all.iter().map(|(a, b)| ((*a).into(), (*b).into())).collect::<Vec<_>>())
        };
        assert_eq!(label(&names, &[("se", ""), ("us", "")]), "$LAYOUT[Swedish,English (US · intl.)]");
        assert_eq!(label(&names, &[("se", "nodeadkeys")]), "$LAYOUT[Swedish (no dead keys)]");
        assert_eq!(label(&names, &[("se", "unknown"), ("xx", "")]), "$LAYOUT[Swedish,Some & layout]");
        assert_eq!(label(&names, &[("se", ""), ("zz", "")]), "$LAYOUT");
        names.language_words = words(&[("Swedish", "svenska")]);
        names.layout_words = words(&[("Swedish (no dead keys)", "Svensk (utan stumma tangenter)")]);
        assert_eq!(label(&names, &[("se", "nodeadkeys")]), "$LAYOUT[Svenska (utan stumma tangenter)]");
    }

    #[test]
    fn the_main_keyboards_layouts() {
        let devices = r#"{"keyboards":[{"main":false,"layout":"de"},{"main":true,"layout":"se, us","variant":",intl"}]}"#;
        assert_eq!(layouts(devices), [("se".into(), String::new()), ("us".into(), "intl".into())]);
        assert!(layouts("").is_empty() && layouts(r#"{"keyboards":[{"main":true,"layout":""}]}"#).is_empty());
    }

    #[test]
    fn gettexts_file() {
        let mut file = Vec::new();
        // First the header with its numbers, then the two tables, and then the texts.
        for number in [0x9504_12de_u32, 0, 1, 20, 28, 1, 36, 3, 37] {
            file.extend(number.to_le_bytes());
        }
        file.extend(b"aABC");
        assert_eq!(parsed(&file).map(|all| all["a"].clone()), Some("ABC".into()));
        assert!(parsed(&file[..39]).is_none() && parsed(b"nothing").is_none() && parsed(b"").is_none());
    }
}
