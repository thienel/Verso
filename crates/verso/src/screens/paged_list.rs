//! Synchronous paged lists. One owner handles the footer, body gestures, page
//! keys, editor and slider timer. Callers supply a page count or measured rows.
//! Asynchronous collections must accept their tickets only when data arrives.
use crate::geom::Rect;
use crate::gfx::{HAlign, TextStyle};
use crate::screens::EventCx;
use crate::ui::gesture::Gesture;
use crate::ui::theme::{INK2, Theme};
use crate::ui::widget::DrawCx;
use crate::ui::widgets::pager::{
    collection::{Bounds, Collection, Navigation},
    gesture::{Outcome, PaginationGesture},
    universal::{Intent, Placement, UniversalPagination},
};
use std::time::Instant;

pub(super) struct Pages {
    pub collection: Collection,
    pub anchor: usize,
    widget: UniversalPagination,
    gesture: PaginationGesture,
    pub list: Rect,
    pub(super) slot: Rect,
    key: u64,
    rows: MeasuredRows,
}

/// Only lists with variable row heights need a mapping from page to item.
#[derive(Default)]
struct MeasuredRows {
    area: Rect,
    ranges: Vec<std::ops::Range<usize>>,
    heights: Vec<i32>,
}

impl MeasuredRows {
    fn pack(&mut self, capacity: i32) {
        self.ranges.clear();
        let (mut first, mut used) = (0, 0);
        for (i, &h) in self.heights.iter().enumerate() {
            if i > first && used + h > capacity {
                self.ranges.push(first..i);
                first = i;
                used = 0;
            }
            used += h;
        }
        self.ranges.push(first..self.heights.len());
    }
}

/// Reserve the same footer on every page, including a short last page.
/// Returns (pager, list) in the same order as Rect::split_bottom.
pub(super) fn split_area(area: Rect, paged: bool, t: &Theme) -> (Rect, Rect) {
    area.split_bottom(if paged { t.control_target() } else { 0 })
}

impl Pages {
    pub fn new(key: u64) -> Self {
        Self {
            anchor: 0,
            collection: Collection::new(key, 1, Bounds::Known(1), 1),
            widget: UniversalPagination::default(),
            gesture: PaginationGesture::default(),
            list: Rect::default(),
            slot: Rect::default(),
            key,
            rows: MeasuredRows::default(),
        }
    }
    /// Navigate by zero-based page index. For a record index use show_row.
    pub fn show_page_index(&mut self, first: usize) {
        if let Some(t) = self.collection.navigate(Navigation::Page(first + 1)) {
            self.collection.accept(t);
        }
    }
    /// A preference save changes values within the same owner, not the caller's page.
    pub fn count_keep_page(&mut self, area: Rect, count: usize, revision: u64, t: &Theme) {
        let shown = self.collection.displayed;
        self.count(area, count, revision, t);
        // Reconfiguring unchanged data already keeps the current page. Navigating
        // back to it during draw would cancel a pending slider selection.
        let target = shown.min(self.page_count());
        if target != self.collection.displayed {
            self.show_page_index(target - 1);
        }
    }
    pub fn count(&mut self, area: Rect, count: usize, revision: u64, t: &Theme) {
        self.rows.ranges.clear();
        self.rows.heights.clear();
        (self.slot, self.list) = split_area(area, count > 1, t);
        self.collection.reconfigure(self.key, revision, 1, Bounds::Known(count.max(1)));
    }
    pub fn page_count(&self) -> usize {
        self.collection.bounds.available()
    }

    /// Fit complete rows, reserving the pager only when their total exceeds the area.
    /// Keep an oversized row on its own page so the fit warning stays reachable.
    pub fn measure_rows(&mut self, area: Rect, heights: impl Iterator<Item = i32>, revision: u64, t: &Theme) {
        let mut rows = std::mem::take(&mut self.rows);
        rows.heights.clear();
        rows.heights.extend(heights);
        let paged = rows.heights.iter().sum::<i32>() > area.h;
        rows.pack(split_area(area, paged, t).1.h);
        self.count_keep_page(area, rows.ranges.len(), revision, t);
        self.rows = rows;
    }
    /// History follows the first visible record when a new layout changes
    /// page boundaries. Repeated draws must leave a pending slide alone.
    pub fn measure_keeping_row(&mut self, area: Rect, heights: Vec<i32>, revision: u64, t: &Theme) {
        let first = self.visible_rows().start;
        let changed = self.rows.area != area
            || self.rows.heights != heights
            || self.collection.gesture_owner(self.list).revision != revision;
        self.rows.area = area;
        let paged = heights.len() > 1 && heights.iter().sum::<i32>() > area.h;
        // A history detail can be shorter than a full control. Keep its
        // footer bottom-aligned even when no complete record fits above it.
        let footer = if paged { t.control_target() } else { 0 };
        self.list = Rect { h: (area.h - footer).max(0), ..area };
        self.slot = Rect::new(area.x, area.bottom() - footer, area.w, footer);
        self.rows.heights = heights;
        self.rows.pack(self.list.h);
        self.collection.reconfigure(self.key, revision, 1, Bounds::Known(self.rows.ranges.len()));
        if changed {
            self.show_row(first);
        }
    }

