//! What the lookup card's online tabs choose with: a drop-down button, and
//! the list of choices that takes the card's place until one is picked.
use crate::{
    geom::Rect,
    gfx::{HAlign, Icon},
    platform::RefreshMode,
    ui::{
        gesture::Gesture,
        theme::{INK, INK_FILL, INK2, PAPER, Theme},
        widget::{DrawCx, Press, PressEvent},
        widgets::{Button, ButtonKind, List, ListEvent, Pager, Row},
    },
};

/// An outlined button with a label, a quiet note and a chevron.
#[derive(Default)]
pub struct DropDown {
    rect: Rect,
    press: Press,
}

impl DropDown {
    /// An empty rectangle hides it.
    pub fn place(&mut self, rect: Rect) {
        self.rect = rect;
    }

    pub fn rect(&self) -> Rect {
        self.rect
    }

    /// True when it was tapped (or long-pressed and released).
    pub fn on_gesture(&mut self, g: &Gesture) -> bool {
        matches!(self.press.on_gesture(g, self.rect), Some(PressEvent::Tap | PressEvent::LongPressEnd))
    }

    pub fn draw(&self, cx: &mut DrawCx, label: &str, note: &str) {
        let t = cx.theme;
        let r = self.rect;
        if r.is_empty() {
            return;
        }
        let (fg, quiet) = if self.press.is_down() {
            cx.canvas.fill_rounded_rect(r, t.radius, INK_FILL);
            cx.hint(r, RefreshMode::Fast);
            (PAPER, PAPER)
        } else {
            (INK, INK2)
        };
        let (pad, icon) = (t.px(16.), t.px(12.));
        let chevron = Rect::new(r.right() - pad - icon, r.y, icon, r.h);
        cx.icon(Icon::ChevronDown, chevron, icon, quiet);
        let mut right = chevron.x - t.mm(1.0);
        if !note.is_empty() {
            let note_style = t.small.gray(quiet);
            let note_w = (cx.text.width(note, note_style).ceil() as i32).min(r.w / 2);
            let note_rect = Rect::new(right - note_w, r.y, note_w + 1, r.h);
            cx.line(note, note_style, note_rect, HAlign::Right);
            right = note_rect.x - t.mm(1.0);
        }
        let left = r.x + pad;
        let label_rect = Rect::new(left, r.y, (right - left).max(0), r.h);
        let style = t.text(crate::ui::theme::TypeRole::Value).size(t.px_f32(12.));
        cx.line(label, style.gray(fg), label_rect, HAlign::Left);
    }
    pub fn draw_labeled(&self, cx: &mut DrawCx, label: &str, value: &str) {
        self.draw_labeled_with_inset(cx, label, value, 0);
    }
    pub fn draw_labeled_with_inset(&self, cx: &mut DrawCx, label: &str, value: &str, inset: i32) {
        let t = cx.theme;
        let r = self.rect.inset_xy(inset, 0);
        if self.rect.is_empty() {
            return;
        }
        let pressed = self.press.is_down();
        if pressed {
            cx.fill(self.rect, INK_FILL);
            cx.hint(self.rect, RefreshMode::Fast);
        }
        let ink = if pressed { PAPER } else { INK };
        let quiet = if pressed { PAPER } else { INK2 };
        let text = Rect { w: (r.w - t.px(14.)).max(1), ..r };
        cx.line(
            label,
            t.text(crate::ui::theme::TypeRole::Secondary).size(t.px_f32(10.)).gray(quiet),
            Rect { h: r.h / 2, ..text },
            HAlign::Left,
        );
        cx.line(
            value,
            t.text(crate::ui::theme::TypeRole::Value).size(t.px_f32(12.)).gray(ink),
            Rect { y: r.y + r.h / 2, h: r.h / 2, ..text },
            HAlign::Left,
        );
        cx.icon(Icon::ChevronDown, Rect::new(r.right() - t.px(12.), r.y, t.px(12.), r.h), t.px(12.), quiet);
    }
}

pub enum Chosen {
    /// Nothing: Back was tapped.
    Back,
    Row(usize),
}

/// Choices in a paged list, with Back below.
pub struct Chooser {
    list: List,
    pub(super) pager: Pager,
    back: Button,
    pub(super) navigation: super::pagination::Navigation,
    pub(super) screen: Rect,
    initial: bool,
    restore_first: Option<usize>,
}

