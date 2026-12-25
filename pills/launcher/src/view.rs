//! What the launcher shows: its tab, the field that appears when the user points at it, and the whole
//! launcher.

use crate::{Launcher, TABS, Tab, answer_id, is_answer_id, maths, web};
use ostrobar_pill::elements::{TextField, chip, column, glyph, line, text};
use ostrobar_protocol::{
    look::{CardWidth, Color, TextSize},
    node::{ChoiceItem, Kind, Node},
    view::{Style, View},
};

/// The height of the list, in rows of text. It is always the same, so that the card doesn't change size.
const LIST_ROWS: u16 = 14;
/// Shown instead of a text that looks like a password.
const HIDDEN_TEXT: &str = "••••••••";

impl Tab {
    fn icon(self) -> &'static str {
        match self {
            Self::Apps => "search",
            Self::Emoji => "emoji",
            Self::Symbols => "symbols",
            Self::Kaomoji => "kaomoji",
            Self::Clipboard => "clipboard",
        }
    }
}

impl Launcher {
    fn t(&self, key: &str) -> String {
        self.texts.t(key, &[])
    }

    fn count_text(&self, key: &str, count: usize) -> String {
        self.texts.t(key, &[("count", (count as f64).into())])
    }

    fn tab_label(&self, tab: Tab) -> String {
        self.t(&format!("tab.{}", tab.name()))
    }

    pub fn tab_view(&self) -> View {
        let (icon, color) =
            if self.copied_until.is_some() { ("copied", "success") } else { ("search", "text") };
        self.view(glyph(icon, TextSize::Medium, color), CardWidth::S)
    }

    pub fn peek(&self) -> View {
        // This field always searches the apps, whatever tab was open last.
        self.view(self.search_field(Tab::Apps, None), CardWidth::S)
    }

    pub fn full_card(&self) -> View {
        let tab_chip = |tab: Tab| chip(self.tab_label(tab), tab == self.tab, format!("tab:{}", tab.name()));
        let items = self.matching_items();
        let hit_count_text =
            if self.is_loading() { self.t("loading") } else { self.count_text("hits", items.len()) };
        let mut top_line: Vec<Node> = TABS.into_iter().map(tab_chip).collect();
        top_line.push(line(0.0, Vec::new()).grow());
        top_line.push(text(hit_count_text, TextSize::Tiny, "textFaint").id("hits"));
        let current_id = match items.iter().any(|item| item.id == self.selected_id) {
            true => self.selected_id.clone(),
            false => items.first().map(|item| item.id.clone()).unwrap_or_default(),
        };
        let empty_text = self.t(match self.tab {
            _ if self.is_loading() => "loading",
            Tab::Clipboard if self.clips.as_ref().is_some_and(Vec::is_empty) => "nothing_copied_yet",
            Tab::Clipboard => "nothing_matches",
            _ => "no_matches",
        });
        let choices = Kind::Choices {
            items,
            marked: current_id,
            action: "take".into(),
            mark_moved: Some("markMoved".into()),
            tiles: matches!(self.tab, Tab::Emoji | Tab::Symbols),
            rows: LIST_ROWS,
            empty: empty_text,
            takes_focus: false,
        };
        let root = column(
            2.0,
            vec![
                self.search_field(self.tab, Some("found")),
                line(1.5, top_line),
                Kind::Separator.into(),
                Node::from(choices).id("found"),
                Kind::Separator.into(),
                self.footer(),
            ],
        );
        self.view(root, CardWidth::M)
    }

    fn view(&self, root: Node, width: CardWidth) -> View {
        View { root, title: self.t("launcher"), width, style: Style::Panel, focus: None }
    }

    fn search_field(&self, tab: Tab, list_id: Option<&str>) -> Node {
        let placeholder = match tab {
            Tab::Apps => self.t("apps_maths_or_a_website"),
            Tab::Kaomoji => self.t("search_kaomoji"),
            Tab::Emoji => self.t("search_emoji"),
            Tab::Symbols => self.t("search_symbols"),
            Tab::Clipboard => self.t("search_clipboard"),
        };
        let field = TextField {
            placeholder,
            text: self.field_text.clone(),
            action: "enter".into(),
            edited: Some("typed".into()),
            icon: tab.icon().into(),
            picks: list_id.map(Into::into),
            focus_in_peek: true,
            ..TextField::default()
        };
        Node::from(field).id(format!("search {}", self.field_number))
    }