    pub fn show_row(&mut self, first: usize) {
        let ranges = &self.rows.ranges;
        self.show_page_index(ranges.iter().position(|r| r.contains(&first)).unwrap_or(ranges.len().saturating_sub(1)));
    }

    /// Only complete rows participate in drawing and hit testing.
    pub fn rows(&self) -> impl Iterator<Item = (usize, Rect)> + '_ {
        let mut y = self.list.y;
        self.visible_rows().filter_map(move |i| {
            let r = Rect::new(self.list.x, y, self.list.w, self.row_height(i));
            y += r.h;
            (r.bottom() <= self.list.bottom()).then_some((i, r))
        })
    }

    pub fn visible_rows(&self) -> std::ops::Range<usize> {
        self.rows.ranges.get(self.collection.displayed - 1).cloned().unwrap_or_default()
    }
    pub fn row_height(&self, i: usize) -> i32 {
        self.rows.heights[i]
    }
    fn intent(&mut self, intent: Intent, cx: &mut EventCx) {
        match intent {
            Intent::Open => self.collection.open(),
            Intent::Collapse => {
                self.collection.collapse();
                self.widget.cancel_edit();
            }
            Intent::Navigate(n) => {
                if let Some(ticket) = self.collection.navigate(n) {
                    self.collection.accept(ticket);
                }
            }
            Intent::Slide(p) => self.collection.slide(p, cx.now),
            Intent::Invalid(s) => cx.contextual_toast(s, None),
            Intent::Consumed => {}
        }
    }
    pub fn gesture(
        &mut self,
        g: &Gesture,
        screen: Rect,
        mode: crate::store::PaginationSwipe,
        cx: &mut EventCx,
    ) -> bool {
        if let Some(i) = self.widget.on_gesture(g, &self.collection, screen, cx.theme) {
            self.gesture.cancel();
            self.intent(i, cx);
            return true;
        }
        match self.gesture.on_gesture(g, self.collection.gesture_owner(self.list), mode) {
            Outcome::Navigate(step) => {
                self.intent(Intent::Navigate(step.into()), cx);
                true
            }
            Outcome::Consumed => true,
            Outcome::Ignored => false,
        }
    }
    pub fn text(&mut self, input: &crate::platform::TextInput, cx: &mut EventCx) {
        if *input == crate::platform::TextInput::Dismiss && !self.widget.editing() && self.collection.expanded {
            self.intent(Intent::Collapse, cx);
            cx.redraw();
            return;
        }
        if let Some(i) = self.widget.input(input, &self.collection) {
            self.intent(i, cx);
            cx.redraw();
        }
    }
    pub fn draw(&mut self, screen: Rect, cx: &mut DrawCx) {
        self.draw_with_warning(screen, cx, cx.theme.small.gray(INK2));
    }
    pub(super) fn draw_with_warning(&mut self, screen: Rect, cx: &mut DrawCx, warning: TextStyle) {
        if self.row_fit_error() {
            cx.paragraph("This record is too tall to display here.", warning, self.list, HAlign::Left);
        }
        if self.page_count() < 2 {
            return;
        }
        self.widget.place(
            Placement { owner: self.slot, parent: self.slot, screen, centered: false },
            &self.collection,
            cx.theme,
            cx.text,
        );
        self.widget.draw(cx, &self.collection);
    }
    pub(super) fn row_fit_error(&self) -> bool {
        self.visible_rows().any(|i| self.row_height(i) > self.list.h)
    }
    pub fn cancel_gesture(&mut self) {
        self.gesture.cancel();
    }

    pub fn active(&self) -> bool {
        self.collection.expanded || self.widget.editing()
    }
    pub fn deadline(&self) -> Option<Instant> {
        self.collection.deadline()
    }
    pub fn tick(&mut self, now: Instant) -> bool {
        if let Some(t) = self.collection.on_tick(now) {
            self.collection.accept(t);
            true
        } else {
            false
        }
    }
    pub fn key(&mut self, key: crate::platform::KeyAction) {
        if let Some(t) = self.collection.navigate(if key.step() > 0 { Navigation::Next } else { Navigation::Previous })
        {
            self.collection.accept(t);
        }
    }
    #[cfg(test)]
    pub(super) fn editor_rect(&self) -> Rect {
        self.widget.geometry.field_hit
    }
    #[cfg(feature = "desktop")]
    pub(super) fn widget(&self) -> &UniversalPagination {
        &self.widget
    }
    #[cfg(feature = "desktop")]
    pub fn capture(&self) -> serde_json::Value {
        use super::settings::shell::rect_json;
        serde_json::json!({"page":self.collection.displayed,"pages":self.page_count(),"first":self.collection.displayed.saturating_sub(1),"list":rect_json(self.list),"expanded":self.collection.expanded,"counter":rect_json(self.widget.geometry.counter),"previous":rect_json(self.widget.geometry.previous),"next":rect_json(self.widget.geometry.next),"fit_error":self.widget.fit_error,"row_fit_error":self.row_fit_error()})
    }
}

