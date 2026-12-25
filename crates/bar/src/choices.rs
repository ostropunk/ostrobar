//! Many items to choose from, as a list or as tiles. GTK only makes widgets for the items that are seen and a
//! few around them. The keyboard focus stays in the text field that searches the list, and the field hands
//! its keys on to [`Choices::handle_move`].

use gtk::{gdk, gio, glib, prelude::*, subclass::prelude::*};
use gtk4 as gtk;
use ostrobar_protocol::node::ChoiceItem;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

/// A key that moves the selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionMove {
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
}

/// How many rows Page Up and Page Down move while the list isn't on the screen yet, so that its rows can't be
/// measured.
const DEFAULT_PAGE_ROWS: u32 = 8;

type ItemCallback = Rc<dyn Fn(&str)>;

mod imp {
    use super::*;
    use std::collections::VecDeque;

    #[derive(Default)]
    pub struct Choices {
        pub overlay: gtk::Overlay,
        pub scrolled_window: gtk::ScrolledWindow,
        pub list_view: RefCell<Option<gtk::ListBase>>,
        pub item_store: RefCell<Option<gio::ListStore>>,
        pub selection: RefCell<Option<gtk::SingleSelection>>,
        pub items: RefCell<Vec<ChoiceItem>>,
        pub empty_message: RefCell<Option<gtk::Widget>>,
        /// The least width of a tile, in pixels. If it is 0, this is a list.
        pub min_tile_width: Cell<i32>,
        /// With tiles: whether the arrow keys move among the tiles, and not in the text field.
        pub is_in_tiles: Cell<bool>,
        /// Whether the list has no text field, so that it takes the keyboard focus itself.
        pub has_own_focus: Cell<bool>,
        /// The item that the pill last gave as the current one.
        pub pill_current_id: RefCell<String>,
        /// Whether the pill is told which item the keys are on, so that it may move them.
        pub tells_pill: Cell<bool>,
        /// The ids that the pill has been told and has not sent back yet.
        pub unanswered_ids: RefCell<VecDeque<String>>,
        pub hovered_id: RefCell<Option<String>>,
        pub height: Cell<i32>,
        pub on_choose: RefCell<Option<ItemCallback>>,
        /// Called with an item's id when the keys or the cursor come to it.
        pub on_move: RefCell<Option<ItemCallback>>,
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
            self.overlay.set_parent(&*self.obj());
        }
        fn dispose(&self) {
            self.overlay.unparent();
        }
    }

    impl WidgetImpl for Choices {
        fn map(&self) {
            self.parent_map();
            self.obj().scroll_to_middle();
        }
        /// The list is a single stop for the Tab key, which goes past the items in it.
        fn focus(&self, _: gtk::DirectionType) -> bool {
            let choices = self.obj();
            self.has_own_focus.get() && !choices.has_focus() && choices.grab_focus()
        }
        fn measure(&self, orientation: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            if orientation == gtk::Orientation::Vertical {
                // The height is the same whatever is in the list, so the card doesn't jump while the user
                // types.
                return (self.height.get(), self.height.get(), -1, -1);
            }
            (0, 0, -1, -1)
        }
        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            let min_tile_width = self.min_tile_width.get();
            if min_tile_width > 0
                && let Some(grid) = self.list_view.borrow().and_downcast_ref::<gtk::GridView>()
            {
                let columns = (width / min_tile_width).max(1) as u32;
                if grid.max_columns() != columns {
                    // The order matters when there are more columns than before. If the new minimum were set
                    // before the new maximum, GTK would limit it to the old maximum.
                    grid.set_min_columns(1);
                    grid.set_max_columns(columns);
                    grid.set_min_columns(columns);
                }
            }
            self.overlay.allocate(width, height, baseline, None);
        }
    }
}

