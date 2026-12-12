//! Fullscreen synopsis using the existing bounded HTML-to-styled-text support
//! and Universal Pagination. No source paths or arbitrary CSS reach rendering.
use super::*;
use crate::screens::paged_text::PagedText;
use crate::ui::layout::ReferenceViewport;
use crate::ui::theme::TypeRole;
use crate::ui::widgets::pager::{
    collection::{Bounds, Collection, Navigation},
    gesture::{Outcome, PaginationGesture},
    universal::{Intent, Placement, UniversalPagination, Variant},
};
pub(super) struct Synopsis {
    pub sheet: Sheet,
    pub text: PagedText,
    theme: Theme,
    screen: Rect,
    body: Rect,
    collection: Collection,
    pagination: UniversalPagination,
    gesture: PaginationGesture,
    pub swipe: crate::store::PaginationSwipe,
}
impl Synopsis {
    pub fn new(base: &Theme, screen: Rect, html: &str) -> Self {
        let v = ReferenceViewport::new(screen);
        let t = base.with_reference(v);
        let mut blocks: Vec<_> =
            crate::screens::dictionary::styled_blocks(&crate::dictionary::html_blocks(html), &t).collect();
        for block in &mut blocks {
            match block {
                crate::gfx::StyledBlock::Paragraph(p) => {
                    p.base = t.text(TypeRole::Body).family(Family::Serif).size(t.px_f32(16.)).leading(1.55);
                    p.indent = p.indent.min(t.px_f32(24.));
                }
                crate::gfx::StyledBlock::Gap(gap) => *gap = t.px_f32(16.),
                _ => {}
            }
        }
        let mut text = PagedText::new(blocks, "synopsis");
        text.pager.reference = true;
        let body = v.rect(16., 61., v.logical_width as f32 - 32., v.logical_height as f32 - 77.);
        text.place(body, &t);
        let sheet = Sheet::fullscreen("Synopsis", false, screen, &t, &mut crate::gfx::TextRenderer::new())
            .expect("Synopsis header fits");
        Self {
            sheet,
            text,
            theme: t,
            screen,
            body,
            collection: Collection::new(0x53594e4f, 1, Bounds::Known(1), 1),
            pagination: UniversalPagination::new(Variant::PassiveNumeric),
            gesture: PaginationGesture::default(),
            swipe: crate::store::PaginationSwipe::Both,
        }
    }
    pub fn visual_state(&self) -> (bool, (usize, usize, bool, bool, bool)) {
        (self.sheet.is_pressed(), self.text.visual_state())
    }
    pub fn on_gesture(&mut self, g: &Gesture) -> Option<()> {
        if self.sheet.on_gesture(g) {
            return Some(());
        }
        let action = if let Some(intent) = self.pagination.on_gesture(g, &self.collection, self.screen, &self.theme) {
            self.gesture.cancel();
            match intent {
                Intent::Navigate(action) => Some(action),
                _ => None,
            }
        } else {
            match self.gesture.on_gesture(g, self.collection.gesture_owner(self.body), self.swipe) {
                Outcome::Navigate(step) => Some(step.into()),
                _ => None,
            }
        };
        if let Some(action) = action {
            self.navigate(action);
        }
        None
    }
    fn navigate(&mut self, action: Navigation) -> bool {
        if let Some(ticket) = self.collection.navigate(action) {
            self.collection.accept(ticket);
            self.text.pager.page = self.collection.displayed - 1;
            return true;
        }
        false
    }
    pub fn on_key(&mut self, key: crate::platform::KeyAction) -> bool {
        self.navigate(if key.step() > 0 { Navigation::Next } else { Navigation::Previous })
    }
    pub fn draw(&mut self, cx: &mut DrawCx) {
        self.text.lay_out(cx.text);
        self.collection.reconfigure(0x53594e4f, 0, 1, Bounds::Known(self.text.pager.pages));
        let t = &self.theme;
        let mut hints = Vec::new();
        let mut local = DrawCx::new(cx.canvas, cx.text, cx.icons, t, &mut hints);
        self.sheet.draw(&mut local);
        self.text.draw_content(&mut local);
        let footer = Rect::new(self.body.x, self.body.bottom() - t.px(44.), self.body.w, t.px(44.));
        self.pagination.place(
            Placement { owner: footer, parent: self.screen, screen: self.screen, centered: false },
            &self.collection,
            t,
            local.text,
        );
        self.pagination.draw(&mut local, &self.collection);
        for h in hints {
            cx.hint(h.rect, h.mode);
        }
    }
}
