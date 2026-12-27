//! Measured whole-row outline pages. This is presentation geometry only;
//! Contents retains the shared collection controller and document destinations.
use crate::{
    geom::Rect,
    gfx::{Family, HAlign, Icon, TextRenderer, Weight},
    ui::{
        gesture::Gesture,
        theme::{DIVIDER, INK, INK2, ROW, RULE, Theme, TypeRole},
        widget::{DrawCx, Press, PressEvent},
        widgets::{ListEvent, Row, list::Lead},
    },
};
use std::ops::Range;

pub(super) struct Rows {
    pub rows: Vec<Row>,
    pub page: usize,
    pub slot: i32,
    pub depths: Vec<usize>,
    pub destinations: Vec<bool>,
    rect: Rect,
    pad: i32,
    heights: Vec<i32>,
    cache: std::collections::BTreeMap<(String, Option<String>, i32, bool, bool), i32>,
    breaks: Vec<usize>,
    press: Press,
    pressed: Option<usize>,
}
pub(super) struct Pages<'a> {
    breaks: &'a [usize],
    len: usize,
}
impl Pages<'_> {
    pub fn pages(&self) -> usize {
        self.breaks.len().max(1)
    }
    pub fn clamp(&self, p: usize) -> usize {
        p.min(self.pages() - 1)
    }
    pub fn range(&self, p: usize) -> Range<usize> {
        let p = self.clamp(p);
        self.breaks.get(p).copied().unwrap_or(0)..self.breaks.get(p + 1).copied().unwrap_or(self.len)
    }
    pub fn page_of(&self, i: usize) -> usize {
        self.breaks.partition_point(|&b| b <= i).saturating_sub(1)
    }
}
impl Rows {
    pub fn body_rect(&self) -> Rect {
        self.rect
    }
    pub fn new(rows: Vec<Row>) -> Self {
        Self {
            rows,
            page: 0,
            slot: 0,
            depths: vec![],
            destinations: vec![],
            rect: Rect::default(),
            pad: 0,
            heights: vec![],
            cache: Default::default(),
            breaks: vec![0],
            press: Press::default(),
            pressed: None,
        }
    }
    pub fn place(&mut self, r: Rect, _h: i32, pad: i32) {
        self.rect = r;
        self.pad = pad;
    }
    pub fn paging(&self) -> Pages<'_> {
        Pages { breaks: &self.breaks, len: self.rows.len() }
    }
    pub fn measure(&mut self, text: &mut TextRenderer, t: &Theme) {
        self.heights = self
            .rows
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let extra = self.depths.get(i).copied().unwrap_or(0).saturating_sub(3) as i32 * t.px(4.);
                let w = (self.rect.w - 2 * self.pad - r.indent - self.slot - t.px(64.) - extra).max(t.px(18.));
                let style = t
                    .text(TypeRole::Body)
                    .family(if matches!(r.lead, Lead::Disclosure(_)) { Family::Sans } else { Family::Serif })
                    .leading(18. / 13.)
                    .weight(if r.bold || r.mark { Weight::SemiBold } else { Weight::Regular });
                let h = text.measure(&r.label, style, Some(w as f32)).1.ceil() as i32;
                (h.min(t.px(72.)) + t.px(16.) + if r.sub.is_some() { t.px(18.) } else { 0 }).max(t.control_target())
            })
            .collect();
        for (row, &height) in self.rows.iter().zip(&self.heights) {
            self.cache.insert((row.label.clone(), row.sub.clone(), row.indent, row.bold, row.mark), height);
        }
        self.partition();
    }
    pub fn prepare(&mut self, t: &Theme) {
        self.heights = self
            .rows
            .iter()
            .map(|r| {
                self.cache
                    .get(&(r.label.clone(), r.sub.clone(), r.indent, r.bold, r.mark))
                    .copied()
                    .unwrap_or(t.control_target() + if r.sub.is_some() { t.px(18.) } else { 0 })
            })
            .collect();
        self.partition();
    }
    fn partition(&mut self) {
        self.breaks = vec![0];
        let mut used = 0;
        for (i, &h) in self.heights.iter().enumerate() {
            if used + h > self.rect.h && used > 0 {
                self.breaks.push(i);
                used = 0;
            }
            used += h;
        }
        self.page = self.paging().clamp(self.page);
        self.press = Press::default();
        self.pressed = None;
    }
    pub fn visible(&self) -> Vec<(usize, Rect)> {
        let range = self.paging().range(self.page);
        let mut y = self.rect.y;
        range
            .map(|i| {
                let h = self.heights.get(i).copied().unwrap_or(1);
                let r = Rect::new(self.rect.x, y, self.rect.w, h);
                y += h;
                (i, r)
            })
            .collect()
    }
    #[cfg(test)]
    pub fn row_rect(&self, k: usize) -> Rect {
        self.visible().get(k).map(|(_, r)| *r).unwrap_or_default()
    }
    pub fn on_gesture(&mut self, g: &Gesture) -> Option<ListEvent> {
        if let Gesture::Down(p) = g {
            self.pressed = self.visible().iter().find(|(_, r)| r.contains(*p)).map(|(i, _)| *i);
        }
        let i = self.pressed?;
        let area = self.visible().iter().find(|(j, _)| *j == i).map(|(_, r)| *r).unwrap_or_default();
        let event = self.press.on_gesture(g, area);
        if !self.press.is_down() {
            self.pressed = None;
        }
        match event {
            Some(PressEvent::Tap) => Some(ListEvent::Tapped(i)),
            Some(PressEvent::LongPress) => Some(ListEvent::LongPressed(i)),
            _ => None,
        }
    }
    pub fn visual_state(&self) -> (usize, Option<usize>, bool) {
        (self.page, self.pressed, self.press.is_down())
    }
    pub fn draw(&self, cx: &mut DrawCx) {
        let t = cx.theme;
        for (i, r) in self.visible() {
            let row = &self.rows[i];
            if row.mark {
                cx.fill(r, ROW);
                cx.fill(Rect::new(r.x, r.y, t.px(3.), r.h), INK);
            }
            let x = r.x + self.pad + row.indent;
            let extra = self.depths.get(i).copied().unwrap_or(0).saturating_sub(3);
            for n in 0..extra {
                let dot = Rect::new(x + self.slot + n as i32 * t.px(4.), r.y + t.px(18.), t.px(2.), t.px(2.));
                cx.canvas.fill_rounded_rect(dot, t.px_f32(1.), INK2);
            }
            let x = x + extra as i32 * t.px(4.);
            let mut body = Rect::new(
                x + self.slot,
                r.y + t.px(8.),
                r.w - self.pad * 2 - row.indent - self.slot - t.px(64.) - extra as i32 * t.px(4.),
                r.h - t.px(16.),
            );
            if let Lead::Disclosure(on) = row.lead {
                cx.icon(
                    if on { Icon::TocExpanded } else { Icon::TocCollapsed },
                    Rect::new(x, r.y, self.slot, t.control_target()),
                    t.px(9.),
                    if on { INK } else { INK2 },
                );
            }
            let style = t
                .text(TypeRole::Body)
                .family(if matches!(row.lead, Lead::Disclosure(_)) { Family::Sans } else { Family::Serif })
                .leading(18. / 13.)
                .weight(if row.bold || row.mark { Weight::SemiBold } else { Weight::Regular });
            let starts = cx.text.line_starts(&row.label, style, body.w);
            let count = starts.len().min(4);
            body.y = r.y + (r.h - count as i32 * t.px(18.) - if row.sub.is_some() { t.px(18.) } else { 0 }) / 2;
            if starts.len() > 4 {
                cx.text.draw_wrapped(cx.canvas, &row.label, style, body.w, 0..3, body);
                cx.line(
                    &row.label[starts[3]..],
                    style,
                    Rect::new(body.x, body.y + t.px(54.), body.w, t.px(18.)),
                    HAlign::Left,
                );
            } else {
                cx.text.draw_wrapped(cx.canvas, &row.label, style, body.w, 0..count, body);
            }
            if let Some(sub) = &row.sub {
                cx.line(
                    sub,
                    t.text(TypeRole::Metadata),
                    Rect::new(body.x, body.y + count as i32 * t.px(18.), body.w, t.px(18.)),
                    HAlign::Left,
                );
            }
            let jump = matches!(row.lead, Lead::Disclosure(_)) && self.destinations.get(i) == Some(&true);
            if row.value.is_some() || jump {
                let value = row.value.as_deref().unwrap_or("");
                let parent = matches!(row.lead, Lead::Disclosure(_));
                let trailing = Rect::new(r.right() - t.px(64.), r.y, t.px(64.), r.h);
                let style = t.text(TypeRole::Metadata).size(t.px_f32(12.));
                if parent && jump {
                    let style = style.gray(INK).weight(Weight::Medium);
                    let value_w = cx.text.width(value, style).ceil() as i32;
                    let arrow =
                        Rect::new(trailing.right() - self.pad - value_w - t.px(15.), body.y, t.px(11.), t.px(18.));
                    cx.fill(Rect::new(trailing.x, body.y - t.px(2.), t.hairline, t.px(22.)), DIVIDER);
                    cx.icon(Icon::PanelArrowRight, arrow, t.px(11.), INK);
                    cx.line(
                        value,
                        style,
                        Rect::new(arrow.right() + t.px(4.), body.y, value_w, t.px(18.)),
                        HAlign::Right,
                    );
                } else {
                    cx.line(
                        value,
                        style
                            .weight(if row.mark && row.sub.is_none() { Weight::SemiBold } else { Weight::Regular })
                            .gray(if row.mark && row.sub.is_none() { INK } else { INK2 }),
                        Rect::new(trailing.x, body.y, trailing.w - self.pad, t.px(18.)),
                        HAlign::Right,
                    );
                }
            }
            cx.hline(r.bottom() - t.hairline, r.x, r.right(), t.hairline, RULE);
        }
    }
}
