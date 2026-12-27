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
    pub fn new(base: &Theme, screen: Rect, html: &str, title: &str) -> Self {
        let v = ReferenceViewport::new(screen);
        let t = base.with_reference(v);
        let parsed = synopsis_blocks(html, title);
        let mut blocks: Vec<_> = crate::screens::dictionary::styled_blocks(&parsed, &t).collect();
        for (index, block) in blocks.iter_mut().enumerate() {
            match block {
                crate::gfx::StyledBlock::Paragraph(p) => {
                    p.base = t.text(TypeRole::Body).family(Family::Serif).size(t.px_f32(16.)).leading(1.55);
                    if index == 0 && parsed.first().is_some_and(|b| b.kind == crate::dictionary::BlockKind::Heading) {
                        p.base = t.text(TypeRole::BookTitle).size(t.px_f32(22.)).leading(24. / 22.);
                    }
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
        let footer = Rect::new(self.body.x, self.body.bottom() - t.control_target(), self.body.w, t.control_target());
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

fn synopsis_blocks(html: &str, title: &str) -> Vec<crate::dictionary::Block> {
    let mut parsed = crate::dictionary::html_blocks(html);
    let normalized = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let title_key = normalized(title);
    let begins = parsed.iter().find(|b| !b.text.trim().is_empty()).is_some_and(|b| {
        let first = normalized(&b.text);
        first == title_key || first.strip_prefix(&title_key).is_some_and(|rest| rest.starts_with(char::is_whitespace))
    });
    if !title_key.is_empty() && !begins {
        let mut heading = crate::dictionary::Block::plain(title);
        heading.kind = crate::dictionary::BlockKind::Heading;
        parsed.insert(0, heading);
        let mut gap = crate::dictionary::Block::plain("");
        gap.kind = crate::dictionary::BlockKind::Gap;
        parsed.insert(1, gap);
    }
    parsed
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn heading_is_measured_once_and_source_runs_remain_intact() {
        let source = "<p><strong>Opening words<br/>Next line</strong><br/>New York Times<strong>best-selling author</strong></p><p>Later paragraph</p>";
        let blocks = synopsis_blocks(source, "Authoritative title");
        assert_eq!(blocks[0].kind, crate::dictionary::BlockKind::Heading);
        assert_eq!(blocks[0].text, "Authoritative title");
        assert!(blocks.iter().any(|b| b.text.contains("Timesbest-selling")));
        assert!(
            blocks.iter().any(|b| b.text == "Opening words"
                && b.spans.iter().any(|s| s.style.contains(crate::dictionary::Style::BOLD)))
        );
        assert!(blocks.iter().any(|b| b.text == "Next line"));
        assert!(blocks.iter().any(|b| b.text == "Later paragraph"));
        let spaced = synopsis_blocks("<p>Times <strong>best-selling</strong> author</p>", "Title");
        assert!(spaced.iter().any(|b| b.text == "Times best-selling author"));
        let same = synopsis_blocks("<h2>Authoritative title</h2><p>Preserved</p>", "Authoritative title");
        assert_eq!(same.iter().filter(|b| b.text == "Authoritative title").count(), 1);
    }
}