impl Chooser {
    pub fn new(rows: Vec<Row>) -> Self {
        Self {
            list: List::new(
                rows.into_iter()
                    .map(|mut r| {
                        r.mark |= r.value.as_deref() == Some("Chosen");
                        r
                    })
                    .collect(),
            ),
            pager: Pager::new(1),
            back: Button::new("Back", ButtonKind::Secondary),
            navigation: Default::default(),
            screen: Rect::default(),
            initial: true,
            restore_first: None,
        }
    }

    pub fn place(&mut self, area: Rect, t: &Theme) {
        // Long lists of single lines are dense, so they take fewer pages.
        let row = t.px(44.);
        self.back.place_with_hit(Rect::default(), Rect::default());
        let full = area;
        self.list.place(full, row, 0);
        if self.list.paging().pages() > 1 {
            let pager = Rect::new(area.x, full.bottom() - t.px(44.), area.w, t.px(44.));
            self.pager.place(pager, t);
            self.list.place(Rect { h: pager.y - t.mm(1.0) - area.y, ..area }, row, 0);
        }
        if let Some(index) = self.restore_first.take() {
            self.list.page = index / self.list.paging().per_page;
        }
        if self.initial && !self.list.rows.is_empty() {
            if let Some(index) = self.list.rows.iter().position(|r| r.mark || r.value.as_deref() == Some("Chosen")) {
                self.list.page = index / self.list.paging().per_page;
            }
            self.initial = false;
        }
        self.pager.set(self.list.page, self.list.paging().pages());
    }

    #[cfg(feature = "desktop")]
    pub fn capture(&self) -> serde_json::Value {
        serde_json::json!({"body":[self.list.body_rect().x,self.list.body_rect().y,self.list.body_rect().w,self.list.body_rect().h],"page":self.pager.page,"pages":self.pager.pages,"rows":self.list.visible().map(|(i,r)|serde_json::json!({"index":i,"label":self.list.rows[i].label,"selected":self.list.rows[i].mark,"rect":[r.x,r.y,r.w,r.h]})).collect::<Vec<_>>(),"pagination":self.navigation.capture()})
    }
    pub(super) fn sync_page(&mut self) {
        self.list.page = self.pager.page;
    }
    pub(super) fn page(&self) -> usize {
        self.list.paging().range(self.list.page).start
    }
    pub(super) fn set_page(&mut self, first: usize) {
        self.restore_first = Some(first);
        self.initial = false;
    }
    pub fn on_key(&mut self, key: crate::platform::KeyAction) -> bool {
        if self.navigation.editing() {
            return false;
        }
        let Some(page) = self.pager.on_key(key) else { return false };
        self.list.page = page;
        true
    }

    pub fn on_gesture(
        &mut self,
        g: &Gesture,
        mode: crate::store::PaginationSwipe,
        cx: &mut crate::screens::EventCx,
    ) -> Option<Chosen> {
        if self.back.on_gesture(g) {
            return Some(Chosen::Back);
        }
        if self.navigation.gesture(g, &mut self.pager, self.list.body_rect(), self.screen, mode, cx) {
            self.list.cancel_press();
        }
        self.list.page = self.pager.page;
        match self.list.on_gesture(g) {
            Some(ListEvent::Tapped(i)) => Some(Chosen::Row(i)),
            _ => None,
        }
    }

    pub fn tick(&mut self, now: std::time::Instant) -> bool {
        let moved = self.navigation.tick(&mut self.pager, now);
        self.list.page = self.pager.page;
        moved
    }
    pub fn draw(&mut self, cx: &mut DrawCx) {
        self.list.draw_lookup(cx);
        self.navigation.draw(&self.pager, self.pager.rect(), self.screen, cx);
        self.back.draw(cx);
    }
}

#[cfg(test)]
impl Chooser {
    pub fn rows(&self) -> &[Row] {
        &self.list.rows
    }

    /// The middle of the visible row `i`.
    pub fn row_point(&self, i: usize) -> crate::geom::Point {
        self.list.row_rect(i).center()
    }

    /// The visible rows and the buttons.
    pub fn targets(&self) -> Vec<Rect> {
        let rows = self.list.paging().range(self.list.page).len();
        let mut targets: Vec<Rect> = (0..rows).map(|i| self.list.row_rect(i)).collect();
        if self.pager.visible() {
            targets.push(self.pager.rect());
        }
        if !self.back.rect().is_empty() {
            targets.push(self.back.rect());
        }
        targets
    }
}
