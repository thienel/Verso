//! Retained Settings failure presentation. No writes, retries or operation ownership.
use super::model::Row;
use crate::{
    screens::Action,
    ui::{
        gesture::Gesture,
        widget::DrawCx,
        widgets::{ButtonKind, recovery::Recovery},
    },
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Correction {
    Retry,
    Review,
    Edit,
    Restart,
}
pub(super) struct SaveFailure {
    pub message: String,
    pub correction: Correction,
    acknowledged: bool,
    view: Option<Recovery>,
}
impl SaveFailure {
    pub fn new(message: impl Into<String>) -> Self {
        let message = message.into();
        let lower = message.to_lowercase();
        let correction = if ["unknown", "indeterminate", "restart", "acknowledgement", "read-only"]
            .iter()
            .any(|s| lower.contains(s))
        {
            Correction::Restart
        } else if ["settings changed", "profile changed", "draft changed"]
            .iter()
            .any(|prefix| lower.starts_with(prefix))
            || lower.contains("stale")
        {
            Correction::Review
        } else {
            if ["new password", "invalid", "unsafe", "unsupported", "needs recovery", "need recovery", "enter a"]
                .iter()
                .any(|s| lower.contains(s))
            {
                Correction::Edit
            } else {
                Correction::Retry
            }
        };
        let message = match correction {
            Correction::Restart => "The save was not safely acknowledged. Exit and restart Verso before editing again.",
            Correction::Review => "Settings or the draft changed before this save could be used. Review the current settings before making a new save.",
            Correction::Retry => "Your changes could not be saved. They remain here. Check device storage, then retry saving.",
            Correction::Edit => &message,
        }.to_owned();
        Self { message, correction, acknowledged: false, view: None }
    }
    #[cfg(feature = "desktop")]
    pub fn capture(&self) -> serde_json::Value {
        serde_json::json!({"active":self.active(),"correction":format!("{:?}",self.correction),"message":self.message,"buttons":self.view.as_ref().map(|v|v.buttons.iter().map(|b| {let r=b.hit_rect();[r.x,r.y,r.w,r.h]}).collect::<Vec<_>>())})
    }
    pub fn active(&self) -> bool {
        !self.acknowledged
    }
    pub fn reopen(&mut self) {
        self.acknowledged = false;
        self.view = None;
    }
    pub fn entry(&self, cx: &mut DrawCx, rect: crate::geom::Rect) {
        if self.active() {
            return;
        }
        cx.fill(rect, crate::ui::theme::PAPER);
        cx.line("Not saved · Review", cx.theme.body, rect, crate::gfx::HAlign::Center);
    }
    pub fn row(&self) -> Row {
        Row::button("save_failure", "Not saved · Review", ButtonKind::Secondary).note(&self.message)
    }
    pub fn draw(&mut self, cx: &mut DrawCx) {
        if !self.active() {
            return;
        }
        if self.view.is_none() {
            self.view = Recovery::new(
                cx.canvas.bounds(),
                cx.theme,
                cx.text,
                "Couldn't finish saving",
                &self.message,
                0,
                "Keep here",
            );
        }
        if let Some(v) = &mut self.view {
            v.buttons[1].label = match self.correction {
                Correction::Retry => "Retry saving",
                Correction::Review => "Review settings",
                Correction::Edit => "Edit settings",
                Correction::Restart => "Exit Verso",
            }
            .into();
            v.sheet.draw(cx);
            Recovery::body(cx, &v.sheet, v.areas, "Couldn't finish saving", &self.message, &[]);
            for b in &v.buttons {
                b.draw(cx);
            }
            v.sheet.draw_border(cx);
        }
    }
    pub fn gesture(&mut self, g: &Gesture) -> Option<Correction> {
        match self.view.as_mut().and_then(|v| v.gesture(g)) {
            Some(0) => {
                self.acknowledged = true;
                self.view = None;
                None
            }
            Some(1) => {
                self.acknowledged = true;
                self.view = None;
                Some(self.correction)
            }
            _ => None,
        }
    }
}
pub(super) fn exit() -> Action {
    Action::Exit
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        geom::Rect,
        gfx::{Canvas, IconRenderer, TextRenderer},
        ui::{layout::ReferenceViewport, theme::Theme},
    };
    #[test]
    fn persistent_settings_recovery_measures_both_fonts_orientations_and_themes() {
        for (w, h) in [(1236, 1648), (1648, 1236)] {
            for literata in [false, true] {
                for dark in [false, true] {
                    let rect = Rect::new(0, 0, w, h);
                    let t = Theme::for_dpi(300).with_reference(ReferenceViewport::new(rect));
                    let mut text = TextRenderer::new();
                    if literata {
                        assert!(text.set_ui_font(Some((
                            "Literata",
                            std::path::Path::new(concat!(
                                env!("CARGO_MANIFEST_DIR"),
                                "/../../assets/fonts/Literata-Regular.ttf"
                            ))
                        ))));
                    }
                    for (cause, expected) in [
                        ("disk full", Correction::Retry),
                        ("Settings changed", Correction::Review),
                        ("Storage outcome is indeterminate", Correction::Restart),
                        ("writer stopped before acknowledgement", Correction::Restart),
                    ] {
                        let mut failure = SaveFailure::new(cause);
                        assert!(failure.correction == expected);
                        let mut canvas = Canvas::new(w as u32, h as u32);
                        canvas.set_dark(dark);
                        let mut icons = IconRenderer::default();
                        let mut hints = vec![];
                        let mut cx = DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut hints);
                        failure.draw(&mut cx);
                        let view = failure.view.as_ref().expect("measured recovery must fit");
                        assert!(rect.contains_rect(&view.sheet.rect()));
                        assert!(Recovery::body(
                            &mut cx,
                            &view.sheet,
                            view.areas,
                            "Couldn't finish saving",
                            &failure.message,
                            &[]
                        ));
                        for button in &view.buttons {
                            assert_eq!(button.hit_rect().h, t.px(44.));
                            assert!(
                                text.width(&button.label, t.text(crate::ui::theme::TypeRole::Label))
                                    <= (button.rect().w - t.px(16.)) as f32
                            );
                        }
                        if expected == Correction::Restart
                            && let Some(out) = std::env::var_os("VERSO_I4FA_EVIDENCE")
                        {
                            let out = std::path::PathBuf::from(out);
                            std::fs::create_dir_all(&out).unwrap();
                            let name = format!(
                                "settings-{}-{}-{}.png",
                                if w > h { "landscape" } else { "portrait" },
                                if literata { "literata" } else { "inter" },
                                if dark { "dark" } else { "light" }
                            );
                            let mut pixels = vec![0; (w * h) as usize];
                            canvas.copy_gray(rect, &mut pixels, w as usize, dark);
                            crate::gfx::save_gray_png(&out.join(name), w as u32, h as u32, &pixels).unwrap();
                        }
                        let keep = view.buttons[0].rect().center();
                        failure.gesture(&Gesture::Down(keep));
                        failure.gesture(&Gesture::Tap(keep));
                        assert!(!failure.active());
                        assert!(!failure.message.is_empty());
                        failure.reopen();
                        assert!(failure.active());
                    }
                }
            }
        }
    }
}
