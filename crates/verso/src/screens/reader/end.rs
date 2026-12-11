//! Finished sheet over the retained final page. Mark unfinished reverses status
//! through Reader's existing FIFO. Home/Next enter the required-save barrier;
//! dismissing this headerless sheet never changes finished state.
use crate::geom::Rect;
use crate::gfx::{HAlign, Icon};
use crate::ui::gesture::Gesture;
use crate::ui::layout::ReferenceViewport;
use crate::ui::theme::{INK, RULE, SECONDARY, Theme, TypeRole};
use crate::ui::widget::DrawCx;
use crate::ui::widgets::{Button, ButtonKind, Sheet};

#[derive(Debug, PartialEq, Eq)]
pub(super) enum EndEvent {
    Close,
    Undo,
    Next,
    Home,
}
pub(super) struct EndSheet {
    theme: Theme,
    sheet: Sheet,
    title: String,
    author: String,
    read: Option<String>,
    next_title: Option<String>,
    next_author: String,
    cover: Option<crate::library::covers::CoverImage>,
    undo: Button,
    home: Button,
    next: Option<Button>,
}
pub(super) fn read_line(stats: &crate::stats::BookStats) -> Option<String> {
    if stats.read_secs < 60 {
        return None;
    }
    Some(format!("Reading time · {}", crate::reader::speed::format_duration(stats.read_secs as f32)))
}
impl EndSheet {
    pub fn new(base: &Theme, screen: Rect, title: &str, read: Option<String>, next: Option<&str>) -> Self {
        let v = ReferenceViewport::new(screen);
        let t = base.with_reference(v);
        let wide = screen.w > screen.h;
        let sheet = Sheet::docked(t.px(if next.is_some() { 286. } else { 210. }), screen, v, true)
            .expect("Finished fits reference viewport");
        let panel = sheet.rect();
        let y = panel.bottom() - t.px(50.);
        let w = t.px(if wide { 64. } else { 88. });
        let h = t.px(40.);
        let gap = t.px(8.);
        let mut home =
            Button::control("Home", if next.is_some() { ButtonKind::Secondary } else { ButtonKind::Primary });
        let mut next_button = next.map(|_| Button::control("Next", ButtonKind::Primary));
        let trailing = panel.right() - t.px(16.);
        if let Some(b) = &mut next_button {
            b.place(Rect::new(trailing - w, y, w, h), &t);
        }
        home.place(Rect::new(trailing - w - if next.is_some() { w + gap } else { 0 }, y, w, h), &t);
        let mut undo = Button::control("", ButtonKind::Text);
        undo.place(
            Rect::new(
                panel.x + t.px(8.),
                y - t.px(2.),
                (home.rect().x - panel.x - t.px(16.)).min(t.px(128.)),
                t.px(44.),
            ),
            &t,
        );
        Self {
            theme: t,
            sheet,
            title: title.into(),
            author: String::new(),
            read,
            next_title: next.map(str::to_owned),
            next_author: String::new(),
            cover: None,
            undo,
            home,
            next: next_button,
        }
    }
    pub fn details(
        mut self,
        author: &str,
        next_author: &str,
        cover: Option<&crate::library::covers::CoverImage>,
    ) -> Self {
        self.author = author.into();
        self.next_author = next_author.into();
        self.cover = cover.map(|image| {
            let w = self.theme.px(52.) as u32;
            crate::library::covers::resize(image, w, w * image.height() / image.width())
        });
        self
    }
    fn lines(&self) -> (Rect, Rect) {
        let p = self.sheet.rect();
        let t = &self.theme;
        let x = p.x + t.px(if self.cover.is_some() { 80. } else { 16. });
        (
            Rect::new(x, p.y + t.px(52.), p.right() - t.px(16.) - x, t.px(26.)),
            Rect::new(x, p.y + t.px(101.), p.right() - t.px(16.) - x, t.px(22.)),
        )
    }
    #[cfg(test)]
    pub fn read(&self) -> Option<&str> {
        self.read.as_deref()
    }
    #[cfg(test)]
    pub fn rect(&self) -> Rect {
        self.sheet.rect()
    }
    #[cfg(test)]
    pub fn buttons(&self) -> (Rect, Rect, Option<Rect>) {
        (self.undo.rect(), self.home.rect(), self.next.as_ref().map(Button::rect))
    }
    pub fn visual_state(&self) -> (bool, bool, bool, bool) {
        (
            self.sheet.is_pressed(),
            self.undo.is_pressed(),
            self.home.is_pressed(),
            self.next.as_ref().is_some_and(Button::is_pressed),
        )
    }
    pub fn on_gesture(&mut self, g: &Gesture) -> Option<EndEvent> {
        use crate::ui::widgets::sheet::PanelGesture;
        match self.sheet.route(g) {
            PanelGesture::Dismiss => return Some(EndEvent::Close),
            PanelGesture::Consumed => return None,
            PanelGesture::Content => {}
        }
        if self.undo.on_gesture(g) {
            Some(EndEvent::Undo)
        } else if self.home.on_gesture(g) {
            Some(EndEvent::Home)
        } else if self.next.as_mut().is_some_and(|b| b.on_gesture(g)) {
            Some(EndEvent::Next)
        } else {
            None
        }
    }
    pub fn draw(&self, cx: &mut DrawCx) {
        let t = &self.theme;
        let mut hints = vec![];
        let mut c = DrawCx::new(cx.canvas, cx.text, cx.icons, t, &mut hints);
        let p = self.sheet.rect();
        self.sheet.draw(&mut c);
        let at = |x, y, w, h| Rect::new(p.x + t.px(x), p.y + t.px(y), t.px(w), t.px(h));
        c.icon(Icon::Check, at(16., 16., 18., 22.), t.px(18.), INK);
        c.line(
            "Finished",
            t.text(TypeRole::Heading).family(crate::gfx::Family::Serif).size(t.px_f32(20.)),
            at(42., 12., 200., 30.),
            HAlign::Left,
        );
        if let Some(image) = &self.cover {
            image.blit(c.canvas, at(16., 52., 52., image.height() as f32 / t.px(1.) as f32));
        }
        let (title, read) = self.lines();
        c.line(
            &self.title,
            t.text(TypeRole::Heading).family(crate::gfx::Family::Serif).size(t.px_f32(16.)),
            title,
            HAlign::Left,
        );
        if !self.author.is_empty() {
            c.line(
                &self.author,
                t.text(TypeRole::Body).size(t.px_f32(12.)).gray(SECONDARY),
                Rect { y: title.bottom(), h: t.px(18.), ..title },
                HAlign::Left,
            );
        }
        if let Some(text) = &self.read {
            c.line(text, t.text(TypeRole::Body).size(t.px_f32(12.)).gray(SECONDARY), read, HAlign::Left);
        }
        if let Some(next) = &self.next_title {
            let y = self.home.rect().y - t.px(84.);
            let r = Rect::new(p.x + t.px(16.), y, p.w - t.px(32.), t.px(76.));
            self.sheet.divider(&mut c, Rect { h: t.hairline, ..r }, RULE);
            c.line(
                "NEXT IN FOLDER",
                t.text(TypeRole::Body).size(t.px_f32(10.)).gray(SECONDARY),
                Rect { y: r.y + t.px(8.), h: t.px(18.), ..r },
                HAlign::Left,
            );
            c.line(
                next,
                t.text(TypeRole::Heading).family(crate::gfx::Family::Serif).size(t.px_f32(13.)),
                Rect { y: r.y + t.px(30.), h: t.px(20.), ..r },
                HAlign::Left,
            );
            if !self.next_author.is_empty() {
                c.line(
                    &self.next_author,
                    t.text(TypeRole::Body).size(t.px_f32(12.)).gray(SECONDARY),
                    Rect { y: r.y + t.px(50.), h: t.px(18.), ..r },
                    HAlign::Left,
                );
            }
        }
        self.undo.draw(&mut c);
        c.line(
            "Mark unfinished",
            t.text(TypeRole::Label).gray(if self.undo.is_pressed() { crate::ui::theme::PAPER } else { INK }),
            self.undo.rect().inset_xy(t.px(8.), 0),
            HAlign::Left,
        );
        self.home.draw(&mut c);
        if let Some(b) = &self.next {
            b.draw(&mut c);
        }
        self.sheet.draw_border(&mut c);
        for h in hints {
            cx.hint(h.rect, h.mode);
        }
    }
}
#[cfg(test)]
pub(super) fn fit_samples(t: &Theme, screen: Rect) -> Vec<crate::ui::fit::Parts> {
    [Some("The Second Book"), None]
        .into_iter()
        .map(|next| {
            let s = EndSheet::new(t, screen, "The First Book", Some("Reading time · 45 min".into()), next);
            let (u, h, n) = s.buttons();
            crate::ui::fit::Parts::new("EndSheet", s.rect(), [Some(u), Some(h), n].into_iter().flatten())
                .reference(8., 16., 40.)
        })
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finished_actions_are_one_row_and_outside_dismissal_does_not_undo() {
        for screen in [Rect::new(0, 0, 600, 800), Rect::new(0, 0, 800, 600)] {
            for next in [Some("Next Book"), None] {
                let mut s = EndSheet::new(&Theme::for_dpi(167), screen, "Book", None, next);
                let (u, h, n) = s.buttons();
                assert!(u.right() < h.x);
                if let Some(n) = n {
                    assert_eq!(n.y, h.y);
                    assert!(h.right() < n.x);
                }
                let p = crate::geom::Point::new(1, 1);
                s.on_gesture(&Gesture::Down(p));
                assert_eq!(s.on_gesture(&Gesture::Tap(p)), Some(EndEvent::Close));
                let p = u.center();
                s.on_gesture(&Gesture::Down(p));
                assert_eq!(s.on_gesture(&Gesture::Tap(p)), Some(EndEvent::Undo));
            }
        }
    }
}
