//! Reader-owned Finished session/request and exact direct-open validation.
//! Query results never authorize saves. Next first crosses the I4.2 required
//! FIFO/Flush barrier, then revalidates the exact book on Library's worker,
//! and only then closes via the production path. Retry retains that Book.
use super::*;
use crate::library::worker::{FinishedReply, FinishedRequest};
use crate::library::{Book, Cover, Metadata as LibraryMetadata};

#[derive(Default)]
pub(super) struct FinishedSession {
    pub current: Option<Book>,
    pub seq: Option<u64>,
    pub reply: Option<FinishedReply>,
    pub due: Option<Instant>,
    pending: Option<Book>,
    attempts: u8,
}
impl FinishedSession {
    pub fn attempts(&self) -> u8 {
        self.attempts
    }
}
impl Reader {
    pub(super) fn finished_current(&self) -> Book {
        let mut book = self.finished_session.current.clone().unwrap_or_else(|| Book {
            id: self.id.clone(),
            path: self.book_path.clone().unwrap_or_default(),
            metadata: LibraryMetadata {
                title: if self.metadata.title.is_empty() {
                    self.book_path.as_deref().map(file_title).unwrap_or_default()
                } else {
                    self.metadata.title.clone()
                },
                authors: self.metadata.authors.clone(),
                ..Default::default()
            },
            legacy_id: String::new(),
            annotation_id: String::new(),
            fingerprint: String::new(),
            fingerprint_attempted: false,
            stamp: Default::default(),
            cover: Cover::Pending,
            available: true,
            metadata_pending: false,
            error: None,
        });
        if book.metadata.title.trim().is_empty() {
            book.metadata.title = if self.metadata.title.is_empty() {
                self.book_path.as_deref().map(file_title).unwrap_or_default()
            } else {
                self.metadata.title.clone()
            };
        }
        if book.metadata.authors.trim().is_empty() {
            book.metadata.authors = self.metadata.authors.clone();
        }
        book
    }
    pub(super) fn cancel_finished(&mut self) {
        if let Some(seq) = self.finished_session.seq.take()
            && let Some(worker) = self.store.running_library_worker()
        {
            worker.cancel_finished(seq);
        }
        self.finished_session.reply = None;
        self.finished_session.pending = None;
        self.finished_session.due = None;
    }
    pub(super) fn begin_finished(&mut self) {
        self.cancel_finished();
        self.finished_session.attempts = 0;
        self.request_finished(None);
    }
    fn request_finished(&mut self, candidate: Option<Book>) {
        let Some(worker) = self.store.running_library_worker() else { return };
        let seq = worker.request_finished(FinishedRequest {
            seq: 0,
            current: self.finished_current(),
            candidate: candidate.clone(),
        });
        self.finished_session.seq = Some(seq);
        self.finished_session.pending = candidate;
        self.finished_session.attempts = self.finished_session.attempts.saturating_add(1);
        self.finished_session.due = Some(Instant::now() + Duration::from_millis(50));
    }
    pub(super) fn validate_finished_open(&mut self, book: Book, cx: &mut EventCx) -> Action {
        if let Err(e) = self.save_all_and_dictionary() {
            log::error!("saving before recommendation: {e:#}");
            self.show_save_recovery(recovery::Intent::Close(Leave::Next(Box::new(book))));
            cx.redraw();
            return Action::None;
        }
        if self.store.running_library_worker().is_none() {
            cx.contextual_toast("This book couldn't be verified. Stay here and try again.", None);
            return Action::None;
        }
        self.request_finished(Some(book));
        cx.redraw();
        Action::None
    }
    pub(super) fn poll_finished(&mut self, cx: &mut EventCx) -> Option<Action> {
        if !matches!(self.overlay, Overlay::End(_)) {
            if self.finished_session.seq.is_some() || self.finished_session.reply.is_some() {
                self.cancel_finished();
            }
            return None;
        }
        if self.recovery.is_some() {
            return None;
        }
        let worker = self.store.running_library_worker()?;
        self.finished_session.due = Some(cx.now + Duration::from_millis(250));
        if let Some(seq) = self.finished_session.seq {
            self.finished_session.due = Some(cx.now + Duration::from_millis(50));
            if let Some(reply) = worker.take_finished(seq, &self.store) {
                self.finished_session.seq = None;
                self.finished_session.due = Some(cx.now + Duration::from_millis(250));
                log::debug!(
                    "Finished query {} for {}: {} records, {} state reads, {} cards, incomplete={}, {:?}",
                    reply.seq,
                    reply.current,
                    reply.inspected,
                    reply.reads,
                    reply.selection.books.len(),
                    reply.selection.incomplete,
                    reply.elapsed
                );
                if reply.current != self.id {
                    return None;
                }
                if let Some(book) = self.finished_session.pending.take() {
                    if reply.candidate.as_ref().is_some_and(|b| b.id == book.id && b.path == book.path) {
                        return Some(self.close_for_destination(Leave::Next(Box::new(book)), cx));
                    }
                    cx.contextual_toast("This book couldn't be verified. Stay here and try again.", None);
                    self.begin_finished();
                } else {
                    if let Some(current) = &reply.completed {
                        self.finished_session.current = Some(current.clone());
                    }
                    self.finished_session.reply = Some(reply);
                }
                self.restore_end(cx.theme);
                cx.redraw();
            }
        } else if self.finished_session.reply.as_ref().is_some_and(|r| !worker.finished_is_current(r, &self.store)) {
            if self.finished_session.attempts < 3 {
                self.request_finished(None);
            }
            self.finished_session.reply = None;
            self.restore_end(cx.theme);
            cx.redraw();
        }
        None
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        self.cancel_finished();
    }
}
