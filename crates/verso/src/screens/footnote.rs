//! A document-resolved footnote over its unchanged marker page. Whole-line
//! pages dock above/below the marker; only Go to note requests navigation.
use crate::store::PaginationSwipe;
use crate::ui::widgets::pager::gesture::{Outcome, PaginationGesture};
use crate::{
    document::{Note, Position},
    geom::Rect,
    gfx::HAlign,
    screens::{dictionary::styled_blocks, paged_text::PagedText},
    ui::{
        gesture::Gesture,
        layout::ReferenceViewport,
        theme::{Theme, TypeRole},
        widget::DrawCx,
        widgets::{Button, ButtonKind, Sheet},
    },
};

pub enum FootnoteEvent {
    Close,
    GoTo(Position),
}
pub struct Footnote {
    sheet: Sheet,
    text: PagedText,
    swipe: PaginationGesture,
    pub pagination_swipe: PaginationSwipe,
    target: Position,
    go: Button,
    title: String,
    theme: Theme,
    screen: Rect,
    marker: Rect,
    placed: bool,
}
fn title(label: &str) -> String {
    if label.is_empty() { "Footnote".into() } else { format!("Footnote {label}") }
}
impl Footnote {
    pub fn new(note: &Note, target: Position, t: &Theme, screen: Rect, marker: Rect) -> Self {
        let mut theme = t.with_reference(ReferenceViewport::new(screen));
        theme.dictionary_body = theme.dictionary_body.size(theme.px_f32(12.5)).leading(18. / 12.5);
        let html = if note.html.trim().is_empty() { "This note has no text." } else { &note.html };
        let mut blocks: Vec<_> = styled_blocks(&crate::dictionary::html_blocks(html), &theme).collect();
        if blocks.iter().all(|b| !matches!(b,crate::gfx::StyledBlock::Paragraph(p) if !p.text.trim().is_empty())) {
            blocks = styled_blocks(&[crate::dictionary::Block::plain("This note has no text.")], &theme).collect();
        }
        let mut f = Self {
            sheet: Sheet::panel(Rect::default(), screen),
            text: PagedText::new(blocks, "note"),
            swipe: PaginationGesture::default(),
            pagination_swipe: PaginationSwipe::Both,
            target,
            go: Button::control("Go to note", ButtonKind::Text).with_icon(crate::gfx::Icon::PanelArrowRight),
            title: title(&note.label),
            theme,
            screen,
            marker,
            placed: false,
        };
        f.place((screen.h as f32 * 0.55).floor() as i32);
        f
    }
    fn place(&mut self, height: i32) {
        let t = &self.theme;
        let s = self.screen;
        let bottom = s.bottom() - height;
        let top = bottom < self.marker.bottom() + t.px(10.);
        let available =
            if top { self.marker.y - s.y - t.px(10.) } else { s.bottom() - self.marker.bottom() - t.px(10.) };
        let height = height.min(available.max(t.px(106.)));
        let rect = Rect::new(s.x, if top { s.y } else { s.bottom() - height }, s.w, height);
        self.sheet = Sheet::contextual(rect, s, true).expect("footnote fits viewport");
        let go = Rect::new(rect.right() - t.px(16.) - t.px(110.), rect.y, t.px(110.), t.control_target());
        self.go.place_with_hit(go, go);
        self.text.pager.reference = true;
        self.text.pager.compact = true;
        self.text.place(
            Rect::new(
                rect.x + t.px(16.),
                rect.y + t.control_target(),
                rect.w - 2 * t.px(16.),
                rect.h - t.control_target(),
            ),
            t,
        );
    }
    #[cfg(test)]
    pub fn go_rect(&self) -> Rect {
        self.go.rect()
    }
    pub fn visual_state(&self) -> (bool, bool, (usize, usize, bool, bool, bool)) {
        (self.sheet.is_pressed(), self.go.is_pressed(), self.text.visual_state())
    }
    pub fn on_gesture(&mut self, g: &Gesture) -> Option<FootnoteEvent> {
        match self.sheet.route(g) {
            crate::ui::widgets::sheet::PanelGesture::Dismiss => {
                self.swipe.cancel();
                return Some(FootnoteEvent::Close);
            }
            crate::ui::widgets::sheet::PanelGesture::Consumed => {
                self.swipe.cancel();
                return None;
            }
            crate::ui::widgets::sheet::PanelGesture::Content => {}
        }
        if self.go.on_gesture(g) {
            return Some(FootnoteEvent::GoTo(self.target.clone()));
        }
        if matches!(g, Gesture::Swipe { .. }) {
            self.text.pager.on_gesture(&Gesture::Cancel(g.pos()));
        }
        let owner = crate::ui::widgets::pager::gesture::Owner { key: 1, revision: 0, body: self.text.body() };
        match self.swipe.on_gesture(g, owner, self.pagination_swipe) {
            Outcome::Navigate(n) => {
                let key = if n == crate::ui::widgets::pager::gesture::Step::Next {
                    crate::platform::KeyAction::PageNext
                } else {
                    crate::platform::KeyAction::PagePrev
                };
                self.text.on_key(key);
            }
            Outcome::Consumed => {}
            Outcome::Ignored => {
                if !matches!(g, Gesture::Swipe { .. }) {
                    self.text.on_gesture(g);
                }
            }
        }
        None
    }
    pub fn on_key(&mut self, key: crate::platform::KeyAction) -> bool {
        self.text.on_key(key)
    }
    pub fn draw(&mut self, cx: &mut DrawCx) {
        if !self.placed {
            self.text.lay_out(cx.text);
            if let Some(h) = self.text.one_page_height() {
                self.place(h + self.theme.px(56.));
                self.text.lay_out(cx.text);
            }
            self.placed = true;
        }
        let mut hints = vec![];
        let mut local = DrawCx::new(cx.canvas, cx.text, cx.icons, &self.theme, &mut hints);
        self.sheet.draw(&mut local);
        let r = self.sheet.rect();
        local.line(
            &self.title,
            self.theme.text(TypeRole::ScreenTitle).size(self.theme.px_f32(16.)),
            Rect::new(r.x + self.theme.px(16.), r.y, r.w - self.theme.px(152.), self.theme.control_target()),
            HAlign::Left,
        );
        self.go.draw(&mut local);
        self.text.draw(&mut local);
        if self.text.pager.visible() {
            local.hline(self.text.pager.rect().y, r.x, r.right(), self.theme.hairline, crate::ui::theme::DIVIDER);
        }
        self.sheet.draw_border(&mut local);
        for hint in hints {
            cx.hint(hint.rect, hint.mode);
        }
    }
    #[cfg(feature = "desktop")]
    pub fn capture_state(&self) -> serde_json::Value {
        serde_json::json!({"marker":[self.marker.x,self.marker.y,self.marker.w,self.marker.h],"rect":[self.sheet.rect().x,self.sheet.rect().y,self.sheet.rect().w,self.sheet.rect().h],"page":self.text.pager.page,"pages":self.text.pager.pages,"go":[self.go.rect().x,self.go.rect().y,self.go.rect().w,self.go.rect().h],"target":self.target.0})
    }
}
#[cfg(test)]
pub(super) fn fit_samples(t: &Theme, screen: Rect) -> Vec<crate::ui::fit::Parts> {
    let f = Footnote::new(
        &Note { label: "12".into(), html: "<p>A long note that runs on.</p>".repeat(80) },
        Position::default(),
        t,
        screen,
        Rect::new(0, screen.h / 3, 20, 20),
    );
    vec![
        crate::ui::fit::Parts::new("Footnote", f.sheet.rect(), [f.text.pager.rect(), f.go_rect()])
            .body(f.text.body(), f.theme.dictionary_body.line_height().ceil() as i32)
            .reference(16., 16., 44.),
    ]
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn notes_dock_away_from_the_marker_in_both_orientations_without_navigation_controls() {
        for (w, h) in [(1236, 1648), (1648, 1236)] {
            for marker_y in [h / 5, h * 4 / 5] {
                for long in [false, true] {
                    let t = Theme::for_dpi(300);
                    let s = Rect::new(0, 0, w, h);
                    let marker = Rect::new(100, marker_y, 20, 20);
                    let mut f = Footnote::new(
                        &Note {
                            label: "2".into(),
                            html: "<p>Second note with <i>italic</i> words.</p>".repeat(if long { 100 } else { 1 }),
                        },
                        Position("note".into()),
                        &t,
                        s,
                        marker,
                    );
                    let (mut canvas, mut text, mut icons) = (
                        crate::gfx::Canvas::new(w as u32, h as u32),
                        crate::gfx::TextRenderer::new(),
                        crate::gfx::IconRenderer::default(),
                    );
                    f.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut vec![]));
                    let r = f.sheet.rect();
                    assert!(r.h <= h * 55 / 100);
                    assert!(r.bottom() <= marker.y || r.y >= marker.bottom());
                    assert_eq!(f.text.pager.pages > 1, long);
                    assert!(f.text.pager.reference && f.text.pager.compact);
                    let outside = if r.y == 0 {
                        crate::geom::Point::new(w / 2, h - 1)
                    } else {
                        crate::geom::Point::new(w / 2, 0)
                    };
                    f.on_gesture(&Gesture::Down(outside));
                    assert!(matches!(f.on_gesture(&Gesture::Tap(outside)), Some(FootnoteEvent::Close)));
                }
            }
        }
    }
}
