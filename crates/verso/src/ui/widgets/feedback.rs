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

/// Center a settled empty result in the space left by its host's navigation
/// and actions. Keep the reason visible even if the optional next step wraps.
pub fn empty(cx: &mut DrawCx, area: Rect, title: &str, next: Option<&str>) {
    use crate::gfx::Weight;
    use crate::ui::theme::{INK2, TypeRole};

    let t = cx.theme;
    let heading = t.reference_text(TypeRole::Body).weight(Weight::SemiBold);
    let Some(next) = next else {
        cx.paragraph(title, heading, area, HAlign::Center);
        return;
    };
    let detail = t.reference_text(TypeRole::Secondary).gray(INK2);
    let title_h = cx.text.measure(title, heading, Some(area.w as f32)).1.ceil() as i32;
    let next_h = cx.text.measure(next, detail, Some(area.w as f32)).1.ceil() as i32;
    let gap = t.px(4.);
    let group = area.center_box(area.w, (title_h + gap + next_h).min(area.h));
    let (top, rest) = group.split_top(title_h.min(group.h));
    cx.paragraph(title, heading, top, HAlign::Center);
    if rest.h > gap {
        cx.paragraph(next, detail, rest.split_top(gap).1, HAlign::Center);
    }
}

/// Static 18.2 chip, positioned within an existing allocation by its owner.
pub fn processing(cx: &mut DrawCx, message: &str, area: Rect, trailing: bool) -> Option<Rect> {
    use crate::ui::theme::{INK, PAPER, TypeRole};
    let t = cx.theme.with_reference(crate::ui::layout::ReferenceViewport::new(cx.bounds()));
    let style = t.reference_text(TypeRole::Metadata).weight(crate::gfx::Weight::Medium).leading(1.0);
    let w = cx.text.width(message, style).ceil() as i32 + t.px(16.);
    let h = t.px(20.);
    let r = Rect::new(if trailing { area.right() - w } else { area.center().x - w / 2 }, area.center().y - h / 2, w, h);
    if !area.contains_rect(&r) {
        return None;
    }
    let label = Feedback::measured(message, style, r.inset_xy(t.px(8.), 0), cx.text)?;
    cx.canvas.fill_rounded_rect(r, t.px_f32(3.), PAPER);
    cx.canvas.stroke_rounded_rect(r, t.px_f32(3.), t.hairline as f32, INK);
    label.draw(cx);
    Some(r)
}

/// 18.6 uses only exposed page space at the active panel's trailing boundary.
pub fn preview(cx: &mut DrawCx, message: &str, screen: Rect, panel: Rect) -> bool {
    let t = cx.theme.with_reference(crate::ui::layout::ReferenceViewport::new(screen));
    let exposed = if panel.x > screen.x {
        Rect::new(screen.x, screen.y, panel.x - screen.x, screen.h)
    } else {
        Rect::new(screen.x, screen.y, screen.w, panel.y - screen.y)
    };
    let area = Rect::new(exposed.x + t.px(16.), exposed.bottom() - t.px(28.), exposed.w - t.px(32.), t.px(20.));
    processing(cx, message, area, true).is_some()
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

#[cfg(test)]
mod processing_tests {
    use super::*;
    use crate::gfx::{Canvas, IconRenderer};
    use crate::ui::theme::{PAPER, Theme};
    #[test]
    fn preview_uses_exposed_page_without_resizing_panel_or_allocating_input() {
        let mut text = TextRenderer::new();
        for literata in [false, true] {
            if literata {
                let p =
                    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts/Literata-Regular.ttf");
                assert!(text.set_ui_font(Some(("Literata", &p))));
            }
            for (w, h) in [(1236_i32, 1648_i32), (1648, 1236)] {
                for dark in [false, true] {
                    let screen = Rect::new(0, 0, w, h);
                    let theme = Theme::for_dpi(300).with_reference(crate::ui::layout::ReferenceViewport::new(screen));
                    let panel = if w > h {
                        Rect::new(theme.px(192.), 0, theme.px(288.), h)
                    } else {
                        Rect::new(0, theme.px(234.), w, h - theme.px(234.))
                    };
                    let mut canvas = Canvas::new(w as u32, h as u32);
                    canvas.set_dark(dark);
                    canvas.fill(PAPER);
                    canvas.fill_rect(panel, 200);
                    let (mut icons, mut hints) = (IconRenderer::default(), vec![]);
                    let before = canvas.gray_data().to_vec();
                    let mut cx = DrawCx::new(&mut canvas, &mut text, &mut icons, &theme, &mut hints);
                    assert!(preview(&mut cx, "Updating preview…", screen, panel));
                    for y in panel.y..panel.bottom() {
                        for x in panel.x..panel.right() {
                            let i = (y * w + x) as usize;
                            assert_eq!(before[i], cx.canvas.gray_data()[i], "active panel pixels stay unchanged");
                        }
                    }
                    if let Ok(dir) = std::env::var("VERSO_FEEDBACK_EVIDENCE") {
                        crate::gfx::save_gray_png(
                            &std::path::Path::new(&dir).join(format!("preview-{literata}-{w}-{dark}.png")),
                            w as u32,
                            h as u32,
                            cx.canvas.gray_data(),
                        )
                        .unwrap();
                    }
                    assert!(hints.is_empty());
                }
            }
        }
    }
}
