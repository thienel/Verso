//! Frozen 65A–C. Eligibility/order/lifetime totals remain aggregate-owned.
//! Cached Library metadata enriches stable IDs only; retained journal names win.
use super::*;
use crate::library::{self, covers};
use crate::stats::aggregate::{BookLine, Filter};
use pagination::Pages;
use std::collections::HashMap;
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Metadata {
    pub books: HashMap<String, library::Book>,
    covers: HashMap<String, covers::CoverImage>,
}
impl Metadata {
    pub fn load(store: &Store) -> Self {
        let mut result = Self::default();
        // Enrichment is optional and bounded; never classify history from it.
        if std::fs::metadata(store.root().join("library.json")).is_ok_and(|m| m.len() <= 8 * 1024 * 1024) {
            for book in store.library().books.into_iter().take(10_000) {
                if result.covers.len() < 128
                    && let library::Cover::Ready(key) = &book.cover
                    && let Ok(image) = covers::load_small(store, key)
                {
                    result.covers.insert(book.id.clone(), image);
                }
                result.books.insert(book.id.clone(), book);
            }
        }
        result
    }
}
pub(super) struct BooksTab {
    pub filter: Filter,
    pub selected: Option<String>,
    pub metadata: std::sync::Arc<Metadata>,
    pub pages: Pages,
    pub detail_pages: Pages,
    pub anchor: Option<usize>,
    pub detail_anchor: Option<usize>,
    filters: [Press; 2],
    filter_rects: [Rect; 2],
    back: Press,
    back_rect: Rect,
    row_press: Press,
    down: Option<String>,
    identity_scroll: i32,
    identity_rect: Rect,
    identity_height: i32,
}
impl BooksTab {
    pub fn new() -> Self {
        Self {
            filter: Filter::All,
            selected: None,
            metadata: Default::default(),
            pages: Pages::new(0x6500),
            detail_pages: Pages::new(0x6501),
            anchor: None,
            detail_anchor: None,
            filters: Default::default(),
            filter_rects: [Rect::default(); 2],
            back: Press::default(),
            back_rect: Rect::default(),
            row_press: Press::default(),
            down: None,
            identity_scroll: 0,
            identity_rect: Rect::default(),
            identity_height: 0,
        }
    }
    pub fn reconcile(&mut self, h: &History) {
        if self.selected.as_ref().is_some_and(|id| h.book(id).is_none()) {
            self.selected = None;
        }
        self.down = None;
        self.row_press = Press::default();
    }
    fn available(&self, id: &str) -> bool {
        self.metadata.books.get(id).is_some_and(|b| b.available)
    }
    pub fn gesture(
        &mut self,
        g: &Gesture,
        screen: Rect,
        h: &History,
        mode: crate::store::PaginationSwipe,
        cx: &mut EventCx,
    ) {
        if self.selected.is_some() {
            // The bounded identity scroll owns gestures starting in its pane.
            if let Gesture::Swipe { dir, from, .. } = g
                && self.identity_rect.contains(*from)
            {
                use crate::ui::gesture::Direction;
                let delta = match dir {
                    Direction::Up => cx.theme.px(44.),
                    Direction::Down => -cx.theme.px(44.),
                    _ => 0,
                };
                self.identity_scroll =
                    (self.identity_scroll + delta).clamp(0, (self.identity_height - self.identity_rect.h).max(0));
                return;
            }
            if self.detail_pages.gesture(g, screen, mode, cx) {
                return;
            }
            if self.back.on_gesture(g, self.back_rect) == Some(PressEvent::Tap) {
                self.selected = None;
            }
            return;
        }
        for (i, filter) in [Filter::All, Filter::Finished].iter().enumerate() {
            if self.filters[i].on_gesture(g, self.filter_rects[i]) == Some(PressEvent::Tap) {
                if self.filter != *filter {
                    self.filter = *filter;
                    self.anchor = Some(0);
                }
                return;
            }
        }
        if self.pages.gesture(g, screen, mode, cx) {
            self.down = None;
            self.row_press = Press::default();
            return;
        }
        let books = h.books(self.filter);
        if let Gesture::Down(p) = g {
            self.down = self
                .pages
                .rows()
                .iter()
                .find(|(_, r)| r.contains(*p))
                .and_then(|(i, _)| books.get(*i))
                .map(|b| b.id.clone());
        }
        if let Some(id) = self.down.clone()
            && let Some((_, r)) = self.pages.rows().iter().find(|(i, _)| books[*i].id == id)
            && self.row_press.on_gesture(g, *r) == Some(PressEvent::Tap)
        {
            self.selected = Some(id);
            self.detail_anchor = Some(0);
            self.identity_scroll = 0;
        }
    }
    pub fn draw(&mut self, cx: &mut DrawCx, area: Rect, screen: Rect, h: &History) {
        if let Some(id) = self.selected.clone() {
            if let Some(book) = h.book(&id) {
                self.draw_detail(cx, area, screen, h, book);
                return;
            }
            self.selected = None;
        }
        let t = cx.theme;
        let wide = screen.w > screen.h;
        let toolbar = Rect { h: t.px(if wide { 44. } else { 48. }), ..area };
        self.filter_rects =
            [Rect { w: t.px(44.), ..toolbar }, Rect::new(area.x + t.px(56.), area.y, t.px(68.), toolbar.h)];
        for (i, label) in ["All", "Finished"].iter().enumerate() {
            let active = matches!((i, self.filter), (0, Filter::All) | (1, Filter::Finished));
            let r = self.filter_rects[i];
            cx.line(label, sans(t, 12., if active { Weight::SemiBold } else { Weight::Regular }), r, HAlign::Left);
            if active {
                let width = cx.text.width(label, sans(t, 12., Weight::SemiBold)).ceil() as i32;
                cx.fill(Rect::new(r.x, r.bottom() - t.px(5.), width, t.px(2.)), INK);
            }
        }
        let books = h.books(self.filter);
        cx.line(&format!("{} books", books.len()), sans(t, 11., Weight::Regular).gray(INK2), toolbar, HAlign::Right);
        let list = Rect::new(area.x, toolbar.bottom(), area.w, area.bottom() - toolbar.bottom());
        let heights = books.iter().map(|b| self.row_height(cx, b, list.w, wide)).collect();
        self.pages.layout(list, heights, if self.filter == Filter::All { 0 } else { 1 }, t);
        if let Some(first) = self.anchor.take() {
            self.pages.show_first(first);
        }
        if books.is_empty() {
            cx.line(
                if self.filter == Filter::All { "No books read yet." } else { "No books finished yet." },
                sans(t, 12., Weight::Regular).gray(INK2),
                Rect { h: t.px(60.), ..list },
                HAlign::Center,
            );
        }
        let rows = self.pages.rows();
        for (k, (i, r)) in rows.iter().enumerate() {
            self.draw_row(cx, *r, books[*i], h.provenance.health != Health::Complete, k + 1 < rows.len());
        }
        self.pages.draw(screen, cx);
    }
    fn row_metadata(&self, b: &BookLine) -> Vec<String> {
        let mut lines = Vec::new();
        if !b.authors.is_empty() {
            lines.push(b.authors.clone());
        }
        if self.filter == Filter::Finished {
            lines.push(match b.finished_dates.last() {
                Some(d) => format!("Last finished {}", long_date(*d)),
                None => "Last finished — · date unknown".into(),
            });
        }
        if !self.available(&b.id) {
            lines.push("Removed from library".into());
        }
        lines
    }
    fn row_height(&self, cx: &mut DrawCx, b: &BookLine, width: i32, wide: bool) -> i32 {
        let t = cx.theme;
        let left_w = width - t.px(44.) - t.px(104.);
        let title_h =
            (cx.text.measure(title(b), serif(t, 14., Weight::Medium).leading(19. / 14.), Some(left_w as f32)).1.ceil()
                as i32)
                .min(t.px(38.));
        let metadata = self.row_metadata(b);
        let meta_h = metadata
            .iter()
            .map(|s| {
                cx.text.measure(s, sans(t, 10., Weight::Regular).leading(1.2), Some(left_w as f32)).1.ceil() as i32
            })
            .sum::<i32>();
        (title_h + meta_h + t.px(16.)).max(t.px(if wide { 66. } else { 78. }))
    }
    fn draw_row(&self, cx: &mut DrawCx, r: Rect, b: &BookLine, partial: bool, divider: bool) {
        let t = cx.theme;
        if divider {
            cx.fill(Rect::new(r.x, r.bottom() - t.hairline, r.w, t.hairline), LINE);
        }
        let cover = Rect::new(r.x, r.center().y - t.px(22.), t.px(30.), t.px(44.));
        if let Some(image) = self.metadata.covers.get(&b.id) {
            covers::resize(image, cover.w as u32, cover.h as u32).blit(cx.canvas, cover);
        } else {
            cx.fill(cover, 0xee);
            cx.fill(Rect { w: t.px(3.), ..cover }, LINE);
        }
        let left = Rect::new(r.x + t.px(44.), r.y + t.px(8.), r.w - t.px(44.) - t.px(104.), r.h - t.px(16.));
        let style = serif(t, 14., Weight::Medium).leading(19. / 14.);
        let height = (cx.text.measure(title(b), style, Some(left.w as f32)).1.ceil() as i32).min(t.px(38.));
        cx.text.draw_lines(cx.canvas, title(b), style, Rect { h: height, ..left }, HAlign::Left, 2);
        let mut y = left.y + height;
        for meta in self.row_metadata(b) {
            let mh =
                cx.text.measure(&meta, sans(t, 10., Weight::Regular).leading(1.2), Some(left.w as f32)).1.ceil() as i32;
            cx.paragraph(
                &meta,
                sans(t, 10., Weight::Regular).leading(1.2),
                Rect::new(left.x, y, left.w, mh),
                HAlign::Left,
            );
            y += mh;
        }
        let right = Rect::new(r.right() - t.px(100.), r.center().y - t.px(20.), t.px(100.), t.px(40.));
        let time = if b.totals.secs > 0 {
            short_duration(b.totals.secs)
        } else if partial {
            "—".into()
        } else {
            "No time recorded".into()
        };
        cx.line(
            &time,
            if b.totals.secs == 0 { sans(t, 11., Weight::Regular) } else { serif(t, 14., Weight::Medium) },
            Rect { h: t.px(22.), ..right },
            HAlign::Right,
        );
        cx.line(
            status(b),
            sans(t, 10., Weight::Regular).gray(INK2),
            Rect { y: right.y + t.px(22.), h: t.px(18.), ..right },
            HAlign::Right,
        );
    }
    fn draw_detail(&mut self, cx: &mut DrawCx, area: Rect, screen: Rect, h: &History, b: &BookLine) {
        let t = cx.theme;
        let wide = screen.w > screen.h;
        let partial = h.provenance.health != Health::Complete;
        self.back_rect = Rect { w: t.px(72.), h: t.px(44.), ..area };
        cx.line("‹ Books", sans(t, 12., Weight::Medium), self.back_rect, HAlign::Left);
        cx.line(
            if partial { "Available all-time records" } else { "All-time · includes rereading" },
            sans(t, 10., Weight::Regular).gray(INK2),
            Rect { y: area.y + t.px(4.), h: t.px(18.), ..area },
            HAlign::Right,
        );
        let content = Rect::new(area.x, area.y + t.px(44.), area.w, area.h - t.px(44.));
        let identity_w = if wide { t.px(162.) } else { content.w };
        self.identity_rect = Rect::new(content.x, content.y, identity_w, t.px(if wide { 92. } else { 90. }));
        let identity = identity_text(b, &self.metadata);
        let mut title_style = serif(t, if wide { 25. } else { 28. }, Weight::SemiBold).tracking(-0.025).leading(1.12);
        let subtitle_style = serif(t, 14., Weight::Regular).leading(18. / 14.);
        let sub_h = if identity.1.is_empty() {
            0
        } else {
            cx.text.measure(&identity.1, subtitle_style, Some(identity_w as f32)).1.ceil() as i32 + t.px(2.)
        };
        let author_h = if b.authors.is_empty() { 0 } else { t.px(20.) };
        let mut title_h = 0;
        for size in (18..=if wide { 25 } else { 28 }).rev() {
            title_style = title_style.size(t.px_f32(size as f32));
            title_h = cx.text.measure(&identity.0, title_style, Some(identity_w as f32)).1.ceil() as i32;
            if title_h + sub_h + author_h <= self.identity_rect.h - t.px(4.) {
                break;
            }
        }
        self.identity_height = title_h + sub_h + author_h + t.px(4.);
        self.identity_rect.h = self.identity_rect.h.min(self.identity_height);
        self.identity_scroll = self.identity_scroll.clamp(0, (self.identity_height - self.identity_rect.h).max(0));
        let mut y = self.identity_rect.y + t.px(4.) - self.identity_scroll;
        cx.text.draw_scrolled(cx.canvas, &identity.0, title_style, self.identity_rect, y);
        y += title_h;
        if sub_h > 0 {
            cx.text.draw_scrolled(cx.canvas, &identity.1, subtitle_style, self.identity_rect, y);
            y += sub_h;
        }
        if author_h > 0 {
            cx.text.draw_scrolled(
                cx.canvas,
                &b.authors,
                sans(t, 11., Weight::Regular).gray(INK2),
                self.identity_rect,
                y + t.px(5.),
            );
        }

        let metric_area =
            Rect::new(content.x, self.identity_rect.bottom(), identity_w, t.px(if wide { 94. } else { 50. }));
        let available = self.available(&b.id);
        let state = if !available { "Removed from library" } else { status(b) };
        cx.line(
            state,
            sans(t, 10., Weight::Regular).gray(INK2),
            Rect::new(area.x + t.px(72.), area.y + t.px(22.), area.w - t.px(72.), t.px(18.)),
            HAlign::Right,
        );
        if b.totals.secs == 0 && !partial {
            let note = format!(
                "{}\nNo reading time was recorded in Verso. Imported or finished before recording began.",
                match b.finished_dates.last() {
                    Some(d) => format!("Marked finished {}.", long_date(*d)),
                    None => "Marked finished · date unknown.".into(),
                }
            );
            cx.paragraph(
                &note,
                sans(t, 11., Weight::Regular).leading(1.4),
                Rect::new(content.x, metric_area.y, identity_w, content.bottom() - metric_area.y),
                HAlign::Left,
            );
            return;
        }
        let unknown = partial && b.totals.secs == 0;
        let cells = [
            (
                if unknown { "—".into() } else { short_duration(b.totals.secs) },
                if partial { "Recorded time" } else { "Time read" },
            ),
            (if unknown { "—".into() } else { grouped(b.totals.pages) }, "Pages read"),
            (if unknown { "—".into() } else { b.days_read.to_string() }, "Reading days"),
        ];
        let metric_slots = if wide {
            vec![
                Rect { h: t.px(50.), ..metric_area },
                Rect::new(metric_area.x, metric_area.y + t.px(50.), metric_area.w / 2, t.px(44.)),
                Rect::new(metric_area.x + metric_area.w / 2, metric_area.y + t.px(50.), metric_area.w / 2, t.px(44.)),
            ]
        } else {
            metric_area.columns(3, 0)
        };
        for (i, ((value, label), r)) in cells.iter().zip(metric_slots).enumerate() {
            let value_h = t.px(if wide && i > 0 { 24. } else { 30. });
            cx.line(
                value,
                serif(t, if wide && i > 0 { 18. } else { 22. }, Weight::Medium),
                Rect { h: value_h, ..r },
                if wide { HAlign::Left } else { HAlign::Center },
            );
            cx.line(
                label,
                sans(t, 10., Weight::Regular).gray(INK2),
                Rect { y: r.y + value_h, h: t.px(20.), ..r },
                if wide { HAlign::Left } else { HAlign::Center },
            );
        }
        let dates = Rect::new(content.x, metric_area.bottom(), identity_w, t.px(if wide { 28. } else { 24. }));
        let first = b.first_read.map_or("—".into(), long_date);
        let ever_finished = b.finished || !b.finished_dates.is_empty();
        let last =
            if ever_finished { b.finished_dates.last().copied() } else { b.last_read }.map_or("—".into(), long_date);
        let date_label =
            format!("First read {first} · {} {last}", if ever_finished { "Last finished" } else { "Last read" });
        if wide {
            cx.line(
                &format!("First read {first}"),
                sans(t, 10., Weight::Regular).gray(INK2),
                Rect { h: t.px(14.), ..dates },
                HAlign::Left,
            );
            cx.line(
                &format!("{} {last}", if ever_finished { "Last finished" } else { "Last read" }),
                sans(t, 10., Weight::Regular).gray(INK2),
                Rect { y: dates.y + t.px(14.), h: t.px(14.), ..dates },
                HAlign::Left,
            );
        } else {
            cx.paragraph(&date_label, sans(t, 10., Weight::Regular).gray(INK2), dates, HAlign::Left);
        }
        let sessions = h.sessions_of(&b.id);
        let history_area = if wide {
            Rect::new(content.x + t.px(182.), content.y, content.w - t.px(182.), content.h)
        } else {
            Rect::new(content.x, dates.bottom(), content.w, content.bottom() - dates.bottom())
        };
        let heading = Rect { h: t.px(if wide { 31. } else { 24. }), ..history_area };
        cx.line("Reading history", serif(t, 15., Weight::Medium), heading, HAlign::Left);
        cx.line(&sessions.len().to_string(), sans(t, 11., Weight::Regular).gray(INK2), heading, HAlign::Right);
        let list =
            Rect::new(history_area.x, heading.bottom(), history_area.w, history_area.bottom() - heading.bottom());
        // Landscape footer spans the full workspace; session rows keep the right pane.
        let height = t.px(48.);
        let heights = vec![height; sessions.len()];
        self.detail_pages.layout(list, heights, 0, t);
        if let Some(first) = self.detail_anchor.take() {
            self.detail_pages.show_first(first);
        }
        for (i, r) in self.detail_pages.rows() {
            let e = sessions[i];
            let (a, z) = e.times();
            if i != self.detail_pages.first() {
                cx.fill(Rect { h: t.hairline, ..r }, LINE);
            }
            cx.line(&long_date(e.day), serif(t, 13., Weight::Regular), Rect { h: t.px(24.), ..r }, HAlign::Left);
            cx.line(&duration(e.session.secs), sans(t, 11., Weight::Medium), Rect { h: t.px(24.), ..r }, HAlign::Right);
            let meta = Rect { y: r.y + t.px(24.), h: t.px(20.), ..r };
            cx.line(
                &format!("{} – {}", a.h24(), z.h24()),
                sans(t, 10., Weight::Regular).gray(INK2),
                meta,
                HAlign::Left,
            );
            cx.line(&pages(e.session.pages), sans(t, 10., Weight::Regular).gray(INK2), meta, HAlign::Right);
        }
        if wide {
            self.detail_pages.footer_width(area);
        }

        self.detail_pages.draw(screen, cx);
    }
    #[cfg(feature = "desktop")]
    pub fn capture(&self, h: &History) -> serde_json::Value {
        serde_json::json!({"filter":format!("{:?}",self.filter),"selected":self.selected,"filter_rects":self.filter_rects.iter().map(|r|rect_json(*r)).collect::<Vec<_>>(),"list":self.pages.capture(),"detail":self.detail_pages.capture(),"back":rect_json(self.back_rect),"books":h.books(self.filter).iter().map(|b|serde_json::json!({"id":b.id,"title":b.title,"secs":b.totals.secs,"pages":b.totals.pages,"days":b.days_read,"sessions":b.sessions,"finished":b.finished,"dates":b.finished_dates.iter().map(|d|d.to_string()).collect::<Vec<_>>(),"available":self.available(&b.id)})).collect::<Vec<_>>()})
    }
}
fn title(b: &BookLine) -> &str {
    if b.title.trim().is_empty() { "Untitled" } else { &b.title }
}
fn status(b: &BookLine) -> &'static str {
    match (b.finished, b.finished_dates.is_empty()) {
        (true, _) => "Finished",
        (false, true) => "Reading",
        (false, false) => "Reading again",
    }
}
fn identity_text(b: &BookLine, metadata: &Metadata) -> (String, String) {
    let mut m = metadata.books.get(&b.id).map(|b| b.metadata.clone()).unwrap_or_default();
    m.title = title(b).into();
    m.authors = b.authors.clone();
    let title = m.current_title();
    (title.title.to_string(), title.subtitle.unwrap_or_default().to_string())
}
