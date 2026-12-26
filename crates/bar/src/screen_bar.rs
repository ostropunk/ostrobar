//! The single widget that a whole bar consists of: the boxes along it with their tabs, and the card or panel
//! that is open. It places them, draws what is around them, and knows what the cursor is on.
//!
//! When the cursor rests on a tab, its card opens as a peek, and closes again when the cursor leaves. A
//! click pins the card: it then has the keyboard focus, and stays open until the user clicks elsewhere or on
//! its tab again, or presses Esc.

use crate::{
    bar_copy::BarPicture,
    bars,
    cover::Cover,
    elements::{CardContext, SLIDER_REST_TIME},
    nodes::{self, CLICKABLE_PART_CLASS},
    sheet::{FOCUS_RING_SPACE, Sheet},
    style::{ROW_HEIGHT, rgba},
    tab::{Cards, Tab, TabEvent, TabKey, has_shown_tab},
    timer::Timer,
};
use gtk::{cairo, gdk, glib, graphene, gsk, prelude::*, subclass::prelude::*};
use gtk4 as gtk;
use ostrobar_compositor::FocusReturnWatch;
use ostrobar_core::{
    box_positions::{BarSpace, CenterAnchor, RowBoxLengths, box_positions, row_length},
    card::{self, Bridge, CardKind, CardSizes, GrowDirection, Origin, Rect},
    give_way,
    keys::Keys,
    layout::Edge,
    theme::Theme,
};
use ostrobar_protocol::{
    message::{ElementValue, Place, PointerButton},
    view::{Part, Style, View},
};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    rc::Rc,
    time::{Duration, Instant},
};

/// A box with its tabs, in order.
#[derive(Clone)]
pub struct TabBox {
    pub name: String,
    /// Whether the box always stays on the bar, and never moves to the second row.
    pub stays_on_bar: bool,
    pub is_centered: bool,
    /// The direction in which its cards grow. None gives the usual one: away from the end of the bar that the
    /// box is at, or both ways from the centre.
    pub cards_open_towards: Option<GrowDirection>,
    /// Whether captures show the rest of the bar without this box. Then it has a border in the accent colour.
    pub is_left_out_of_captures: bool,
    pub tabs: Vec<Tab>,
}

impl TabBox {
    /// Divides the box where a tab that captures leave out is beside one that they show.
    pub fn split_by_captures(self, left_out_pills: &BTreeSet<String>) -> Vec<Self> {
        let is_left_out = |tab: &Tab| left_out_pills.contains(&tab.pill);
        if !self.tabs.iter().any(is_left_out) {
            return vec![self];
        }
        let parts = self.tabs.chunk_by(|tab, next_tab| is_left_out(tab) == is_left_out(next_tab));
        let to_box = |tabs: &[Tab]| Self {
            is_left_out_of_captures: is_left_out(&tabs[0]),
            tabs: tabs.to_vec(),
            name: self.name.clone(),
            ..self
        };
        parts.map(to_box).collect()
    }
}

/// How wide the border is around a box that captures leave out, in pixels.
const LEFT_OUT_BORDER_WIDTH: f32 = 2.0;

/// The name of the pill in the ⋯ boxes. The start and the end of the bar each have such a box, on the side
/// towards the centre. One of them is shown when there is a second row.
pub const MORE_PILL: &str = "more";

/// The name of the ⚠ box and its pill, which lists the problems. It stays the same for compatibility: commands such as
/// `ostrobar bar focusPill configCheck` use it.
pub const PROBLEMS_PILL: &str = "configCheck";

/// Where the boxes and tabs have been placed.
#[derive(Default)]
struct PlacedTabs {
    tab_areas: Vec<(TabPosition, Rect)>,
    box_areas: Vec<((usize, usize), Rect)>,
}

/// The length of each tab in pixels, by its row, its box and its place in the box. If it is 0, the tab isn't
/// shown there.
type TabLengths = [Vec<Vec<i32>>; 3];

/// How the space is shared: the tabs on the bar, the tabs in the second row, and the length of all the
/// content if the bar has to scroll. `scroll_length` is None if it doesn't.
struct BarLayout {
    in_bar: TabLengths,
    in_second_row: TabLengths,
    scroll_length: Option<i32>,
}

/// Returns every box, by its row and its place in the row.
fn box_indexes<T>(rows: &[Vec<T>; 3]) -> impl Iterator<Item = (usize, usize)> + use<T> {
    rows.each_ref()
        .map(Vec::len)
        .into_iter()
        .enumerate()
        .flat_map(|(row_index, box_count)| (0..box_count).map(move |box_index| (row_index, box_index)))
}

/// Returns the lengths of the boxes.
fn lengths_of_boxes(tab_lengths: &TabLengths, gap: i32) -> [Vec<i32>; 3] {
    tab_lengths.each_ref().map(|row| row.iter().map(|tabs| row_length(tabs, gap)).collect())
}

fn as_rows(box_lengths: &[Vec<i32>; 3]) -> RowBoxLengths<'_> {
    RowBoxLengths { start: &box_lengths[0], center: &box_lengths[1], end: &box_lengths[2] }
}

/// Returns which box in the middle row is centred on the screen, and which point of the box is at the middle.
/// That is the middle of the pill that the user's config centres, or else of the box itself. If the box is divided, all its
/// parts are centred together.
fn find_anchor(row: &[TabBox], row_lengths: &[Vec<i32>], tab_gap: i32, box_gap: i32) -> Option<CenterAnchor> {
    let centered_tab =
        row.iter().enumerate().filter(|(_, tab_box)| tab_box.is_centered).find_map(|(box_index, tab_box)| {
            let tab_index = tab_box.tabs.iter().position(|tab| tab.is_centered)?;
            (row_lengths[box_index][tab_index] > 0).then_some((box_index, tab_index))
        });
    if let Some((index, tab_index)) = centered_tab {
        let tab_lengths = &row_lengths[index];
        let middle = row_length(&tab_lengths[..=tab_index], tab_gap) - tab_lengths[tab_index] / 2;
        return Some(CenterAnchor { index, middle });
    }
    let index = row.iter().position(|tab_box| tab_box.is_centered)?;
    let parts = row.iter().zip(row_lengths).skip(index).take_while(|(tab_box, _)| tab_box.is_centered);
    let part_lengths: Vec<_> = parts.map(|(_, tab_lengths)| row_length(tab_lengths, tab_gap)).collect();
    Some(CenterAnchor { index, middle: row_length(&part_lengths, box_gap) / 2 })
}

/// Used while the tabs are being placed.
struct TabPlacer<'a> {
    bar: &'a ScreenBar,
    rows: &'a [Vec<TabBox>; 3],
    /// The thickness of a pill, in pixels.
    pill_thickness: i32,
    /// The gap between the tabs in a box, in pixels.
    tab_gap: i32,
    placed: PlacedTabs,
}

impl TabPlacer<'_> {
    fn place_box(
        &mut self,
        (row_index, box_index): (usize, usize),
        tab_lengths: &[i32],
        mut bar_offset: i32,
        edge_offset: i32,
    ) {
        let thickness = self.pill_thickness as f32;
        let area_at =
            |offset: i32, length: i32| Rect::new(offset as f32, edge_offset as f32, length as f32, thickness);
        let box_length = row_length(tab_lengths, self.tab_gap);
        if box_length > 0 {
            self.placed.box_areas.push(((row_index, box_index), area_at(bar_offset, box_length)));
        }
        for (tab_index, length) in tab_lengths.iter().enumerate().filter(|(_, length)| **length > 0) {
            let tab = &self.rows[row_index][box_index].tabs[tab_index];
            tab.button.set_child_visible(true);
            place_widget(&tab.button, self.bar.to_window_coordinates(area_at(bar_offset, *length)));
            let is_first = tab_lengths[..tab_index].iter().all(|l| *l <= 0);
            let is_last = tab_lengths[tab_index + 1..].iter().all(|l| *l <= 0);
            tab.set_rounded_ends((is_first, is_last));
            self.placed.tab_areas.push(((row_index, box_index, tab_index), area_at(bar_offset, *length)));
            bar_offset += length + self.tab_gap;
        }
    }

    /// Places the second row. If everything fits on one line, it is divided into start, centre and end like
    /// the bar itself. Otherwise it gets as many lines as it needs. Returns where it ends, in pixels from the
    /// edge of the screen.
    fn place_second_row(&mut self, tab_lengths: &TabLengths, room: BarSpace, top: i32) -> i32 {
        let box_lengths = lengths_of_boxes(tab_lengths, self.tab_gap);
        let row_lengths = box_lengths.iter().map(|row| row_length(row, room.gap)).filter(|l| *l > 0);
        let total_length: i32 = row_lengths.map(|l| l + 2 * room.gap).sum();
        let mut last_line = 0;
        if room.space_before + total_length + room.space_after <= room.length {
            let box_offsets = box_positions(as_rows(&box_lengths), room, None);
            for (row_index, box_index) in box_indexes(tab_lengths) {
                self.place_box(
                    (row_index, box_index),
                    &tab_lengths[row_index][box_index],
                    box_offsets[row_index][box_index],
                    top,
                );
            }
        } else {
            let all_lengths = box_lengths.concat();
            for ((row_index, box_index), (line, bar_offset)) in
                box_indexes(tab_lengths).zip(give_way::second_row_places(&all_lengths, room))
            {
                self.place_box(
                    (row_index, box_index),
                    &tab_lengths[row_index][box_index],
                    bar_offset,
                    top + line * (self.pill_thickness + room.gap),
                );
                last_line = last_line.max(line);
            }
        }
        top + (last_line + 1) * (self.pill_thickness + room.gap)
    }
}

/// A tab, by its row, its box and its place in the box.
pub type TabPosition = (usize, usize, usize);

/// What all the bars share. Only one card can be pinned at a time. While one is, the bars get the cursor on
/// every screen, so that a click elsewhere closes the card, and so that a window that the cursor passes over
/// doesn't take the keyboard from it.
#[derive(Default)]
pub struct SharedBars {
    bars: RefCell<Vec<glib::WeakRef<ScreenBar>>>,
    bar_with_keyboard: RefCell<Option<glib::WeakRef<ScreenBar>>>,
    /// Called when a card has opened or closed.
    on_card_change: RefCell<Option<Rc<dyn Fn()>>>,
    keyboard_returns: FocusReturnWatch,
}

impl SharedBars {
    pub fn new() -> Self {
        Self { keyboard_returns: FocusReturnWatch::start(), ..Self::default() }
    }

    pub fn connect_card_change(&self, callback: impl Fn() + 'static) {
        self.on_card_change.replace(Some(Rc::new(callback)));
    }

    /// Tells that a card has opened or closed. This happens a moment later, because the function that is
    /// called looks at the bar.
    fn report_card_change(&self) {
        if let Some(callback) = self.on_card_change.borrow().clone() {
            glib::idle_add_local_once(move || callback());
        }
    }

    fn bar_with_keyboard(&self) -> Option<ScreenBar> {
        self.bar_with_keyboard.borrow().as_ref().and_then(glib::WeakRef::upgrade)
    }
}

/// How long the cursor rests on a tab before its card opens, how long it is away before the card closes, and
/// how long the content of a card takes to fade in and out. The time for the frame's movement comes from the
/// theme.
#[derive(Debug, Clone, Copy, Default)]
pub struct CardTimings {
    pub open_delay: Duration,
    pub close_delay: Duration,
    pub fade_in: Duration,
    pub fade_out: Duration,
}

/// How the cards behave, and what everything is drawn with.
#[derive(Clone)]
pub struct BarSettings {
    pub theme: Rc<Theme>,
    /// Whether a peek opens when the cursor rests on a tab.
    pub peeks_on_hover: bool,
    /// The keys that control the bar.
    pub keys: Rc<Keys>,
    pub timings: CardTimings,
    /// Whether a peek opens when the keyboard focus comes to a tab.
    pub peeks_on_focus: bool,
    /// Where the keyboard focus starts on the bar: "left", "right", "center", "last" or the name of a pill.
    pub start_tab: String,
    pub screen_name: String,
    /// What gives way when there is too little room, in order.
    pub space_saving_order: Vec<String>,
    /// Whether boxes can move to a second row. Otherwise the bar scrolls.
    pub allows_second_row: bool,
    /// The width and height of the screen in pixels, which limit the size of a card.
    pub screen_size: (i32, i32),
}

type KeyboardCallback = RefCell<Option<Box<dyn Fn(bool)>>>;

pub(crate) mod imp {
    use super::*;

