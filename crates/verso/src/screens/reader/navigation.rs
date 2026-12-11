//! Navigation integration on the existing Reader/worker/presentation lifecycle.
//! Requested coordinates never replace the last presented origin. Rotation snapshots
//! carry only the book and document anchor; numeric drafts must be entered again.
use super::*;
use crate::screens::reader_menu::{Identity, Resume};

impl Reader {
    pub(super) fn navigation_identity(&self) -> Identity {
        Identity {
            book: self.id.clone(),
            session: self.bars.opened,
            layout: self.cache.generation,
            page_map: self.page_map_generation,
        }
    }
    pub(super) fn sync_menu_navigation(&mut self, now: Instant) {
        let identity = self.navigation_identity();
        if let Overlay::Menu(menu) = &mut self.overlay {
            menu.set_capabilities(
                self.pdf.is_none() || self.metadata.searchable,
                !self.toc.is_empty() || self.contents_pending || self.contents_failed,
            );
            menu.synchronize(
                identity,
                self.pages,
                !self.layout.busy() && !self.bars.pages_stale && self.error.is_none(),
                now,
            );
        }
    }
    pub fn navigation_resume(&self) -> Option<Resume> {
        let editing = matches!(&self.overlay, Overlay::Menu(m) if m.editing());
        (self.back.is_some() || editing).then(|| Resume {
            book: self.id.clone(),
            origin: self.back.as_ref().map(|o| o.position.clone()),
            editing,
        })
    }
    pub fn restore_navigation(&mut self, resume: Option<&Resume>) {
        let Some(resume) = resume.filter(|r| r.book == self.id) else { return };
        if self.back.as_ref().map(|o| &o.position) != resume.origin.as_ref() {
            self.back =
                resume.origin.as_ref().map(|position| Origin { position: position.clone(), page: 0, generation: 0 });
        }
        if resume.editing
            && let Overlay::Menu(menu) = &mut self.overlay
        {
            menu.restore_editor();
        }
        self.resolve_return();
    }
    /// A newer request cannot expose a superseded raster that never reached the screen.
    /// Keep an Arc to the existing pool buffer; never allocate a second document raster.
    pub(super) fn retain_presented(&mut self) {
        let Some(presented) = self.last_presented.as_ref() else { return };
        if self.shown.as_ref().is_none_or(|shown| !Arc::ptr_eq(shown, presented)) {
            self.shown = Some(presented.clone());
            self.page_status = None;
            self.stats_turn = Turn::Jump;
            if !self.trying_text() {
                self.anchor = presented.position.clone();
            }
        }
    }
    pub(super) fn clear_return(&mut self) {
        if self.returning {
            self.retain_presented();
            self.jump = 0;
            self.jump_destination = None;
            self.pending_position = None;
            self.turn_pending = false;
            self.target_shown();
        }
        self.back = None;
        self.back_lookup = None;
        self.returning = false;
        self.return_destination = None;
    }
    pub(super) fn resolve_return(&mut self) {
        let Some(origin) = &self.back else { return };
        if self.layout.busy()
            || self.page_map_generation != self.cache.generation
            || origin.generation == self.cache.generation
            || self.back_lookup.is_some_and(|r| r.generation == self.cache.generation)
        {
            return;
        }
        let position = origin.position.clone();
        // Share the existing non-reused Locate request allocator with offers/pills.
        let request = self.offer.request(self.cache.generation);
        self.back_lookup = Some(request);
        self.worker.send(Command::Locate { request, position });
    }
    pub(super) fn return_located(
        &mut self,
        request: crate::document::thread::LocateRequest,
        found: Option<(usize, u32)>,
        cx: &mut EventCx,
    ) {
        if self.back_lookup.take_if(|r| *r == request).is_none() || request.generation != self.cache.generation {
            return;
        }
        if let (Some(origin), Some((page, _))) = (&mut self.back, found) {
            origin.page = page;
            origin.generation = request.generation;
        }
        // A missing projection retains the anchor and generic Return action.
        cx.redraw();
    }
    pub(super) fn navigation_presented(&mut self) {
        self.navigation_presented_at(Instant::now());
    }
    pub(super) fn navigation_presented_at(&mut self, now: Instant) {
        // Preview rasters are not reading positions. Keep the last valid origin.
        if !self.presentation_ready() {
            return;
        }
        let Some(page) = self.shown.as_ref().filter(|p| p.generation == self.cache.generation) else { return };
        let destination = (page.generation, page.number, page.part);
        let different =
            self.last_presented.as_ref().is_none_or(|p| (p.generation, p.number) != (page.generation, page.number));
        if different {
            // A rendered intermediate page is not a timed reading step.
            let turn = match &self.last_presented {
                Some(p)
                    if p.generation == page.generation
                        && self.stats_turn == Turn::Forward
                        && p.number + 1 == page.number =>
                {
                    Turn::Forward
                }
                Some(p)
                    if p.generation == page.generation
                        && self.stats_turn == Turn::Back
                        && page.number + 1 == p.number =>
                {
                    Turn::Back
                }
                _ => Turn::Jump,
            };
            self.stats_turn = turn;
            if self.reading_bare() {
                if let Some(sample) = self.bars.sampler.shown(now, page.offset, turn) {
                    self.bars.speed.add(sample);
                    self.bars.global_speed.add(sample);
                    self.bars.unsaved_seed = true;
                }
            } else {
                self.bars.sampler.reset();
            }
        }

        self.last_presented = Some(page.clone());
        self.search_presented(destination);
        self.request_search_marks();
        if self.returning && self.return_destination == Some(destination) {
            self.clear_return();
            self.navigation_redraw = true;
            self.worker.waker().wake();
        }
    }
}
