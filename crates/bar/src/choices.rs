//! Many to choose from, as a list or as tiles. GTK makes widgets only for what's seen of it, and a bit around that.
//! The keyboard stays in the field that picks in it: the keys are handed on ([`Choices::key`]).

use gtk::{gdk, gio, glib, prelude::*, subclass::prelude::*};
use gtk4 as gtk;
use ostrobar_protocol::node::Item;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

/// A key, for the one in the list that's on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
}

/// Page Up and Page Down in a list that isn't on the screen yet.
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
        /// Tiles: how wide each is at least, in pixels. 0: a list.
        pub tile: Cell<i32>,
        /// Tiles: the keys are among them, not in the text.
        pub inside: Cell<bool>,
        /// No field picks in it: it has the keyboard itself. And which it was last given as the one it's about.
        pub alone: Cell<bool>,
        pub given: RefCell<String>,
        /// The pill is told where the keys are, so it may move them: those it's been told that haven't come back from it.
        pub follows: Cell<bool>,
        pub told: RefCell<VecDeque<String>>,
        pub hovered: RefCell<Option<String>>,
        pub height: Cell<i32>,
        pub take: RefCell<Option<Told>>,
        /// The keys, or the pointer, came to another.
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
        /// It's one stop: Tab goes past what's in it.
        fn focus(&self, _: gtk::DirectionType) -> bool {
            let list = self.obj();
            self.alone.get() && !list.has_focus() && list.grab_focus()
        }
        fn measure(&self, way: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            if way == gtk::Orientation::Vertical {
                // (as high whatever's in it: the card doesn't jump as it's typed)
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
                    // (the least goes first when there are more, else GTK holds it under the old most)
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
    /// `height` in pixels; `tile`: how wide a tile is at least, 0 for a list. `show` makes what's seen of one, `take` and
    /// `at` are told its id.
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
        // (the field has the keyboard, also after a click here)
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

    /// What there is now. With others in it than before the keys start at `current`; else they stay where they are.
    /// True: they came to another.
    pub fn set(&self, items: &[Item], current: &str, empty: Option<gtk::Widget>) -> bool {
        let imp = self.imp();
        let (Some(store), Some(chosen)) = (imp.store.borrow().clone(), imp.chosen.borrow().clone()) else {
            return false;
        };
        let before = self.current();
        // (a list of its own that gets more: the keys stay where they are in it)
        let stays =
            before.as_deref().filter(|id| imp.alone.get() && items.iter().any(|item| item.id == **id));
        // (what it was told comes back, maybe after the keys have gone on: that moves nothing)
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
        // (only what's another is drawn again)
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
            // (new ones above the keys' own are seen too, where there's room)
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
            // (it goes along with what it's about, but nothing moves under the user's eyes)
            if follows { self.stand(Some(at)) } else { chosen.set_selected(at as u32) }
        } else {
            chosen.set_selected(on);
        }
        (others || follows) && self.current() != before
    }

    /// `follows`: the pill is told where the keys are.
    pub fn set_alone(&self, alone: bool, follows: bool) {
        self.imp().alone.set(alone);
        self.imp().follows.set(alone && follows);
        self.set_focusable(alone);
        if alone {
            self.add_css_class("stop");
            self.add_css_class("alone");
        }
    }

    /// The keys are on the first, or there's none.
    pub fn at_start(&self) -> bool {
        self.position().is_none_or(|at| at == 0)
    }

    /// The one it's about in the middle, in a list of its own. (Once it's laid out: before that it has no length.)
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
                // (all rows are as high)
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

    /// Takes the one the keys are on. False: there's none.
    pub fn take(&self) -> bool {
        let take = self.imp().take.borrow().clone();
        take.zip(self.current()).map(|(take, id)| take(&id)).is_some()
    }

    fn position(&self) -> Option<usize> {
        let at = self.imp().chosen.borrow().as_ref()?.selected();
        (at != gtk::INVALID_LIST_POSITION).then_some(at as usize)
    }

    /// The id of the one the keys are on.
    pub fn current(&self) -> Option<String> {
        self.imp().items.borrow().get(self.position()?).map(|item| item.id.clone())
    }

    /// And what's said of it.
    pub fn said(&self) -> Option<String> {
        self.imp().items.borrow().get(self.position()?).map(Item::said)
    }

    /// Whether the keys ← and → move among the tiles.
    fn go_in(&self, inside: bool) {
        self.imp().inside.set(inside);
        if let Some(view) = self.imp().view.borrow().as_ref() {
            if inside { view.add_css_class("inside") } else { view.remove_css_class("inside") }
        }
    }

    /// The field was typed in: ← and → are its own again, and the first is the one that's on.
    pub fn typed(&self) {
        self.go_in(false);
        if self.position().is_some_and(|at| at > 0) {
            self.stand(Some(0));
            self.moved();
        }
    }

    /// False: the key is the field's own.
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
                // (into them, at the one that's on)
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
            // (out of them, to the text)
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

    /// How many rows are seen at once, but for one: it's still there after a page.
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
