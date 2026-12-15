//! Drawing helpers shared by the reader's files: `bar_data` (what the bars
//! show) and `same_pixels` (whether a page draws as the one shown).
use super::*;

/// Whether `next` draws exactly as `shown` does, highlights included.
pub(super) fn same_pixels(shown: &Page, next: &Page) -> bool {
    (shown.color, shown.dark, shown.contrast) == (next.color, next.dark, next.contrast)
        && shown
            .painted
            .iter()
            .map(|p| (p.rect, p.style, p.color))
            .eq(next.painted.iter().map(|p| (p.rect, p.style, p.color)))
        && *shown.pixels == *next.pixels
}
/// What the bars show for `page` (or the target page before one is shown).
pub(super) fn bar_data<'a>(
    toc: &'a [TocEntry],
    metadata: &'a Metadata,
    page_map: &'a PageMap,
    page: Option<&Page>,
    target: usize,
    pages: usize,
    bars: &'a BarState,
) -> reader::bars::BarData<'a> {
    let measured = bars.speed.value().or_else(|| bars.global_speed.value());
    reader::bars::BarData {
        toc,
        title: &metadata.title,
        author: &metadata.authors,
        // A preview's number belongs to its partial layout, not to these
        // contents and page count: the anchor's page in them stands in. Its
        // progress counts text, the same in any layout.
        page: page.filter(|_| !bars.pages_stale).map_or(target, |p| p.number),
        pages,
        progress: page.map_or(0, |p| bars.progress(p)),
        offset: page.and_then(|p| p.offset),
        text: bars.text.as_deref(),
        hidden: Some(&bars.hidden),
        ticks: bars.ticks.as_deref(),
        // The book's own speed, else the one carried over from other books
        // (a book with a few samples of its own has started from neither),
        // else a typical one: time left shows from the first page.
        speed: Some(measured.unwrap_or(crate::reader::speed::TYPICAL_CHARS_PER_SEC)),
        speed_estimated: measured.is_none(),
        page_map: Some(page_map),
        fixed: page.is_some_and(|p| pdf::parse_position(&p.position).is_some()),
        clock: bars.clock,
        battery: bars.battery,
        pages_stale: bars.pages_stale,
        unsaved: false,
        processing: None,
    }
}

/// Actual presented context carried back to Home after the durable exit gate.
/// This is session-only; an unopened/stale layout never supplies page estimates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct HomeReading {
    pub id: String,
    pub page: usize,
    pub progress: u32,
    pub chapter: Option<String>,
    pub book: [Option<String>; 3],
    pub chapter_values: [Option<String>; 3],
}
impl Reader {
    pub(super) fn arm_processing(&mut self, now: Instant) {
        if let Some(label) = self.pending_processing().filter(|s| *s != "Updating layout…") {
            self.processing_at = Some((label, now + Duration::from_millis(150)));
            self.processing_visible = false;
        }
    }
    pub(super) fn pending_processing(&self) -> Option<&'static str> {
        if self.shown.is_none() || self.error.is_some() {
            return None;
        }
        if self.layout_notice() {
            return Some("Updating layout…");
        }
        if self.annotations.pending {
            return Some("Saving…");
        }
        if self.image_pending.is_some() {
            return Some("Loading image…");
        }
        if self.link_pending.is_some() {
            return Some("Opening link…");
        }
        if self.selection.busy() {
            return Some("Selecting…");
        }
        if self.shown.as_ref().is_some_and(|p| {
            (self.turn_pending && !self.is_target(p))
                || (self.cache.pending(self.target, self.target_part)
                    && (!self.is_target(p) || p.contrast != self.contrast() || p.dark != self.dark))
        }) {
            return Some("Loading page…");
        }
        None
    }
    pub(super) fn processing_message(&self) -> Option<&'static str> {
        let label = self.pending_processing()?;
        if self.layout_notice() || self.processing_at.is_some_and(|(old, _)| old == label && self.processing_visible) {
            Some(label)
        } else {
            None
        }
    }

    pub(crate) fn home_reading(&self) -> Option<HomeReading> {
        if let Some(closed) = &self.closed_home {
            return Some(closed.clone());
        }
        let page = self.shown.as_ref().filter(|p| p.generation == self.cache.generation)?;
        if self.bars.pages_stale || self.layout.busy() || self.error.is_some() {
            return None;
        }
        let mut data =
            bar_data(&self.toc, &self.metadata, &self.page_map, Some(page), self.target, self.pages, &self.bars);
        // Home never invents a typical-speed estimate.
        if data.speed_estimated {
            data.speed = None;
        }
        let value = |item| {
            data.text(item).map(|text| {
                if text.head.is_empty() {
                    text.tail
                } else if text.tail.is_empty() {
                    text.head
                } else {
                    format!("{} · {}", text.head, text.tail)
                }
            })
        };
        let chapter =
            reader::chapter(&self.toc, page.number).map(|i| self.toc[i].title.clone()).filter(|s| !s.trim().is_empty());
        use crate::page_layout::BarItem;
        Some(HomeReading {
            id: self.id.clone(),
            page: page.number,
            progress: self.bars.progress(page),
            chapter,
            book: [
                value(BarItem::PageTotal),
                Some(format!(
                    "{} pages left in book",
                    self.bars
                        .hidden
                        .main_before(self.pages)
                        .saturating_sub(self.bars.hidden.main_before(page.number + 1))
                )),
                value(BarItem::TimeLeftBook),
            ],
            chapter_values: [
                value(BarItem::PageInChapter),
                value(BarItem::PagesLeft).map(|s| format!("{s} in chapter")),
                value(BarItem::TimeLeftChapter),
            ],
        })
    }
}
