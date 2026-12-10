//! Frozen 44A/44B menu inside the production Reader. The page keeps its full
//! viewport; only this headerless shell covers it. Shared Sheet owns outside
//! gestures and Slider owns scrubbing. Reader owns all document/navigation state.
//! I3.1 retains legacy tools and release-to-seek; numeric Screen/Return integration
//! belongs to I3.3. Its 44 px row stays allocated without a placeholder action.
use crate::document::PageNumbering;
use crate::geom::Rect;
use crate::gfx::{Family, HAlign, Icon, TextStyle, Weight};
use crate::platform::RefreshMode;
use crate::ui::gesture::Gesture;
use crate::ui::layout::ReferenceViewport;
use crate::ui::theme::{INK, INK_FILL, INK3, LABEL, PAPER, ROW, Theme, TypeRole};
use crate::ui::widget::{DrawCx, Press, PressEvent};
use crate::ui::widgets::sheet::PanelGesture;
use crate::ui::widgets::{IconButton, Sheet, Slider, SliderEvent};
use std::time::{Duration, Instant};

const SWIPE_SETTLE: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuEvent {
    Close,
    Contents,
    Search,
    Bookmark,
    Notes,
    Text,
    Layout,
    Page(usize),
    Chapter(isize),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BookKind {
    Text,
    Pdf,
    Comic,
}

pub struct MenuBook<'a> {
    pub chapter: &'a str,
    pub page: usize,
    pub pages: usize,
    pub percent: Option<u32>,
    pub pages_ready: bool,
    pub pages_stale: bool,
    pub numbering: PageNumbering<'a>,
}

struct Tool {
    event: MenuEvent,
    icon: Option<Icon>,
    label: &'static str,
    rect: Rect,
    press: Press,
}

