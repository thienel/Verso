//! One exact-origin confirmation on the shared sheet and profile transaction.
use crate::geom::Rect;
use crate::gfx::{HAlign, TextRenderer};
use crate::store::Store;
use crate::sync::service::RedirectChallenge;
use crate::ui::gesture::Gesture;
use crate::ui::theme::Theme;
use crate::ui::widget::DrawCx;
use crate::ui::widgets::{Button, ButtonKind, Sheet};

pub(super) struct TrustSheet {
    pub challenge: RedirectChallenge,
    sheet: Sheet,
    theme: Theme,
    lines: Vec<(String, Rect)>,
    cancel: Button,
    accept: Button,
}
impl TrustSheet {
    pub fn new(challenge: RedirectChallenge, t: &Theme, screen: Rect, store: &Store) -> Result<Self, String> {
        let viewport = crate::ui::layout::ReferenceViewport::new(screen);
        let t = t.with_reference(viewport);
        let mut text = TextRenderer::new();
        if let Some(font) = store.settings().ui_font {
            text.set_ui_font(Some((&font.name, &font.file)));
        }
        let width = if screen.w > screen.h { t.px(288.) } else { screen.w };
        let w = width - t.px(32.);
        let mut y = t.px(12.);
        let content = ["Trust redirect destination?".to_owned(), challenge.origin.clone(),
            "Trust permits future Sync credential transmission to this exact origin for the saved account. Other hosts and ports still require confirmation. Cancel sends no credentials to this destination.".into()];
        let mut lines = vec![];
        for value in content {
            let h = text.measure(&value, t.body, Some(w as f32)).1.ceil() as i32;
            lines.push((value, Rect::new(t.px(16.), y, w, h)));
            y += h + t.px(8.);
        }
        let sheet = Sheet::docked(y + t.px(60.), screen, viewport, true)
            .ok_or("Destination confirmation cannot fit this viewport")?;
        let r = sheet.rect();
        for (_, rect) in &mut lines {
            rect.x += r.x;
            rect.y += r.y;
        }
        let mut cancel = Button::control("Cancel", ButtonKind::Secondary);
        let mut accept = Button::control("Trust", ButtonKind::Primary);
        let bw = (r.w - t.px(40.)) / 2;
        cancel.place(Rect::new(r.x + t.px(16.), r.bottom() - t.px(56.), bw, t.px(44.)), &t);
        accept.place(Rect::new(cancel.rect().right() + t.px(8.), cancel.rect().y, bw, t.px(44.)), &t);
        Ok(Self { challenge, sheet, theme: t, lines, cancel, accept })
    }
    pub fn draw(&self, cx: &mut DrawCx) {
        self.sheet.draw(cx);
        for (line, rect) in &self.lines {
            cx.paragraph(line, self.theme.body, *rect, HAlign::Left);
        }
        self.cancel.draw(cx);
        self.accept.draw(cx);
    }
    pub fn gesture(&mut self, g: &Gesture) -> Option<bool> {
        if self.sheet.on_gesture(g) || self.cancel.on_gesture(g) {
            Some(false)
        } else {
            self.accept.on_gesture(g).then_some(true)
        }
    }
    #[cfg(feature = "desktop")]
    pub fn capture(&self) -> serde_json::Value {
        serde_json::json!({"kind":"redirect-trust","origin":self.challenge.origin,"trust":super::super::shell::rect_json(self.accept.rect()),"cancel":super::super::shell::rect_json(self.cancel.rect())})
    }
}