    #[derive(Default)]
    pub struct ScreenBar {
        /// The boxes at the start, in the centre and at the end of the bar.
        pub rows: RefCell<[Vec<TabBox>; 3]>,
        pub settings: RefCell<Option<BarSettings>>,
        pub edge: Cell<Option<Edge>>,
        pub thickness: Cell<i32>,
        /// Where each visible tab is. All places in here are given as if the bar was at the top of the
        /// screen.
        pub tab_areas: RefCell<Vec<(TabPosition, Rect)>>,
        /// Where each visible box is.
        pub box_areas: RefCell<Vec<((usize, usize), Rect)>>,
        /// The card that is open.
        pub open_sheet: RefCell<Option<Sheet>>,
        /// Whether the open card is waiting to be built again. It must be, because the theme or something
        /// else about its look has changed, but the user is dragging something in it. So it keeps its old
        /// look until the user lets go.
        pub is_rebuild_pending: Cell<bool>,
        /// The cards that are closing, which are still drawn until they are gone.
        pub closing_sheets: RefCell<Vec<Sheet>>,
        /// A peek that is already built for the tab the cursor is on, but not shown yet.
        pub prepared_peek: RefCell<Option<Sheet>>,
        /// The tab that the cursor is on.
        pub hovered_tab: Cell<Option<TabPosition>>,
        /// Where the cursor is. None if it is outside the bar and its cards.
        pub pointer_position: Cell<Option<(f32, f32)>>,
        /// Whether a card was just closed while the cursor was on the bar or the card. While this is set, no
        /// peek opens, because the card would otherwise open again at once under a cursor that hasn't moved.
        /// It is cleared when the cursor moves to another tab or off the tab.
        pub is_peek_blocked: Cell<bool>,
        /// The value of [`super::ScreenBar::has_yielded_input`].
        pub has_yielded_input: Cell<bool>,
        /// The tab that the keyboard focus is on, or whose card it is in. None if the user isn't controlling
        /// the bar with the keyboard.
        pub keyboard_tab: Cell<Option<TabPosition>>,
        /// Whether the user has moved around in the open card with the keyboard, or opened it from the
        /// keyboard. Until then, the pill's own shortcuts come before the bar's keys. After that, the keys
        /// that move in the card come first.
        pub card_keys_come_first: Cell<bool>,
        /// The part of a tab that the user is pressing, if that part can be clicked by itself, and its
        /// action.
        pub pressed_clickable: RefCell<Option<(TabPosition, String)>>,
        /// The tab whose card the middle button was pressed on.
        pub middle_pressed_card: Cell<Option<TabPosition>>,
        /// The tab that the keyboard focus was on last, where it can start again.
        pub last_keyboard_tab: Cell<Option<TabPosition>>,
        /// Whether the text field of a peek had the keyboard when this was last checked. It is kept to notice
        /// when that changes.
        pub was_ready_for_typing: Cell<bool>,
        /// What the other bars were last told about whether this one holds the keyboard. It is kept to notice
        /// when that changes.
        pub was_holding_keyboard: Cell<bool>,
        /// How many steps have been taken to save space, such as hiding or shortening tabs.
        pub space_saving_steps: Cell<usize>,
        /// The boxes that are in the second row.
        pub second_row_boxes: RefCell<Vec<(usize, usize)>>,
        /// The area of the second row, while it is open.
        pub second_row_area: Cell<Option<Rect>>,
        /// Whether a click on ⋯ keeps the second row open.
        pub is_second_row_pinned: Cell<bool>,
        /// Whether the cursor keeps the second row open.
        pub is_second_row_hovered: Cell<bool>,
        /// The timer that closes the second row when the cursor has left it.
        pub second_row_close_timer: Timer,
        /// How far the bar is scrolled, and the most it can be, in pixels.
        pub scroll_offset_and_max: Cell<(f32, f32)>,
        /// On a side bar: the tab that is folded out over the screen, and the widget with its content.
        pub unfolded_tab: RefCell<Option<(TabPosition, gtk::Widget)>>,
        /// The timer that opens a peek when the cursor has rested on a tab.
        pub peek_open_timer: Timer,
        /// The timer that closes the peek when the cursor has left it.
        pub peek_close_timer: Timer,
        /// Whether something is moving, so that the bar is drawn again at each frame.
        pub is_animating: Cell<bool>,
        pub shared: RefCell<Rc<SharedBars>>,
        /// Called when the bar should take the keyboard or give it up.
        pub on_keyboard_change: KeyboardCallback,
        /// The tabs that there is no room for now.
        pub hidden_tabs: RefCell<BTreeSet<TabKey>>,
        /// Called when `hidden_tabs` changes.
        pub on_hidden_tabs_change: RefCell<Option<Rc<dyn Fn()>>>,
        pub on_use: RefCell<Option<Rc<dyn Fn()>>>,
        /// The copy of the bar that captures show, and the pills that it is drawn without. None if captures show the bar itself, or
        /// nothing of it.
        pub copy: RefCell<Option<(BarPicture, BTreeSet<String>)>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ScreenBar {
        const NAME: &'static str = "OstrobarScreenBar";
        type Type = super::ScreenBar;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for ScreenBar {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().add_pointer_handlers();
        }
        fn dispose(&self) {
            self.obj().remove_everything();
            self.obj().update_keyboard_hold();
        }
    }

    impl WidgetImpl for ScreenBar {
        // The window decides how big the bar is.
        fn measure(&self, _: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            (1, 1, -1, -1)
        }

        fn size_allocate(&self, _: i32, _: i32, _: i32) {
            let Some(settings) = self.settings.borrow().clone() else { return };
            self.obj().place_tabs(&settings);
            self.obj().place_sheets(&settings);
            self.obj().make_room_for_level_bars();
            self.obj().update_input_region();
        }

