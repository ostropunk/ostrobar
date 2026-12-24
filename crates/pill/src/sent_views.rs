//! Keeps track of what the bar has been sent.

use crate::Bar;
use ostrobar_protocol::{
    message::{FromPill, Place},
    node::Node,
    view::{Part, View},
};
use std::{
    collections::{BTreeMap, HashMap},
    io,
};

/// The views that were last sent for each place, so that only changes are sent. A pill with several tabs uses
/// [`SentTabs`](crate::SentTabs) instead.
#[derive(Debug, Default)]
pub struct SentViews(HashMap<Place, HashMap<Part, View>>);

impl SentViews {
    pub fn show(
        &mut self,
        bar: &Bar,
        place: &Place,
        views: impl IntoIterator<Item = (Part, View)>,
    ) -> io::Result<()> {
        views
            .into_iter()
            .filter_map(|(part, view)| self.show_if_changed(place, part, view))
            .try_for_each(|m| bar.send(&m))
    }

    /// Removes the pill from a place, because there is nothing to show there.
    pub fn hide(&mut self, bar: &Bar, place: &Place) -> io::Result<()> {
        self.hide_if_shown(place).map_or(Ok(()), |message| bar.send(&message))
    }

    /// Replaces a single element, wherever a view has one with the same id. The rest of the view isn't sent
    /// again.
    pub fn update(&mut self, bar: &Bar, part: Part, node: &Node) -> io::Result<()> {
        self.replace_node(part, node).iter().try_for_each(|message| bar.send(message))
    }

    fn show_if_changed(&mut self, place: &Place, part: Part, view: View) -> Option<FromPill> {
        let views = self.0.entry(place.clone()).or_default();
        if views.get(&part) == Some(&view) {
            return None;
        }
        views.insert(part, view.clone());
        Some(FromPill::Show { place: place.clone(), part, view })
    }

    /// A place without views is already hidden.
    fn hide_if_shown(&mut self, place: &Place) -> Option<FromPill> {
        let before = self.0.insert(place.clone(), HashMap::new());
        before.is_none_or(|views| !views.is_empty()).then(|| FromPill::Hide { place: place.clone() })
    }

    fn replace_node(&mut self, part: Part, node: &Node) -> Vec<FromPill> {
        let Some(id) = &node.id else { return Vec::new() };
        let mut messages = Vec::new();
        for (place, views) in &mut self.0 {
            let shown = views.get_mut(&part).and_then(|view| view.root.find_mut(id));
            if let Some(there) = shown.filter(|there| *there != node) {
                there.clone_from(node);
                messages.push(FromPill::Update { place: place.clone(), part, nodes: vec![node.clone()] });
            }
        }
        messages
    }

    pub fn has(&self, place: &Place, part: Part) -> bool {
        self.0.get(place).is_some_and(|views| views.contains_key(&part))
    }

    /// Makes sure that this part is sent the next time, even if it hasn't changed. It is needed when the bar
    /// has changed the view by itself, as it does with a chip that is pressed.
    pub fn forget(&mut self, part: Part) {
        // Remove the place when it has no views left, since it would otherwise count as hidden.
        self.0.retain(|_, views| views.remove(&part).is_none() || !views.is_empty());
    }

    /// Forgets the places that are gone. `stays` says which ones are left.
    pub fn retain(&mut self, is_left: impl Fn(&Place) -> bool) {
        self.0.retain(|place, _| is_left(place));
    }

    /// Forgets the places of entries that are gone.
    pub fn retain_entries<T>(&mut self, instances: &BTreeMap<String, T>) {
        self.retain(|place| instances.contains_key(&place.instance));
    }

    /// Forgets everything, so that all of it is sent again.
    pub fn clear(&mut self) {
        self.0.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts::{column, text, view};
    use ostrobar_protocol::look::{CardWidth, TextSize};

    fn view_with(count: &str) -> View {
        let count = text(count, TextSize::Body, "text").id("count");
        view(column(1.0, vec![count, text("rest", TextSize::Body, "text")]), "a".into(), CardWidth::S)
    }

    #[test]
    fn only_what_is_another_is_sent() {
        let (mut sent, a, b) = (SentViews::default(), Place::for_instance("a"), Place::for_instance("b"));
        assert!(matches!(sent.show_if_changed(&a, Part::Tab, view_with("1")), Some(FromPill::Show { .. })));
        assert_eq!(sent.show_if_changed(&a, Part::Tab, view_with("1")), None);
        assert!(
            sent.show_if_changed(&b, Part::Tab, view_with("1")).is_some()
                && sent.show_if_changed(&a, Part::Peek, view_with("1")).is_some()
        );
        assert!(sent.show_if_changed(&a, Part::Tab, view_with("2")).is_some());
        sent.forget(Part::Tab);
        assert!(!sent.has(&a, Part::Tab) && sent.has(&a, Part::Peek));
        assert!(sent.show_if_changed(&a, Part::Tab, view_with("2")).is_some(), "the bar's was another");
        sent.retain_entries(&BTreeMap::from([("b".to_owned(), ())]));
        assert!(!sent.has(&a, Part::Tab) && sent.show_if_changed(&a, Part::Tab, view_with("2")).is_some());
    }

    #[test]
    fn hidden_once_and_then_shown_whole() {
        let (mut sent, a) = (SentViews::default(), Place::for_instance("a"));
        assert_eq!(
            sent.hide_if_shown(&a),
            Some(FromPill::Hide { place: a.clone() }),
            "also when nothing was shown yet"
        );
        assert_eq!(sent.hide_if_shown(&a), None);
        assert!(sent.show_if_changed(&a, Part::Tab, view_with("1")).is_some());
        sent.forget(Part::Tab);
        assert!(sent.hide_if_shown(&a).is_some(), "forgotten isn't hidden");
        assert!(sent.show_if_changed(&a, Part::Tab, view_with("1")).is_some(), "the bar has dropped it");
    }

    #[test]
    fn one_node_where_it_is_and_when_its_another() {
        let mut sent = SentViews::default();
        for place in ["a", "b"] {
            sent.show_if_changed(&Place::for_instance(place), Part::Peek, view_with("1"));
        }
        let node = text("2", TextSize::Body, "text").id("count");
        assert_eq!(sent.replace_node(Part::Tab, &node), []);
        assert_eq!(sent.replace_node(Part::Peek, &node).len(), 2);
        assert_eq!(sent.replace_node(Part::Peek, &node), []);
        assert_eq!(sent.replace_node(Part::Peek, &node.clone().id("gone")), []);
        assert_eq!(
            sent.show_if_changed(&Place::for_instance("a"), Part::Peek, view_with("2")),
            None,
            "the view has it"
        );
    }
}
