//! For a pill that has several tabs, each with its own cards.

use crate::Bar;
use ostrobar_protocol::{
    message::{FromPill, Place},
    view::{Part, View},
};
use std::{collections::BTreeMap, io};

/// A tab: its id, its view, its peek and its full card.
pub type Tab = (String, View, Option<View>, Option<View>);

/// The tabs that were last sent for each entry, so that only changes are sent.
#[derive(Debug, Default)]
pub struct SentTabs(BTreeMap<String, Vec<Tab>>);

impl SentTabs {
    /// Shows an entry's tabs, in this order.
    pub fn show(&mut self, bar: &Bar, instance: &str, tabs: Vec<Tab>) -> io::Result<()> {
        let before = self.0.insert(instance.into(), tabs.clone());
        let ids = |tabs: &[Tab]| tabs.iter().map(|tab| tab.0.clone()).collect::<Vec<_>>();
        if before.as_deref().map(ids).as_ref() != Some(&ids(&tabs)) {
            bar.send(&FromPill::Tabs { place: Place::for_instance(instance), tabs: ids(&tabs) })?;
        }
        for tab in tabs {
            let old_tab = before.iter().flatten().find(|one| one.0 == tab.0);
            if old_tab == Some(&tab) {
                continue;
            }
            let (id, view, peek, full) = tab;
            let place = Place { tab: Some(id), ..Place::for_instance(instance) };
            // A card can't be removed by itself. The tab is hidden and then shown again without it.
            if old_tab
                .is_some_and(|had| had.2.is_some() && peek.is_none() || had.3.is_some() && full.is_none())
            {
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

    /// Forgets the entries that are gone. `stays` says which ones are left.
    pub fn retain(&mut self, is_left: impl Fn(&str) -> bool) {
        self.0.retain(|instance, _| is_left(instance));
    }

    /// Forgets everything, so that all of it is sent again.
    pub fn clear(&mut self) {
        self.0.clear();
    }
}