        /// In a pinned card, the Tab key starts again at the top after the last element. It doesn't go to the
        /// tabs on the bar, because they aren't part of the card.
        fn focus(&self, direction: gtk::DirectionType) -> bool {
            let card_body =
                self.open_sheet.borrow().as_ref().filter(|s| s.part == Part::Full).map(|s| s.body.clone());
            let Some(card_body) = card_body else { return self.parent_focus(direction) };
            let wraps_around =
                matches!(direction, gtk::DirectionType::TabForward | gtk::DirectionType::TabBackward);
            card_body.child_focus(direction)
                || wraps_around && {
                    if let Some(root) = self.obj().root() {
                        root.set_focus(gtk::Widget::NONE);
                    }
                    card_body.child_focus(direction)
                }
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            if let Some(settings) = self.settings.borrow().as_ref() {
                self.obj().draw(snapshot, &settings.theme, &|_| true);
                if let Some((picture, left_out_pills)) = self.copy.borrow().as_ref() {
                    let copy_snapshot = gtk::Snapshot::new();
                    // The ⚠ box can have a message from a hidden pill.
                    let is_drawn = |pill: &str| pill != PROBLEMS_PILL && !left_out_pills.contains(pill);
                    self.obj().draw(&copy_snapshot, &settings.theme, &is_drawn);
                    picture.set_drawing(copy_snapshot.to_node());
                }
            }
        }
    }
}

glib::wrapper! {
    pub struct ScreenBar(ObjectSubclass<imp::ScreenBar>) @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl ScreenBar {
    pub fn new(edge: Edge, shared: Rc<SharedBars>) -> Self {
        let bar: Self = glib::Object::new();
        bar.imp().edge.set(Some(edge));
        shared.bars.borrow_mut().retain(|r| r.upgrade().is_some());
        shared.bars.borrow_mut().push(bar.downgrade());
        bar.imp().shared.replace(shared);
        bar
    }

    pub fn connect_keyboard_change(&self, callback: impl Fn(bool) + 'static) {
        self.imp().on_keyboard_change.replace(Some(Box::new(callback)));
    }

    /// Has the bar draw a copy of itself without some of the pills, each time it draws itself.
    pub fn set_copy(&self, copy: Option<(BarPicture, BTreeSet<String>)>) {
        self.imp().copy.replace(copy);
        self.queue_draw();
    }

    /// Calls `callback` when the set of tabs that are hidden for lack of room changes.
    pub fn connect_hidden_tabs_change(&self, callback: impl Fn() + 'static) {
        self.imp().on_hidden_tabs_change.replace(Some(Rc::new(callback)));
    }

    /// Calls `callback` when the pointer enters the bar, a key is pressed there or a card opens.
    pub fn connect_use(&self, callback: impl Fn() + 'static) {
        self.imp().on_use.replace(Some(Rc::new(callback)));
    }

    pub fn report_use(&self) {
        if let Some(callback) = self.imp().on_use.borrow().clone() {
            callback();
        }
    }

    /// Whether an instance has a tab on this bar that isn't hidden for lack of room, or an open card.
    pub fn shows_instance(&self, pill: &str, instance: &str) -> bool {
        let mut tab_keys = Vec::new();
        self.for_each_tab(|tab| tab_keys.push(tab.key()));
        let open_position = self.imp().open_sheet.borrow().as_ref().map(|sheet| sheet.tab_position);
        let tab_with_open_card = open_position.and_then(|position| self.tab(position)).map(|tab| tab.key());
        let hidden_tabs = self.imp().hidden_tabs.borrow();
        has_shown_tab(tab_keys.into_iter(), &hidden_tabs, tab_with_open_card.as_ref(), pill, instance)
    }

    /// Sets the boxes and settings of the bar. If the pill of the open card is still there, the card stays
    /// open, and the keyboard focus stays too. The user may have changed the bar from that very card.
    pub fn set_boxes(&self, rows: [Vec<TabBox>; 3], settings: BarSettings, thickness: i32) {
        let imp = self.imp();
        let find_new_position = |tab: &Tab| {
            let is_same_tab = |t: &Tab| t.pill == tab.pill && t.instance == tab.instance && t.id == tab.id;
            rows.iter().enumerate().find_map(|(row_index, row)| {
                row.iter().enumerate().find_map(|(box_index, tab_box)| {
                    Some((row_index, box_index, tab_box.tabs.iter().position(is_same_tab)?))
                })
            })
        };
        let position_after_change =
            |position: TabPosition| self.tab(position).and_then(|tab| find_new_position(&tab));
        let keyboard_tab = imp.keyboard_tab.get().and_then(position_after_change);
        let open_position =
            imp.open_sheet.borrow().as_ref().and_then(|s| position_after_change(s.tab_position));
        // The cursor has left the card, and it may not come back to tell so again.
        let is_closing_peek = imp.peek_close_timer.is_running();
        let moved_sheet = open_position.and_then(|position| Some((position, imp.open_sheet.take()?)));
        self.remove_everything();
        for (row_index, row) in rows.iter().enumerate() {
            for (box_index, tab_box) in row.iter().enumerate() {
                for (tab_index, tab) in tab_box.tabs.iter().enumerate() {
                    tab.button.set_parent(self);
                    let weak_bar = self.downgrade();
                    tab.button.connect_clicked(move |_| {
                        if let Some(bar) = weak_bar.upgrade() {
                            bar.handle_click((row_index, box_index, tab_index));
                        }
                    });
                }
            }
        }
        imp.rows.replace(rows);
        imp.settings.replace(Some(settings));
        imp.thickness.set(thickness);
        imp.keyboard_tab.set(keyboard_tab);
        if let Some((position, sheet)) = moved_sheet {
            self.reopen_sheet(position, sheet);
        }
        self.mark_tabs();
        self.update_keyboard_hold();
        self.report_typing_readiness_change();
        if is_closing_peek {
            self.close_peek_later();
        }
        if let Some(tab) =
            keyboard_tab.filter(|_| !self.has_pinned_card()).and_then(|position| self.tab(position))
        {
            tab.button.grab_focus();
        }
        self.queue_resize();
    }

    /// Puts the card that was open back at the pill's new tab. The card is built again if its look has
    /// changed. If the user is dragging something in it, that waits until the user lets go, and its text has
    /// the old colours until then.
    fn reopen_sheet(&self, position: TabPosition, mut sheet: Sheet) {
        let Some(tab) = self.tab(position) else { return sheet.remove_from_parent() };
        let cards = tab.cards().clone();
        let Some(view) = cards.view(sheet.part) else {
            tab.send_event(TabEvent::Closed { is_by_tab: false });
            return sheet.remove_from_parent();
        };
        let is_same =
            self.imp().settings.borrow().as_ref().is_some_and(|settings| sheet.has_theme(&settings.theme))
                && *sheet.formats() == tab.formats
                && sheet.kind == self.card_kind(&cards, view);
        if is_same || sheet.is_dragging() {
            sheet.tab_position = position;
            sheet.set_view(view);
            if !is_same {
                self.rebuild_after_drag();
            }
        } else if let Some(mut new_sheet) = self.build_sheet(position, sheet.part) {
            let focus = self.root().and_then(|r| r.focus());
            new_sheet.take_over_from(&sheet, focus.as_ref());
            sheet.remove_from_parent();
            sheet = new_sheet;
        }
        self.imp().open_sheet.replace(Some(sheet));
    }

    fn rebuild_after_drag(&self) {
        if self.imp().is_rebuild_pending.replace(true) {
            return;
        }
        let weak_bar = self.downgrade();
        glib::timeout_add_local(SLIDER_REST_TIME, move || {
            let Some(bar) = weak_bar.upgrade() else { return glib::ControlFlow::Break };
            if bar.imp().open_sheet.borrow().as_ref().is_some_and(Sheet::is_dragging) {
                return glib::ControlFlow::Continue;
            }
            bar.imp().is_rebuild_pending.set(false);
            let open_sheet = bar.imp().open_sheet.take();
            if let Some(sheet) = open_sheet {
                bar.reopen_sheet(sheet.tab_position, sheet);
                bar.queue_resize();
            }
            glib::ControlFlow::Break
        });
    }

    fn card_kind(&self, cards: &Cards, view: &View) -> CardKind {
        match cards.opens_as.unwrap_or(view.style) {
            _ if self.is_side_bar() => CardKind::SideCard,
            Style::Card | Style::Grown => CardKind::Card,
            Style::Panel => CardKind::Panel,
        }
    }

    pub fn for_each_tab(&self, mut action: impl FnMut(&Tab)) {
        self.imp().rows.borrow().iter().flatten().flat_map(|bar_box| &bar_box.tabs).for_each(&mut action);
    }

    /// Updates the open card, and the one that is being prepared, when the pill's cards have changed.
    pub fn refresh_cards(&self, tab: &Tab) {
        let imp = self.imp();
        let position_if_same_tab = |sheet: &Option<Sheet>| {
            let position = sheet.as_ref()?.tab_position;
            self.tab(position).filter(|t| t.button == tab.button).map(|_| position)
        };
        if position_if_same_tab(&imp.prepared_peek.borrow()).is_some() {
            self.prepare_peek();
        }
        if position_if_same_tab(&imp.open_sheet.borrow()).is_none() {
            return;
        }
        let is_still_open = {
            let mut open_sheet = imp.open_sheet.borrow_mut();
            let Some(sheet) = open_sheet.as_mut() else { return };
            let cards = tab.cards();
            match cards.view(sheet.part).filter(|_| tab.button.is_visible()) {
                Some(view) => {
                    sheet.set_view(view);
                    true
                }
                None => false,
            }
        };
        if is_still_open { self.queue_allocate() } else { self.close_card() }
    }

    /// Returns the bar's settings and thickness as they are now, for setting them again with other boxes.
    pub fn settings_and_thickness(&self) -> Option<(BarSettings, i32)> {
        Some((self.imp().settings.borrow().clone()?, self.imp().thickness.get()))
    }

    pub fn tab(&self, (row_index, box_index, tab_index): TabPosition) -> Option<Tab> {
        Some(self.imp().rows.borrow().get(row_index)?.get(box_index)?.tabs.get(tab_index)?.clone())
    }

    fn remove_everything(&self) {
        let imp = self.imp();
        self.stop_peek_timers();
        if let Some(sheet) = imp.open_sheet.take() {
            if let Some(tab) = self.tab(sheet.tab_position) {
                tab.send_event(TabEvent::Closed { is_by_tab: false });
            }
            sheet.remove_from_parent();
        }
        imp.keyboard_tab.set(None);
        imp.prepared_peek.take().iter().for_each(Sheet::remove_from_parent);
        imp.closing_sheets.take().iter().for_each(Sheet::remove_from_parent);
        self.remove_unfolded_tab();
        imp.is_second_row_hovered.set(false);
        imp.second_row_close_timer.stop();
        imp.hovered_tab.set(None);
        imp.tab_areas.take();
        imp.box_areas.take();
        for tab in imp.rows.take().iter().flatten().flat_map(|bar_box| &bar_box.tabs) {
            tab.button.unparent();
        }
    }

    // ── opening and closing ──

    pub fn has_pinned_card(&self) -> bool {
        self.imp().open_sheet.borrow().as_ref().is_some_and(|s| s.part == Part::Full)
    }

    /// Whether another window, such as the one from the keyring, is asking the user for something. What is
    /// open here then stays open, but it gives up the keyboard, and it only gets the cursor where it is on
    /// the screen.
    pub fn has_yielded_input(&self) -> bool {
        self.imp().has_yielded_input.get()
    }

    pub fn set_input_yielded(&self, is_yielded: bool) {
        self.imp().has_yielded_input.set(is_yielded);
        self.update_input_region();
    }

    /// Whether the compositor has given the keyboard back to a window by itself since this moment.
    pub fn was_keyboard_returned(&self, since: Instant) -> bool {
        self.imp().shared.borrow().keyboard_returns.has_returned_since(since)
    }

    /// Whether a card is pinned on another bar.
    fn does_other_bar_hold_keyboard(&self) -> bool {
        self.imp().shared.borrow().bar_with_keyboard().is_some_and(|other| other != *self)
    }

    /// Whether a card is pinned here, or the user is controlling this bar with the keyboard. The keyboard and
    /// the cursor then belong to this bar.
    pub fn holds_keyboard(&self) -> bool {
        self.imp().keyboard_tab.get().is_some() || self.has_pinned_card()
    }

    /// Whether a peek is open with a field that is ready to type in. The field has the keyboard, but the card
    /// still closes when the cursor leaves.
    pub fn is_ready_for_typing(&self) -> bool {
        let is_ready_peek = |sheet: &Sheet| sheet.part == Part::Peek && sheet.has_autofocus_field();
        !self.holds_keyboard() && self.imp().open_sheet.borrow().as_ref().is_some_and(is_ready_peek)
    }

    /// Whether this bar should have the keyboard now.
    pub fn wants_keyboard(&self) -> bool {
        self.holds_keyboard() || self.is_ready_for_typing()
    }

    fn report_typing_readiness_change(&self) {
        let is_typing = self.is_ready_for_typing();
        if self.imp().was_ready_for_typing.replace(is_typing) != is_typing
            && !self.holds_keyboard()
            && let Some(callback) = self.imp().on_keyboard_change.borrow().as_ref()
        {
            callback(false);
        }
    }

    /// Tells the other bars if this one has started or stopped holding the keyboard.
    pub fn update_keyboard_hold(&self) {
        let holds_keyboard = self.holds_keyboard();
        if self.imp().was_holding_keyboard.replace(holds_keyboard) != holds_keyboard {
            self.claim_or_release_keyboard(holds_keyboard);
        }
    }

    /// Returns the bars on this screen, in the order that the key for the next bar goes through them.
    pub fn bars_on_screen(&self) -> Vec<Self> {
        let screen_name =
            |bar: &Self| bar.imp().settings.borrow().as_ref().map(|settings| settings.screen_name.clone());
        let shared = self.imp().shared.borrow();
        let mut bars: Vec<_> = shared.bars.borrow().iter().filter_map(glib::WeakRef::upgrade).collect();
        bars.retain(|bar| screen_name(bar) == screen_name(self) && bar.root().is_some());
        bars.sort_by_key(|bar| match bar.edge() {
            Edge::Top => 0,
            Edge::Left => 1,
            Edge::Right => 2,
            Edge::Bottom => 3,
        });
        bars
    }

    fn claim_or_release_keyboard(&self, holds_keyboard: bool) {
        let shared = self.imp().shared.borrow().clone();
        let other_bar = shared.bar_with_keyboard().filter(|other_bar| other_bar != self);
        if holds_keyboard {
            shared.bar_with_keyboard.replace(Some(self.downgrade()));
            if let Some(other_bar) = other_bar {
                other_bar.close_and_release_keyboard();
            }
        } else if other_bar.is_none() {
            shared.bar_with_keyboard.take();
        }
        for bar in shared.bars.borrow().iter().filter_map(glib::WeakRef::upgrade) {
            bar.update_input_region();
        }
        if let Some(callback) = self.imp().on_keyboard_change.borrow().as_ref() {
            callback(holds_keyboard);
        }
    }

    fn handle_click(&self, position: TabPosition) {
        // The user is using the mouse, so the keyboard no longer controls the bar.
        self.imp().keyboard_tab.set(None);
        let Some(tab) = self.tab(position) else { return };
        if tab.pill == MORE_PILL {
            self.imp().is_second_row_pinned.set(!self.imp().is_second_row_pinned.get());
            self.update_keyboard_hold();
            return self.queue_allocate();
        }
        let is_shown = self
            .imp()
            .open_sheet
            .borrow()
            .as_ref()
            .is_some_and(|s| s.tab_position == position && s.part == Part::Full);
        if let Some(action) = tab.click_action() {
            // The tab has a click action of its own, so the click is for the pill, and its card is only a
            // peek.
            if self.imp().open_sheet.borrow().as_ref().is_some_and(|s| s.tab_position == position) {
                self.close_card_with(true);
            }
            tab.send_event(TabEvent::Action(action, None));
        } else if is_shown {
            self.close_card_with(true);
        } else if tab.cards().view(Part::Full).is_some() {
            self.open_card(position, Part::Full);
        } else {
            tab.send_event(TabEvent::Click(PointerButton::Left));
        }
        self.update_keyboard_hold();
    }

    fn build_sheet(&self, position: TabPosition, part: Part) -> Option<Sheet> {
        let tab = self.tab(position)?;
        let settings = self.imp().settings.borrow().clone()?;
        let cards = tab.cards().clone();
        let view = cards.view(part)?.clone();
        let kind = self.card_kind(&cards, &view);
        let grows_from_pill = kind == CardKind::Card
            && cards.opens_as.unwrap_or(view.style) == Style::Grown
            && self.is_at_box_end(position);
        let formats = tab.formats.clone();
        let key_tips = settings.keys.button_keys(&tab.pill, tab.default_shortcuts.as_ref());
        let (weak_bar, tab_key, surface_tab) = (self.downgrade(), tab.key(), tab.clone());
        let on_action = move |action: &str, value: Option<ElementValue>| {
            // Enter in an empty field doesn't count as typing.
            let has_typed = matches!(&value, Some(ElementValue::Text(text)) if !text.is_empty());
            tab.send_event(TabEvent::Action(action.into(), value));
            // The user has typed in a peek, so the card is in use now and is pinned. This is done after the
            // pill has been told, which also happens a moment later. Nothing can be asked about the card before that:
            // a field also sends its text when the card is changed and the field goes away.
            if has_typed {
                let (weak_bar, tab_key) = (weak_bar.clone(), tab_key.clone());
                glib::idle_add_local_once(move || {
                    if let Some(bar) = weak_bar.upgrade() {
                        bar.pin_typed_in_peek(&tab_key);
                    }
                });
            }
        };
        let [label_widths, value_widths] =
            [(); 2].map(|()| gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal));
        let on_resized =
            move |action: &str, size| surface_tab.send_event(TabEvent::SurfaceSized(action.into(), size));
        let (on_action, on_resized) = (Box::new(on_action), Box::new(on_resized));
        let context = CardContext {
            theme: settings.theme,
            formats,
            label_widths,
            value_widths,
            on_used: on_action,
            on_resized,
            key_tips,
        };
        Some(Sheet::new(self, position, part, (kind, grows_from_pill), view, Rc::new(context)))
    }

    /// Builds the peek that the cursor is about to open, while the cursor rests on the tab.
    fn prepare_peek(&self) {
        let imp = self.imp();
        imp.prepared_peek.take().iter().for_each(Sheet::remove_from_parent);
        if let Some(position) = imp.hovered_tab.get().filter(|position| self.can_peek(*position)) {
            imp.prepared_peek.replace(self.build_sheet(position, Part::Peek));
        }
        self.queue_allocate();
    }

    fn can_peek(&self, position: TabPosition) -> bool {
        let imp = self.imp();
        let open_card = imp.open_sheet.borrow().as_ref().map(|s| (s.tab_position, s.part));
        imp.settings.borrow().as_ref().is_some_and(|settings| settings.peeks_on_hover)
            && !imp.is_peek_blocked.get()
            && !self.does_other_bar_hold_keyboard()
            && !self.holds_keyboard()
            && self.clickable_under_pointer().is_none()
            && open_card.is_none_or(|(open_position, part)| open_position != position && part != Part::Full)
            && self.tab(position).is_some_and(|t| t.cards().peek.is_some())
    }

    pub fn open_card(&self, position: TabPosition, part: Part) {
        let imp = self.imp();
        self.stop_peek_timers();
        let Some(tab) = self.tab(position) else { return };
        // If the same view is already open, it stays as it is and is only pinned.
        let mut typing_place = None;
        let is_already_open = {
            let mut open_sheet = imp.open_sheet.borrow_mut();
            let view = tab.cards().view(part).cloned();
            match open_sheet.as_mut().filter(|s| s.tab_position == position && Some(&s.view) == view.as_ref())
            {
                Some(sheet) => {
                    sheet.part = part;
                    true
                }
                None => false,
            }
        };
        if !is_already_open {
            let prepared_peek = imp.prepared_peek.take().filter(|s| {
                let is_usable = s.tab_position == position && Some(&s.view) == tab.cards().view(part);
                if !is_usable {
                    s.remove_from_parent();
                }
                is_usable
            });
            let Some(mut sheet) = prepared_peek.or_else(|| self.build_sheet(position, part)) else { return };
            sheet.part = part;
            if let Some(mut old_sheet) = imp.open_sheet.take() {
                // If the new card grows out of the same box, the frame continues from where it is.
                let continues_frame = (
                    old_sheet.tab_position.0,
                    old_sheet.tab_position.1,
                    old_sheet.kind,
                    old_sheet.grows_from_pill,
                ) == (position.0, position.1, sheet.kind, sheet.grows_from_pill)
                    && (sheet.kind == CardKind::Card && !sheet.grows_from_pill
                        || old_sheet.tab_position == position);
                if old_sheet.tab_position != position
                    && let Some(tab) = self.tab(old_sheet.tab_position)
                {
                    tab.send_event(TabEvent::Closed { is_by_tab: false });
                }
                if old_sheet.tab_position == position {
                    typing_place = sheet.take_typed_text_from(&old_sheet);
                }
                if continues_frame {
                    sheet.continue_movement_of(&old_sheet);
                    old_sheet.remove_from_parent();
                } else {
                    old_sheet.start_closing();
                    imp.closing_sheets.borrow_mut().push(old_sheet);
                }
            }
            sheet.body.set_child_visible(true);
            sheet.heading.set_child_visible(true);
            imp.open_sheet.replace(Some(sheet));
        }
        imp.card_keys_come_first.set(imp.keyboard_tab.get().is_some());
        self.remove_unfolded_tab();
        self.mark_tabs();
        // If a card is pinned on another bar, this closes it first.
        self.update_keyboard_hold();
        tab.send_event(TabEvent::Opened(part, self.panel_row_count()));
        self.report_use();
        self.report_card_change();
        self.report_typing_readiness_change();
        let is_typing = self.is_ready_for_typing();
        if let Some(sheet) = imp.open_sheet.borrow().as_ref().filter(|_| part == Part::Full || is_typing) {
            sheet.take_focus(imp.keyboard_tab.get().is_some());
            // If the field already has text, the user continues after it, instead of replacing it.
            match typing_place {
                Some((field, cursor)) => sheet.continue_in_field(&field, cursor),
                None if sheet.has_autofocus_field() => sheet.set_cursor(-1),
                None => {}
            }
        }
        self.queue_allocate();
        self.start_animation();
    }

    /// Pins the peek that the user has typed in, if it is still open. Its tab may have moved.
    fn pin_typed_in_peek(&self, tab_key: &TabKey) {
        let open_position = self.imp().open_sheet.borrow().as_ref().map(|sheet| sheet.tab_position);
        if let Some(position) = open_position
            && self.is_ready_for_typing()
            && self.tab(position).is_some_and(|tab| tab.key() == *tab_key)
        {
            self.open_card(position, Part::Full);
        }
    }

    /// Opens a card because its pill asks for it. Returns false if the pill isn't on this bar, or has no such
    /// card.
    pub fn open_card_for(&self, pill: &str, place: &Place, part: Part) -> bool {
        let position = self.imp().tab_areas.borrow().iter().map(|(position, _)| *position).find(|position| {
            self.tab(*position).is_some_and(|t| t.is_at(pill, place) && t.cards().view(part).is_some())
        });
        // A peek doesn't replace a card that is pinned.
        if let Some(position) = position
            .filter(|_| part == Part::Full || !self.has_pinned_card() && !self.does_other_bar_hold_keyboard())
        {
            self.open_card(position, part);
        }
        position.is_some()
    }

    /// Closes a card because its pill asks for it. If `gives_up_keyboard` is true, the bar gives up the keyboard too.
    pub fn close_card_for(&self, pill: &str, place: &Place, gives_up_keyboard: bool) {
        let open_position = self.imp().open_sheet.borrow().as_ref().map(|s| s.tab_position);
        if open_position.and_then(|position| self.tab(position)).is_some_and(|t| t.is_at(pill, place)) {
            // The peek must not open again just because the cursor is still on the tab.
            self.imp().is_peek_blocked.set(self.imp().pointer_position.get().is_some());
            if gives_up_keyboard { self.close_and_release_keyboard() } else { self.close_card() }
        }
    }

    /// Makes a screen reader say this text, if the pill's card is open.
    pub fn announce_in_card(&self, pill: &str, place: &Place, text: &str) {
        if let Some(sheet) = self.imp().open_sheet.borrow().as_ref()
            && self.tab(sheet.tab_position).is_some_and(|t| t.is_at(pill, place))
        {
            sheet.body.announce(text, gtk::AccessibleAnnouncementPriority::Medium);
        }
    }

    fn report_card_change(&self) {
        self.imp().shared.borrow().report_card_change();
    }

    pub fn has_open_card(&self) -> bool {
        self.imp().open_sheet.borrow().is_some()
    }

    /// Returns where a pill's popups of this size go, as if the bar was at the top. None if the pill has no
    /// tab here.
    pub fn popup_area(&self, pill: &str, place: &Place, size: (i32, i32)) -> Option<Rect> {
        let tab_areas = self.imp().tab_areas.borrow().clone();
        let position = tab_areas
            .iter()
            .map(|(position, _)| *position)
            .find(|position| self.tab(*position).is_some_and(|t| t.is_at(pill, place)))?;
        let settings = self.imp().settings.borrow().clone()?;
        let kind = if self.is_side_bar() { CardKind::SideCard } else { CardKind::Panel };
        let (width, height) = (size.0 as f32, size.1 as f32);
        Some(card::open_frame(
            kind,
            self.tab_origin(position)?,
            (width, height),
            self.card_sizes(kind, &settings),
        ))
    }

    fn card_sizes(&self, kind: CardKind, settings: &BarSettings) -> CardSizes {
        let sizes = &settings.theme.sizes;
        let (length, depth) = if self.is_side_bar() {
            (settings.screen_size.1, settings.screen_size.0)
        } else {
            settings.screen_size
        };
        CardSizes {
            bar_length: length.min(self.bar_length()) as f32,
            screen_depth: depth as f32,
            screen_margin: sizes.panel_margin as f32,
            gap: if kind == CardKind::SideCard { sizes.box_gap } else { sizes.panel_gap } as f32,
            max_curve_height: sizes.flare as f32,
            corner_radius: sizes.card_radius as f32,
        }
    }

    /// Returns how many rows of text a panel has room for.
    fn panel_row_count(&self) -> u16 {
        let settings = self.imp().settings.borrow();
        let Some(settings) = settings.as_ref() else { return 0 };
        let measures = self.card_sizes(CardKind::Panel, settings);
        let bar_area = Rect::new(0.0, 0.0, 0.0, settings.theme.sizes.bar_height as f32);
        // The panel's heading and the space at its bottom are taken off.
        let height = card::max_view_height(CardKind::Panel, bar_area, measures)
            - settings.theme.scaled_px(50.0) as f32;
        (height / settings.theme.scaled_px(ROW_HEIGHT) as f32).max(0.0) as u16
    }

    /// Returns each visible tab with its place in the window, and which of its cards is open, if any.
    pub fn visible_tabs(&self) -> Vec<(Tab, Rect, Option<Part>)> {
        let open_card = self.imp().open_sheet.borrow().as_ref().map(|s| (s.tab_position, s.part));
        let tab_areas = self.imp().tab_areas.borrow();
        let with_open_part = |(position, area): &(TabPosition, Rect)| {
            Some((
                self.tab(*position)?,
                self.to_window_coordinates(*area),
                open_card.filter(|(open_position, _)| open_position == position).map(|(_, part)| part),
            ))
        };
        tab_areas.iter().filter_map(with_open_part).collect()
    }

    pub fn close_card(&self) {
        self.close_card_with(false);
    }

    fn close_card_with(&self, is_by_tab: bool) {
        let imp = self.imp();
        self.stop_peek_timers();
        let (was_pinned, was_typing) = (self.has_pinned_card(), self.is_ready_for_typing());
        let Some(mut sheet) = imp.open_sheet.take() else { return };
        if let Some(tab) = self.tab(sheet.tab_position) {
            tab.send_event(TabEvent::Closed { is_by_tab });
        }
        if was_pinned {
            imp.is_peek_blocked.set(imp.pointer_position.get().is_some());
            // If the user came from the tab with the keyboard, the focus goes back there.
            let tab = imp.keyboard_tab.get().and_then(|position| self.tab(position));
            if !tab.is_some_and(|t| t.button.grab_focus())
                && let Some(root) = self.root()
            {
                root.set_focus(gtk::Widget::NONE);
            }
        }
        if was_typing && let Some(root) = self.root() {
            root.set_focus(gtk::Widget::NONE);
        }
        sheet.start_closing();
        imp.closing_sheets.borrow_mut().push(sheet);
        self.report_card_change();
        self.update_keyboard_hold();
        self.report_typing_readiness_change();
        self.mark_tabs();
        self.queue_allocate();
        self.start_animation();
    }

    /// Marks the tab whose card is open, and the other tabs in its box.
    fn mark_tabs(&self) {
        let open_card =
            self.imp().open_sheet.borrow().as_ref().map(|s| (s.tab_position, s.kind, s.grows_from_pill));
        // A peek doesn't count as open here. It comes and goes as the user moves along the bar.
        let pinned_tab = open_card.filter(|_| self.has_pinned_card()).map(|card| card.0);
        // A tab that has grown into its card lies under the card, so clicks there are for the card.
        let grown_tab = open_card.filter(|card| card.2).map(|card| card.0);
        let open_tab = open_card.filter(|card| !card.2).map(|(position, kind, _)| (position, kind));
        for (row_index, row) in self.imp().rows.borrow().iter().enumerate() {
            for (box_index, tab_box) in row.iter().enumerate() {
                for (tab_index, tab) in tab_box.tabs.iter().enumerate() {
                    let is_open_tab =
                        open_tab.is_some_and(|(position, _)| position == (row_index, box_index, tab_index));
                    tab.set_card_open(pinned_tab == Some((row_index, box_index, tab_index)));
                    tab.button.set_can_target(grown_tab != Some((row_index, box_index, tab_index)));
                    let is_in_card_box = open_tab.is_some_and(|(position, kind)| {
                        kind == CardKind::Card && (position.0, position.1) == (row_index, box_index)
                    });
                    for (class, applies) in [("on", is_open_tab), ("near", is_in_card_box && !is_open_tab)] {
                        if applies {
                            tab.button.add_css_class(class)
                        } else {
                            tab.button.remove_css_class(class)
                        }
                    }
                }
            }
        }
    }

    // ── the cursor ──

    /// Lets the mouse wheel scroll the bar when it is longer than its screen.
    fn add_scroll_handler(&self) {
        let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
        wheel.connect_scroll(glib::clone!(
            #[weak(rename_to = bar)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, x, y| {
                let imp = bar.imp();
                let on_bar = imp.pointer_position.get().is_some_and(|(_, y)| y < imp.thickness.get() as f32);
                if !on_bar || imp.scroll_offset_and_max.get().1 < 0.5 {
                    return glib::Propagation::Proceed;
                }
                bar.scroll_by((x + y) as f32 * 60.0);
                glib::Propagation::Stop
            }
        ));
        self.add_controller(wheel);
    }