pub struct ReaderMenu {
    theme: Theme,
    shell: Sheet,
    wide: bool,
    heading: Rect,
    meta: Rect,
    bookmark: IconButton,
    pub progress: Slider,
    prev: IconButton,
    next: IconButton,
    rtl: bool,
    return_row: Rect,
    tools: Vec<Tool>,
    settled_at: Option<Instant>,
    ignoring: bool,
    tap_owner: Option<Rect>,
    scrub_origin: Option<f32>,
}
impl ReaderMenu {
    pub fn new(t: &Theme, screen: Rect, page: usize, pages: usize, kind: BookKind, rtl: bool) -> Self {
        let v = ReferenceViewport::new(screen);
        let t = t.with_reference(v);
        let wide = screen.w > screen.h;
        // Measured frozen source: 1 border + 59.75 header + 32 scrubber +
        // 44 reserved Return + 56 toolbar. Landscape header = 70.5.
        let panel = if wide { screen.split_right(t.px(216.0)).0 } else { screen.split_bottom(t.px(192.75)).0 };
        let shell = Sheet::contextual(panel, screen, true).expect("Reader Menu fits the reference viewport");
        let at = |x: f32, y: f32, w: f32, h: f32| Rect::new(panel.x + t.px(x), panel.y + t.px(y), t.px(w), t.px(h));
        let width = if wide { 216.0 } else { 360.0 };
        let top = if wide { 20.0 } else { 13.0 };
        let heading_h = if wide { 17.5 } else { 18.75 };
        let heading = at(16.0, top, width - 72.0, heading_h);
        let meta = at(16.0, top + heading_h + 5.0, width - 72.0, 20.0);
        let mut bookmark = IconButton::control(Icon::ReaderBookmark);
        bookmark.size = Some(t.px(if wide { 17.0 } else { 18.0 }));
        // Visual glyph, actual hit and header allocation remain distinct.
        bookmark.place(at(
            width - if wide { 40.0 } else { 44.0 },
            top - 4.0,
            if wide { 32.0 } else { 36.0 },
            if wide { 32.0 } else { 36.0 },
        ));
        let scrub_top = if wide { 70.5 } else { 60.75 };
        let mut progress = Slider::control(0.0, pages.saturating_sub(1) as f32, 1.0, page as f32).with_rtl(rtl);
        // Shared slider includes its thumb in the rect; extend by its radius
        // so the canonical track endpoints remain x=48 and width-48.
        progress.place(at(42.5, scrub_top, width - 85.0, 32.0), &t);
        let mut prev = IconButton::control(Icon::ReaderPreviousChapter);
        prev.size = Some(t.px(15.0));
        prev.place(at(8.0, scrub_top, 32.0, 32.0));
        let mut next = IconButton::control(Icon::ReaderNextChapter);
        next.size = Some(t.px(15.0));
        next.place(at(width - 40.0, scrub_top, 32.0, 32.0));
        let return_row = at(0.0, scrub_top + 32.0, width, 44.0);
        let actions_top = return_row.bottom();
        let definitions = [
            (MenuEvent::Notes, Some(Icon::ReaderNotes), "Notes"),
            (MenuEvent::Layout, Some(Icon::ReaderLayout), "Layout"),
            (MenuEvent::Search, Some(Icon::ReaderSearch), "Search"),
            (MenuEvent::Contents, Some(Icon::ReaderContents), "Contents"),
            (
                MenuEvent::Text,
                (kind != BookKind::Text).then_some(Icon::ReaderView),
                if kind == BookKind::Text { "Text" } else { "View" },
            ),
        ];
        let visible: Vec<_> = definitions
            .into_iter()
            .filter(|(event, _, _)| {
                kind != BookKind::Comic || !matches!(event, MenuEvent::Search | MenuEvent::Contents)
            })
            .collect();
        let allocation = Rect::new(panel.x, actions_top, panel.w, panel.bottom() - actions_top);
        let slots = if wide {
            allocation.rows(visible.len(), 0)
        } else {
            allocation.inset_xy(t.px(8.0), 0).columns(visible.len(), 0)
        };
        let tools = visible
            .into_iter()
            .zip(slots)
            .map(|((event, icon, label), rect)| Tool { event, icon, label, rect, press: Press::default() })
            .collect();
        Self {
            theme: t,
            shell,
            wide,
            heading,
            meta,
            bookmark,
            progress,
            prev,
            next,
            rtl,
            return_row,
            tools,
            settled_at: None,
            ignoring: false,
            tap_owner: None,
            scrub_origin: None,
        }
    }
    pub fn set_rtl(&mut self, rtl: bool) {
        self.rtl = rtl;
        self.progress.rtl = rtl;
    }
    pub fn opened_by_swipe(&mut self, now: Instant) {
        self.settled_at = Some(now + SWIPE_SETTLE);
    }
    pub fn ignores(&mut self, g: &Gesture, now: Instant) -> bool {
        if matches!(g, Gesture::Down(_)) {
            self.ignoring = self.settled_at.is_some_and(|t| now < t);
        }
        self.ignoring
    }
    pub fn set_bookmark(&mut self, on: bool, ready: bool) {
        self.bookmark.icon = if on { Icon::ReaderBookmarkFilled } else { Icon::ReaderBookmark };
        self.bookmark.dimmed = !ready;
    }
    #[cfg(test)]
    pub fn bookmark_rect(&self) -> Rect {
        self.bookmark.rect()
    }
    #[cfg(test)]
    pub fn bookmark_filled(&self) -> bool {
        self.bookmark.icon == Icon::ReaderBookmarkFilled
    }
    #[cfg(test)]
    pub fn bookmark_dimmed(&self) -> bool {
        self.bookmark.dimmed
    }
    #[cfg(test)]
    pub fn panel(&self) -> Rect {
        self.shell.rect()
    }
    /// Stable semantic lookup for tests; presentation order follows 44A/B.
    #[cfg(test)]
    pub fn button_rects(&self) -> Vec<Rect> {
        [MenuEvent::Contents, MenuEvent::Notes, MenuEvent::Text, MenuEvent::Layout]
            .into_iter()
            .filter_map(|event| self.tools.iter().find(|t| t.event == event).map(|t| t.rect))
            .collect()
    }
    pub fn draw(&mut self, cx: &mut DrawCx, book: &MenuBook<'_>) {
        let t = &self.theme;
        // Shell/control drawing uses the accepted reference theme only here.
        let mut hints = Vec::new();
        {
            let mut local = DrawCx::new(cx.canvas, cx.text, cx.icons, t, &mut hints);
            let cx = &mut local;
            self.shell.draw(cx);
            let heading = t
                .text(TypeRole::Heading)
                .family(Family::Serif)
                .size(t.px_f32(if self.wide { 14.0 } else { 15.0 }))
                .tracking(0.0);
            cx.line(book.chapter, heading, self.heading, HAlign::Left);
            // Deliberately passive until I3.3: no fake editable page-number button.
            let label = progress_label(book.numbering, book.page, book.pages, book.percent, book.pages_stale);
            cx.line(&label, t.text(TypeRole::Secondary).tabular_numbers(), self.meta, HAlign::Left);
            self.bookmark.draw(cx);
            if book.pages_ready {
                self.progress.draw(cx);
            } else {
                cx.line("Laying out…", t.text(TypeRole::Metadata), self.progress.bounds(), HAlign::Center);
            }
            self.prev.draw(cx);
            self.next.draw(cx);
            let divider_y = self.return_row.bottom();
            self.shell.divider(cx, Rect::new(self.shell.rect().x, divider_y, self.shell.rect().w, t.px(1.0)), ROW);
            for (i, tool) in self.tools.iter().enumerate() {
                let r = tool.rect;
                let fg = if tool.press.is_down() {
                    cx.fill(r, INK_FILL);
                    cx.hint(r, RefreshMode::Fast);
                    PAPER
                } else {
                    INK
                };
                let icon = if self.wide {
                    Rect::new(r.x + t.px(16.0), r.center().y - t.px(9.0), t.px(18.0), t.px(18.0))
                } else {
                    Rect::new(r.center().x - t.px(9.0), r.center().y - t.px(16.5), t.px(18.0), t.px(18.0))
                };
                if let Some(glyph) = tool.icon {
                    cx.icon(glyph, icon, t.px(18.0), fg);
                } else {
                    cx.line(
                        "Aa",
                        TextStyle::new(t.px_f32(12.5), Weight::SemiBold, Family::Serif).gray(fg).tracking(-0.03),
                        icon,
                        HAlign::Center,
                    );
                }
                let text = if self.wide {
                    Rect::new(r.x + t.px(46.0), r.y, r.w - t.px(78.0), r.h)
                } else {
                    Rect::new(r.x, r.center().y + t.px(5.5), r.w, t.px(11.0))
                };
                let style = t
                    .text(TypeRole::Label)
                    .size(t.px_f32(if self.wide { 13.0 } else { 11.0 }))
                    .gray(if tool.press.is_down() { PAPER } else { LABEL });
                cx.line(tool.label, style, text, if self.wide { HAlign::Left } else { HAlign::Center });
                if self.wide {
                    cx.icon(
                        Icon::ReaderChevron,
                        Rect::new(r.right() - t.px(29.0), r.y, t.px(13.0), r.h),
                        t.px(13.0),
                        if tool.press.is_down() { PAPER } else { INK3 },
                    );
                    if i > 0 {
                        self.shell.divider(cx, Rect { h: t.px(1.0), ..r }, ROW);
                    }
                }
            }
            self.shell.draw_border(cx);
        }
        for hint in hints {
            cx.hint(hint.rect, hint.mode);
        }
    }
    pub fn visual_state(&self) -> (Vec<bool>, u32) {
        (
            std::iter::once(self.bookmark.is_pressed())
                .chain([self.prev.is_pressed(), self.next.is_pressed()])
                .chain(self.tools.iter().map(|t| t.press.is_down()))
                .collect(),
            self.progress.value.to_bits(),
        )
    }
    pub fn on_gesture(&mut self, g: &Gesture, pages_ready: bool) -> Option<MenuEvent> {
        match self.shell.route(g) {
            PanelGesture::Dismiss => return Some(MenuEvent::Close),
            PanelGesture::Consumed => return None,
            PanelGesture::Content => {}
        }
        if let Gesture::Down(p) = g {
            self.scrub_origin = self.progress.bounds().contains(*p).then_some(self.progress.value);
            self.tap_owner = std::iter::once(self.bookmark.rect())
                .chain([self.prev.rect(), self.next.rect(), self.progress.bounds()])
                .chain(self.tools.iter().map(|t| t.rect))
                .find(|r| r.contains(*p));
        }
        // Press is shared with legacy callers; this adopted host checks both
        // endpoints without changing those callers or allowing cross-control taps.
        let cancelled = match g {
            Gesture::Tap(p) if self.tap_owner.is_none_or(|r| !r.contains(*p)) => Some(Gesture::Cancel(*p)),
            _ => None,
        };
        let g = cancelled.as_ref().unwrap_or(g);
        if self.bookmark.on_gesture(g) {
            return Some(MenuEvent::Bookmark);
        }
        for tool in &mut self.tools {
            if tool.press.on_gesture(g, tool.rect) == Some(PressEvent::Tap) {
                return Some(tool.event);
            }
        }
        self.prev.enabled = pages_ready;
        self.next.enabled = pages_ready;
        if self.prev.on_gesture(g) {
            return Some(MenuEvent::Chapter(if self.rtl { 1 } else { -1 }));
        }
        if self.next.on_gesture(g) {
            return Some(MenuEvent::Chapter(if self.rtl { -1 } else { 1 }));
        }
        if matches!(g, Gesture::Cancel(_)) {
            // Slider's legacy cancel path reports Released; cancellation is never
            // document navigation in this adopted host. Restore only its draft.
            let _ = self.progress.on_gesture(g);
            if let Some(value) = self.scrub_origin.take() {
                self.progress.value = value;
            }
            return None;
        }
        // Keep existing release-to-seek semantics; the 250 ms document adapter
        // and presentation-confirmed Return will be integrated together in I3.3.
        if pages_ready && let Some(SliderEvent::Released(v)) = self.progress.on_gesture(g) {
            return Some(MenuEvent::Page(v as usize));
        }
        None
    }
}

