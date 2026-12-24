//! What the pill shows: the number of updates, and the list of them.

use crate::check::{Found, Package};
use ostrobar_pill::{
    Clock, Words,
    parts::{button, column, glyph, line, scroll, small, text},
};
use ostrobar_protocol::{
    look::{CardWidth, TextSize},
    node::{Kind, Node},
    view::{Style, View},
};

/// The greatest height of the list before it scrolls, in rows of text.
const ROWS: u16 = 15;
/// The most rows in the list, because a view has a limited size.
const MOST: usize = 500;

pub struct Shown<'a> {
    pub words: &'a Words,
    pub clock: &'a Clock,
    pub found: &'a Found,
    pub checking: bool,
}

impl Shown<'_> {
    fn t(&self, key: &str) -> String {
        self.words.t(key, &[])
    }

    fn failed(&self) -> Option<String> {
        (!self.found.errors.is_empty()).then(|| self.found.errors.join(" · "))
    }

    pub fn tab(&self) -> View {
        let count = self.found.count();
        let failed = self.failed();
        // A failure has an icon of its own, so that it can be seen without telling the colours apart.
        let (icon, color) = if failed.is_some() { ("warning", "warning") } else { ("updates", "text") };
        let mut parts = vec![glyph(icon, TextSize::Body, color)];
        let mut said = vec![self.t("name")];
        if count > 0 {
            parts.push(text(count.to_string(), TextSize::Body, "text"));
            said.push(count.to_string());
        }
        said.extend(failed);
        view(line(1.5, parts), said.join(", "))
    }

    pub fn card(&self) -> View {
        let check = button("", "refresh", "check").id("check").spoken(self.t("card.check_button"));
        let update = Kind::Button {
            label: self.t("card.update_button"),
            icon: String::new(),
            action: "update".into(),
            accent: true,
            listens: String::new(),
        };
        let top = line(1.5, vec![self.state().grow(), check, Node::from(update).id("update")]);
        let Found { repositories, aur, .. } = self.found;
        let heading =
            self.words.t("card.repositories", &[("count", repositories.len().to_string().as_str().into())]);
        let mut rows = Vec::new();
        for (heading, all) in [(heading, repositories), (format!("AUR · {}", aur.len()), aur)] {
            if !all.is_empty() {
                let spoken = heading.replace(" · ", ", ");
                rows.push(text(heading, TextSize::Small, "textDim").spoken(spoken));
                rows.extend(all.iter().map(|one| self.package(one)));
            }
        }
        let more = rows.len().saturating_sub(MOST);
        if more > 0 {
            rows.truncate(MOST);
            rows.push(text(format!("+{more}"), TextSize::Small, "textFaint"));
        }
        let mut all = vec![top];
        if !rows.is_empty() {
            all.push(scroll(ROWS, column(0.5, rows)).id("list"));
        }
        view(column(2.0, all), self.t("name"))
    }

    /// Tells when the last check was made, or what went wrong. A screen reader says it when a check begins and
    /// ends, and then also how many updates there are.
    fn state(&self) -> Node {
        self.says_state().id("state").announce()
    }

    fn says_state(&self) -> Node {
        if self.checking {
            return small(self.t("card.checking"), "textFaint");
        }
        if let Some(failed) = self.failed() {
            return small(failed.clone(), "warning").spoken(failed.replace(" · ", ", "));
        }
        let time = self.clock.time(self.found.checked);
        let mut said = vec![self.words.t("card.checked", &[("time", time.as_str().into())])];
        said.extend(self.found.helper.clone());
        let count = self.words.t("notification.count", &[("count", (self.found.count() as f64).into())]);
        small(said.join(" · "), "textFaint").spoken(format!("{count}, {}", said.join(", ")))
    }

    fn package(&self, one: &Package) -> Node {
        let Package { name, from, to } = one;
        let values =
            [("name", name.as_str().into()), ("from", from.as_str().into()), ("to", to.as_str().into())];
        let parts = vec![
            text(name, TextSize::Body, "text").grow(),
            text(format!("{from}  →  {to}"), TextSize::Small, "textFaint"),
        ];
        line(2.0, parts).id(format!("package:{name}")).spoken(self.words.t("card.package_spoken", &values))
    }
}

fn view(root: Node, name: String) -> View {
    View { root, name, width: CardWidth::S, style: Style::Card, focus: None }
}