    fn add_pointer_handlers(&self) {
        let motion = gtk::EventControllerMotion::new();
        motion.set_propagation_phase(gtk::PropagationPhase::Capture);
        motion.connect_enter(glib::clone!(
            #[weak(rename_to = bar)]
            self,
            move |_, x, y| {
                bar.report_use();
                bar.update_pointer(Some((x, y)));
            }
        ));
        motion.connect_motion(glib::clone!(
            #[weak(rename_to = bar)]
            self,
            move |_, x, y| bar.update_pointer(Some((x, y)))
        ));
        motion.connect_leave(glib::clone!(
            #[weak(rename_to = bar)]
            self,
            move |_| bar.update_pointer(None)
        ));
        self.add_controller(motion);

        // A click on a field in a peek pins the card, so that it stays open while the field is used.
        let press = gtk::GestureClick::new();
        press.set_propagation_phase(gtk::PropagationPhase::Capture);
        press.connect_pressed(glib::clone!(
            #[weak(rename_to = bar)]
            self,
            move |press, _, x, y| {
                let part = bar.clickable_under_pointer();
                if part.is_some() {
                    // Takes the click before the tab gets it.
                    press.set_state(gtk::EventSequenceState::Claimed);
                }
                bar.imp().pressed_clickable.replace(part);
                bar.handle_press(x, y);
            }
        ));
        press.connect_released(glib::clone!(
            #[weak(rename_to = bar)]
            self,
            move |_, _, _, _| {
                let part = bar.imp().pressed_clickable.take();
                if let Some((position, action)) =
                    part.filter(|part| bar.clickable_under_pointer().as_ref() == Some(part))
                    && let Some(tab) = bar.tab(position)
                {
                    tab.send_event(TabEvent::Action(action, None));
                }
            }
        ));
        self.add_controller(press);

        self.add_scroll_handler();

        // A click on the empty space of a card counts as a click on its tab.
        let click = gtk::GestureClick::new();
        click.connect_released(glib::clone!(
            #[weak(rename_to = bar)]
            self,
            move |_, _, x, y| {
                let open_card = bar
                    .imp()
                    .open_sheet
                    .borrow()
                    .as_ref()
                    .map(|s| (s.tab_position, bar.frame_with_box(s, s.current_frame)));
                let (x, y) = bar.to_bar_coordinates((x, y));
                if let Some((position, _)) =
                    bar.unfolded_tab_and_area().filter(|(_, area)| area.contains(x, y))
                {
                    return bar.handle_click(position);
                }
                if let Some((position, frame)) = open_card
                    && frame.contains(x, y)
                    && bar.tab_at_point(x, y).is_none_or(|tab| tab == position)
                {
                    bar.handle_click(position);
                }
            }
        ));
        self.add_controller(click);

        // A card that has grown out of its pill is still that pill, so the middle button does the same there
        // as on the tab.
        let middle = gtk::GestureClick::builder().button(gdk::BUTTON_MIDDLE).build();
        middle.connect_pressed(glib::clone!(
            #[weak(rename_to = bar)]
            self,
            move |_, _, x, y| {
                // Just after a card has opened, GTK still sends a press to the tab too, which then counts the click.
                let position = bar.grown_card_at(x, y);
                let is_for_tab =
                    position.and_then(|position| bar.tab(position)).is_some_and(|tab| tab.is_pressed.get());
                bar.imp().middle_pressed_card.set(position.filter(|_| !is_for_tab));
            }
        ));
        middle.connect_released(glib::clone!(
            #[weak(rename_to = bar)]
            self,
            move |_, _, x, y| {
                // The card may have opened after the button was pressed on the tab. The click is then the tab's own, and
                // would otherwise count twice.
                let position = bar.imp().middle_pressed_card.take();
                let position = position.filter(|position| bar.grown_card_at(x, y) == Some(*position));
                if let Some(tab) = position.and_then(|position| bar.tab(position)) {
                    tab.send_event(TabEvent::Click(PointerButton::Middle));
                }
            }
        ));
        self.add_controller(middle);
    }

    /// Returns the tab of the card at this point of the window, if the card has grown out of its pill.
    fn grown_card_at(&self, x: f64, y: f64) -> Option<TabPosition> {
        let (x, y) = self.to_bar_coordinates((x, y));
        let open_sheet = self.imp().open_sheet.borrow();
        let sheet = open_sheet.as_ref().filter(|s| s.grows_from_pill && s.current_frame.contains(x, y));
        sheet.map(|s| s.tab_position)
    }

    fn handle_press(&self, x: f64, y: f64) {
        let (bar_offset, edge_offset) = self.to_bar_coordinates((x, y));
        if !self.is_over_card(bar_offset, edge_offset) && self.tab_at_point(bar_offset, edge_offset).is_none()
        {
            let pinned_bar = self.imp().shared.borrow().bar_with_keyboard();
            return pinned_bar.iter().for_each(Self::close_and_release_keyboard);
        }
        let Some(position) =
            self.imp().open_sheet.borrow().as_ref().filter(|s| s.part == Part::Peek).map(|s| s.tab_position)
        else {
            return;
        };
        let mut widget_under_pointer = self.pick(x, y, gtk::PickFlags::DEFAULT);
        while let Some(widget) = widget_under_pointer {
            let is_field =
                widget.is::<gtk::Editable>() || widget.is::<gtk::Scale>() || widget.is::<gtk::DropDown>();
            if is_field {
                // If the pill has a full card too, its fields are meant to be used there, so the peek isn't
                // pinned.
                if self.tab(position).is_some_and(|t| t.cards().full.is_none()) {
                    self.open_card(position, Part::Full);
                    widget.grab_focus();
                }
                return;
            }
            widget_under_pointer = widget.parent().filter(|p| p != self);
        }
    }

