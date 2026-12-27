//! Dictionary confirmations adapt the shared docked Sheet and Universal Pagination.
//! Native shaped text pages retain every transfer and long resource/set name.
use super::*;
use crate::screens::paged_list::Pages;
use crate::ui::{layout::ReferenceViewport, widgets::Sheet};

pub(crate) struct Confirmation<T> {
    pub target: T,
    pub cancel: Button,
    pub delete: Button,
    sheet: Sheet,
    title: String,
    message: String,
    screen: Rect,
    pages: Pages,
    text_pages: Vec<String>,
    text: Rect,
    heading: Rect,
    dismissible: bool,
    recovery: bool,
}
impl<T> Confirmation<T> {
    pub fn new(base: &Theme, screen: Rect, target: T, title: &str, message: String) -> Self {
        let t = shell::theme(base, screen);
        let sheet = Sheet::docked(t.px(300.).min(screen.h), screen, ReferenceViewport::new(screen), true)
            .expect("dictionary confirmation fits reference viewport");
        let r = sheet.rect();
        let mut cancel = Button::control("Cancel", ButtonKind::Secondary);
        let action = match title {
            "Sync current position?" => "Send",
            "Trust redirect destination?" => "Trust",
            "Remove bookmark and its note?" => "Remove",
            "Remove saved DeepL key?" => "Remove key",
            "Upload historical progress?" => "Upload",
            "Replace watched folder" => "Replace",
            "Reassign languages" => "Reassign",
            "Forget dictionary" => "Forget",
            "Remove dictionary pack" => "Remove",
            "Delete set" => "Delete set",
            _ => "Delete",
        };
        let mut delete = Button::control(action, ButtonKind::Primary);
        cancel.place(Rect::new(r.right() - t.px(192.), r.bottom() - t.px(54.), t.px(80.), t.control_target()), &t);
        delete.place(Rect::new(r.right() - t.px(104.), r.bottom() - t.px(54.), t.px(88.), t.control_target()), &t);
        let text = Rect { y: r.y + t.px(48.), h: r.h - t.px(112.), ..t.content_column(r) };
        Self {
            target,
            cancel,
            delete,
            sheet,
            title: title.into(),
            message,
            screen,
            pages: Pages::new(0x7d90),
            text_pages: vec![],
            text,
            heading: Rect::default(),
            dismissible: true,
            recovery: false,
        }
    }
    /// Recovery hierarchy with the shared alert heading; pagination stays with this owner.
    pub fn recovery(mut self) -> Self {
        self.recovery = true;
        self.explicit_acknowledgement()
    }
    pub fn explicit_acknowledgement(mut self) -> Self {
        self.dismissible = false;
        self.sheet = self.sheet.explicit_acknowledgement();
        self
    }
    pub fn into_target(self) -> T {
        self.target
    }
    fn body_style(&self, t: &Theme) -> crate::gfx::TextStyle {
        if self.recovery { t.text(crate::ui::theme::TypeRole::Body).leading(1.45) } else { t.body }
    }
    fn page_area(&self, page: &str, t: &Theme, text: &mut TextRenderer) -> Rect {
        let mut area = self.pages.list;
        if self.title != "Sync current position?" {
            area.h = text.measure(page, self.body_style(t), Some(area.w as f32)).1.ceil() as i32;
        }
        area
    }
    pub fn prepare(&mut self, t: &Theme, text: &mut TextRenderer) {
        if !self.text_pages.is_empty() {
            return;
        }
        // R02 Sync conflict is an approved feature variant with its original geometry.
        if self.title != "Sync current position?" {
            let width = t.content_width(self.sheet.rect().w);
            let style =
                t.text(crate::ui::theme::TypeRole::Heading).family(crate::gfx::Family::Serif).size(t.px_f32(19.));
            let heading_width = width - if self.recovery { t.px(26.) } else { 0 };
            let heading_h = text.measure(&self.title, style, Some(heading_width as f32)).1.ceil() as i32;
            let body_h = text.measure(&self.message, self.body_style(t), Some(width as f32)).1.ceil() as i32;
            let height = (heading_h + body_h + t.px(100.)).min(self.screen.h);
            self.sheet = Sheet::docked(height, self.screen, ReferenceViewport::new(self.screen), self.dismissible)
                .expect("decision fits reference viewport");
            let r = self.sheet.rect();
            self.heading =
                Rect::new(r.x + t.px(if self.recovery { 42. } else { 16. }), r.y + t.px(16.), heading_width, heading_h);
            self.text = Rect::new(
                r.x + t.px(16.),
                self.heading.bottom() + t.px(8.),
                width,
                r.bottom() - t.px(60.) - self.heading.bottom() - t.px(8.),
            );
            let w = (r.w - t.px(40.)) / 2;
            for (i, b) in [&mut self.cancel, &mut self.delete].into_iter().enumerate() {
                let hit = Rect::new(
                    r.x + t.px(16.) + i as i32 * (w + t.px(8.)),
                    r.bottom() - t.px(52.),
                    w,
                    t.control_target(),
                );
                b.place_in(hit, t.dialog_action_height());
            }
        }
        let measured = text.measure(&self.message, self.body_style(t), Some(self.text.w as f32)).1.ceil() as i32;
        let content_h = if self.title != "Sync current position?" && measured <= self.text.h {
            self.text.h
        } else {
            (self.text.h - t.control_target()).max(t.body.line_height().ceil() as i32)
        };
        self.text_pages = text.pages(&self.message, self.body_style(t), self.text.w, content_h);
        self.pages.count(self.text, self.text_pages.len(), 0, t);
    }
    /// App-wide users apply exactly the incumbent Settings/dictionary theme.
    pub fn draw_reference(&mut self, original: &mut DrawCx) {
        let theme = shell::theme(original.theme, self.screen);
        let mut hints = Vec::new();
        let mut cx = DrawCx::new(original.canvas, original.text, original.icons, &theme, &mut hints);
        cx.battery = original.battery;
        self.draw(&mut cx);
        for hint in hints {
            original.hint(hint.rect, hint.mode);
        }
    }
    pub fn reference_gesture(
        &mut self,
        g: &Gesture,
        cx: &mut EventCx,
        mode: crate::store::PaginationSwipe,
    ) -> Option<bool> {
        let theme = shell::theme(cx.theme, self.screen);
        let mut local = EventCx {
            theme: &theme,
            screen: cx.screen,
            now: cx.now,
            battery: cx.battery,
            toast: cx.toast,
            forced: cx.forced,
            needs_redraw: cx.needs_redraw,
            swipe: cx.swipe,
            dark: cx.dark,
        };
        self.gesture(g, &mut local, mode)
    }
    pub fn draw(&mut self, cx: &mut DrawCx) {
        self.prepare(cx.theme, cx.text);
        let t = cx.theme;
        self.sheet.draw(cx);
        let r = self.sheet.rect();
        if self.title == "Sync current position?" {
            cx.line(
                &self.title,
                t.body.weight(crate::gfx::Weight::SemiBold),
                Rect { y: r.y + t.px(12.), h: t.px(24.), ..t.content_column(r) },
                HAlign::Left,
            );
        } else if self.recovery {
            crate::ui::widgets::recovery::Recovery::heading(cx, &self.sheet, self.heading, &self.title);
        } else {
            cx.paragraph(
                &self.title,
                t.text(crate::ui::theme::TypeRole::Heading).family(crate::gfx::Family::Serif).size(t.px_f32(19.)),
                self.heading,
                HAlign::Left,
            );
        }
        if let Some(page) = self.text_pages.get(self.pages.collection.displayed - 1) {
            let area = self.page_area(page, t, cx.text);
            cx.paragraph(page, self.body_style(t), area, HAlign::Left);
        }
        if self.title != "Sync current position?" {
            self.sheet.divider(cx, Rect::new(r.x, r.bottom() - t.px(60.), r.w, t.hairline), crate::ui::theme::RULE);
        }
        self.cancel.draw(cx);
        self.delete.draw(cx);
        self.pages.draw(self.screen, cx);
        if self.title != "Sync current position?" {
            self.sheet.draw_border(cx);
        }
    }
    /// The incumbent Cancel/confirm contract, including outside dismissal.
    pub fn on_gesture(&mut self, g: &Gesture) -> Option<bool> {
        if self.sheet.on_gesture(g) || self.cancel.on_gesture(g) {
            return Some(false);
        }
        self.delete.on_gesture(g).then_some(true)
    }
    pub(in crate::screens) fn gesture_active(&self) -> bool {
        self.pages.active()
    }
    pub fn gesture(&mut self, g: &Gesture, cx: &mut EventCx, mode: crate::store::PaginationSwipe) -> Option<bool> {
        // Expanded pagination owns outside dismissal before the containing dialog.
        if self.pages.active() {
            self.pages.gesture(g, self.screen, mode, cx);
            return None;
        }
        if let Some(choice) = self.on_gesture(g) {
            return Some(choice);
        }
        self.pages.gesture(g, self.screen, mode, cx);
        None
    }
    /// True cancels the containing confirmation. An expanded child consumes Escape first.
    pub fn input(&mut self, input: &TextInput, cx: &mut EventCx) -> bool {
        if *input == TextInput::Dismiss && !self.pages.active() && self.dismissible {
            return true;
        }
        self.pages.text(input, cx);
        false
    }
    pub fn key(&mut self, key: crate::platform::KeyAction, cx: &mut EventCx) {
        self.pages.key(key);
        cx.redraw();
    }
    pub fn deadline(&self) -> Option<std::time::Instant> {
        self.pages.deadline()
    }
    pub fn tick(&mut self, cx: &mut EventCx) {
        if self.pages.tick(cx.now) {
            cx.redraw();
        }
    }
    #[cfg(test)]
    pub(in crate::screens) fn fit_parts(
        &mut self,
        t: &Theme,
        text: &mut TextRenderer,
        name: &'static str,
    ) -> crate::ui::fit::Parts {
        self.prepare(t, text);
        crate::ui::fit::Parts::new(name, self.sheet.rect(), [self.cancel.hit_rect(), self.delete.hit_rect()])
            .reference(16., 8., 44.)
            .body(
                self.pages.list,
                text.measure(
                    &self.text_pages[self.pages.collection.displayed - 1],
                    self.body_style(t),
                    Some(self.pages.list.w as f32),
                )
                .1
                .ceil() as i32,
            )
    }
    #[cfg(test)]
    pub(super) fn expand_pages(&mut self) {
        self.pages.collection.open();
    }
    #[cfg(test)]
    pub(super) fn content_pages(&self) -> &[String] {
        &self.text_pages
    }
    #[cfg(test)]
    pub(super) fn current_page(&self) -> usize {
        self.pages.collection.displayed
    }
    #[cfg(feature = "desktop")]
    pub fn capture(&self) -> serde_json::Value {
        serde_json::json!({"title":self.title,"message":self.message,"panel":shell::rect_json(self.sheet.rect()),"pages":self.text_pages.len(),"page":self.pages.collection.displayed,"cancel":shell::rect_json(self.cancel.rect()),"confirm":shell::rect_json(self.delete.rect()),"action":self.delete.label,"pagination":self.pages.capture()})
    }
}

