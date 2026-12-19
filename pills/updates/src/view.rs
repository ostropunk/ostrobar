//! What's shown: the count, and the list.

use crate::check::{Found, Package};
use ostrobar_pill::{
    Clock, Words,
    parts::{button, column, glyph, line, small, text},
};
use ostrobar_protocol::{
    look::{CardWidth, TextSize},
    node::{Kind, Node},
    view::{Style, View},
};

/// Rows before the list scrolls.
const ROWS: u16 = 15;
/// More aren't listed: a view has its limit.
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
        // (a sign of its own, not only a colour)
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
            let child = Box::new(column(0.5, rows));
            all.push(Node::from(Kind::Scroll { rows: ROWS, child }).id("list"));
        }
        view(column(2.0, all), self.t("name"))
    }

    /// When it was checked, or what went wrong.
    fn state(&self) -> Node {
        if self.checking {
            return small(self.t("card.checking"), "textFaint").id("state");
        }
        if let Some(failed) = self.failed() {
            return small(failed.clone(), "warning").id("state").spoken(failed.replace(" · ", ", "));
        }
        if self.found.checked == 0 {
            return small("", "textFaint").id("state");
        }
        let time = self.clock.time(self.found.checked);
        let mut said = vec![self.words.t("card.checked", &[("time", time.as_str().into())])];
        said.extend(self.found.helper.clone());
        small(said.join(" · "), "textFaint").id("state").spoken(said.join(", "))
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