    fn update_pointer(&self, point: Option<(f64, f64)>) {
        let imp = self.imp();
        let point = point.map(|point| self.to_bar_coordinates(point));
        imp.pointer_position.set(point);
        let hovered_tab = point.and_then(|(x, y)| self.tab_at_point(x, y));
        let is_new_tab = hovered_tab != imp.hovered_tab.get();
        if is_new_tab {
            imp.hovered_tab.set(hovered_tab);
            imp.is_peek_blocked.set(false);
            if let Some(tab) = hovered_tab.and_then(|hovered_tab| self.tab(hovered_tab)) {
                tab.send_event(TabEvent::Prepare);
            }
            self.prepare_peek();
            if !self.holds_keyboard() {
                self.remove_unfolded_tab();
                hovered_tab.into_iter().for_each(|hovered_tab| self.unfold_tab(hovered_tab));
            }
        }
        self.update_second_row_hover(hovered_tab, point);
        let open_card = imp.open_sheet.borrow().as_ref().map(|s| (s.tab_position, s.part));
        if self.holds_keyboard() {
            return self.stop_peek_timers();
        }
        let is_over_card = point.is_some_and(|(x, y)| self.is_over_card(x, y))
            || (hovered_tab.is_some() && hovered_tab == open_card.map(|card| card.0));
        if is_over_card || open_card.is_none() {
            imp.peek_close_timer.stop();
        } else if !imp.peek_close_timer.is_running() {
            self.close_peek_later();
        }
        // When a side bar's tab is folded out, the card only opens from the part that is over the screen.
        // Resting on the tab itself only folds it out.
        let is_past_bar = point.is_some_and(|(_, y)| y >= imp.thickness.get() as f32);
        let can_open = is_past_bar || imp.unfolded_tab.borrow().is_none();
        match hovered_tab.filter(|hovered_tab| can_open && self.can_peek(*hovered_tab)) {
            Some(hovered_tab) if is_new_tab || !imp.peek_open_timer.is_running() => {
                self.start_timer(&imp.peek_open_timer, self.timings().open_delay, move |bar| {
                    if bar.can_peek(hovered_tab) {
                        bar.open_card(hovered_tab, Part::Peek);
                    }
                });
            }
            Some(_) => {}
            None => imp.peek_open_timer.stop(),
        }
    }

    fn close_peek_later(&self) {
        self.start_timer(&self.imp().peek_close_timer, self.timings().close_delay, Self::close_card);
    }

    fn start_timer(&self, timer: &Timer, delay: Duration, action: impl FnOnce(&Self) + 'static) {
        let weak_bar = self.downgrade();
        timer.start(delay, move || {
            if let Some(bar) = weak_bar.upgrade() {
                action(&bar);
            }
        });
    }

    fn stop_peek_timers(&self) {
        self.imp().peek_open_timer.stop();
        self.imp().peek_close_timer.stop();
    }

    fn tab_at_point(&self, x: f32, y: f32) -> Option<TabPosition> {
        if let Some((position, _)) = self.unfolded_tab_and_area().filter(|(_, area)| area.contains(x, y)) {
            return Some(position);
        }
        // A card lies over the tabs that don't belong to it.
        let open_sheet = self.imp().open_sheet.borrow();
        let sheet_over_tabs =
            open_sheet.as_ref().filter(|s| s.kind == CardKind::Card && s.target_frame.contains(x, y));
        let is_uncovered = |position: TabPosition| {
            sheet_over_tabs.is_none_or(|s| {
                if s.grows_from_pill {
                    position == s.tab_position
                } else {
                    (position.0, position.1) == (s.tab_position.0, s.tab_position.1)
                }
            })
        };
        self.imp()
            .tab_areas
            .borrow()
            .iter()
            .find(|(position, area)| area.contains(x, y) && is_uncovered(*position))
            .map(|(position, _)| *position)
    }

    /// Returns the part of a tab under the cursor that can be clicked by itself, and its action.
    fn clickable_under_pointer(&self) -> Option<(TabPosition, String)> {
        let (x, y) = self.imp().pointer_position.get()?;
        let position = self.tab_at_point(x, y)?;
        let window_point = self.to_window_coordinates(Rect::new(x, y, 0.0, 0.0));
        let widget = self.pick(window_point.x.into(), window_point.y.into(), gtk::PickFlags::DEFAULT);
        let part = std::iter::successors(widget, gtk::prelude::WidgetExt::parent)
            .find(|w| w.has_css_class(CLICKABLE_PART_CLASS))?;
        Some((position, part.widget_name().into()))
    }

    /// Whether this place is on the open card, or on the way from its tab to it.
    fn is_over_card(&self, x: f32, y: f32) -> bool {
        let open_sheet = self.imp().open_sheet.borrow();
        let Some(sheet) = open_sheet.as_ref() else { return false };
        let path_to_card = self.card_origin(sheet).map(|origin| match sheet.kind {
            CardKind::Card => origin.box_rect,
            _ => Rect { h: sheet.target_frame.y - origin.pill_rect.y, ..origin.pill_rect },
        });
        self.frame_with_box(sheet, sheet.target_frame).contains(x, y)
            || path_to_card.is_some_and(|path| path.contains(x, y))
    }

    // ── where things are ──

    pub fn edge(&self) -> Edge {
        self.imp().edge.get().unwrap_or(Edge::Top)
    }

    fn is_side_bar(&self) -> bool {
        self.edge().is_side()
    }

    fn pixel_size(&self) -> (f32, f32) {
        (self.width() as f32, self.height() as f32)
    }

    fn to_bar_coordinates(&self, (x, y): (f64, f64)) -> (f32, f32) {
        card::turn_to_top((x as f32, y as f32), self.edge(), self.pixel_size())
    }

    fn to_window_coordinates(&self, rect: Rect) -> Rect {
        card::turn_to_edge(rect, self.edge(), self.pixel_size())
    }

    pub fn bar_length(&self) -> i32 {
        if self.is_side_bar() { self.height() } else { self.width() }
    }

    fn place_tabs(&self, settings: &BarSettings) {
        let imp = self.imp();
        let theme = &*settings.theme;
        // A pill is as thick as the bar, minus the theme's space around it.
        let pill_thickness = imp.thickness.get() - (theme.sizes.bar_height - theme.sizes.pill_height);
        let pill_offset = (imp.thickness.get() - pill_thickness) / 2;
        let tab_gap = theme.spacing(0.5);
        let room = BarSpace {
            length: self.bar_length(),
            space_before: theme.scaled_px(10.0),
            space_after: theme.spacing(2.0),
            gap: theme.sizes.box_gap,
        };
        let rows = imp.rows.borrow();
        let BarLayout { in_bar, in_second_row, scroll_length } =
            self.fit_tabs(&rows, settings, room, tab_gap);

        let box_lengths = lengths_of_boxes(&in_bar, tab_gap);
        let anchor = find_anchor(&rows[1], &in_bar[1], tab_gap, room.gap);
        let content_length = scroll_length.unwrap_or(room.length);
        let max_scroll = (content_length - room.length) as f32;
        let scroll = imp.scroll_offset_and_max.get().0.clamp(0.0, max_scroll);
        imp.scroll_offset_and_max.set((scroll, max_scroll));
        let box_offsets =
            box_positions(as_rows(&box_lengths), BarSpace { length: content_length, ..room }, anchor);

        let mut tab_placer =
            TabPlacer { bar: self, rows: &rows, pill_thickness, tab_gap, placed: PlacedTabs::default() };
        for (row_index, box_index) in box_indexes(&in_bar) {
            tab_placer.place_box(
                (row_index, box_index),
                &in_bar[row_index][box_index],
                box_offsets[row_index][box_index] - scroll as i32,
                pill_offset,
            );
        }
        // The area starts on the bar itself, so there is no gap that the cursor has to cross.
        let second_row_area = self.is_second_row_open().then(|| {
            let bottom =
                tab_placer.place_second_row(&in_second_row, room, imp.thickness.get() + theme.scaled_px(2.0));
            Rect::new(0.0, pill_offset as f32, room.length as f32, (bottom - pill_offset) as f32)
        });
        imp.second_row_area.set(second_row_area.filter(|_| !imp.second_row_boxes.borrow().is_empty()));
        let placed = tab_placer.placed;
        self.hide_unplaced_tabs(&rows, &placed.tab_areas);
        imp.tab_areas.replace(placed.tab_areas);
        imp.box_areas.replace(placed.box_areas);
        self.place_unfolded_tab(theme);
    }

    /// Works out what gives way for lack of room, and how long each tab is then. The tabs are told whether to
    /// use their short form, and the boxes that move to the second row are saved in `second_row_boxes`.
    fn fit_tabs(
        &self,
        rows: &[Vec<TabBox>; 3],
        settings: &BarSettings,
        room: BarSpace,
        tab_gap: i32,
    ) -> BarLayout {
        let imp = self.imp();
        let pinned_tab =
            imp.open_sheet.borrow().as_ref().filter(|s| s.part == Part::Full).map(|s| s.tab_position);
        let is_beside_pinned = |row_index: usize, box_index: usize| {
            pinned_tab
                .is_some_and(|(pinned_row, pinned_box, _)| pinned_row == row_index && pinned_box != box_index)
        };
        let (mut positions, mut boxes, mut more_length) = (Vec::new(), Vec::new(), 0);
        for (row_index, box_index) in box_indexes(rows) {
            let tab_box = &rows[row_index][box_index];
            if tab_box.name == MORE_PILL {
                more_length = tab_box.tabs.iter().map(|tab| tab.form_lengths().0).sum();
                continue;
            }
            let to_pill = |tab: &Tab| {
                let (full_length, short_length) =
                    if tab.hides_for_pinned_card && is_beside_pinned(row_index, box_index) {
                        (0, 0)
                    } else {
                        tab.form_lengths()
                    };
                give_way::PillLengths {
                    name: tab.pill.clone(),
                    full_length,
                    short_length,
                    hides_first: tab.hides_first,
                }
            };
            positions.push((row_index, box_index));
            let pills = tab_box.tabs.iter().map(to_pill).collect();
            boxes.push(give_way::BoxLengths {
                name: tab_box.name.clone(),
                row: row_index,
                stays_on_bar: tab_box.stays_on_bar,
                pills,
            });
        }
        let (steps, _) =
            give_way::read_steps(&boxes, &settings.space_saving_order, settings.allows_second_row);
        let fit =
            give_way::fit_boxes(&boxes, &steps, room, tab_gap, more_length, imp.space_saving_steps.get());
        imp.space_saving_steps.set(fit.steps_taken);

        let no_lengths =
            || rows.each_ref().map(|row| row.iter().map(|tab_box| vec![0; tab_box.tabs.len()]).collect());
        let (mut in_bar, mut in_second_row): (TabLengths, TabLengths) = (no_lengths(), no_lengths());
        for (((row_index, box_index), tab_box), (forms, is_moved)) in
            positions.iter().zip(&boxes).zip(fit.forms.iter().zip(&fit.is_moved))
        {
            let row_lengths = if *is_moved { &mut in_second_row } else { &mut in_bar };
            row_lengths[*row_index][*box_index] = tab_box
                .pills
                .iter()
                .zip(forms)
                .map(|(pill, form)| give_way::pill_length(pill, *form))
                .collect();
            for (tab, form) in rows[*row_index][*box_index].tabs.iter().zip(forms) {
                tab.show_short_form(*form == give_way::PillForm::Short);
            }
        }
        for (row_index, box_index) in box_indexes(rows).filter(|(row_index, box_index)| {
            rows[*row_index][*box_index].name == MORE_PILL && fit.more_row == Some(*row_index)
        }) {
            in_bar[row_index][box_index] = vec![more_length];
        }
        let second_row_boxes: Vec<_> = positions
            .iter()
            .zip(&fit.is_moved)
            .filter(|(_, is_moved)| **is_moved)
            .map(|(position, _)| *position)
            .collect();
        imp.second_row_boxes.replace(second_row_boxes);
        BarLayout { in_bar, in_second_row, scroll_length: fit.scroll_length }
    }

    /// Hides the tabs that weren't placed, and only those. A tab that was hidden even for a moment would lose
    /// the keyboard focus, or a click that is under way.
    fn hide_unplaced_tabs(&self, rows: &[Vec<TabBox>; 3], placed_tabs: &[(TabPosition, Rect)]) {
        let mut hidden = BTreeSet::new();
        for (row_index, box_index) in box_indexes(rows) {
            for (tab_index, tab) in rows[row_index][box_index].tabs.iter().enumerate() {
                if !placed_tabs.iter().any(|(position, _)| *position == (row_index, box_index, tab_index)) {
                    tab.button.set_child_visible(false);
                    // A tab with nothing to show doesn't count as hidden, because it may be waiting for its
                    // content.
                    if tab.form_lengths().0 > 0 {
                        hidden.insert(tab.key());
                    }
                }
            }
        }
        let imp = self.imp();
        if imp.hidden_tabs.replace(hidden.clone()) != hidden
            && let Some(callback) = imp.on_hidden_tabs_change.borrow().clone()
        {
            // This is done afterwards, because the tabs are being placed now.
            glib::idle_add_local_once(move || callback());
        }
    }

    // ── the second row ──

    /// Whether the second row is open. It is while ⋯ has been clicked, while the cursor is on ⋯ or on the
    /// row, while the keyboard controls the bar, and while a card from the row is open.
    fn is_second_row_open(&self) -> bool {
        let imp = self.imp();
        let is_in_second_row =
            |position: TabPosition| imp.second_row_boxes.borrow().contains(&(position.0, position.1));
        imp.is_second_row_pinned.get()
            || imp.is_second_row_hovered.get()
            || imp.keyboard_tab.get().is_some()
            || imp.open_sheet.borrow().as_ref().is_some_and(|s| is_in_second_row(s.tab_position))
    }

    /// Opens the second row when the cursor comes to ⋯, and keeps it open while the cursor is on ⋯ or on
    /// the row. When the cursor has left both, the row closes after a moment.
    fn update_second_row_hover(&self, hovered_tab: Option<TabPosition>, cursor: Option<(f32, f32)>) {
        let imp = self.imp();
        let is_on_more =
            hovered_tab.and_then(|hovered_tab| self.tab(hovered_tab)).is_some_and(|t| t.pill == MORE_PILL);
        let thickness = imp.thickness.get() as f32;
        let is_on_second_row = |(x, y): (f32, f32)| {
            y >= thickness && imp.second_row_area.get().is_some_and(|area| area.contains(x, y))
        };
        if is_on_more || imp.is_second_row_hovered.get() && cursor.is_some_and(is_on_second_row) {
            imp.second_row_close_timer.stop();
            if !imp.is_second_row_hovered.replace(true) {
                self.queue_allocate();
            }
        } else if imp.is_second_row_hovered.get() && !imp.second_row_close_timer.is_running() {
            self.start_timer(&imp.second_row_close_timer, self.timings().close_delay, |bar| {
                bar.imp().is_second_row_hovered.set(false);
                bar.queue_allocate();
            });
        }
    }

