//! Passive entry for a late/wake server position. It opens the same decision
//! without jumping. Exact anchor/fraction equivalence suppresses redundant work;
//! a different anchor on the same raster keeps a reachable decision. Source
//! provenance stays on the candidate through reflow/rotation. No decline grants
//! upload authority and no speculative render is persisted.
use super::*;
use crate::document::thread::LocateRequest;
use crate::sync::Remote;

/// A server position found in a layout, waiting to be taken or dismissed.
#[derive(Debug)]
pub(super) struct Pill {
    pub remote: Remote,
    /// Its page in layout `generation`.
    pub page: usize,
    pub progress: u32,
    pub generation: u64,
    /// Where the tap jumps: the position, or None when it was found by its
    /// percentage (the page then).
    pub jump: Option<Position>,
    /// The page it was first drawn over, as (generation, number): showing
    /// another one dismisses it.
    pub over: Option<(u64, usize)>,
}

impl Reader {
    /// Asks the book thread for the waiting position's page, once per
    /// remote and layout. A percentage alone needs no lookup.
    pub(super) fn pill_locate(&mut self, cx: &mut EventCx) {
        let Some((remote, _)) = &self.sync.pulled else { return };
        let generation = self.cache.generation;
        let pill = &self.sync.pill;
        if pill.as_ref().is_some_and(|p| p.remote == *remote && p.generation == generation)
            || (self.sync.lookup.as_ref()).is_some_and(|(r, l)| *l == *remote && r.generation == generation)
            || self.layout.busy()
            || self.pages == 0
            || self.shown.is_none()
        {
            return;
        }
        let remote = remote.clone();
        let request = self.offer.request(generation);
        let position = remote.position.clone();
        self.sync.lookup = Some((request, remote));
        match position {
            Some(position) => self.worker.send(Command::Locate { request, position }),
            None => self.pill_located(request, None, cx),
        }
    }
    /// Whether a book-thread answer is the pill's.
    pub(super) fn pill_lookup(&self, request: LocateRequest) -> bool {
        self.sync.lookup.as_ref().is_some_and(|(r, _)| *r == request)
    }
    /// The book thread's answer (`found` None: not in the book): the pill,
    /// unless the position falls on the page shown or nowhere.
    pub(super) fn pill_located(&mut self, request: LocateRequest, found: Option<(usize, u32)>, cx: &mut EventCx) {
        let Some((_, remote)) = self.sync.lookup.take_if(|(r, _)| *r == request) else { return };
        let waiting = self.sync.pulled.as_ref().is_some_and(|(r, _)| *r == remote);
        if !waiting || request.generation != self.cache.generation {
            return;
        }
        let here = (self.shown.as_ref()).filter(|p| p.generation == request.generation).map(|p| p.number);
        let page = found.map(|(page, _)| page).or_else(|| {
            let percent = remote.percent?;
            Some(offer::page_by_progress(percent, self.pages).0)
        });
        match page {
            Some(page) if Some(page) != here || !self.remote_equivalent(&remote) => {
                log::info!("server position waiting in the pill: p. {} of {}", page + 1, self.pages);
                let jump = found.and(remote.position.clone());
                let progress = found
                    .map(|(_, progress)| progress)
                    .unwrap_or_else(|| (remote.percent.unwrap_or(0.0).clamp(0.0, 1.0) * 10_000.0).round() as u32);
                self.sync.pill =
                    Some(Pill { remote, page, progress, generation: request.generation, jump, over: None });
                cx.redraw();
            }
            Some(_) => {
                self.sync.pill = None;
                self.offer.decline_server(&remote);
                self.sync.pulled = None;
            }
            None => {
                let jump = remote.position.clone();
                self.sync.pill = Some(Pill {
                    remote,
                    page: usize::MAX,
                    progress: 0,
                    generation: request.generation,
                    jump,
                    over: None,
                });
                cx.redraw();
            }
        }
    }
    /// A page reached the reader: one other than the page the pill was
    /// drawn over dismisses it, and a relayout finds its page again.
    pub(super) fn pill_shown(&mut self, cx: &mut EventCx) {
        let Some(page) = &self.shown else { return };
        let here = (page.generation, page.number);
        if let Some(pill) = &self.sync.pill {
            if pill.generation != page.generation {
                self.sync.pill = None;
            } else if pill.page == here.1 && self.remote_equivalent(&pill.remote) {
                // Turned on, or reached its page another way.
                let Some(pill) = self.sync.pill.take() else { return };
                self.offer.decline_server(&pill.remote);
                self.sync.pulled = None;
            }
        }
        self.pill_locate(cx);
    }
    /// The pill shows over a bare page in its layout, other than its own.
    pub(super) fn pill_visible(&self) -> bool {
        let Some(pill) = &self.sync.pill else { return false };
        self.sync_authorized()
            && self.recovery.is_none()
            && !self.covered
            && matches!(self.overlay, Overlay::None)
            && !self.selection.extending
            && self.selection.selected.is_none()
            && self.search_bar.is_none()
            && !self.layout.busy()
            && pill.generation == self.cache.generation
            && !self.card_visible()
            && self
                .shown
                .as_ref()
                .is_some_and(|p| p.generation == pill.generation && !self.remote_equivalent(&pill.remote))
    }
    pub(super) fn pill_label(&self) -> String {
        if self.sync.pill.is_none() {
            return String::new();
        }
        if self.sync.pill.as_ref().is_some_and(|p| p.remote.cached) {
            "Previously received".into()
        } else {
            "Reading position available".into()
        }
    }
    /// Draws the pill above `bottom`, and remembers the page under it.
    pub(super) fn draw_pill(&mut self, cx: &mut DrawCx, bottom: i32) {
        self.sync.rect = Rect::default();
        if !self.pill_visible() {
            return;
        }
        let t = cx.theme.with_reference(crate::ui::layout::ReferenceViewport::new(self.screen));
        let label = self.pill_label();
        let width = (cx.text.width(&label, t.text(crate::ui::theme::TypeRole::Label).size(t.px_f32(11.))).ceil()
            as i32
            + t.px(30.))
        .max(t.px(88.));
        let target = Rect::new(
            self.screen.x + (self.screen.w - width) / 2,
            self.screen.bottom() - bottom - t.control_target(),
            width,
            t.control_target(),
        );
        self.sync.rect = crate::ui::widgets::recovery::persistent_label(cx, target, Some(&label));
        let here = self.shown.as_ref().map(|p| (p.generation, p.number));
        if let Some(pill) = &mut self.sync.pill {
            pill.over = pill.over.or(here);
        }
    }
    /// Touches that start on the pill are its own (true); a tap jumps to
    /// its page with the way back.
    pub(super) fn pill_gesture(&mut self, g: &Gesture, cx: &mut EventCx) -> bool {
        if let Gesture::Down(p) = *g {
            self.sync.touch = self.pill_visible() && self.sync.rect.contains(p);
        }
        if !self.sync.touch {
            return false;
        }
        if g.ends_touch() {
            self.sync.touch = false;
            if matches!(g, Gesture::Tap(_))
                && let Some(pill) = self.sync.pill.take()
            {
                if self.pending_turn {
                    self.commit_turn(cx);
                }
                if !self.sync_authorized() {
                    return true;
                }
                let Some(here) = self.last_presented.as_ref().map(|p| (p.generation, p.number)) else {
                    return true;
                };
                let label =
                    if pill.page < self.pages { self.bars.hidden.point_label(pill.page) } else { "Unavailable".into() };
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .ok()
                    .and_then(|d| crate::clock::LocalDateTime::at(d.as_secs()));
                let mut card = offer::Card::new(
                    offer::Source::Server(pill.remote, 0),
                    pill.page,
                    &label,
                    pill.jump.is_none(),
                    pill.progress / 100,
                    here,
                    now,
                    cx.theme,
                    self.screen,
                );
                card.jump = pill.jump;
                card.set_here_label(format!(
                    "p. {} · {}%",
                    self.bars.hidden.point_label(here.1),
                    self.last_presented.as_ref().map_or(0, |p| p.progress / 100)
                ));
                if matches!(&card.source,offer::Source::Server(r,_) if r.cached) {
                    card.detail = format!("Previously received · {}", card.detail);
                }
                self.configure_offer_card(&mut card);
                self.offer.show(card);
                cx.redraw();
            }
        }
        true
    }
}
