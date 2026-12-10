//! Desktop-only review compositions using the production collection widget.
//! Contents mode is the real in-memory collection, with isolated generated TOC
//! entries; the other modes expose frozen variants without service simulation.
use super::contents::{Contents, ContentsEvent};
use crate::document::{PageMap, PageNumbering, Position, TocEntry};
use crate::geom::Rect;
use crate::gfx::{HAlign, TextRenderer};
use crate::page_layout::PageNumbers;
use crate::screens::{Action, EventCx, Screen};
use crate::ui::gesture::Gesture;
use crate::ui::layout::ReferenceViewport;
use crate::ui::theme::{PAPER, SECONDARY, Theme, TypeRole};
use crate::ui::widget::DrawCx;
use crate::ui::widgets::pager::collection::{Bounds, Collection, Navigation};
use crate::ui::widgets::pager::universal::{Intent, Placement, UniversalPagination, Variant};

pub struct PaginationReview {
    bounds: Rect,
    mode: String,
    theme: Option<Theme>,
    rows: Vec<(String, Rect, Collection, UniversalPagination)>,
    contents: Option<Contents>,
}
impl PaginationReview {
    pub fn new(bounds: Rect, mode: &str) -> Self {
        Self { bounds, mode: mode.into(), theme: None, rows: Vec::new(), contents: None }
    }
    fn prepare(&mut self, base: &Theme, text: &mut TextRenderer) {
        let v = ReferenceViewport::new(self.bounds);
        let t = base.with_reference(v);
        if self.mode == "pagination-contents" {
            let toc: Vec<_> = (0..120)
                .map(|i| TocEntry {
                    title: format!("Chapter {}", i + 1),
                    level: 1,
                    page: i,
                    position: Position(format!("chapter-{i}")),
                    y: None,
                })
                .collect();
            let map = PageMap::default();
            let numbering =
                PageNumbering { map: &map, mode: PageNumbers::Screen, hidden: crate::reader::hidden::Hidden::none() };
            self.contents = Some(Contents::new(base, self.bounds, &toc, numbering, 0, 120, false, None, None));
        } else if self.mode == "pagination-collapsed" {
            let cases = [
                ("Hidden · 0 / 1", Bounds::Known(1), 1, Variant::Standard),
                ("Two pages", Bounds::Known(2), 1, Variant::Standard),
                ("Three pages", Bounds::Known(3), 2, Variant::Standard),
                ("Numerical", Bounds::Known(68), 12, Variant::Standard),
                ("Three digits", Bounds::Known(999), 999, Variant::Standard),
                ("Four digits", Bounds::Known(1200), 1000, Variant::Standard),
                ("Unknown · no next", Bounds::Unknown { available: 12 }, 12, Variant::Standard),
                ("Compact", Bounds::Known(5), 1, Variant::Compact),
                ("Centered empty shelf", Bounds::Known(5), 1, Variant::Compact),
                ("Passive numerical", Bounds::Known(3), 2, Variant::PassiveNumeric),
            ];
            for (i, (label, bounds, page, variant)) in cases.into_iter().enumerate() {
                let c = Collection::new(i as u64, 6, bounds, page);
                let mut p = UniversalPagination::new(variant);
                let owner = v.rect(0., i as f32 * 44., v.logical_width as f32, 44.);
                p.place(Placement { owner, parent: self.bounds, screen: self.bounds, centered: i == 8 }, &c, &t, text);
                self.rows.push((label.into(), owner, c, p));
            }
        } else {
            let keyboard = self.mode == "pagination-keyboard";
            let cases = if keyboard {
                vec![(v.logical_width as f32, 1200, 1000, 12, "UP02 · exact entry")]
            } else {
                vec![
                    (480., 68, 47, 12, "26B.2 · full width"),
                    (288., 68, 47, 12, "26B.10 · narrow owner"),
                    (264., 68, 47, 12, "UP01 · bar-only parent fallback"),
                ]
            };
            for (i, (width, total, page, origin, label)) in cases.into_iter().enumerate() {
                let mut c = Collection::new(i as u64, 6, Bounds::Known(total), origin);
                c.open();
                if let Some(ticket) = c.navigate(Navigation::Page(page)) {
                    c.accept(ticket);
                }
                let mut p = UniversalPagination::default();
                if keyboard {
                    let draft = crate::ui::widgets::text_field::EditState {
                        value: "1000".into(),
                        cursor: 4,
                        ..Default::default()
                    };
                    p.restore_draft(&Some(draft), &c, self.bounds, &t);
                }
                let bottom = if keyboard { v.logical_height as f32 } else { (i + 1) as f32 * 112. };
                let owner = v.rect(v.logical_width as f32 - width, 0., width, bottom);
                let parent = v.rect(0., 0., v.logical_width as f32, bottom);
                p.place(Placement { owner, parent, screen: self.bounds, centered: false }, &c, &t, text);
                self.rows.push((
                    label.into(),
                    v.rect(8., if keyboard { 8. } else { i as f32 * 112. }, v.logical_width as f32 - 16., 18.),
                    c,
                    p,
                ));
            }
        }
        self.theme = Some(t);
    }
    fn intent(c: &mut Collection, p: &mut UniversalPagination, intent: Intent, cx: &mut EventCx) {
        match intent {
            Intent::Open => c.open(),
            Intent::Collapse => c.collapse(),
            Intent::Navigate(action) => {
                if let Some(ticket) = c.navigate(action) {
                    c.accept(ticket);
                }
            }
            Intent::Slide(page) => c.slide(page, cx.now),
            Intent::Invalid(message) => cx.toast(message, None),
            Intent::Consumed => {}
        }
        if !c.expanded {
            p.cancel_edit();
        }
        cx.redraw();
    }
}
impl Screen for PaginationReview {
    fn draw(&mut self, cx: &mut DrawCx) {
        if self.theme.is_none() {
            self.prepare(cx.theme, cx.text);
        }
        if let Some(contents) = &mut self.contents {
            contents.draw(cx);
            return;
        }
        let t = self.theme.as_ref().unwrap();
        let mut hints = Vec::new();
        let mut local = DrawCx::new(cx.canvas, cx.text, cx.icons, t, &mut hints);
        local.canvas.fill(PAPER);
        for (label, area, c, p) in &mut self.rows {
            if self.mode == "pagination-collapsed" {
                local.line(
                    label,
                    t.text(TypeRole::Body).size(t.px_f32(11.)).gray(SECONDARY),
                    area.inset_xy(t.px(8.), 0),
                    HAlign::Left,
                );
            } else {
                local.line(label, t.text(TypeRole::Body).size(t.px_f32(11.)).gray(SECONDARY), *area, HAlign::Left);
            }
            let geo = p.geometry;
            let owner = if self.mode == "pagination-collapsed" {
                area.inset_xy(t.px(6.0), 0)
            } else {
                let width = if label.starts_with("26B.10") {
                    288.
                } else if label.starts_with("UP01") {
                    264.
                } else {
                    ReferenceViewport::new(self.bounds).logical_width as f32
                };
                Rect::new(
                    self.bounds.right() - t.px(width),
                    self.bounds.y,
                    t.px(width),
                    if self.mode == "pagination-keyboard" { self.bounds.h } else { geo.bar.bottom() },
                )
            };
            let parent = Rect { x: self.bounds.x, w: self.bounds.w, ..owner };
            p.place(
                Placement { owner, parent, screen: self.bounds, centered: label == "Centered empty shelf" },
                c,
                t,
                local.text,
            );
            p.draw(&mut local, c);
        }
        for hint in hints {
            cx.hint(hint.rect, hint.mode);
        }
    }
    fn on_gesture(&mut self, g: Gesture, cx: &mut EventCx) -> Action {
        if let Some(contents) = &mut self.contents {
            if let Some(ContentsEvent::PaginationError(message)) = contents.on_gesture(&g, cx.theme) {
                cx.toast(message, None);
            }
            cx.redraw();
            return Action::None;
        }
        let Some(t) = &self.theme else { return Action::None };
        for (_, _, c, p) in &mut self.rows {
            if let Some(intent) = p.on_gesture(&g, c, self.bounds, t) {
                Self::intent(c, p, intent, cx);
                break;
            }
        }
        Action::None
    }
    fn on_key(&mut self, key: crate::platform::KeyAction, cx: &mut EventCx) -> Action {
        if let Some(contents) = &mut self.contents
            && contents.on_key(key)
        {
            cx.redraw();
        }
        Action::None
    }
    fn deadline(&self) -> Option<std::time::Instant> {
        self.contents
            .as_ref()
            .and_then(Contents::deadline)
            .or_else(|| self.rows.iter().filter_map(|(_, _, c, _)| c.deadline()).min())
    }
    fn on_tick(&mut self, cx: &mut EventCx) -> Action {
        if let Some(contents) = &mut self.contents
            && contents.on_tick(cx.now)
        {
            cx.redraw();
        }
        for (_, _, c, _) in &mut self.rows {
            if let Some(ticket) = c.on_tick(cx.now) {
                c.accept(ticket);
                cx.redraw();
            }
        }
        Action::None
    }
}