    // ── a bar that scrolls ──

    pub fn scroll_by(&self, distance: f32) {
        let (offset, max_offset) = self.imp().scroll_offset_and_max.get();
        let new_offset = (offset + distance).clamp(0.0, max_offset);
        if new_offset != offset {
            self.imp().scroll_offset_and_max.set((new_offset, max_offset));
            self.queue_allocate();
        }
    }

    /// Scrolls the bar until this tab is visible.
    pub fn scroll_to_tab(&self, position: TabPosition) {
        let tab_area =
            self.imp().tab_areas.borrow().iter().find(|(other, _)| *other == position).map(|(_, area)| *area);
        let arrow_space = self
            .imp()
            .settings
            .borrow()
            .as_ref()
            .map_or(0.0, |settings| settings.theme.scaled_px(24.0) as f32);
        if let Some(tab_area) = tab_area.filter(|area| area.y < self.imp().thickness.get() as f32) {
            let overflow = tab_area.right() - (self.bar_length() as f32 - arrow_space);
            self.scroll_by(if tab_area.x < arrow_space {
                tab_area.x - arrow_space
            } else {
                overflow.max(0.0)
            });
        }
    }

    /// Draws ‹ and › at the ends where there is more to scroll to. A side bar has arrows up and down instead.
    fn draw_scroll_arrows(&self, snapshot: &gtk::Snapshot, theme: &Theme, background: &gdk::RGBA) {
        let (offset, max_offset) = self.imp().scroll_offset_and_max.get();
        let arrow_width = theme.scaled_px(18.0) as f32;
        let thickness = self.imp().thickness.get() as f32;
        let is_side = self.is_side_bar();
        for (is_shown, arrow_offset, symbol) in [
            (offset > 0.5, 0.0, if is_side { "\u{2303}" } else { "\u{2039}" }),
            (
                max_offset - offset > 0.5,
                self.bar_length() as f32 - arrow_width,
                if is_side { "\u{2304}" } else { "\u{203a}" },
            ),
        ] {
            if !is_shown {
                continue;
            }
            let rect = self.to_window_coordinates(Rect::new(arrow_offset, 0.0, arrow_width, thickness));
            fill_rounded(snapshot, rect, 0.0, &rgba(theme.color_named("bg"), background.alpha().into()));
            let layout = self.create_pango_layout(Some(symbol));
            let (w, h) = layout.pixel_size();
            let middle =
                graphene::Point::new(rect.x + (rect.w - w as f32) / 2.0, rect.y + (rect.h - h as f32) / 2.0);
            snapshot.save();
            snapshot.translate(&middle);
            snapshot.append_layout(&layout, &rgba(theme.color_named("textSoft"), 1.0));
            snapshot.restore();
        }
    }

    // ── a side bar's pill folded out ──

    /// Shows a side bar's tab over the screen, as it would look on a bar at the top, with its text too. Its
    /// place on the bar doesn't change.
    pub fn unfold_tab(&self, position: TabPosition) {
        let imp = self.imp();
        if !self.is_side_bar() || imp.open_sheet.borrow().as_ref().is_some_and(|s| s.tab_position == position)
        {
            return;
        }
        let Some(content) =
            self.tab(position).filter(|t| t.pill != MORE_PILL).and_then(|tab| tab.unfolded_content())
        else {
            return;
        };
        // The tab already gives a screen reader the same text.
        content.update_state(&[gtk::accessible::State::Hidden(true)]);
        // The bar itself handles the cursor here, and never this content, because the content may be removed
        // while the cursor is on it.
        content.set_can_target(false);
        // It is lit up as if the cursor was on it, for as long as it is shown.
        content.add_css_class("lit");
        content.set_parent(self);
        let thickness =
            imp.tab_areas.borrow().iter().find(|(t, _)| *t == position).map_or(0.0, |(_, area)| area.h);
        // There is nothing more to show than what the tab already shows.
        if self.unfolded_length(&content) <= thickness + 1.0 {
            return content.unparent();
        }
        imp.unfolded_tab.replace(Some((position, content)));
        self.queue_allocate();
    }

    /// Returns the length of a folded-out tab in pixels. It must be asked for each time: the content only gets
    /// the bar's font a moment after it was put on the bar, and that changes its length.
    fn unfolded_length(&self, content: &gtk::Widget) -> f32 {
        let inset = self.imp().settings.borrow().as_ref().map_or(0, |settings| settings.theme.tab_padding());
        (content.measure(gtk::Orientation::Horizontal, -1).1 + 2 * inset) as f32
    }

    pub fn remove_unfolded_tab(&self) {
        if let Some((_, widget)) = self.imp().unfolded_tab.take() {
            widget.unparent();
            self.queue_allocate();
        }
    }

    /// Returns the tab that is folded out and its area, which goes from the edge of the bar and over the
    /// screen.
    fn unfolded_tab_and_area(&self) -> Option<(TabPosition, Rect)> {
        let unfolded_tab = self.imp().unfolded_tab.borrow();
        let (position, content) = unfolded_tab.as_ref()?;
        let tab_area = self
            .imp()
            .tab_areas
            .borrow()
            .iter()
            .find(|(other, _)| other == position)
            .map(|(_, area)| *area)?;
        let max_length = self
            .imp()
            .settings
            .borrow()
            .as_ref()
            .map_or(f32::MAX, |settings| settings.screen_size.0 as f32 / 2.0);
        Some((*position, Rect { h: self.unfolded_length(content).min(max_length), ..tab_area }))
    }

    fn place_unfolded_tab(&self, theme: &Theme) {
        if let (Some((_, area)), Some((_, widget))) =
            (self.unfolded_tab_and_area(), self.imp().unfolded_tab.borrow().as_ref())
        {
            let area = self.to_window_coordinates(area);
            let inset = theme.tab_padding() as f32;
            place_widget(widget, Rect::new(area.x + inset, area.y, area.w - 2.0 * inset, area.h));
        }
    }

    /// Whether the tab is at the end of its box that its card grows away from, so that nothing in the box is
    /// on that side of it.
    fn is_at_box_end(&self, position: TabPosition) -> bool {
        let tab_areas = self.imp().tab_areas.borrow();
        let mut box_tabs = tab_areas
            .iter()
            .map(|(other, _)| *other)
            .filter(|other| (other.0, other.1) == (position.0, position.1));
        match self.tab_origin(position).map(|origin| origin.grow_direction) {
            Some(GrowDirection::Right) => box_tabs.next_back() == Some(position),
            Some(GrowDirection::Left) => box_tabs.next() == Some(position),
            _ => false,
        }
    }

    /// Returns where a card comes from. If it has grown out of its pill alone, the pill counts as its box.
    fn card_origin(&self, sheet: &Sheet) -> Option<Origin> {
        let origin = self.tab_origin(sheet.tab_position)?;
        Some(if sheet.grows_from_pill { Origin { box_rect: origin.pill_rect, ..origin } } else { origin })
    }

    /// Returns the frame of a card. If it has grown out of its pill alone, the frame also covers the other
    /// tabs in the box, and what is below them.
    fn frame_with_box(&self, sheet: &Sheet, rect: Rect) -> Rect {
        match self.tab_origin(sheet.tab_position).filter(|_| sheet.grows_from_pill) {
            Some(Origin { box_rect: box_area, .. }) => {
                let x = rect.x.min(box_area.x);
                Rect { x, w: rect.right().max(box_area.right()) - x, ..rect }
            }
            None => rect,
        }
    }

    /// Lets the bars on a tab, such as those of a sound, use the room beside a card that has grown out of
    /// another tab in the same box.
    fn make_room_for_level_bars(&self) {
        let imp = self.imp();
        let (open_sheet, closing_sheets) = (imp.open_sheet.borrow(), imp.closing_sheets.borrow());
        let tab_areas = imp.tab_areas.borrow();
        let area_of = |position: TabPosition| {
            tab_areas.iter().find(|(other, _)| *other == position).map(|(_, area)| *area)
        };
        for (position, area) in tab_areas.iter() {
            let is_beside = |s: &&Sheet| {
                s.grows_from_pill
                    && s.tab_position != *position
                    && (s.tab_position.0, s.tab_position.1) == (position.0, position.1)
            };
            let room = open_sheet.iter().chain(closing_sheets.iter()).find(is_beside).and_then(|sheet| {
                let is_to_right = area_of(sheet.tab_position)?.x > area.x;
                Some(bars::CardRoom {
                    reach: sheet.current_frame.h,
                    is_card_right: is_to_right,
                    is_card_above: self.edge() == Edge::Bottom,
                })
            });
            if let Some(tab) = self.tab(*position) {
                tab.set_room(room);
            }
        }
    }

    /// Returns how far a card that grows out of its pill has come, from 0, when it is still the pill, to 1.
    fn card_growth(&self, theme: &Theme, sheet: &Sheet) -> f32 {
        let closed_height = self.tab_origin(sheet.tab_position).map_or(0.0, |origin| origin.pill_rect.h);
        ((sheet.current_frame.h - closed_height) / theme.scaled_px(24.0) as f32).clamp(0.0, 1.0)
    }

    /// Returns where the card of a tab comes from: its box, its pill, and the direction in which it grows.
    fn tab_origin(&self, position: TabPosition) -> Option<Origin> {
        let imp = self.imp();
        let box_area = imp.box_areas.borrow().iter().find(|(other, _)| *other == (position.0, position.1))?.1;
        let tab_area = imp.tab_areas.borrow().iter().find(|(other, _)| *other == position)?.1;
        let chosen_direction = imp.rows.borrow().get(position.0)?.get(position.1)?.cards_open_towards;
        let direction = chosen_direction
            .unwrap_or([GrowDirection::Right, GrowDirection::Both, GrowDirection::Left][position.0.min(2)]);
        Some(Origin { box_rect: box_area, pill_rect: tab_area, grow_direction: direction })
    }

    fn place_sheets(&self, settings: &BarSettings) {
        let imp = self.imp();
        let mut has_visible_sheet = false;
        let mut sheets: Vec<_> = Vec::new();
        let (mut open_sheet, mut prepared_peek, mut closing_sheets) =
            (imp.open_sheet.borrow_mut(), imp.prepared_peek.borrow_mut(), imp.closing_sheets.borrow_mut());
        sheets.extend(open_sheet.as_mut());
        sheets.extend(prepared_peek.as_mut());
        sheets.extend(closing_sheets.iter_mut());
        for sheet in sheets {
            let Some(origin) = self.card_origin(sheet) else { continue };
            let open_frame = self.place_sheet(sheet, origin, settings);
            if sheet.current_frame == Rect::default() {
                sheet.set_frame(card::closed_frame(sheet.kind, origin, open_frame));
            }
            if sheet.body.is_child_visible() {
                sheet.move_frame_to(if sheet.is_closing {
                    card::closed_frame(sheet.kind, origin, open_frame)
                } else {
                    open_frame
                });
                if let Some(tab) = self.tab(sheet.tab_position).filter(|_| sheet.grows_from_pill) {
                    let area_of = |cover: &Cover| {
                        let bounds = cover.compute_bounds(self)?;
                        // Only the square that is visible counts. On a tab the widget is as high as the tab,
                        // and the picture is in the middle of it.
                        let side = bounds.width().min(bounds.height());
                        let (x, y) = (bounds.width() - side, bounds.height() - side);
                        Some(Rect::new(bounds.x() + x / 2.0, bounds.y() + y / 2.0, side, side))
                    };
                    sheet.place_covers(&nodes::find_all(tab.button.upcast_ref()), area_of);
                }
                has_visible_sheet = true;
            }
        }
        drop((open_sheet, prepared_peek, closing_sheets));
        if has_visible_sheet {
            self.start_animation();
        }
    }

    /// Places the content of a card where it is when the card is open. Returns the frame of the open card.
    fn place_sheet(&self, sheet: &Sheet, origin: Origin, settings: &BarSettings) -> Rect {
        let theme = &settings.theme;
        let px = |n: f64| theme.scaled_px(n) as f32;
        let measures = self.card_sizes(sheet.kind, settings);
        // A card that grows out of its box has the tabs along its top, and its heading beside them.
        let has_tabs_on_top =
            sheet.kind == CardKind::Card && self.edge() == Edge::Top && !sheet.grows_from_pill;
        // The content has room for the ring around the keyboard focus itself, so that is taken off here.
        let ring_space = FOCUS_RING_SPACE as f32;
        let (padding, space_below) = (px(16.0), px(14.0) - ring_space);
        // A card that has grown out of its pill alone covers the pill's place too, and has no heading.
        let space_above = if has_tabs_on_top {
            px(10.0)
        } else if sheet.grows_from_pill {
            space_below
        } else {
            px(36.0)
        } - ring_space;

        let width = theme.card_width(sheet.view.width) as f32;
        let max_width = if self.is_side_bar() {
            measures.screen_depth - origin.box_rect.bottom() - measures.gap
        } else {
            measures.bar_length
        };
        let width = width.min(max_width - 2.0 * measures.screen_margin).max(if has_tabs_on_top {
            origin.box_rect.w
        } else {
            0.0
        });
        let content_width = width - 2.0 * padding;
        let content_height = sheet.body.measure(gtk::Orientation::Vertical, content_width as i32).1 as f32;
        let covered_height = if sheet.grows_from_pill { origin.box_rect.h } else { 0.0 };
        let content_height = content_height
            .min(
                card::max_view_height(sheet.kind, origin.box_rect, measures) + covered_height
                    - space_above
                    - space_below,
            )
            .max(1.0);
        let frame = card::open_frame(
            sheet.kind,
            origin,
            (width, space_above + content_height + space_below - covered_height),
            measures,
        );

        let window_frame = self.to_window_coordinates(frame);
        let tabs_height = if has_tabs_on_top { origin.box_rect.h } else { 0.0 };
        place_widget(
            &sheet.body,
            Rect::new(
                window_frame.x + padding,
                window_frame.y + tabs_height + space_above,
                content_width,
                content_height,
            ),
        );
        let heading_area = if has_tabs_on_top {
            card::heading_space(frame, origin.box_rect)
        } else {
            Rect::new(window_frame.x, window_frame.y + px(8.0), window_frame.w, px(26.0))
        };
        let heading_width = heading_area.w - padding - px(10.0);
        sheet
            .heading
            .set_visible(!sheet.grows_from_pill && !sheet.view.title.is_empty() && heading_width > px(40.0));
        if sheet.heading.is_visible() {
            place_widget(
                &sheet.heading,
                Rect::new(heading_area.x + padding, heading_area.y, heading_width, heading_area.h),
            );
        }
        frame
    }