fn progress_label(
    numbering: PageNumbering<'_>,
    page: usize,
    pages: usize,
    percent: Option<u32>,
    pages_stale: bool,
) -> String {
    if pages_stale {
        return String::new();
    }
    match (numbering.position_label(page, pages), percent) {
        (Some(pos), Some(percent)) => format!("{} · {percent}%", crate::gfx::isolate_bidi(&pos)),
        (Some(pos), None) => pos,
        (None, Some(percent)) => format!("{percent}%"),
        (None, None) => String::new(),
    }
}

#[cfg(test)]
pub(super) fn fit_samples(t: &Theme, screen: Rect, text: &mut crate::gfx::TextRenderer) -> Vec<crate::ui::fit::Parts> {
    use crate::ui::fit::Parts;
    let m = ReaderMenu::new(t, screen, 10, 100, BookKind::Text, false);
    // Generic fit's legacy physical target/margin floors cannot describe
    // frozen edge-docked controls. Their exact hit/allocation geometry is checked
    // below across all six reference viewports; this sweep checks text widths.
    let mut samples = Vec::new();
    for tool in &m.tools {
        let style = m.theme.text(TypeRole::Label).size(m.theme.px_f32(if m.wide { 13.0 } else { 11.0 }));
        let title = if m.wide { Rect { w: tool.rect.w - m.theme.px(78.0), ..tool.rect } } else { tool.rect };
        samples.push(
            Parts::new("ReaderMenu label", m.shell.rect(), [])
                .title(title, text.width(tool.label, style).ceil() as i32),
        );
    }
    samples
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Point;
    use crate::ui::gesture::Direction;
    fn tap(menu: &mut ReaderMenu, p: Point) -> Option<MenuEvent> {
        menu.on_gesture(&Gesture::Down(p), true);
        menu.on_gesture(&Gesture::Tap(p), true)
    }
    #[test]
    fn progress_label_shows_page_count_and_the_book_percent_once_known() {
        use crate::document::{PageMap, PageMapEntry};
        use crate::page_layout::PageNumbers;
        let empty = PageMap::default();
        let screen =
            PageNumbering { map: &empty, mode: PageNumbers::Screen, hidden: crate::reader::hidden::Hidden::none() };
        assert_eq!(progress_label(screen, 111, 438, Some(26), false), "112 / 438 · 26%");
        assert_eq!(progress_label(screen, 0, 438, Some(0), false), "1 / 438 · 0%");
        assert_eq!(progress_label(screen, 437, 438, Some(100), false), "438 / 438 · 100%");
        assert_eq!(progress_label(screen, 0, 0, Some(100), false), "100%");
        assert_eq!(progress_label(screen, 111, 438, None, false), "112 / 438");

        let map = PageMap {
            entries: vec![
                PageMapEntry { page: 2, label: "iv".into() },
                PageMapEntry { page: 7, label: "12".into() },
                PageMapEntry { page: 7, label: "13".into() },
                PageMapEntry { page: 20, label: "340".into() },
            ],
        };
        let book = PageNumbering { map: &map, mode: PageNumbers::Book, hidden: crate::reader::hidden::Hidden::none() };
        assert_eq!(progress_label(book, 7, 25, Some(26), false), "12–13 / 340 · 26%");
        assert_eq!(progress_label(book, 7, 25, None, false), "12–13 / 340");
        assert_eq!(progress_label(book, 2, 25, Some(5), false), "iv · 5%");
        // Before the first marker: no book label, so just the percentage (or empty while scrubbing).
        assert_eq!(progress_label(book, 0, 25, Some(2), false), "2%");
        assert_eq!(progress_label(book, 0, 25, None, false), "");
        // While pages are stale, the label is hidden in both modes.
        assert_eq!(progress_label(book, 7, 25, Some(26), true), "");
        assert_eq!(progress_label(screen, 111, 438, Some(26), true), "");
    }

    #[test]
    fn frozen_composition_and_actions_fit_each_profile_without_physical_resizing() {
        for (w, h, dpi) in [(600, 800, 167), (1236, 1648, 300), (1860, 2480, 300)] {
            for wide in [false, true] {
                let screen = Rect::new(0, 0, if wide { h } else { w }, if wide { w } else { h });
                let t = Theme::for_dpi(dpi);
                let mut menu = ReaderMenu::new(&t, screen, 10, 100, BookKind::Text, false);
                let expected =
                    [MenuEvent::Notes, MenuEvent::Layout, MenuEvent::Search, MenuEvent::Contents, MenuEvent::Text];
                assert_eq!(menu.tools.iter().map(|t| t.event).collect::<Vec<_>>(), expected);
                assert_eq!(menu.return_row.h, menu.theme.px(44.0));
                assert_eq!(
                    if wide { menu.panel().w } else { menu.panel().h },
                    menu.theme.px(if wide { 216.0 } else { 192.75 })
                );
                let controls: Vec<_> = std::iter::once(menu.bookmark.rect())
                    .chain([menu.prev.rect(), menu.progress.bounds(), menu.next.rect()])
                    .chain(menu.tools.iter().map(|t| t.rect))
                    .collect();
                for (i, a) in controls.iter().enumerate() {
                    assert!(menu.panel().contains_rect(a), "{screen:?}: {a:?}");
                    for b in &controls[i + 1..] {
                        assert!(a.intersect(b).is_none(), "{a:?} / {b:?}");
                    }
                }
                for (i, event) in expected.into_iter().enumerate() {
                    let p = menu.tools[i].rect.center();
                    assert_eq!(tap(&mut menu, p), Some(event));
                }
                let ribbon = menu.bookmark_rect().center();
                menu.set_bookmark(true, false);
                assert!(menu.bookmark_filled() && menu.bookmark_dimmed());
                assert_eq!(tap(&mut menu, ribbon), Some(MenuEvent::Bookmark));
                let mut comic = ReaderMenu::new(&t, screen, 0, 10, BookKind::Comic, false);
                assert_eq!(
                    comic.tools.iter().map(|t| t.event).collect::<Vec<_>>(),
                    [MenuEvent::Notes, MenuEvent::Layout, MenuEvent::Text]
                );
                let view = comic.tools[2].rect.center();
                assert_eq!(tap(&mut comic, view), Some(MenuEvent::Text));
                let mut text = crate::gfx::TextRenderer::new();
                for parts in fit_samples(&t, screen, &mut text) {
                    assert!(crate::ui::fit::check(&t, screen, &parts).is_empty());
                }
            }
        }
    }
    #[test]
    fn shell_consumes_crossing_cancel_swipe_and_long_press_without_dismissing_or_activating() {
        let t = Theme::for_dpi(300);
        let mut menu = ReaderMenu::new(&t, Rect::new(0, 0, 1236, 1648), 10, 100, BookKind::Text, false);
        let outside = Point::new(300, 300);
        let inside = menu.tools[4].rect.center();
        for (from, to) in [(outside, inside), (inside, outside)] {
            assert_eq!(menu.on_gesture(&Gesture::Down(from), true), None);
            assert_eq!(menu.on_gesture(&Gesture::Tap(to), true), None);
        }
        for end in [
            Gesture::Cancel(outside),
            Gesture::Swipe { dir: Direction::Up, from: outside, to: outside },
            Gesture::End(outside),
        ] {
            menu.on_gesture(&Gesture::Down(outside), true);
            assert_eq!(menu.on_gesture(&end, true), None);
        }
        menu.on_gesture(&Gesture::Down(inside), true);
        menu.on_gesture(&Gesture::LongPress(inside), true);
        assert_eq!(menu.on_gesture(&Gesture::End(inside), true), None);
        assert_eq!(tap(&mut menu, outside), Some(MenuEvent::Close));
    }
    #[test]
    fn swipe_settling_and_legacy_rtl_scrubbing_keep_their_ownership() {
        let t = Theme::for_dpi(300);
        let mut m = ReaderMenu::new(&t, Rect::new(0, 0, 1236, 1648), 10, 100, BookKind::Text, true);
        let now = Instant::now();
        m.opened_by_swipe(now);
        let p = m.progress.rect().center();
        assert!(m.ignores(&Gesture::Down(p), now));
        assert!(m.ignores(&Gesture::Tap(p), now + SWIPE_SETTLE));
        assert!(!m.ignores(&Gesture::Down(p), now + SWIPE_SETTLE));
        let prev = m.prev.rect().center();
        assert_eq!(tap(&mut m, prev), Some(MenuEvent::Chapter(1)));
        let left = Point::new(m.progress.rect().x + 10, p.y);
        assert!(matches!(tap(&mut m,left),Some(MenuEvent::Page(p)) if p>50));
    }
}
