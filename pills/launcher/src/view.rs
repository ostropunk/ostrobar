//! What the launcher shows: its tab, the field that appears when the user points at it, and the whole
//! launcher.

use crate::{Launcher, TABS, Tab, answer_id, is_answer, maths, web};
use ostrobar_pill::parts::{chip, column, glyph, line, text};
use ostrobar_protocol::{
    look::{CardWidth, Color, TextSize},
    node::{Item, Kind, Node},
    view::{Style, View},
};

/// The height of the list, in rows of text. It is always the same, so that the card doesn't change size.
const ROWS: u16 = 14;
/// Shown instead of a text that looks like a password.
const HIDDEN: &str = "••••••••";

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
        self.words.t(key, &[])
    }

    fn count(&self, key: &str, count: usize) -> String {
        self.words.t(key, &[("count", (count as f64).into())])
    }

    fn category(&self, tab: Tab) -> String {
        self.t(&format!("category.{}", tab.name()))
    }

    pub fn tab_view(&self) -> View {
        let (icon, color) = if self.copied.is_some() { ("copied", "success") } else { ("search", "text") };
        self.view(glyph(icon, TextSize::Medium, color), CardWidth::S)
    }

    pub fn peek(&self) -> View {
        // This field always searches the apps, whatever tab was open last.
        self.view(self.field(Tab::Apps, None), CardWidth::S)
    }

    pub fn full(&self) -> View {
        let page = |tab: Tab| chip(self.category(tab), tab == self.tab, format!("tab:{}", tab.name()));
        let found = self.found();
        let hits = if self.loading() { self.t("loading") } else { self.count("hits", found.len()) };
        let mut top: Vec<Node> = TABS.into_iter().map(page).collect();
        top.push(line(0.0, Vec::new()).grow());
        top.push(text(hits, TextSize::Tiny, "textFaint").id("hits"));
        let current = match found.iter().any(|item| item.id == self.at) {
            true => self.at.clone(),
            false => found.first().map(|item| item.id.clone()).unwrap_or_default(),
        };
        let empty = self.t(match self.tab {
            _ if self.loading() => "loading",
            Tab::Clipboard if self.clips.as_ref().is_some_and(Vec::is_empty) => "nothing_copied_yet",
            Tab::Clipboard => "nothing_matches",
            _ => "no_matches",
        });
        let choices = Kind::Choices {
            items: found,
            current,
            action: "take".into(),
            at: Some("at".into()),
            tiles: matches!(self.tab, Tab::Emoji | Tab::Symbols),
            rows: ROWS,
            empty,
            alone: false,
        };
        let root = column(
            2.0,
            vec![
                self.field(self.tab, Some("found")),
                line(1.5, top),
                Kind::Separator.into(),
                Node::from(choices).id("found"),
                Kind::Separator.into(),
                self.foot(),
            ],
        );
        self.view(root, CardWidth::M)
    }

    fn view(&self, root: Node, width: CardWidth) -> View {
        View { root, name: self.t("launcher"), width, style: Style::Panel, focus: None }
    }

    fn field(&self, tab: Tab, picks: Option<&str>) -> Node {
        let says = match tab {
            Tab::Apps => self.t("apps_maths_or_a_website"),
            Tab::Kaomoji => self.t("search_kaomoji"),
            tab => self.words.t("search", &[("category", self.category(tab).to_lowercase().into())]),
        };
        let field = Kind::TextField {
            label: String::new(),
            placeholder: says.clone(),
            text: self.put.clone(),
            action: "enter".into(),
            edited: Some("typed".into()),
            icon: tab.icon().into(),
            picks: picks.map(Into::into),
            ready: true,
        };
        Node::from(field).id(format!("search {}", self.puts)).spoken(says)
    }

    /// The line at the bottom of the card: the name of the selected symbol, and what the keys do.
    pub fn foot(&self) -> Node {
        let on = self
            .symbols
            .as_ref()
            .filter(|_| self.tab.has_symbols())
            .and_then(|all| all.get(if self.at.is_empty() { self.first.as_deref()? } else { &self.at }));
        let name = on.map_or_else(String::new, |one| match (self.tab, one.text.chars().next()) {
            (Tab::Emoji | Tab::Symbols, Some(c)) => {
                format!("{}   {}   U+{:X}", one.text, one.name, u32::from(c))
            }
            _ => one.name.clone(),
        });
        let on = if self.at.is_empty() { self.first.as_deref().unwrap_or_default() } else { &self.at };
        let mut keys = vec![self.t(match self.tab {
            Tab::Apps if on == "url" => "enter_opens_in_the_browser",
            Tab::Apps if on == "web" => "enter_searches",
            Tab::Apps if !is_answer(on) => "enter_starts",
            _ => "enter_copies_2",
        })];
        if self.tab == Tab::Clipboard {
            keys.push(self.t("shift_del_removes"));
        }
        keys.extend([self.t("tab_switches"), self.t("esc_closes")]);
        let name = text(name, TextSize::Small, "textSoft").grow();
        line(4.0, vec![name, text(keys.join(" · "), TextSize::Tiny, "textFaint")]).id("foot")
    }

    /// Returns what matches the typed text.
    pub fn found(&self) -> Vec<Item> {
        match self.tab {
            Tab::Apps => self.found_apps(),
            Tab::Clipboard => self.found_clips(),
            tab => {
                let all = self.symbols.iter().flat_map(|all| all.find(tab, &self.typed, &self.kept.recent));
                let one = |one: &crate::symbols::Symbol| Item {
                    id: one.text.clone(),
                    label: one.text.clone(),
                    value: if tab == Tab::Kaomoji { one.name.clone() } else { String::new() },
                    // A screen reader has a name of its own for many of the characters, so only one name is said.
                    spoken: Some(if one.name.is_empty() { &one.text } else { &one.name }.clone()),
                    ..Item::default()
                };
                all.map(one).collect()
            }
        }
    }

    fn found_apps(&self) -> Vec<Item> {
        let item = |id: &str, label: String, detail: String, icon: &str, color: &str| Item {
            id: id.into(),
            label,
            detail,
            icon: icon.into(),
            color: Some(Color::theme(color)),
            ..Item::default()
        };
        let mut all = Vec::new();
        if let Some(expression) = maths::expression(&self.typed).filter(|_| !self.answer.1.is_empty()) {
            let says = self.words.t("enter_copies", &[("calc_expr", expression.into())]);
            let mut answer =
                item(&answer_id(&self.answer.1), format!("= {}", self.answer.1), says, "calculator", "aqua");
            answer.faint = self.answer.0 != expression;
            all.push(answer);
        }
        let address = web::address(&self.typed);
        if let Some(address) = &address {
            all.push(item("url", self.t("open_in_the_browser"), address.clone(), "web", "blue"));
        }
        all.extend(crate::apps::find(&self.apps, &self.typed, &self.kept.launches).into_iter().map(|app| {
            Item {
                id: format!("app:{}", app.id),
                label: app.name.clone(),
                detail: if app.generic.is_empty() { app.comment.clone() } else { app.generic.clone() },
                app: app.id.clone(),
                ..Item::default()
            }
        }));
        if address.is_none() && !self.typed.trim().is_empty() {
            all.push(item("web", self.t("search_the_web"), self.typed.trim().into(), "search", "yellow"));
        }
        all
    }

    fn found_clips(&self) -> Vec<Item> {
        let clips = self.clips.as_deref().unwrap_or_default();
        let one = |clip: &crate::clips::Clip| {
            let hidden = || self.count("hidden_looks_like_a_password_characters", clip.text.chars().count());
            let lines: Vec<_> = clip.text.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
            Item {
                id: clip.id.clone(),
                label: if clip.secret { format!("{HIDDEN}  {}", hidden()) } else { lines.join("  ⏎  ") },
                spoken: Some(if clip.secret { hidden() } else { lines.join(", ") }),
                picture: clip.picture.then(|| {
                    self.pictures.get(&clip.id).map(|file| file.to_string_lossy().into()).unwrap_or_default()
                }),
                ..Item::default()
            }
        };
        crate::clips::find(clips, &self.typed).into_iter().map(one).collect()
    }
}