#[cfg(test)]
mod geometry_tests {
    use super::*;
    #[test]
    fn measured_decisions_preserve_long_context_and_approved_sync_geometry() {
        let base = Theme::for_dpi(300);
        for serif in [false, true] {
            for screen in [Rect::new(0, 0, 360, 480), Rect::new(0, 0, 480, 360)] {
                let mut text = TextRenderer::new();
                if serif {
                    let font = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join("../../assets/fonts/Literata-Regular.ttf");
                    assert!(text.set_ui_font(Some(("Literata", &font))));
                }
                let theme = shell::theme(&base, screen);
                for long in [false, true] {
                    let message: String = if long {
                        (0..24)
                            .map(|i| format!("Language {i}: Previous dictionary set → New dictionary set.\n"))
                            .collect()
                    } else {
                        "Delete set ‘Reference dictionaries’? Installed dictionary files are kept.".into()
                    };
                    let mut view = Confirmation::new(
                        &base,
                        screen,
                        (),
                        if long {
                            "Delete this dictionary set and its saved lookup order?"
                        } else {
                            "Delete a dictionary set?"
                        },
                        message.clone(),
                    );
                    view.prepare(&theme, &mut text);
                    assert_eq!(view.text_pages.concat(), message);
                    let area = view.page_area(&view.text_pages[0], &theme, &mut text);
                    assert_eq!(area.y, view.heading.bottom() + theme.px(8.));
                    assert_eq!(
                        area.h,
                        text.measure(&view.text_pages[0], view.body_style(&theme), Some(area.w as f32)).1.ceil() as i32
                    );
                    assert!(area.bottom() <= view.pages.list.bottom());
                    assert!(view.heading.bottom() <= view.text.y);
                    assert!(view.text.bottom() <= view.cancel.rect().y);
                    assert!(screen.contains_rect(&view.sheet.rect()));
                    for b in [&view.cancel, &view.delete] {
                        assert_eq!(b.hit_rect().h, theme.px(44.));
                        assert!(screen.contains_rect(&b.hit_rect()));
                    }
                    if screen.w > screen.h {
                        assert_eq!(view.sheet.rect().w, theme.px(288.));
                    } else if !long {
                        assert!(view.sheet.rect().h < screen.h);
                    }
                    if let Ok(out) = std::env::var("I4FC_EVIDENCE") {
                        let mut canvas = crate::gfx::Canvas::new(screen.w as u32, screen.h as u32);
                        let mut icons = crate::gfx::IconRenderer::default();
                        canvas.fill(crate::ui::theme::PAPER);
                        view.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &theme, &mut vec![]));
                        crate::gfx::save_gray_png(
                            &std::path::Path::new(&out).join(format!("decision-{}-{serif}-{long}.png", screen.w)),
                            screen.w as u32,
                            screen.h as u32,
                            canvas.gray_data(),
                        )
                        .unwrap();
                    }
                }
                let mut sync =
                    Confirmation::new(&base, screen, (), "Sync current position?", "This device / Server".into());
                sync.prepare(&theme, &mut text);
                assert_eq!(
                    sync.sheet.rect(),
                    Sheet::docked(theme.px(300.).min(screen.h), screen, ReferenceViewport::new(screen), true)
                        .unwrap()
                        .rect()
                );
            }
        }
    }
}
