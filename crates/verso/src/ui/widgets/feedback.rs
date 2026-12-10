//! Static, measured feedback for adopted panels. The feature owns pending,
//! failed and retry state; this presentation has no timer, input or service.
//! A failed fit is reported to its owner, never clipped or resized to fit.

use crate::geom::Rect;
use crate::gfx::{HAlign, TextRenderer, TextStyle};
use crate::ui::widget::DrawCx;

pub struct Feedback {
    label: String,
    style: TextStyle,
    rect: Rect,
}

impl Feedback {
    pub fn measured(label: impl Into<String>, style: TextStyle, rect: Rect, text: &mut TextRenderer) -> Option<Self> {
        if rect.is_empty() {
            return None;
        }
        let label = label.into();
        let (_, height) = text.measure(&label, style, Some(rect.w as f32));
        if text.longest_word(&label, style) > rect.w as f32 || height > rect.h as f32 {
            return None;
        }
        Some(Self { label, style, rect })
    }

    pub fn draw(&self, cx: &mut DrawCx) {
        cx.paragraph(&self.label, self.style, self.rect, HAlign::Left);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::theme::{Theme, TypeRole};
    #[test]
    fn feedback_refuses_unreadable_width_or_height_at_the_intended_type_size() {
        let mut text = TextRenderer::new();
        let style = Theme::for_dpi(167).text(TypeRole::Body);
        assert!(Feedback::measured("Retrying save…", style, Rect::new(0, 0, 500, 100), &mut text).is_some());
        assert!(Feedback::measured("Retrying save…", style, Rect::new(0, 0, 5, 100), &mut text).is_none());
        assert!(Feedback::measured("Retrying save…", style, Rect::new(0, 0, 500, 1), &mut text).is_none());
    }
}