    /// The line at the bottom of the card: the name of the selected symbol, and what the keys do.
    pub fn footer(&self) -> Node {
        let selected_symbol = self.symbols.as_ref().filter(|_| self.tab.has_symbols()).and_then(|symbols| {
            symbols.get(if self.selected_id.is_empty() {
                self.first_id.as_deref()?
            } else {
                &self.selected_id
            })
        });
        let description =
            selected_symbol.map_or_else(String::new, |symbol| match (self.tab, symbol.text.chars().next()) {
                (Tab::Emoji | Tab::Symbols, Some(c)) => {
                    format!("{}   {}   U+{:X}", symbol.text, symbol.name, u32::from(c))
                }
                _ => symbol.name.clone(),
            });
        let selected_id = if self.selected_id.is_empty() {
            self.first_id.as_deref().unwrap_or_default()
        } else {
            &self.selected_id
        };
        let mut key_hints = vec![self.t(match self.tab {
            Tab::Apps if selected_id == "url" => "enter_opens_in_the_browser",
            Tab::Apps if selected_id == "web" => "enter_searches",
            Tab::Apps if !is_answer_id(selected_id) => "enter_starts",
            _ => "enter_copies_hint",
        })];
        if self.tab == Tab::Clipboard {
            key_hints.push(self.t("shift_del_removes"));
        }
        key_hints.extend([self.t("tab_switches"), self.t("esc_closes")]);
        let description_node = text(description, TextSize::Small, "textSoft").grow();
        line(4.0, vec![description_node, text(key_hints.join(" · "), TextSize::Tiny, "textFaint")]).id("foot")
    }

    /// Returns what matches the typed text.
    pub fn matching_items(&self) -> Vec<ChoiceItem> {
        match self.tab {
            Tab::Apps => self.matching_apps(),
            Tab::Clipboard => self.matching_clips(),
            tab => {
                let matches = self
                    .symbols
                    .iter()
                    .flat_map(|symbols| symbols.find_matches(tab, &self.typed_text, &self.history.recent));
                let symbol_item = |symbol: &crate::symbols::Symbol| ChoiceItem {
                    id: symbol.text.clone(),
                    label: symbol.text.clone(),
                    value: if tab == Tab::Kaomoji { symbol.name.clone() } else { String::new() },
                    // A screen reader has a name of its own for many of the characters, so only one name is said.
                    spoken: Some(if symbol.name.is_empty() { &symbol.text } else { &symbol.name }.clone()),
                    ..ChoiceItem::default()
                };
                matches.map(symbol_item).collect()
            }
        }
    }

    fn matching_apps(&self) -> Vec<ChoiceItem> {
        let new_item = |id: &str, label: String, detail: String, icon: &str, color: &str| ChoiceItem {
            id: id.into(),
            label,
            detail,
            icon: icon.into(),
            color: Some(Color::theme(color)),
            ..ChoiceItem::default()
        };
        let mut items = Vec::new();
        if let Some(expression) =
            maths::find_expression(&self.typed_text).filter(|_| !self.answer.1.is_empty())
        {
            let detail = self.texts.t("enter_copies", &[("expression", expression.into())]);
            let mut answer_item = new_item(
                &answer_id(&self.answer.1),
                format!("= {}", self.answer.1),
                detail,
                "calculator",
                "aqua",
            );
            answer_item.faint = self.answer.0 != expression;
            items.push(answer_item);
        }
        let address = web::full_address(&self.typed_text);
        if let Some(address) = &address {
            items.push(new_item("url", self.t("open_in_the_browser"), address.clone(), "web", "blue"));
        }
        items.extend(
            crate::apps::find_matches(&self.apps, &self.typed_text, &self.history.launches).into_iter().map(
                |app| ChoiceItem {
                    id: format!("app:{}", app.id),
                    label: app.name.clone(),
                    detail: if app.generic_name.is_empty() {
                        app.comment.clone()
                    } else {
                        app.generic_name.clone()
                    },
                    app: app.id.clone(),
                    ..ChoiceItem::default()
                },
            ),
        );
        if address.is_none() && !self.typed_text.trim().is_empty() {
            items.push(new_item(
                "web",
                self.t("search_the_web"),
                self.typed_text.trim().into(),
                "search",
                "yellow",
            ));
        }
        items
    }

    fn matching_clips(&self) -> Vec<ChoiceItem> {
        let clips = self.clips.as_deref().unwrap_or_default();
        let clip_item = |clip: &crate::clips::Clip| {
            let hidden_text =
                || self.count_text("hidden_looks_like_a_password_characters", clip.text.chars().count());
            let lines: Vec<_> = clip.text.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
            ChoiceItem {
                id: clip.id.clone(),
                label: if clip.is_secret {
                    format!("{HIDDEN_TEXT}  {}", hidden_text())
                } else {
                    lines.join("  ⏎  ")
                },
                spoken: Some(if clip.is_secret { hidden_text() } else { lines.join(", ") }),
                picture: clip.is_picture.then(|| {
                    self.picture_files
                        .get(&clip.id)
                        .map(|file| file.to_string_lossy().into())
                        .unwrap_or_default()
                }),
                ..ChoiceItem::default()
            }
        };
        crate::clips::find_matches(clips, &self.typed_text).into_iter().map(clip_item).collect()
    }
}