#[test]
fn redraw_keeps_pending_slider_until_a_revision_changes_the_collection() {
    let t = Theme::for_dpi(167);
    let area = Rect::new(0, 80, 600, 700);
    let mut pages = Pages::new(1);
    pages.count_keep_page(area, 8, 10, &t);
    pages.collection.open();
    pages.collection.slide(6, Instant::now());
    let due = pages.deadline().unwrap();
    pages.count_keep_page(area, 8, 10, &t);
    assert_eq!(pages.deadline(), Some(due));
    assert!(pages.tick(due));
    assert_eq!(pages.collection.displayed, 6);
    pages.collection.slide(3, due);
    pages.count_keep_page(area, 8, 11, &t);
    assert_eq!(pages.collection.displayed, 6);
    assert_eq!(pages.deadline(), None);
    pages.count_keep_page(area, 2, 12, &t);
    assert_eq!(pages.collection.displayed, 2);
}

#[test]
fn measured_rows_reserve_one_footer_and_confine_overflow_to_its_page() {
    let area = Rect::new(12, 20, 320, 144);
    let t = Theme::for_dpi(300).with_reference(crate::ui::layout::ReferenceViewport::new(Rect::new(0, 0, 360, 480)));
    let mut pages = Pages::new(1);
    pages.measure_rows(area, [100, 44].into_iter(), 0, &t);
    assert_eq!(pages.visible_rows(), 0..2);
    assert_eq!(pages.list, area);

    pages.measure_rows(area, [55, 45, 101, 10].into_iter(), 1, &t);
    assert_eq!(pages.page_count(), 3);
    for (index, range) in [0..2, 2..3, 3..4].into_iter().enumerate() {
        pages.show_page_index(index);
        assert_eq!(pages.visible_rows(), range);
        assert_eq!(pages.row_fit_error(), index == 1);
        assert_eq!(pages.list, Rect { h: 100, ..area });
        assert_eq!(pages.slot, Rect::new(area.x, pages.list.bottom(), area.w, 44));
    }
    pages.measure_rows(area, std::iter::empty(), 2, &t);
    assert_eq!(pages.page_count(), 1);
    assert_eq!(pages.visible_rows(), 0..0);
    assert_eq!(pages.list, area);
    assert!(!pages.row_fit_error());
}

#[test]
fn resizing_history_keeps_the_record_and_redraw_keeps_the_slider() {
    let t = Theme::for_dpi(300).with_reference(crate::ui::layout::ReferenceViewport::new(Rect::new(0, 0, 360, 480)));
    let area = Rect::new(12, 20, 320, 144);
    let mut pages = Pages::new(7);
    pages.measure_keeping_row(area, vec![50; 13], 1, &t);
    pages.show_row(5);
    assert_eq!(pages.visible_rows(), 4..6);
    let taller = Rect { h: 194, ..area };
    pages.measure_keeping_row(taller, vec![50; 13], 1, &t);
    assert_eq!(pages.visible_rows(), 3..6);
    let slot = pages.slot;
    pages.collection.open();
    pages.collection.slide(5, Instant::now());
    let due = pages.deadline().unwrap();
    pages.measure_keeping_row(taller, vec![50; 13], 1, &t);
    assert!(pages.tick(due));
    assert_eq!(pages.visible_rows(), 12..13);
    assert_eq!(pages.slot, slot);
}