glib::wrapper! {
    pub struct Choices(ObjectSubclass<imp::Choices>) @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Choices {
    /// `height` is in pixels. `min_tile_width` is the least width of a tile, or 0 for a list. `make_widget` makes the widget
    /// for an item, `on_choose` is called with the id of an item that is chosen, and `on_move` with the id of the item
    /// that the keys or the cursor come to.
    pub fn new(
        height: i32,
        min_tile_width: i32,
        make_widget: impl Fn(&ChoiceItem) -> gtk::Widget + 'static,
        on_choose: impl Fn(&str) + 'static,
        on_move: impl Fn(&str) + 'static,
    ) -> Self {
        let choices: Self = glib::Object::new();
        let imp = choices.imp();
        imp.height.set(height);
        imp.min_tile_width.set(min_tile_width);
        imp.on_move.replace(Some(Rc::new(on_move)));
        let item_store = gio::ListStore::new::<glib::BoxedAnyObject>();
        let selection =
            gtk::SingleSelection::builder().autoselect(false).can_unselect(true).model(&item_store).build();
        let factory = gtk::SignalListItemFactory::new();
        let on_choose: ItemCallback = Rc::new(on_choose);
        imp.on_choose.replace(Some(on_choose.clone()));
        factory.connect_bind(glib::clone!(
            #[weak]
            choices,
            move |_, list_item| {
                let Some(list_item) = list_item.downcast_ref::<gtk::ListItem>() else { return };
                let Some(item) = list_item.item().and_downcast::<glib::BoxedAnyObject>() else { return };
                let item = item.borrow::<ChoiceItem>();
                let widget = make_widget(&item);
                choices.add_pointer_handlers(&widget, &item.id, &on_choose);
                list_item.set_child(Some(&widget));
                list_item.set_accessible_label(&item.spoken_text());
            }
        ));
        factory.connect_unbind(|_, list_item| {
            if let Some(list_item) = list_item.downcast_ref::<gtk::ListItem>() {
                list_item.set_child(gtk::Widget::NONE);
            }
        });
        let list_view: gtk::ListBase = if min_tile_width > 0 {
            gtk::GridView::builder().model(&selection).factory(&factory).build().upcast()
        } else {
            gtk::ListView::builder().model(&selection).factory(&factory).build().upcast()
        };
        list_view.add_css_class("choices");
        // The text field keeps the keyboard focus, also after a click here.
        list_view.set_can_focus(false);
        imp.scrolled_window.set_hscrollbar_policy(gtk::PolicyType::Never);
        imp.scrolled_window.set_focusable(false);
        imp.scrolled_window.set_child(Some(&list_view));
        imp.overlay.set_child(Some(&imp.scrolled_window));
        imp.list_view.replace(Some(list_view));
        imp.item_store.replace(Some(item_store));
        imp.selection.replace(Some(selection));
        choices
    }

    fn add_pointer_handlers(&self, widget: &gtk::Widget, id: &str, on_choose: &ItemCallback) {
        let click = gtk::GestureClick::builder().button(gdk::BUTTON_PRIMARY).build();
        click.connect_pressed(|click, _, _, _| _ = click.set_state(gtk::EventSequenceState::Claimed));
        let (item_id, on_choose) = (id.to_owned(), on_choose.clone());
        click.connect_released(move |click, _, x, y| {
            if click.widget().is_some_and(|w| w.contains(x, y)) {
                on_choose(&item_id);
            }
        });
        widget.add_controller(click);
        if self.imp().min_tile_width.get() == 0 {
            return;
        }
        let motion = gtk::EventControllerMotion::new();
        motion.connect_enter(glib::clone!(
            #[weak(rename_to = choices)]
            self,
            #[to_owned]
            id,
            move |_, _, _| {
                choices.imp().hovered_id.replace(Some(id.clone()));
                choices.report_current_item(&id);
            }
        ));
        motion.connect_leave(glib::clone!(
            #[weak(rename_to = choices)]
            self,
            #[to_owned]
            id,
            move |_| {
                if choices.imp().hovered_id.borrow_mut().take_if(|hovered_id| *hovered_id == id).is_some()
                    && let Some(current_id) = choices.current_id()
                {
                    choices.report_current_item(&current_id);
                }
            }
        ));
        widget.add_controller(motion);
    }

    fn report_current_item(&self, id: &str) {
        if self.imp().tells_pill.get() {
            self.imp().unanswered_ids.borrow_mut().push_back(id.into());
        }
        let on_move = self.imp().on_move.borrow().clone();
        on_move.into_iter().for_each(|callback| callback(id));
    }

    /// Shows these items. If they are other items than before, the keys start at `current`, and otherwise
    /// they stay where they are. A list with its own keyboard focus keeps the keys on the same item if it is
    /// still there, unless the pill has moved them. Returns true if the keys came to another item.
    pub fn set_items(&self, items: &[ChoiceItem], current: &str, empty_message: Option<gtk::Widget>) -> bool {
        let imp = self.imp();
        let (Some(item_store), Some(selection)) =
            (imp.item_store.borrow().clone(), imp.selection.borrow().clone())
        else {
            return false;
        };
        let id_before = self.current_id();
        // When a list with its own keyboard focus gets more items, the keys stay on the same item.
        let kept_id = id_before
            .as_deref()
            .filter(|id| imp.has_own_focus.get() && items.iter().any(|item| item.id == **id));
        // The pill sends back each id it was told, perhaps after the keys have moved on. Such an answer must
        // not move them back.
        let is_echo = {
            let mut unanswered_ids = imp.unanswered_ids.borrow_mut();
            let index = unanswered_ids.iter().position(|id| id == current);
            unanswered_ids.drain(..index.map_or(0, |index| index + 1));
            index.is_some()
        };
        let has_pill_moved = *imp.pill_current_id.borrow() != current && !is_echo;
        let follows_pill = has_pill_moved && imp.tells_pill.get();
        let start_id = kept_id.filter(|_| !follows_pill).unwrap_or(current);
        let old_count = imp.items.borrow().len();
        imp.pill_current_id.replace(current.into());
        let has_other_items = {
            let old_items = imp.items.borrow();
            old_items.len() != items.len()
                || old_items.iter().zip(items).any(|(old_item, new_item)| old_item.id != new_item.id)
        };
        // Only the items that have changed are drawn again.
        let old_items = imp.items.replace(items.to_vec());
        let same_at_start =
            old_items.iter().zip(items).take_while(|(old_item, new_item)| old_item == new_item).count();
        let same_at_end = old_items[same_at_start..].iter().rev().zip(items[same_at_start..].iter().rev());
        let same_at_end = same_at_end.take_while(|(old_item, new_item)| old_item == new_item).count();
        let new_items: Vec<_> = items[same_at_start..items.len() - same_at_end]
            .iter()
            .cloned()
            .map(glib::BoxedAnyObject::new)
            .collect();
        let selected_index = selection.selected();
        let is_at_top = imp.has_own_focus.get() && imp.scrolled_window.vadjustment().value() <= 0.0;
        if old_items.len() - same_at_start - same_at_end > 0 || !new_items.is_empty() {
            item_store.splice(
                same_at_start as u32,
                (old_items.len() - same_at_start - same_at_end) as u32,
                &new_items,
            );
        }
        if let Some(old_message) = imp.empty_message.replace(empty_message.clone()) {
            imp.overlay.remove_overlay(&old_message);
        }
        if let Some(empty_message) = empty_message.filter(|_| items.is_empty()) {
            empty_message.set_halign(gtk::Align::Center);
            empty_message.set_valign(gtk::Align::Center);
            empty_message.set_can_target(false);
            imp.overlay.add_overlay(&empty_message);
        } else {
            imp.empty_message.take();
        }
        if has_other_items {
            self.set_in_tiles(false);
            imp.hovered_id.take();
            let index = items.iter().position(|item| item.id == start_id);
            self.select(index.or((!items.is_empty()).then_some(0)));
            // New items above the selected one are shown too, if there is room.
            if is_at_top && index.is_some_and(|index| index > 0 && index < self.page_rows()) {
                self.scroll_to_item(0);
            }
            if old_count != items.len() {
                self.scroll_to_middle();
            }
        } else if imp.has_own_focus.get()
            && has_pill_moved
            && (follows_pill || !self.has_focus())
            && let Some(index) = items.iter().position(|item| item.id == current)
        {
            // If the pill follows the keys, the list scrolls to the pill's item. Otherwise the item is only
            // marked, so that nothing moves while the user is looking.
            if follows_pill { self.select(Some(index)) } else { selection.set_selected(index as u32) }
        } else {
            selection.set_selected(selected_index);
        }
        (has_other_items || follows_pill) && self.current_id() != id_before
    }

    /// `has_own_focus` means that the list has no text field and takes the keyboard focus itself. `tells_pill` means
    /// that the pill is told which item the keys are on.
    pub fn set_own_focus(&self, has_own_focus: bool, tells_pill: bool) {
        self.imp().has_own_focus.set(has_own_focus);
        self.imp().tells_pill.set(has_own_focus && tells_pill);
        self.set_focusable(has_own_focus);
        if has_own_focus {
            self.add_css_class("stop");
            self.add_css_class("alone");
        }
    }

    /// Whether the keys are on the first item, or on none.
    pub fn is_at_start(&self) -> bool {
        self.selected_index().is_none_or(|index| index == 0)
    }

    /// Scrolls the selected item to the middle, in a list without a text field that the user isn't in. This
    /// waits until the list is laid out, because it has no length before that.
    fn scroll_to_middle(&self) {
        if !self.imp().has_own_focus.get() || self.has_focus() {
            return;
        }
        self.add_tick_callback(|choices, _| {
            let imp = choices.imp();
            let (adjustment, count) = (imp.scrolled_window.vadjustment(), imp.items.borrow().len());
            if adjustment.page_size() <= 0.0 {
                return glib::ControlFlow::Continue;
            }
            if let Some(index) = choices.selected_index() {
                // All rows have the same height.
                let middle = adjustment.upper() * (index as f64 + 0.5) / count.max(1) as f64;
                adjustment.set_value(middle - adjustment.page_size() / 2.0);
            }
            glib::ControlFlow::Break
        });
    }

    fn select(&self, index: Option<usize>) {
        let imp = self.imp();
        let Some(selection) = imp.selection.borrow().clone() else { return };
        let Some(index) = index else { return selection.set_selected(gtk::INVALID_LIST_POSITION) };
        selection.set_selected(index as u32);
        self.scroll_to_item(index as u32);
    }

    fn scroll_to_item(&self, index: u32) {
        let list_view = self.imp().list_view.borrow().clone();
        if let Some(list) = list_view.and_downcast_ref::<gtk::ListView>() {
            list.scroll_to(index, gtk::ListScrollFlags::NONE, None);
        } else if let Some(grid) = list_view.and_downcast_ref::<gtk::GridView>() {
            grid.scroll_to(index, gtk::ListScrollFlags::NONE, None);
        }
    }

    /// Chooses the item that the keys are on. Returns false if there is none.
    pub fn choose_current(&self) -> bool {
        let on_choose = self.imp().on_choose.borrow().clone();
        on_choose.zip(self.current_id()).map(|(on_choose, id)| on_choose(&id)).is_some()
    }

    fn selected_index(&self) -> Option<usize> {
        let index = self.imp().selection.borrow().as_ref()?.selected();
        (index != gtk::INVALID_LIST_POSITION).then_some(index as usize)
    }

    /// Returns the id of the item that the keys are on.
    pub fn current_id(&self) -> Option<String> {
        self.imp().items.borrow().get(self.selected_index()?).map(|item| item.id.clone())
    }

    /// Returns what the screen reader says about the item that the keys are on.
    pub fn spoken_text(&self) -> Option<String> {
        self.imp().items.borrow().get(self.selected_index()?).map(ChoiceItem::spoken_text)
    }

    /// Sets whether the arrow keys move among the tiles.
    fn set_in_tiles(&self, is_in_tiles: bool) {
        self.imp().is_in_tiles.set(is_in_tiles);
        if let Some(list_view) = self.imp().list_view.borrow().as_ref() {
            if is_in_tiles { list_view.add_css_class("inside") } else { list_view.remove_css_class("inside") }
        }
    }

    /// Called when the user has typed in the field: ← and → move in the text again, and the first item is
    /// selected.
    pub fn handle_typing(&self) {
        self.set_in_tiles(false);
        if self.selected_index().is_some_and(|index| index > 0) {
            self.select(Some(0));
            self.report_move();
        }
    }

    /// Moves the selection with a key. Returns false if the key belongs to the text field.
    pub fn handle_move(&self, selection_move: SelectionMove) -> bool {
        let imp = self.imp();
        let count = imp.items.borrow().len();
        let Some(index) = self.selected_index() else {
            return !matches!(selection_move, SelectionMove::Left | SelectionMove::Right);
        };
        let has_tiles = imp.min_tile_width.get() > 0;
        let columns = match imp.list_view.borrow().and_downcast_ref::<gtk::GridView>() {
            Some(grid) => grid.max_columns() as usize,
            None => 1,
        };
        if has_tiles && !imp.is_in_tiles.get() {
            return match selection_move {
                // The keys go in among the tiles, at the selected one.
                SelectionMove::Down | SelectionMove::PageDown => {
                    self.set_in_tiles(true);
                    self.report_move();
                    true
                }
                SelectionMove::Up | SelectionMove::PageUp => true,
                SelectionMove::Left | SelectionMove::Right => false,
            };
        }
        let page_items = self.page_rows() * columns;
        let last_index = count - 1;
        let new_index = match selection_move {
            SelectionMove::Left | SelectionMove::Right if !has_tiles => return false,
            // The keys go back from the tiles to the text.
            SelectionMove::Up if has_tiles && index < columns => {
                self.set_in_tiles(false);
                return true;
            }
            SelectionMove::Left => index.saturating_sub(1),
            SelectionMove::Right => (index + 1).min(last_index),
            SelectionMove::Up => index.saturating_sub(columns),
            SelectionMove::Down => (index + columns).min(last_index),
            SelectionMove::PageUp => index.saturating_sub(page_items),
            SelectionMove::PageDown => (index + page_items).min(last_index),
        };
        if new_index != index {
            self.select(Some(new_index));
            self.report_move();
        }
        true
    }

    /// Returns how many rows Page Up and Page Down move: one less than fit at once, so one row from before is
    /// still seen.
    fn page_rows(&self) -> usize {
        let first_row = self.imp().list_view.borrow().as_ref().and_then(gtk::prelude::WidgetExt::first_child);
        let row_height = first_row.map_or(0, |row| row.height());
        let rows = if row_height > 0 { self.height() / row_height - 1 } else { DEFAULT_PAGE_ROWS as i32 };
        rows.max(1) as usize
    }

    fn report_move(&self) {
        if let Some(current_id) = self.current_id() {
            self.report_current_item(&current_id);
        }
    }
}
