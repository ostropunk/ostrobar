//! Many items to choose from, as a list or as tiles. GTK only makes widgets for the items that are seen and a
//! few around them. The keyboard focus stays in the text field that searches the list, and the field hands
//! its keys on to [`Choices::key`].

use gtk::{gdk, gio, glib, prelude::*, subclass::prelude::*};
use gtk4 as gtk;
use ostrobar_protocol::node::Item;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

/// A key that moves the selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
}

/// How many rows Page Up and Page Down move while the list isn't on the screen yet, so that its rows can't be
/// measured.
const PAGE: u32 = 8;

type Told = Rc<dyn Fn(&str)>;

mod imp {
    use super::*;
    use std::collections::VecDeque;

    #[derive(Default)]
    pub struct Choices {
        pub all: gtk::Overlay,
        pub scrolled: gtk::ScrolledWindow,
        pub view: RefCell<Option<gtk::ListBase>>,
        pub store: RefCell<Option<gio::ListStore>>,
        pub chosen: RefCell<Option<gtk::SingleSelection>>,
        pub items: RefCell<Vec<Item>>,
        pub empty: RefCell<Option<gtk::Widget>>,
        /// The least width of a tile, in pixels. If it is 0, this is a list.
        pub tile: Cell<i32>,
        /// With tiles: whether the arrow keys move among the tiles, and not in the text field.
        pub inside: Cell<bool>,
        /// Whether the list has no text field, so that it takes the keyboard focus itself.
        pub alone: Cell<bool>,
        /// The item that the pill last gave as the current one.
        pub given: RefCell<String>,
        /// Whether the pill is told which item the keys are on, so that it may move them.
        pub follows: Cell<bool>,
        /// The ids that the pill has been told and has not sent back yet.
        pub told: RefCell<VecDeque<String>>,
        pub hovered: RefCell<Option<String>>,
        pub height: Cell<i32>,
        pub take: RefCell<Option<Told>>,
        /// Called with an item's id when the keys or the pointer come to it.
        pub at: RefCell<Option<Told>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Choices {
        const NAME: &'static str = "OstrobarChoices";
        type Type = super::Choices;
        type ParentType = gtk::Widget;
        fn class_init(class: &mut Self::Class) {
            class.set_accessible_role(gtk::AccessibleRole::Group);
        }
    }

    impl ObjectImpl for Choices {
        fn constructed(&self) {
            self.parent_constructed();
            self.all.set_parent(&*self.obj());
        }
        fn dispose(&self) {
            self.all.unparent();
        }
    }

    impl WidgetImpl for Choices {
        fn map(&self) {
            self.parent_map();
            self.obj().centre();
        }
        /// The list is a single stop for the Tab key, which goes past the items in it.
        fn focus(&self, _: gtk::DirectionType) -> bool {
            let list = self.obj();
            self.alone.get() && !list.has_focus() && list.grab_focus()
        }
        fn measure(&self, way: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            if way == gtk::Orientation::Vertical {
                // The height is the same whatever is in the list, so the card doesn't jump while the user
                // types.
                return (self.height.get(), self.height.get(), -1, -1);
            }
            (0, 0, -1, -1)
        }
        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            let tile = self.tile.get();
            if tile > 0
                && let Some(grid) = self.view.borrow().and_downcast_ref::<gtk::GridView>()
            {
                let columns = (width / tile).max(1) as u32;
                if grid.max_columns() != columns {
                    // The order matters when there are more columns than before. If the new minimum were set
                    // before the new maximum, GTK would limit it to the old maximum.
                    grid.set_min_columns(1);
                    grid.set_max_columns(columns);
                    grid.set_min_columns(columns);
                }
            }
            self.all.allocate(width, height, baseline, None);
        }
    }
}

