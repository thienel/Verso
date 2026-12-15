//! Statistics collections adapt the shared Universal Pagination and I4.P owners.
use super::*;
use crate::ui::widgets::pager::{
    collection::{Bounds, Collection, Navigation},
    gesture::{Outcome, PaginationGesture},
    universal::{Intent, Placement, UniversalPagination},
};

pub(super) struct Pages {
    pub collection: Collection,
    widget: UniversalPagination,
    gesture: PaginationGesture,
    pub list: Rect,
    slot: Rect,
    pub ranges: Vec<std::ops::Range<usize>>,
    pub heights: Vec<i32>,
    key: u64,
    area: Rect,
    revision: u64,
}
impl Pages {
    pub(super) fn notice_context(&self) -> u64 {
        crate::ui::widgets::toast::context((
            self.key,
            self.revision,
            self.collection.displayed,
            self.collection.expanded,
            self.collection.bounds.available(),
        ))
    }

    pub fn new(key: u64) -> Self {
        Self {
            collection: Collection::new(key, 1, Bounds::Known(1), 1),
            widget: UniversalPagination::default(),
            gesture: PaginationGesture::default(),
            list: Rect::default(),
            slot: Rect::default(),
            ranges: std::iter::once(0..0).collect(),
            heights: Vec::new(),
            key,
            area: Rect::default(),
            revision: 0,
        }
    }
    pub fn first(&self) -> usize {
        self.ranges.get(self.collection.displayed.saturating_sub(1)).map_or(0, |r| r.start)
    }
    pub fn show_first(&mut self, first: usize) {
        let page =
            self.ranges.iter().position(|r| r.contains(&first)).unwrap_or(self.ranges.len().saturating_sub(1)) + 1;
        if let Some(ticket) = self.collection.navigate(Navigation::Page(page)) {
            self.collection.accept(ticket);
        }
    }
    pub fn layout(&mut self, area: Rect, heights: Vec<i32>, revision: u64, t: &Theme) {
        let first = self.first();
        let changed = self.area != area || self.heights != heights || self.revision != revision;
        self.area = area;
        self.revision = revision;
        let paged = heights.len() > 1 && heights.iter().sum::<i32>() > area.h;
        let footer = if paged { t.px(44.) } else { 0 };
        self.list = Rect { h: (area.h - footer).max(0), ..area };
        self.slot = Rect::new(area.x, area.bottom() - footer, area.w, footer);
        self.ranges.clear();
        let (mut start, mut used) = (0, 0);
        for (i, h) in heights.iter().enumerate() {
            if used + h > self.list.h && i > start {
                self.ranges.push(start..i);
                start = i;
                used = 0;
            }
            used += h;
        }
        self.ranges.push(start..heights.len());
        self.heights = heights;
        self.collection.reconfigure(self.key, revision, 1, Bounds::Known(self.ranges.len()));
        if changed {
            self.show_first(first);
        }
    }
    pub fn footer_width(&mut self, area: Rect) {
        self.slot.x = area.x;
        self.slot.w = area.w;
    }
    pub fn rows(&self) -> Vec<(usize, Rect)> {
        let mut y = self.list.y;
        self.ranges[self.collection.displayed - 1]
            .clone()
            .filter_map(|i| {
                let r = Rect::new(self.list.x, y, self.list.w, self.heights[i]);
                y += r.h;
                // Never paint a partial record into the footer/navigation.
                (r.bottom() <= self.list.bottom()).then_some((i, r))
            })
            .collect()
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
                sans(cx.theme, 11., Weight::Regular).gray(INK2),
                self.list,
                HAlign::Left,
            );
        }
        if self.ranges.len() < 2 {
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
    pub fn draw_history(&mut self, screen: Rect, cx: &mut DrawCx, total: usize) {
        if self.ranges.len() > 1 {
            let t = cx.theme;
            cx.fill(Rect { h: t.hairline, ..self.slot }, LINE);
            let first = self.first();
            let end = self.rows().last().map_or(first, |(i, _)| i + 1);
            cx.line(
                &format!("Sessions {}–{end} of {total}", first + 1),
                sans(t, 10., Weight::Regular).gray(INK2),
                Rect { w: self.slot.w - t.px(120.), ..self.slot },
                HAlign::Left,
            );
        }
        self.draw(screen, cx);
    }
    fn row_fit_error(&self) -> bool {
        self.ranges[self.collection.displayed - 1].clone().any(|i| self.heights[i] > self.list.h)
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
    #[cfg(feature = "desktop")]
    pub fn capture(&self) -> serde_json::Value {
        serde_json::json!({"page":self.collection.displayed,"pages":self.ranges.len(),"first":self.first(),"list":rect_json(self.list),"expanded":self.collection.expanded,"counter":rect_json(self.widget.geometry.counter),"fit_error":self.widget.fit_error,"row_fit_error":self.row_fit_error()})
    }
}