    /// Sets where the bar gets the cursor: on the bar itself, on what is open, and on the way between them.
    /// Clicks on the rest of the window go through it to what is below. While a card is pinned on any bar,
    /// the whole window gets the cursor.
    fn update_input_region(&self) {
        let Some(surface) = self.native().and_then(|n| n.surface()) else { return };
        let imp = self.imp();
        if imp.shared.borrow().bar_with_keyboard().is_some() && !imp.has_yielded_input.get() {
            let whole_window = cairo::RectangleInt::new(0, 0, self.width(), self.height());
            return surface.set_input_region(Some(&cairo::Region::create_rectangle(&whole_window)));
        }
        let to_pixels = |rect: Rect| {
            let area = self.to_window_coordinates(rect);
            let (x, y) = (area.x.floor(), area.y.floor());
            cairo::RectangleInt::new(
                x as i32,
                y as i32,
                (area.right() - x).ceil() as i32,
                (area.bottom() - y).ceil() as i32,
            )
        };
        let bar_area = Rect::new(0.0, 0.0, self.bar_length() as f32, imp.thickness.get() as f32);
        let region = cairo::Region::create_rectangle(&to_pixels(bar_area));
        if let Some(sheet) = imp.open_sheet.borrow().as_ref() {
            _ = region.union_rectangle(&to_pixels(self.frame_with_box(sheet, sheet.target_frame)));
            if let Some(origin) = self.tab_origin(sheet.tab_position).filter(|_| sheet.kind != CardKind::Card)
            {
                _ = region.union_rectangle(&to_pixels(Rect {
                    h: sheet.target_frame.y - origin.pill_rect.y,
                    ..origin.pill_rect
                }));
            }
        }
        for area in [imp.second_row_area.get(), self.unfolded_tab_and_area().map(|(_, area)| area)]
            .into_iter()
            .flatten()
        {
            _ = region.union_rectangle(&to_pixels(area));
        }
        surface.set_input_region(Some(&region));
    }

    fn timings(&self) -> CardTimings {
        self.imp().settings.borrow().as_ref().map(|settings| settings.timings).unwrap_or_default()
    }

    /// Moves everything that is on its way, one step for each frame of the screen.
    fn start_animation(&self) {
        if self.imp().is_animating.replace(true) {
            return;
        }
        self.add_tick_callback(|bar, clock| {
            let imp = bar.imp();
            let frame_time = clock.frame_time();
            let duration_ms =
                imp.settings.borrow().as_ref().map_or(0.0, |settings| settings.theme.animation_ms as f32);
            let timings = bar.timings();
            let mut is_moving = false;
            if let Some(sheet) = imp.open_sheet.borrow_mut().as_mut() {
                is_moving |= sheet.advance_animation(frame_time, duration_ms, timings);
            }
            let mut gone_widgets = Vec::new();
            for sheet in imp.closing_sheets.borrow_mut().iter_mut() {
                is_moving |= sheet.advance_animation(frame_time, duration_ms, timings);
            }
            imp.closing_sheets.borrow_mut().retain_mut(|sheet| {
                let is_still_closing = !sheet.has_closed();
                if !is_still_closing {
                    gone_widgets.push((sheet.body.clone(), sheet.heading.clone()));
                }
                is_still_closing
            });
            if !gone_widgets.is_empty() {
                gone_widgets.iter().for_each(|(body, heading)| {
                    body.unparent();
                    heading.unparent();
                });
                bar.queue_allocate();
            }
            bar.make_room_for_level_bars();
            bar.queue_draw();
            if is_moving {
                return glib::ControlFlow::Continue;
            }
            imp.is_animating.set(false);
            glib::ControlFlow::Break
        });
    }

    // ── drawing ──

    /// Draws the bar with its cards, but only the pills for which `is_drawn` is true. It gets the pill's name.
    fn draw(&self, snapshot: &gtk::Snapshot, theme: &Theme, is_drawn: &dyn Fn(&str) -> bool) {
        let imp = self.imp();
        let is_drawn_at = |position| self.tab(position).is_some_and(|tab| is_drawn(&tab.pill));
        let background = rgba(theme.color_named("bg"), theme.opacity);
        let radius = theme.sizes.radius as f32;
        let (open_sheet, closing_sheets) = (imp.open_sheet.borrow(), imp.closing_sheets.borrow());
        let sheets = || {
            closing_sheets.iter().chain(open_sheet.as_ref()).filter(|sheet| is_drawn_at(sheet.tab_position))
        };
        let is_in_card = |position: (usize, usize)| {
            sheets().any(|s| s.kind == CardKind::Card && (s.tab_position.0, s.tab_position.1) == position)
        };
        // A tab that has grown into its card is drawn together with the card.
        let is_grown_tab =
            |position: TabPosition| sheets().any(|s| s.grows_from_pill && s.tab_position == position);
        let rows = imp.rows.borrow();
        let draw_tabs = |(row_index, box_index): (usize, usize)| {
            let is_shown =
                |t: &Tab| t.button.is_visible() && t.button.is_child_visible() && is_drawn(&t.pill);
            for (tab_index, tab) in
                rows[row_index][box_index].tabs.iter().enumerate().filter(|(_, tab)| is_shown(tab))
            {
                if !is_grown_tab((row_index, box_index, tab_index)) {
                    self.snapshot_child(&tab.button, snapshot);
                }
            }
        };
        let is_box_drawn = |(row_index, box_index): (usize, usize)| {
            rows[row_index][box_index].tabs.iter().all(|tab| is_drawn(&tab.pill))
        };
        for (position, area) in imp.box_areas.borrow().iter() {
            if is_in_card(*position) || !is_box_drawn(*position) {
                continue;
            }
            let area = self.to_window_coordinates(*area);
            fill_rounded(snapshot, area, radius, &background);
            draw_tabs(*position);
            if rows[position.0][position.1].is_left_out_of_captures {
                let area = graphene::Rect::new(area.x, area.y, area.w, area.h);
                let accent = rgba(theme.color_named("accent"), 1.0);
                let outline = gsk::RoundedRect::from_rect(area, radius);
                snapshot.append_border(&outline, &[LEFT_OUT_BORDER_WIDTH; 4], &[accent; 4]);
            }
        }
        self.draw_scroll_arrows(snapshot, theme, &background);
        if let Some((_, area)) = self.unfolded_tab_and_area().filter(|(position, _)| is_drawn_at(*position)) {
            let (rect, border_role) = (
                self.to_window_coordinates(area),
                if imp.keyboard_tab.get().is_some() { "accent" } else { "bgHigh" },
            );
            fill_rounded(snapshot, rect, radius, &rgba(theme.color_named("bg"), 1.0));
            let frame =
                gsk::RoundedRect::from_rect(graphene::Rect::new(rect.x, rect.y, rect.w, rect.h), radius);
            let border_width = if imp.keyboard_tab.get().is_some() { 2.0 } else { 1.0 };
            snapshot.append_border(
                &frame,
                &[border_width; 4],
                &[rgba(theme.color_named(border_role), 1.0); 4],
            );
            if let Some((_, widget)) = imp.unfolded_tab.borrow().as_ref() {
                // A text can be longer than the room that a folded-out tab may take.
                snapshot.push_clip(&graphene::Rect::new(rect.x, rect.y, rect.w, rect.h));
                self.snapshot_child(widget, snapshot);
                snapshot.pop();
            }
        }
        for sheet in sheets() {
            self.draw_sheet(snapshot, theme, sheet, &background);
            if sheet.grows_from_pill {
                // The tab fades out while the card grows. The pictures that both of them have move along with
                // the card.
                let opacity_lost = self.card_growth(theme, sheet);
                if let Some(tab) = self.tab(sheet.tab_position).filter(|_| opacity_lost < 1.0) {
                    snapshot.push_opacity(f64::from(1.0 - opacity_lost));
                    self.snapshot_child(&tab.button, snapshot);
                    snapshot.pop();
                }
                sheet.draw_covers(snapshot);
            }
            if sheet.kind == CardKind::Card {
                draw_tabs((sheet.tab_position.0, sheet.tab_position.1));
            }
        }
    }

    fn draw_sheet(&self, snapshot: &gtk::Snapshot, theme: &Theme, sheet: &Sheet, background: &gdk::RGBA) {
        if sheet.current_frame.h < 0.5 || sheet.current_frame.w < 0.5 {
            return;
        }
        let (row_index, box_index, _) = sheet.tab_position;
        let is_left_out = self.imp().rows.borrow()[row_index]
            .get(box_index)
            .is_some_and(|tab_box| tab_box.is_left_out_of_captures);
        let border = rgba(theme.color_named(if is_left_out { "accent" } else { "border" }), 1.0);
        let (box_radius, card_radius) = (theme.sizes.radius as f32, theme.sizes.card_radius as f32);
        let card_area = self.to_window_coordinates(self.frame_with_box(sheet, sheet.current_frame));
        let radius = match sheet.kind {
            // The corners get rounder while the card grows.
            CardKind::Card => {
                let box_height = self.card_origin(sheet).map_or(0.0, |origin| origin.box_rect.h);
                box_radius
                    + (card_radius - box_radius)
                        * ((sheet.current_frame.h - box_height) / 40.0).clamp(0.0, 1.0)
            }
            _ => card_radius.min(card_area.h / 2.0).min(card_area.w / 2.0),
        };
        let is_panel = sheet.kind == CardKind::Panel;
        let bridge = self.bridge(theme, sheet);
        if is_panel {
            snapshot.push_opacity(f64::from(sheet.opacity));
        }
        // The corners are square where the bridge to the pill joins the panel.
        let square_corners = match &bridge {
            Some(bridge) if is_panel => bridge.square_corners(sheet.current_frame, radius),
            _ => (false, false),
        };
        let corner_radius = |is_square: bool| if is_square { 0.0 } else { radius };
        let corner_size = |radius: f32| graphene::Size::new(radius, radius);
        let (near_corners, far_corners) = (
            (corner_size(corner_radius(square_corners.0)), corner_size(corner_radius(square_corners.1))),
            (corner_size(radius), corner_size(radius)),
        );
        // A corner beside the other tabs in the box is square. The corners at the far end get round as the
        // card grows past those tabs.
        let (near_corners, far_corners) =
            match self.tab_origin(sheet.tab_position).filter(|_| sheet.grows_from_pill) {
                Some(origin) => {
                    let growth = self.card_growth(theme, sheet);
                    let (is_first, is_last) = (
                        origin.pill_rect.x <= origin.box_rect.x,
                        origin.pill_rect.right() >= origin.box_rect.right(),
                    );
                    let end_corner =
                        |is_end: bool, share: f32| corner_size(if is_end { radius } else { radius * share });
                    (
                        (end_corner(is_first, 0.0), end_corner(is_last, 0.0)),
                        (end_corner(is_first, growth), end_corner(is_last, growth)),
                    )
                }
                None => (near_corners, far_corners),
            };
        let (top_corners, bottom_corners) = if self.edge() == Edge::Bottom {
            (far_corners, near_corners)
        } else {
            (near_corners, far_corners)
        };
        let rect = graphene::Rect::new(card_area.x, card_area.y, card_area.w, card_area.h);
        let outline =
            gsk::RoundedRect::new(rect, top_corners.0, top_corners.1, bottom_corners.1, bottom_corners.0);
        snapshot.push_rounded_clip(&outline);
        snapshot.append_color(background, &rect);
        if sheet.grows_from_pill {
            self.draw_box_background(snapshot, theme, sheet);
        }
        snapshot.pop();
        let is_box_height = sheet.kind == CardKind::Card
            && sheet.current_frame.h <= self.card_origin(sheet).map_or(0.0, |origin| origin.box_rect.h) + 0.5;
        if !is_box_height {
            snapshot.append_border(&outline, &[1.0; 4], &[border; 4]);
        }
        if let Some(bridge) = bridge.filter(|_| is_panel) {
            self.draw_bridge(snapshot, bridge, background, &border, is_left_out);
        }
        snapshot.push_rounded_clip(&outline);
        if !is_panel {
            snapshot.push_opacity(f64::from(sheet.opacity));
        }
        self.snapshot_child(&sheet.body, snapshot);
        if sheet.heading.is_visible() {
            self.snapshot_child(&sheet.heading, snapshot);
        }
        if !is_panel {
            snapshot.pop();
        }
        snapshot.pop();
        if is_panel {
            snapshot.pop();
        }
    }

