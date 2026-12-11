//! Resolving the saved entries for the current layout, and what that
//! says about a page.

use super::*;

impl State {
    pub(super) fn begin_edit(&mut self) {
        if self.before_edit.is_none() {
            self.before_edit = Some((self.collection.clone(), self.resolved.clone()));
        }
    }
    pub fn revise_failed(&mut self) {
        if !self.pending && self.save_error.take().is_some() {
            if let Some((collection, resolved)) = self.before_edit.take() {
                self.collection = collection;
                self.resolved = resolved;
            }
            self.transition = None;
        }
    }
    pub fn visible_records(&self) -> &[Annotation] {
        self.before_edit.as_ref().map_or(&self.collection.records, |(c, _)| &c.records)
    }
    pub fn resolve(&mut self, generation: u64, worker: &Worker) {
        self.resolve_with(generation, &mut |c| worker.send(c));
    }
    pub(super) fn resolve_with(&mut self, generation: u64, send: &mut dyn FnMut(Command)) {
        if !self.ready {
            return;
        }
        self.invalidate_import("Highlights changed. Preview the import again.");
        // The book thread drops a request from an older layout unanswered,
        // and a reply under an older resolution would be dropped here anyway.
        self.bookmark_request = None;
        self.resolving = true;
        self.revision += 1;
        self.resolved.clear();
        send(Command::Resolve {
            generation,
            revision: self.revision,
            records: self.collection.records.clone(),
            fingerprint: self.fingerprint(),
            preview: false,
        });
    }
    /// The open book's content fingerprint, once loaded.
    pub(super) fn fingerprint(&self) -> String {
        self.service.as_ref().map(|w| w.book.fingerprint.clone()).unwrap_or_default()
    }
    /// The saved index of highlight `number`, counting highlights only in
    /// saved order (what `Page::annotations` holds).
    pub fn highlight(&self, number: usize) -> Option<usize> {
        self.visible_records().iter().enumerate().filter(|(_, a)| a.kind == Kind::Highlight).nth(number).map(|(i, _)| i)
    }
    /// Whether a page rendered under `revision` paints the current records'
    /// highlights. Never while a resolution runs: their numbers may change.
    pub fn paints_current(&self, revision: u64) -> bool {
        !self.resolving && revision == self.painted
    }
    /// Whether a resolved highlight covers `page` in the current layout.
    pub fn highlighted(&self, page: usize) -> bool {
        self.resolved.iter().any(|e| {
            e.page.is_some_and(|first| (first..=e.last).contains(&page))
                && self.collection.records.get(e.index).is_some_and(|a| a.kind == Kind::Highlight)
        })
    }
    /// The saved entries are still loading or being checked for this layout
    /// (the bookmark button is dimmed meanwhile).
    pub fn checking(&self) -> bool {
        !self.ready || self.resolving
    }
    /// The page of each saved entry in the current layout, by saved index;
    /// None while locating and for unresolved entries.
    pub fn pages(&self) -> Vec<Option<usize>> {
        let mut pages = vec![None; self.visible_records().len()];
        if !self.resolving {
            for e in self.before_edit.as_ref().map_or(&self.resolved, |(_, r)| r) {
                if let Some(p) = pages.get_mut(e.index) {
                    *p = e.page;
                }
            }
        }
        pages
    }
    /// Entry indices in reading order; unresolved entries (and all entries,
    /// until a resolution completes) follow in saved order.
    pub fn ordered(&self) -> Vec<usize> {
        let resolved = self.before_edit.as_ref().map_or(&self.resolved, |(_, r)| r);
        if resolved.len() == self.visible_records().len() {
            resolved.iter().map(|e| e.index).collect()
        } else {
            (0..self.visible_records().len()).collect()
        }
    }
}
