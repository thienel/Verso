//! Dictionary confirmations adapt the shared docked Sheet and Universal Pagination.
//! Native shaped text pages retain every transfer and long resource/set name.
use super::*;
use crate::screens::settings::pagination::Pages;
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
}
impl<T> Confirmation<T> {
    pub fn new(base: &Theme, screen: Rect, target: T, title: &str, message: String) -> Self {
        let t = shell::theme(base, screen);
        let sheet = Sheet::docked(t.px(300.).min(screen.h), screen, ReferenceViewport::new(screen), true)
            .expect("dictionary confirmation fits reference viewport");
        let r = sheet.rect();
        let width = r.w - t.px(32.);
        let mut cancel = Button::control("Cancel", ButtonKind::Secondary);
        let action = match title {
            "Sync current position?" => "Send",
            "Reassign languages" => "Reassign",
            "Forget dictionary" => "Forget",
            "Remove dictionary pack" => "Remove",
            "Delete set" => "Delete set",
            _ => "Delete",
        };
        let mut delete = Button::control(action, ButtonKind::Primary);
        cancel.place(Rect::new(r.right() - t.px(192.), r.bottom() - t.px(54.), t.px(80.), t.px(44.)), &t);
        delete.place(Rect::new(r.right() - t.px(104.), r.bottom() - t.px(54.), t.px(88.), t.px(44.)), &t);
        let text = Rect::new(r.x + t.px(16.), r.y + t.px(48.), width, r.h - t.px(112.));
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
        }
    }
    pub fn into_target(self) -> T {
        self.target
    }
    pub fn prepare(&mut self, t: &Theme, text: &mut TextRenderer) {
        if !self.text_pages.is_empty() {
            return;
        }
        let content_h = (self.text.h - t.px(44.)).max(t.body.line_height().ceil() as i32);
        self.text_pages = text.pages(&self.message, t.body, self.text.w, content_h);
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
        cx.line(
            &self.title,
            t.body.weight(crate::gfx::Weight::SemiBold),
            Rect::new(r.x + t.px(16.), r.y + t.px(12.), r.w - t.px(32.), t.px(24.)),
            HAlign::Left,
        );
        if let Some(page) = self.text_pages.get(self.pages.collection.displayed - 1) {
            cx.paragraph(page, t.body, self.pages.list, HAlign::Left);
        }
        self.cancel.draw(cx);
        self.delete.draw(cx);
        self.pages.draw(self.screen, cx);
    }
    /// The incumbent Cancel/confirm contract, including outside dismissal.
    pub fn on_gesture(&mut self, g: &Gesture) -> Option<bool> {
        if self.sheet.on_gesture(g) || self.cancel.on_gesture(g) {
            return Some(false);
        }
        self.delete.on_gesture(g).then_some(true)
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
        if *input == TextInput::Dismiss && !self.pages.active() {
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