    /// Draws the background of the other tabs in the box, beside the open card. It continues down along the
    /// card and fades into the card's own colour.
    fn draw_box_background(&self, snapshot: &gtk::Snapshot, theme: &Theme, sheet: &Sheet) {
        let Some(origin) = self.tab_origin(sheet.tab_position) else { return };
        let opacity = f64::from(self.card_growth(theme, sheet)) * theme.opacity;
        let color = rgba(theme.color_named("bgRaised"), opacity);
        let (mut tab_area, mut fade_area) =
            (Rect { y: sheet.current_frame.y, ..origin.pill_rect }, sheet.current_frame);
        (fade_area.y, fade_area.h) = (tab_area.y + tab_area.h, sheet.current_frame.h - tab_area.h);
        if fade_area.h <= 0.0 {
            return;
        }
        let sides =
            [(origin.box_rect.x, origin.pill_rect.x), (origin.pill_rect.right(), origin.box_rect.right())];
        for (start, end) in sides.into_iter().filter(|(start, end)| end > start) {
            for area in [&mut tab_area, &mut fade_area] {
                (area.x, area.w) = (start, end - start);
            }
            let flat_area = self.to_window_coordinates(tab_area);
            snapshot.append_color(
                &color,
                &graphene::Rect::new(flat_area.x, flat_area.y, flat_area.w, flat_area.h),
            );
            let gradient_area = self.to_window_coordinates(fade_area);
            let (top_point, bottom_point) = (
                graphene::Point::new(0.0, gradient_area.y),
                graphene::Point::new(0.0, gradient_area.y + gradient_area.h),
            );
            let (start_point, end_point) = if self.edge() == Edge::Bottom {
                (bottom_point, top_point)
            } else {
                (top_point, bottom_point)
            };
            let stops = [gsk::ColorStop::new(0.0, color), gsk::ColorStop::new(1.0, color.with_alpha(0.0))];
            let rect =
                graphene::Rect::new(gradient_area.x, gradient_area.y, gradient_area.w, gradient_area.h);
            snapshot.append_linear_gradient(&rect, &start_point, &end_point, &stops);
        }
    }

    fn bridge(&self, theme: &Theme, sheet: &Sheet) -> Option<Bridge> {
        let sizes = &theme.sizes;
        Some(Bridge::new(
            self.tab_origin(sheet.tab_position)?,
            sheet.current_frame,
            sizes.radius as f32,
            sizes.flare as f32,
        ))
    }

    fn draw_bridge(
        &self,
        snapshot: &gtk::Snapshot,
        bridge: Bridge,
        background: &gdk::RGBA,
        border: &gdk::RGBA,
        is_left_out: bool,
    ) {
        let (shape, outline) = bridge.svg_paths();
        snapshot.save();
        if self.edge() == Edge::Bottom {
            snapshot.translate(&graphene::Point::new(0.0, self.height() as f32));
            snapshot.scale(1.0, -1.0);
        }
        if let (Ok(shape), Ok(outline)) = (gsk::Path::parse(&shape), gsk::Path::parse(&outline)) {
            snapshot.append_fill(&shape, gsk::FillRule::Winding, background);
            if is_left_out {
                // The bridge covers one pixel of the box, but this box has a wider border, which must not cross the bridge.
                let uncovered_width = LEFT_OUT_BORDER_WIDTH - 1.0;
                let uncovered_top = bridge.top - LEFT_OUT_BORDER_WIDTH;
                let width = self.width() as f32;
                snapshot.push_clip(&graphene::Rect::new(0.0, uncovered_top, width, uncovered_width));
                snapshot.save();
                snapshot.translate(&graphene::Point::new(0.0, -uncovered_width));
                snapshot.append_fill(&shape, gsk::FillRule::Winding, background);
                snapshot.restore();
                snapshot.pop();
            }
            snapshot.append_stroke(&outline, &gsk::Stroke::new(1.0), border);
        }
        snapshot.restore();
    }
}

fn place_widget(widget: &impl IsA<gtk::Widget>, area: Rect) {
    let transform = gsk::Transform::new().translate(&graphene::Point::new(area.x.round(), area.y.round()));
    widget.allocate(area.w.round() as i32, area.h.round() as i32, -1, Some(transform));
}

fn fill_rounded(snapshot: &gtk::Snapshot, area: Rect, radius: f32, color: &gdk::RGBA) {
    let rect = graphene::Rect::new(area.x, area.y, area.w, area.h);
    snapshot.push_rounded_clip(&gsk::RoundedRect::from_rect(rect, radius));
    snapshot.append_color(color, &rect);
    snapshot.pop();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nodes::TabLook;
    use ostrobar_protocol::{
        look::{Align, CardWidth, TextSize},
        node::Kind,
    };

    #[test]
    #[ignore = "it needs a display: run tests/fields.sh"]
    fn a_box_is_divided_at_a_pill_that_captures_leave_out() {
        gtk::init().expect("a display");
        let look = TabLook { theme: example_theme(), side: None, is_unfolded: false, text_color: None };
        let tab = |pill: &str| Tab::new(pill, pill, false, look.clone(), |_| {});
        let tab_box = TabBox {
            name: "example".into(),
            stays_on_bar: false,
            is_centered: true,
            cards_open_towards: None,
            is_left_out_of_captures: false,
            tabs: ["a", "b", "c", "d"].map(tab).into(),
        };
        let split = |left_out_pills: &[&str]| {
            let left_out_pills = left_out_pills.iter().map(ToString::to_string).collect();
            let parts = tab_box.clone().split_by_captures(&left_out_pills).into_iter();
            let names = |tabs: &[Tab]| tabs.iter().map(|tab| tab.pill.clone()).collect::<String>();
            parts.map(|part| (names(&part.tabs), part.is_left_out_of_captures)).collect::<Vec<_>>()
        };
        let part = |names: &str, is_left_out| (names.to_owned(), is_left_out);
        assert_eq!(split(&[]), [part("abcd", false)]);
        assert_eq!(split(&["b"]), [part("a", false), part("b", true), part("cd", false)]);
        assert_eq!(split(&["a", "b", "c", "d"]), [part("abcd", true)]);
        // The parts are centred together, as the whole box was: 40 + 10 + 40 + 10 + 80 + 4.
        let parts = tab_box.split_by_captures(&["b".to_owned()].into());
        let lengths = [vec![40], vec![40], vec![40, 40]];
        assert_eq!(find_anchor(&parts, &lengths, 4, 10), Some(CenterAnchor { index: 0, middle: 92 }));
    }

    fn example_theme() -> Rc<Theme> {
        Rc::new(Theme::new("test", &ostrobar_core::Object::new(), &Default::default()))
    }

    fn example_tab(side: Option<nodes::SideRoom>, on_event: impl Fn(TabEvent) + 'static) -> Tab {
        let look = TabLook { theme: example_theme(), side, is_unfolded: false, text_color: None };
        Tab::new("example", "example", false, look, on_event)
    }

    fn view(text: &str) -> View {
        let (size, color) = (TextSize::Body, None);
        let text = Kind::Text { text: text.into(), size, color, bold: false, wrap: false };
        let line = Kind::Line { gap: 1.0, align: Align::Center, wrap: false, children: vec![text.into()] };
        View {
            root: line.into(),
            title: "Example".into(),
            width: CardWidth::default(),
            style: Style::default(),
            focus: None,
        }
    }

    fn bar_with_tab(edge: Edge, tab: Tab) -> ScreenBar {
        let tab_box = TabBox {
            name: "example".into(),
            stays_on_bar: true,
            is_centered: false,
            cards_open_towards: None,
            is_left_out_of_captures: false,
            tabs: vec![tab],
        };
        let settings = BarSettings {
            theme: example_theme(),
            peeks_on_hover: true,
            keys: Rc::default(),
            timings: CardTimings::default(),
            peeks_on_focus: false,
            start_tab: String::new(),
            screen_name: String::new(),
            space_saving_order: Vec::new(),
            allows_second_row: false,
            screen_size: (1280, 800),
        };
        let bar = ScreenBar::new(edge, Rc::default());
        bar.set_boxes([vec![tab_box], Vec::new(), Vec::new()], settings, 40);
        bar
    }

    fn show_window(window: &gtk::Window) {
        // Nobody looks at this display, so GTK only draws when the window opens.
        window.set_visible(false);
        window.present();
        while glib::MainContext::default().iteration(false) {}
    }

    /// Runs in `tests/fields.sh`, because GTK needs a display.
    #[test]
    #[ignore = "it needs a display: run tests/fields.sh"]
    fn a_middle_click_counts_once_when_the_card_opens_during_it() {
        gtk::init().expect("a display");
        let click_count = Rc::new(Cell::new(0));
        let tab = example_tab(None, {
            let click_count = click_count.clone();
            move |event| {
                click_count.set(
                    click_count.get() + u32::from(matches!(event, TabEvent::Click(PointerButton::Middle))),
                );
            }
        });
        tab.show_view(Some(&view("Example")), None);
        let card = View { style: Style::Grown, ..view("A card") };
        tab.set_cards(Cards { peek: Some(card), ..Cards::default() });
        let bar = bar_with_tab(Edge::Top, tab);
        let window = gtk::Window::new();
        window.set_child(Some(&bar));
        show_window(&window);
        let controllers = bar.observe_controllers();
        let middle_button = (0..controllers.n_items())
            .filter_map(|i| controllers.item(i).and_downcast::<gtk::GestureClick>())
            .find(|gesture| gesture.button() == gdk::BUTTON_MIDDLE)
            .expect("the middle button does something on a card");
        let tab_click = bar.tab((0, 0, 0)).expect("a tab").button.observe_controllers();
        let tab_click = (0..tab_click.n_items())
            .filter_map(|i| tab_click.item(i).and_downcast::<gtk::GestureClick>())
            .find(|gesture| gesture.button() == 0)
            .expect("the tab takes every button");
        let tab_area = bar.imp().tab_areas.borrow()[0].1;
        let point = (f64::from(tab_area.x + 5.0), f64::from(tab_area.y + 5.0));
        let send = |signal: &str| {
            middle_button.emit_by_name::<()>(signal, &[&1, &point.0, &point.1]);
            while glib::MainContext::default().iteration(false) {}
        };
        send("pressed");
        bar.open_card((0, 0, 0), Part::Peek);
        bar.allocate(bar.width(), bar.height(), -1, None);
        assert!(bar.grown_card_at(point.0, point.1).is_some(), "the card is open");
        send("released");
        assert_eq!(click_count.get(), 0, "it was pressed on the tab, which counts it by itself");
        // The tab gets a press before the bar does.
        for signal in ["pressed", "released"] {
            tab_click.emit_by_name::<()>(signal, &[&1, &5.0, &5.0]);
            send(signal);
        }
        assert_eq!(click_count.get(), 0, "the tab got the press too, although its card was open");
        send("pressed");
        send("released");
        assert_eq!(click_count.get(), 1, "a click on the card");
    }

    /// Runs in `tests/fields.sh`, because GTK needs a display.
    #[test]
    #[ignore = "it needs a display: run tests/fields.sh"]
    fn what_is_typed_is_sent_when_the_pill_takes_its_field_away() {
        gtk::init().expect("a display");
        let sent_texts = Rc::new(RefCell::new(Vec::new()));
        let tab = example_tab(None, {
            let sent_texts = sent_texts.clone();
            move |event| {
                if let TabEvent::Action(_, Some(ElementValue::Text(text))) = event {
                    sent_texts.borrow_mut().push(text);
                }
            }
        });
        tab.show_view(Some(&view("Example")), None);
        let text_area = Kind::TextArea {
            label: "Reply".into(),
            text: String::new(),
            rows: 3,
            action: "send".into(),
            edited: Some("edited".into()),
        };
        let card = View { root: text_area.into(), ..view("") };
        tab.set_cards(Cards { full: Some(card), ..Cards::default() });
        let bar = bar_with_tab(Edge::Top, tab.clone());
        let window = gtk::Window::new();
        window.set_child(Some(&bar));
        show_window(&window);
        bar.open_card((0, 0, 0), Part::Full);
        bar.allocate(bar.width(), bar.height(), -1, None);
        let field = find_text_view(bar.upcast_ref()).expect("the card has a field");
        assert!(field.is_mapped());
        field.buffer().set_text("Lunch at twelve");
        // The pill answers with another card before the typing has paused.
        tab.set_cards(Cards { full: Some(view("Closed")), ..Cards::default() });
        bar.refresh_cards(&tab);
        while glib::MainContext::default().iteration(false) {}
        assert_eq!(*sent_texts.borrow(), ["Lunch at twelve"]);
    }

    fn find_text_view(widget: &gtk::Widget) -> Option<gtk::TextView> {
        if let Some(text_view) = widget.downcast_ref::<gtk::TextView>() {
            return Some(text_view.clone());
        }
        std::iter::successors(widget.first_child(), gtk::Widget::next_sibling)
            .find_map(|child| find_text_view(&child))
    }

    /// Runs in `tests/fields.sh`, because GTK needs a display.
    #[test]
    #[ignore = "it needs a display: run tests/fields.sh"]
    fn a_folded_out_tab_is_as_long_as_its_text_in_the_bars_font() {
        gtk::init().expect("a display");
        gtk::Settings::default().expect("a display").set_gtk_font_name(Some("Sans 10"));
        let css = gtk::CssProvider::new();
        css.load_from_string("window { font-family: monospace; }");
        let window = gtk::Window::new();
        let display = gtk::prelude::WidgetExt::display(&window);
        gtk::style_context_add_provider_for_display(&display, &css, gtk::STYLE_PROVIDER_PRIORITY_USER);

        let side = Some(nodes::SideRoom { characters: 3, shows_text: false });
        let tab = example_tab(side, |_| {});
        tab.show_view(Some(&view("ill, till, fill")), None);
        let bar = bar_with_tab(Edge::Left, tab);
        window.set_child(Some(&bar));
        let show_window = || show_window(&window);
        show_window();
        bar.unfold_tab((0, 0, 0));
        let length = || bar.unfolded_tab_and_area().expect("it is folded out").1.h;
        let length_before = length();
        show_window();
        let content = bar.imp().unfolded_tab.borrow().as_ref().expect("it is folded out").1.clone();
        let text_length = content.measure(gtk::Orientation::Horizontal, -1).1 as f32;
        assert!(text_length > length_before, "the font hasn't changed: {length_before}, {text_length}");
        assert!(length() > text_length, "{} and {text_length}", length());
    }
}
