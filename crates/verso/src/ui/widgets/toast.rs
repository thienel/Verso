//! Measured transient notice. App owns replacement, expiry and dismissal;
//! presentation never changes viewport allocation or operation state.

use std::time::{Duration, Instant};

use crate::geom::Rect;
use crate::gfx::{HAlign, Icon};
use crate::ui::theme::{INK, PAPER, TypeRole};
use crate::ui::widget::DrawCx;

/// An opaque comparison token; never log payloads or copy sensitive drafts.
/// Feature owners supply only their existing non-sensitive identity/revisions.
pub(crate) fn context(value: impl std::hash::Hash) -> u64 {
    use std::hash::Hasher;
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    value.hash(&mut hash);
    hash.finish()
}

pub const TOAST_TIME: Duration = Duration::from_millis(2500);

pub struct Toast {
    pub text: String,
    pub icon: Option<Icon>,
    pub until: Instant,
    image_viewport: bool,
    // None is a confirmed receipt (or an independently owned terminal result).
    // EventCx ordinary messages are bound by App after their producer returns.
    pub(crate) contextual: bool,
    pub(crate) origin: Option<(usize, u64, u64)>,
}

impl Toast {
    pub fn new(text: impl Into<String>, icon: Option<Icon>, now: Instant) -> Self {
        Self {
            text: text.into(),
            icon,
            until: now + TOAST_TIME,
            image_viewport: false,
            contextual: false,
            origin: None,
        }
    }

    /// Reuses the application notice owner inside an overlay's image viewport.
    pub fn in_image_viewport(&mut self) {
        self.image_viewport = true;
    }

    /// Draw inside the active owner's available region. Image Viewer retains
    /// its approved viewport exception, independent of ordinary placement.
    pub fn draw_in(&self, cx: &mut DrawCx, available: Rect) -> Rect {
        let t = cx.theme.with_reference(crate::ui::layout::ReferenceViewport::new(cx.bounds()));
        let area = if self.image_viewport {
            let screen = cx.bounds();
            if screen.w > screen.h {
                Rect { w: screen.w - t.px(76.), ..screen }
            } else {
                Rect { h: screen.h - t.px(56.), ..screen }
            }
        } else {
            available
        };
        self.render(cx, area, area.bottom() - t.px(16.))
    }

    pub fn draw_above(&self, cx: &mut DrawCx, bottom: i32) -> Rect {
        self.render(cx, cx.bounds(), bottom)
    }

    fn render(&self, cx: &mut DrawCx, area: Rect, bottom: i32) -> Rect {
        let t = cx.theme.with_reference(crate::ui::layout::ReferenceViewport::new(cx.bounds()));
        let style = t.text(TypeRole::Label).size(t.px_f32(12.)).weight(crate::gfx::Weight::Medium);
        let pad = t.px(12.);
        let icon = if self.icon.is_some() { t.px(12. + 8.) } else { 0 };
        let max_text = (area.w - t.px(32.) - pad * 2 - icon).max(1);
        let mut text_w = (cx.text.width(&self.text, style).ceil() as i32).min(max_text);
        let (_, mut text_h) = cx.text.measure(&self.text, style, Some(text_w as f32));
        if text_h.ceil() as i32 + t.px(12.) > area.h - t.px(32.) {
            text_w = max_text;
            text_h = cx.text.measure(&self.text, style, Some(text_w as f32)).1;
        }
        let h = t.px(32.).max(text_h.ceil() as i32 + t.px(12.));
        let w = text_w + pad * 2 + icon;
        let r = Rect::new(area.center().x - w / 2, (bottom - h).max(area.y), w, h);
        if !area.contains_rect(&r) {
            log::warn!("Transient notice does not fit its active owner region");
            return Rect::default();
        }
        cx.canvas.fill_rounded_rect(r, t.px_f32(3.), PAPER);
        cx.canvas.stroke_rounded_rect(r, t.px_f32(3.), t.hairline as f32, INK);
        let mut inner = r.inset_xy(pad, (h - text_h.ceil() as i32) / 2);
        if let Some(glyph) = self.icon {
            let (slot, rest) = inner.split_left(t.px(12.));
            cx.icon(glyph, slot, t.px(12.), INK);
            inner = rest.split_left(t.px(8.)).1;
        }
        cx.paragraph(&self.text, style, inner, HAlign::Center);
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gfx::{Canvas, IconRenderer, TextRenderer};
    use crate::ui::theme::Theme;

    #[test]
    fn notice_fit_native_fonts_themes_and_image_viewport() {
        let mut text = TextRenderer::new();
        for literata in [false, true] {
            if literata {
                let path =
                    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts/Literata-Regular.ttf");
                assert!(text.set_ui_font(Some(("Literata", &path))));
            }
            for (w, h) in [(1236_i32, 1648_i32), (1648, 1236)] {
                for dark in [false, true] {
                    for (name, message) in [
                        ("short", "Copied"),
                        (
                            "long",
                            "The destination folder is unavailable. Your original files remain unchanged; choose another folder and try again.",
                        ),
                    ] {
                        let theme = Theme::for_dpi(300);
                        let mut canvas = Canvas::new(w as u32, h as u32);
                        canvas.set_dark(dark);
                        canvas.fill(PAPER);
                        let (mut icons, mut hints) = (IconRenderer::default(), vec![]);
                        let mut cx = DrawCx::new(&mut canvas, &mut text, &mut icons, &theme, &mut hints);
                        let screen = cx.bounds();
                        let rt = theme.with_reference(crate::ui::layout::ReferenceViewport::new(screen));
                        let area = Rect { h: screen.h - rt.px(160.), ..screen };
                        let notice = Toast::new(message, None, Instant::now());
                        let r = notice.draw_in(&mut cx, area);
                        assert!(area.contains_rect(&r) && !r.is_empty());
                        if name == "short" {
                            assert_eq!(r.h, rt.px(32.));
                        }
                        let style = rt.text(TypeRole::Label).size(rt.px_f32(12.)).weight(crate::gfx::Weight::Medium);
                        let (_, height) = cx.text.measure(message, style, Some((r.w - rt.px(24.)) as f32));
                        assert!(height.ceil() as i32 <= r.h - rt.px(12.), "required text fits without truncation");
                        if let Ok(dir) = std::env::var("VERSO_FEEDBACK_EVIDENCE") {
                            let path =
                                std::path::Path::new(&dir).join(format!("notice-{literata}-{w}-{dark}-{name}.png"));
                            crate::gfx::save_gray_png(&path, w as u32, h as u32, cx.canvas.gray_data()).unwrap();
                        }
                        let mut image = Toast::new("Trimmed", None, Instant::now());
                        image.in_image_viewport();
                        let r = image.draw_in(&mut cx, screen);
                        let viewport = if w > h {
                            Rect { w: w - rt.px(76.), ..screen }
                        } else {
                            Rect { h: h - rt.px(56.), ..screen }
                        };
                        assert_eq!(r.center().x, viewport.center().x);
                        assert_eq!(r.bottom(), viewport.bottom() - rt.px(16.));
                        assert!(hints.is_empty(), "static feedback never schedules animation refresh");
                    }
                }
            }
        }
    }
}
