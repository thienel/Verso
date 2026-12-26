//! Settings collections adapt the shared Universal Pagination and I4.P owners.
use crate::geom::Rect;
use crate::gfx::HAlign;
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

pub(in crate::screens) struct Pages {
    pub collection: Collection,
    pub anchor: usize,
    widget: UniversalPagination,
    gesture: PaginationGesture,
    pub list: Rect,
    slot: Rect,
    key: u64,
    rows: MeasuredRows,
}

/// Only lists with variable row heights need a mapping from page to item.
#[derive(Default)]
struct MeasuredRows {
    ranges: Vec<std::ops::Range<usize>>,
    heights: Vec<i32>,
}

/// Reserve the same footer on every page, including a short last page.
/// Returns (pager, list) in the same order as Rect::split_bottom.
pub(super) fn split_area(area: Rect, paged: bool, t: &Theme) -> (Rect, Rect) {
    area.split_bottom(if paged { t.control_target() } else { 0 })
}

// Preserve the same item through successive rotations, even if a new page starts earlier.
pub(super) fn visible_anchor(anchor: usize, range: std::ops::Range<usize>) -> usize {
    if range.contains(&anchor) { anchor } else { range.start }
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
    pub fn show_first(&mut self, first: usize) {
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
            self.show_first(target - 1);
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
        rows.ranges.clear();
        let paged = rows.heights.iter().sum::<i32>() > area.h;
        let capacity = split_area(area, paged, t).1.h;
        let (mut first, mut used) = (0, 0);
        for (i, &h) in rows.heights.iter().enumerate() {
            if i > first && used + h > capacity {
                rows.ranges.push(first..i);
                first = i;
                used = 0;
            }
            used += h;
        }
        rows.ranges.push(first..rows.heights.len());
        self.count_keep_page(area, rows.ranges.len(), revision, t);
        self.rows = rows;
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
        if self.row_fit_error() {
            cx.paragraph(
                "This record is too tall to display here.",
                cx.theme.small.gray(INK2),
                self.list,
                HAlign::Left,
            );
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
    fn row_fit_error(&self) -> bool {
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
    pub(in crate::screens) fn editor_rect(&self) -> Rect {
        self.widget.geometry.field_hit
    }
    #[cfg(feature = "desktop")]
    pub fn capture(&self) -> serde_json::Value {
        serde_json::json!({"page":self.collection.displayed,"pages":self.page_count(),"first":self.collection.displayed.saturating_sub(1),"list":super::shell::rect_json(self.list),"expanded":self.collection.expanded,"counter":super::shell::rect_json(self.widget.geometry.counter),"previous":super::shell::rect_json(self.widget.geometry.previous),"next":super::shell::rect_json(self.widget.geometry.next),"fit_error":self.widget.fit_error,"row_fit_error":self.row_fit_error()})
    }
}

/// A title is charged once, attached to its first child. Gaps disappear at page starts.
#[derive(Clone, Copy, Default)]
pub(in crate::screens) struct Band {
    pub fixed: Option<i32>,
    pub title: i32,
    pub gap: i32,
}

pub(in crate::screens) struct Plan {
    pub row: i32,
    pub ranges: Vec<std::ops::Range<usize>>,
}

/// 44 is the control target, 48 the regular list rhythm and 56 the
/// spacious Settings category row. Fixed content never shares spare space.
pub(in crate::screens) fn pack(t: &Theme, height: i32, items: &[Band]) -> Plan {
    let (min, preferred, max) = (t.control_target(), t.px(48.), t.px(56.));
    let cost = |i: usize, start: usize, row: i32| {
        let item = items[i];
        item.fixed.unwrap_or(row) + item.title + if i == start { 0 } else { item.gap }
    };
    let minimum: i32 = (0..items.len()).map(|i| cost(i, 0, min)).sum();
    let paged = minimum > height;
    let budget = (height - if paged { min } else { 0 }).max(0);
    let mut fixed = 0;
    let mut flexible = 0;
    let mut row = preferred;
    for (i, item) in items.iter().enumerate() {
        let next_fixed = fixed + cost(i, 0, 0);
        let next_flexible = flexible + i32::from(item.fixed.is_none());
        if next_fixed + next_flexible * preferred > budget {
            let expanded = if flexible == 0 { preferred } else { ((budget - fixed) / flexible).min(max) };
            let shrunk = (budget - next_fixed) / next_flexible.max(1);
            row = if !paged {
                let n = items.iter().filter(|v| v.fixed.is_none()).count() as i32;
                min + (height - minimum) / n.max(1)
            } else if next_flexible > 0
                && shrunk >= min
                && (flexible == 0 || preferred - shrunk <= expanded - preferred)
            {
                shrunk
            } else {
                expanded
            };
            break;
        }
        fixed = next_fixed;
        flexible = next_flexible;
    }
    let mut ranges = vec![];
    let (mut start, mut used) = (0, 0);
    for i in 0..items.len() {
        if i > start && used + cost(i, start, row) > budget {
            ranges.push(start..i);
            start = i;
            used = 0;
        }
        used += cost(i, start, row);
    }
    ranges.push(start..items.len());
    Plan { row, ranges }
}

#[test]
fn preferred_fit_tie_breaks_and_complete_sections() {
    let t = Theme::for_dpi(300).with_reference(crate::ui::layout::ReferenceViewport::new(Rect::new(0, 0, 360, 480)));
    let items = [Band::default(); 24];
    assert_eq!(pack(&t, 436, &items[..3]).row, 48);
    assert_eq!(pack(&t, 436, &items).row, 49);
    assert_eq!(pack(&t, 452, &items).row, 45);
    for h in [316, 436] {
        let mut items = items;
        items[5] = Band { title: 32, gap: 12, fixed: None };
        items[7].fixed = Some(65);
        let plan = pack(&t, h, &items);
        assert_eq!(plan.ranges.iter().cloned().flatten().collect::<Vec<_>>(), (0..24).collect::<Vec<_>>());
        for range in &plan.ranges {
            let used: i32 = range
                .clone()
                .map(|i| {
                    items[i].title + items[i].fixed.unwrap_or(plan.row) + if i > range.start { items[i].gap } else { 0 }
                })
                .sum();
            assert!(used <= h - 44);
        }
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
        pages.show_first(index);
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
