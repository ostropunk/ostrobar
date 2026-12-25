//! What the pill shows: the number of updates, and the list of them.

use crate::check::{CheckResult, Package};
use ostrobar_pill::{
    DateTimeFormat, Texts,
    elements::{button, column, glyph, line, main_button, scrollable, small_wrapped_text, text},
};
use ostrobar_protocol::{
    look::{CardWidth, TextSize},
    node::Node,
    view::{Style, View},
};

/// The greatest height of the list before it scrolls, in rows of text.
const MAX_LIST_ROWS: u16 = 15;
/// The most rows in the list, because a view has a limited size.
const MAX_PACKAGE_ROWS: usize = 500;

pub struct ViewData<'a> {
    pub texts: &'a Texts,
    pub date_time_format: &'a DateTimeFormat,
    pub check_result: &'a CheckResult,
    pub is_checking: bool,
}

impl ViewData<'_> {
    fn t(&self, key: &str) -> String {
        self.texts.t(key, &[])
    }

    fn error_text(&self) -> Option<String> {
        (!self.check_result.errors.is_empty()).then(|| self.check_result.errors.join(" · "))
    }

    pub fn tab(&self) -> View {
        let count = self.check_result.update_count();
        let error_text = self.error_text();
        // A failure has an icon of its own, so that it can be seen without telling the colours apart.
        let (icon, color) = if error_text.is_some() { ("warning", "warning") } else { ("updates", "text") };
        let mut parts = vec![glyph(icon, TextSize::Body, color)];
        let mut spoken_parts = vec![self.t("name")];
        if count > 0 {
            parts.push(text(count.to_string(), TextSize::Body, "text"));
            spoken_parts.push(count.to_string());
        }
        spoken_parts.extend(error_text);
        view(line(1.5, parts), spoken_parts.join(", "))
    }

    pub fn card(&self) -> View {
        let check_button = button("", "refresh", "check").id("check").spoken(self.t("card.check_button"));
        let update_button = main_button(self.t("card.update_button"), "", "update");
        let top_line = line(1.5, vec![self.status_line().grow(), check_button, update_button.id("update")]);
        let CheckResult { repositories, aur, .. } = self.check_result;
        let heading =
            self.texts.t("card.repositories", &[("count", repositories.len().to_string().as_str().into())]);
        let mut rows = Vec::new();
        for (heading, packages) in [(heading, repositories), (format!("AUR · {}", aur.len()), aur)] {
            if !packages.is_empty() {
                let spoken = heading.replace(" · ", ", ");
                rows.push(text(heading, TextSize::Small, "textDim").spoken(spoken));
                rows.extend(packages.iter().map(|package| self.package_row(package)));
            }
        }
        let hidden_count = rows.len().saturating_sub(MAX_PACKAGE_ROWS);
        if hidden_count > 0 {
            rows.truncate(MAX_PACKAGE_ROWS);
            rows.push(text(format!("+{hidden_count}"), TextSize::Small, "textFaint"));
        }
        let mut nodes = vec![top_line];
        if !rows.is_empty() {
            nodes.push(scrollable(MAX_LIST_ROWS, column(0.5, rows)).id("list"));
        }
        view(column(2.0, nodes), self.t("name"))
    }

    /// Tells when the last check was made, or what went wrong. A screen reader says it when a check begins and
    /// ends, and then also how many updates there are.
    fn status_line(&self) -> Node {
        self.silent_status_line().id("state").announce()
    }

    fn silent_status_line(&self) -> Node {
        if self.is_checking {
            return small_wrapped_text(self.t("card.checking"), "textFaint");
        }
        if let Some(error_text) = self.error_text() {
            return small_wrapped_text(error_text.clone(), "warning").spoken(error_text.replace(" · ", ", "));
        }
        let time = self.date_time_format.time(self.check_result.checked_at);
        let mut status_parts = vec![self.texts.t("card.checked", &[("time", time.as_str().into())])];
        status_parts.extend(self.check_result.helper.clone());
        let spoken_count = self
            .texts
            .t("notification.count", &[("count", (self.check_result.update_count() as f64).into())]);
        small_wrapped_text(status_parts.join(" · "), "textFaint")
            .spoken(format!("{spoken_count}, {}", status_parts.join(", ")))
    }

    fn package_row(&self, package: &Package) -> Node {
        let Package { name, old_version, new_version } = package;
        let values = [
            ("name", name.as_str().into()),
            ("from", old_version.as_str().into()),
            ("to", new_version.as_str().into()),
        ];
        let parts = vec![
            text(name, TextSize::Body, "text").grow(),
            text(format!("{old_version}  →  {new_version}"), TextSize::Small, "textFaint"),
        ];
        line(2.0, parts).id(format!("package:{name}")).spoken(self.texts.t("card.package_spoken", &values))
    }
}

fn view(root: Node, title: String) -> View {
    View { root, title, width: CardWidth::S, style: Style::Card, focus: None }
}
