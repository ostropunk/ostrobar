//! For a pill that has several tabs, each with its own cards.

use crate::Bar;
use ostrobar_protocol::{
    message::{FromPill, Place},
    view::{Part, View},
};
use std::{collections::BTreeMap, io};

/// A tab: its id, its view, its peek and its full card.
pub type TabWithCards = (String, View, Option<View>, Option<View>);

/// The tabs that were last sent for each entry, so that only changes are sent.
#[derive(Debug, Default)]
pub struct SentTabs(BTreeMap<String, Vec<TabWithCards>>);

impl SentTabs {
    /// Shows an entry's tabs, in this order.
    pub fn show(&mut self, bar: &Bar, instance: &str, tabs: Vec<TabWithCards>) -> io::Result<()> {
        let old_tabs = self.0.insert(instance.into(), tabs.clone());
        let tab_ids = |tabs: &[TabWithCards]| tabs.iter().map(|tab| tab.0.clone()).collect::<Vec<_>>();
        if old_tabs.as_deref().map(tab_ids).as_ref() != Some(&tab_ids(&tabs)) {
            bar.send(&FromPill::Tabs { place: Place::for_instance(instance), tabs: tab_ids(&tabs) })?;
        }
        for tab in tabs {
            let old_tab = old_tabs.iter().flatten().find(|old_tab| old_tab.0 == tab.0);
            if old_tab == Some(&tab) {
                continue;
            }
            let (id, view, peek, full) = tab;
            let place = Place { tab: Some(id), ..Place::for_instance(instance) };
            // A card can't be removed by itself. The tab is hidden and then shown again without it.
            if old_tab.is_some_and(|old_tab| {
                old_tab.2.is_some() && peek.is_none() || old_tab.3.is_some() && full.is_none()
            }) {
                bar.send(&FromPill::Hide { place: place.clone() })?;
            }
            for (part, view) in [(Part::Tab, Some(view)), (Part::Peek, peek), (Part::Full, full)] {
                if let Some(view) = view {
                    bar.send(&FromPill::Show { place: place.clone(), part, view })?;
                }
            }
        }
        Ok(())
    }

    /// Forgets the entries that are gone. `is_left` says which ones are left.
    pub fn retain(&mut self, is_left: impl Fn(&str) -> bool) {
        self.0.retain(|instance, _| is_left(instance));
    }

    /// Forgets everything, so that all of it is sent again.
    pub fn forget_all(&mut self) {
        self.0.clear();
    }
}