glib::wrapper! {
    pub struct Choices(ObjectSubclass<imp::Choices>) @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Choices {
    /// `height` is in pixels. `tile` is the least width of a tile, or 0 for a list. `show` makes the widget
    /// for an item, `take` is called with the id of an item that is chosen, and `at` with the id of the item
    /// that the keys or the pointer come to.
    pub fn new(
        height: i32,
        tile: i32,
        show: impl Fn(&Item) -> gtk::Widget + 'static,
        take: impl Fn(&str) + 'static,
        at: impl Fn(&str) + 'static,
    ) -> Self {
        let choices: Self = glib::Object::new();
        let imp = choices.imp();
        imp.height.set(height);
        imp.tile.set(tile);
        imp.at.replace(Some(Rc::new(at)));
        let store = gio::ListStore::new::<glib::BoxedAnyObject>();
        let chosen =
            gtk::SingleSelection::builder().autoselect(false).can_unselect(true).model(&store).build();
        let factory = gtk::SignalListItemFactory::new();
        let take: Told = Rc::new(take);
        imp.take.replace(Some(take.clone()));
        factory.connect_bind(glib::clone!(
            #[weak]
            choices,
            move |_, cell| {
                let Some(cell) = cell.downcast_ref::<gtk::ListItem>() else { return };
                let Some(item) = cell.item().and_downcast::<glib::BoxedAnyObject>() else { return };
                let item = item.borrow::<Item>();
                let widget = show(&item);
                choices.listen(&widget, &item.id, &take);
                cell.set_child(Some(&widget));
                cell.set_accessible_label(&item.said());
            }
        ));
        factory.connect_unbind(|_, cell| {
            if let Some(cell) = cell.downcast_ref::<gtk::ListItem>() {
                cell.set_child(gtk::Widget::NONE);
            }
        });
        let view: gtk::ListBase = if tile > 0 {
            gtk::GridView::builder().model(&chosen).factory(&factory).build().upcast()
        } else {
            gtk::ListView::builder().model(&chosen).factory(&factory).build().upcast()
        };
        view.add_css_class("choices");
        // The text field keeps the keyboard focus, also after a click here.
        view.set_can_focus(false);
        imp.scrolled.set_hscrollbar_policy(gtk::PolicyType::Never);
        imp.scrolled.set_focusable(false);
        imp.scrolled.set_child(Some(&view));
        imp.all.set_child(Some(&imp.scrolled));
        imp.view.replace(Some(view));
        imp.store.replace(Some(store));
        imp.chosen.replace(Some(chosen));
        choices
    }

    fn listen(&self, widget: &gtk::Widget, id: &str, take: &Told) {
        let click = gtk::GestureClick::builder().button(gdk::BUTTON_PRIMARY).build();
        click.connect_pressed(|click, _, _, _| _ = click.set_state(gtk::EventSequenceState::Claimed));
        let (its, take) = (id.to_owned(), take.clone());
        click.connect_released(move |click, _, x, y| {
            if click.widget().is_some_and(|w| w.contains(x, y)) {
                take(&its);
            }
        });
        widget.add_controller(click);
        if self.imp().tile.get() == 0 {
            return;
        }
        let over = gtk::EventControllerMotion::new();
        over.connect_enter(glib::clone!(
            #[weak(rename_to = choices)]
            self,
            #[to_owned]
            id,
            move |_, _, _| {
                choices.imp().hovered.replace(Some(id.clone()));
                choices.tell(&id);
            }
        ));
        over.connect_leave(glib::clone!(
            #[weak(rename_to = choices)]
            self,
            #[to_owned]
            id,
            move |_| {
                if choices.imp().hovered.borrow_mut().take_if(|on| *on == id).is_some()
                    && let Some(now) = choices.current()
                {
                    choices.tell(&now);
                }
            }
        ));
        widget.add_controller(over);
    }

    fn tell(&self, id: &str) {
        if self.imp().follows.get() {
            self.imp().told.borrow_mut().push_back(id.into());
        }
        let at = self.imp().at.borrow().clone();
        at.into_iter().for_each(|at| at(id));
    }

    /// Shows these items. If they are other items than before, the keys start at `current`, and otherwise
    /// they stay where they are. A list with its own keyboard focus keeps the keys on the same item if it is
    /// still there, unless the pill has moved them. Returns true if the keys came to another item.
    pub fn set(&self, items: &[Item], current: &str, empty: Option<gtk::Widget>) -> bool {
        let imp = self.imp();
        let (Some(store), Some(chosen)) = (imp.store.borrow().clone(), imp.chosen.borrow().clone()) else {
            return false;
        };
        let before = self.current();
        // When a list with its own keyboard focus gets more items, the keys stay on the same item.
        let stays =
            before.as_deref().filter(|id| imp.alone.get() && items.iter().any(|item| item.id == **id));
        // The pill sends back each id it was told, perhaps after the keys have moved on. Such an answer must
        // not move them back.
        let comes_back = {
            let mut told = imp.told.borrow_mut();
            let at = told.iter().position(|id| id == current);
            told.drain(..at.map_or(0, |at| at + 1));
            at.is_some()
        };
        let moved = *imp.given.borrow() != current && !comes_back;
        let follows = moved && imp.follows.get();
        let start = stays.filter(|_| !follows).unwrap_or(current);
        let many = imp.items.borrow().len();
        imp.given.replace(current.into());
        let others = {
            let had = imp.items.borrow();
            had.len() != items.len() || had.iter().zip(items).any(|(had, now)| had.id != now.id)
        };
        // Only the items that have changed are drawn again.
        let had = imp.items.replace(items.to_vec());
        let same = had.iter().zip(items).take_while(|(had, now)| had == now).count();
        let end = had[same..].iter().rev().zip(items[same..].iter().rev());
        let end = end.take_while(|(had, now)| had == now).count();
        let new: Vec<_> =
            items[same..items.len() - end].iter().cloned().map(glib::BoxedAnyObject::new).collect();
        let on = chosen.selected();
        let at_top = imp.alone.get() && imp.scrolled.vadjustment().value() <= 0.0;
        if had.len() - same - end > 0 || !new.is_empty() {
            store.splice(same as u32, (had.len() - same - end) as u32, &new);
        }
        if let Some(old) = imp.empty.replace(empty.clone()) {
            imp.all.remove_overlay(&old);
        }
        if let Some(empty) = empty.filter(|_| items.is_empty()) {
            empty.set_halign(gtk::Align::Center);
            empty.set_valign(gtk::Align::Center);
            empty.set_can_target(false);
            imp.all.add_overlay(&empty);
        } else {
            imp.empty.take();
        }
        if others {
            self.go_in(false);
            imp.hovered.take();
            let at = items.iter().position(|item| item.id == start);
            self.stand(at.or((!items.is_empty()).then_some(0)));
            // New items above the selected one are shown too, if there is room.
            if at_top && at.is_some_and(|at| at > 0 && at < self.page()) {
                self.scroll_to(0);
            }
            if many != items.len() {
                self.centre();
            }
        } else if imp.alone.get()
            && moved
            && (follows || !self.has_focus())
            && let Some(at) = items.iter().position(|item| item.id == current)
        {
            // If the pill follows the keys, the list scrolls to the pill's item. Otherwise the item is only
            // marked, so that nothing moves while the user is looking.
            if follows { self.stand(Some(at)) } else { chosen.set_selected(at as u32) }
        } else {
            chosen.set_selected(on);
        }
        (others || follows) && self.current() != before
    }

    /// `alone` means that the list has no text field and takes the keyboard focus itself. `follows` means
    /// that the pill is told which item the keys are on.
    pub fn set_alone(&self, alone: bool, follows: bool) {
        self.imp().alone.set(alone);
        self.imp().follows.set(alone && follows);
        self.set_focusable(alone);
        if alone {
            self.add_css_class("stop");
            self.add_css_class("alone");
        }
    }

    /// Whether the keys are on the first item, or on none.
    pub fn at_start(&self) -> bool {
        self.position().is_none_or(|at| at == 0)
    }

    /// Scrolls the selected item to the middle, in a list without a text field that the user isn't in. This
    /// waits until the list is laid out, because it has no length before that.
    fn centre(&self) {
        if !self.imp().alone.get() || self.has_focus() {
            return;
        }
        self.add_tick_callback(|list, _| {
            let imp = list.imp();
            let (along, count) = (imp.scrolled.vadjustment(), imp.items.borrow().len());
            if along.page_size() <= 0.0 {
                return glib::ControlFlow::Continue;
            }
            if let Some(at) = list.position() {
                // All rows have the same height.
                let middle = along.upper() * (at as f64 + 0.5) / count.max(1) as f64;
                along.set_value(middle - along.page_size() / 2.0);
            }
            glib::ControlFlow::Break
        });
    }

    fn stand(&self, at: Option<usize>) {
        let imp = self.imp();
        let Some(chosen) = imp.chosen.borrow().clone() else { return };
        let Some(at) = at else { return chosen.set_selected(gtk::INVALID_LIST_POSITION) };
        chosen.set_selected(at as u32);
        self.scroll_to(at as u32);
    }

    fn scroll_to(&self, at: u32) {
        let view = self.imp().view.borrow().clone();
        if let Some(list) = view.and_downcast_ref::<gtk::ListView>() {
            list.scroll_to(at, gtk::ListScrollFlags::NONE, None);
        } else if let Some(grid) = view.and_downcast_ref::<gtk::GridView>() {
            grid.scroll_to(at, gtk::ListScrollFlags::NONE, None);
        }
    }

    /// Chooses the item that the keys are on. Returns false if there is none.
    pub fn take(&self) -> bool {
        let take = self.imp().take.borrow().clone();
        take.zip(self.current()).map(|(take, id)| take(&id)).is_some()
    }

    fn position(&self) -> Option<usize> {
        let at = self.imp().chosen.borrow().as_ref()?.selected();
        (at != gtk::INVALID_LIST_POSITION).then_some(at as usize)
    }

    /// Returns the id of the item that the keys are on.
    pub fn current(&self) -> Option<String> {
        self.imp().items.borrow().get(self.position()?).map(|item| item.id.clone())
    }

    /// Returns what the screen reader says about the item that the keys are on.
    pub fn said(&self) -> Option<String> {
        self.imp().items.borrow().get(self.position()?).map(Item::said)
    }

    /// Sets whether the arrow keys move among the tiles.
    fn go_in(&self, inside: bool) {
        self.imp().inside.set(inside);
        if let Some(view) = self.imp().view.borrow().as_ref() {
            if inside { view.add_css_class("inside") } else { view.remove_css_class("inside") }
        }
    }

    /// Called when the user has typed in the field: ← and → move in the text again, and the first item is
    /// selected.
    pub fn typed(&self) {
        self.go_in(false);
        if self.position().is_some_and(|at| at > 0) {
            self.stand(Some(0));
            self.moved();
        }
    }

    /// Moves the selection with a key. Returns false if the key belongs to the text field.
    pub fn key(&self, way: Move) -> bool {
        let imp = self.imp();
        let count = imp.items.borrow().len();
        let Some(at) = self.position() else { return !matches!(way, Move::Left | Move::Right) };
        let tiles = imp.tile.get() > 0;
        let columns = match imp.view.borrow().and_downcast_ref::<gtk::GridView>() {
            Some(grid) => grid.max_columns() as usize,
            None => 1,
        };
        if tiles && !imp.inside.get() {
            return match way {
                // The keys go in among the tiles, at the selected one.
                Move::Down | Move::PageDown => {
                    self.go_in(true);
                    self.moved();
                    true
                }
                Move::Up | Move::PageUp => true,
                Move::Left | Move::Right => false,
            };
        }
        let page = self.page() * columns;
        let last = count - 1;
        let to = match way {
            Move::Left | Move::Right if !tiles => return false,
            // The keys go back from the tiles to the text.
            Move::Up if tiles && at < columns => {
                self.go_in(false);
                return true;
            }
            Move::Left => at.saturating_sub(1),
            Move::Right => (at + 1).min(last),
            Move::Up => at.saturating_sub(columns),
            Move::Down => (at + columns).min(last),
            Move::PageUp => at.saturating_sub(page),
            Move::PageDown => (at + page).min(last),
        };
        if to != at {
            self.stand(Some(to));
            self.moved();
        }
        true
    }

    /// Returns how many rows Page Up and Page Down move: one less than fit at once, so one row from before is
    /// still seen.
    fn page(&self) -> usize {
        let child = self.imp().view.borrow().as_ref().and_then(gtk::prelude::WidgetExt::first_child);
        let row = child.map_or(0, |row| row.height());
        let rows = if row > 0 { self.height() / row - 1 } else { PAGE as i32 };
        rows.max(1) as usize
    }

    fn moved(&self) {
        if let Some(now) = self.current() {
            self.tell(&now);
        }
    }
}
