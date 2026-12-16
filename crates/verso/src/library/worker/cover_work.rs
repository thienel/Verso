//! Identity and cover work on the worker thread: `Background::fingerprint_books`,
//! `use_tile_sizes`, `covers` and its `next_cover` order, and the repairs the
//! UI asks for (`repair_requested`, `repair_covers`). `cover_key` and
//! `stale_cover_keys` name the cover files a book uses.
use super::background::SAVE_EVERY;
use super::scan::{Cancelled, fingerprint};
use super::types::{push_error, working_time};
use super::*;

/// Real cover changes are batched into one index publication per interval.
const PUBLISH_INTERVAL: Duration = Duration::from_millis(250);

pub(super) fn cover_key(book: &Book, color: crate::gfx::ColorMode, stretch: bool) -> String {
    match &book.cover {
        Cover::Ready(key) | Cover::Unavailable(key) => key.clone(),
        Cover::Pending => covers::key(book, color, stretch),
    }
}
/// Cover keys the old index used that no book of the new one does: a changed
/// file or a reassigned identity gets a new key and strands the old files.
pub(super) fn stale_cover_keys(
    old: &LibraryIndex,
    new: &LibraryIndex,
    color: crate::gfx::ColorMode,
    stretch: bool,
) -> Vec<String> {
    let kept: HashSet<String> =
        new.books.iter().flat_map(|b| [cover_key(b, color, stretch), covers::key(b, color, stretch)]).collect();
    let stale: HashSet<String> =
        old.books.iter().map(|b| cover_key(b, color, stretch)).filter(|k| !kept.contains(k)).collect();
    stale.into_iter().collect()
}

enum Next {
    Interrupted,
    Repairs,
    Cover(usize),
}

impl Background {
    /// Hashes books whose identity is still unattempted. Returns whether
    /// shutdown or a queued edit interrupted it, and how many were hashed.
    pub(super) fn fingerprint_books(&mut self, errors: &mut Vec<String>) -> (bool, usize) {
        let mut fingerprinted = 0;
        let mut interrupted = false;
        for i in 0..self.index.books.len() {
            if let Some(request) = self.channel.take_warm_request() {
                self.warm(request);
            }
            if interrupted || self.channel.interrupted() {
                interrupted = true;
                break;
            }
            let book = &self.index.books[i];
            if book.available && book.fingerprint.is_empty() && !book.fingerprint_attempted {
                let channel = &self.channel;
                let result = fingerprint(&book.path, &|| channel.fingerprint_yield());
                // Shutdown and queued folder edits cancel the read. Leave the
                // book unattempted so the restarted pass hashes it again.
                if result.as_ref().is_err_and(|e| e.is::<Cancelled>()) {
                    interrupted = true;
                    break;
                }
                match result {
                    Ok(fingerprint) => {
                        let book = &mut self.index.books[i];
                        book.fingerprint = fingerprint;
                        book.fingerprint_attempted = true;
                        self.unsaved = true;
                        fingerprinted += 1;
                        if fingerprinted % SAVE_EVERY == 0 {
                            self.save(errors, "library identity");
                        }
                    }
                    Err(e) => push_error(errors, format!("Couldn't fingerprint {}: {e}", book.path.display())),
                }
            }
        }
        (interrupted, fingerprinted)
    }

    /// Moves the sizes the library drew covers at to the front of the kept
    /// list, dropping the least recent beyond [`covers::TILE_SIZES`] with
    /// their files. True when a size is new and its thumbnails are needed.
    pub(super) fn use_tile_sizes(&mut self, drawn: &[(u32, u32)]) -> bool {
        let mut sizes = self.tile_sizes.clone();
        let mut added = false;
        for &size in drawn.iter().filter(|&&s| covers::tile_size(s)) {
            match sizes.iter().position(|&s| s == size) {
                Some(i) => {
                    sizes.remove(i);
                }
                None => added = true,
            }
            sizes.insert(0, size);
        }
        if sizes == self.tile_sizes {
            return false;
        }
        for &size in sizes.iter().skip(covers::TILE_SIZES) {
            log::info!("cover size {}x{}: no longer kept", size.0, size.1);
            covers::remove_tile_size(&self.store, size);
        }
        sizes.truncate(covers::TILE_SIZES);
        if let Err(e) = covers::save_tile_sizes(&self.store, &sizes) {
            log::warn!("saving cover sizes: {e:#}");
        }
        self.tile_sizes = sizes;
        added
    }

    /// Makes missing thumbnails, visible books first, then Home's. Home shows
    /// its covers once they are all there, not after the whole library's, and
    /// not one by one. True when a scan request, folder edit or shutdown
    /// interrupted it.
    pub(super) fn covers(&mut self, errors: &mut Vec<String>) -> bool {
        let (covers_started, waited) = (Instant::now(), self.channel.waited.get());
        let mut pending: BTreeSet<_> =
            self.index.books.iter().enumerate().filter(|(_, b)| b.available).map(|(i, _)| i).collect();
        let id_indices: HashMap<_, _> = self.index.books.iter().enumerate().map(|(i, b)| (b.id.clone(), i)).collect();
        let home_books = |store: &Store| -> Vec<usize> {
            let books = store.home_summary().unwrap_or_default().books;
            books.iter().filter_map(|e| id_indices.get(&e.book.id).copied()).collect()
        };
        let mut home = home_books(&self.store);
        let mut since_publish = Instant::now();
        let (mut confirmed, mut changed, mut unsaved) = (0, 0, 0);
        let listed = self.startup_listing.take().unwrap_or_else(|| covers::Listing::of(&self.store));
        while !pending.is_empty() {
            if self.channel.take_home_request() {
                self.rebuild_home();
                home = home_books(&self.store);
            }
            if let Some(request) = self.channel.take_warm_request() {
                self.warm(request);
            }
            let (repaired, repair_changed) = self.repair_requested(errors);
            for i in repaired {
                pending.remove(&i);
            }
            if repair_changed {
                self.changed();
                unsaved += 1;
            }
            // Repairs can take the last pending books.
            if pending.is_empty() {
                break;
            }
            let next = match self.channel.next_cover(&pending, &id_indices, &home) {
                Next::Interrupted => return true,
                Next::Repairs => continue,
                Next::Cover(i) => i,
            };
            pending.remove(&next);
            match covers::generate(&self.index.books[next], &self.store, &self.tile_sizes, &listed, self.stretch_covers)
            {
                Ok(cover) if cover != self.index.books[next].cover => {
                    let next_key = match &cover {
                        Cover::Ready(k) | Cover::Unavailable(k) => Some(k.as_str()),
                        Cover::Pending => None,
                    };
                    if let Cover::Ready(old) = &self.index.books[next].cover
                        && next_key != Some(old.as_str())
                    {
                        covers::remove(&self.store, old, &self.tile_sizes);
                    }
                    self.index.books[next].cover = cover;
                    self.changed();
                    changed += 1;
                    unsaved += 1;
                }
                Ok(_) => confirmed += 1,
                Err(e) => push_error(errors, format!("Couldn't cache cover: {e}")),
            }
            if !home.is_empty() {
                home.retain(|i| pending.contains(i));
                if home.is_empty() && std::mem::take(&mut self.home_stale) {
                    self.refresh_home_metadata();
                }
            }
            if unsaved >= SAVE_EVERY {
                self.save(errors, "covers");
                unsaved = 0;
            }
            if self.unpublished && since_publish.elapsed() >= PUBLISH_INTERVAL {
                self.publish();
                since_publish = Instant::now();
            }
            self.set_status(false, true, errors);
        }
        let color = self.store.color_mode();
        let keep = self.index.books.iter().map(|b| cover_key(b, color, self.stretch_covers)).collect();
        covers::sweep_orphans(&self.store, &listed, &keep);
        let took = working_time(covers_started, self.channel.waited.get() - waited);
        log::info!("library covers: {confirmed} confirmed, {changed} changed in {took}");
        false
    }

    /// Returns the books processed and whether any cover changed.
    pub(super) fn repair_requested(&mut self, errors: &mut Vec<String>) -> (Vec<usize>, bool) {
        let ids = std::mem::take(&mut self.channel.lock().repairs);
        if ids.is_empty() {
            return (Vec::new(), false);
        }
        let (repaired, changed) = repair_covers(
            &mut self.index,
            &ids,
            &self.store,
            &self.tile_sizes,
            self.stretch_covers,
            &mut self.attempted,
            errors,
        );
        if !repaired.is_empty() {
            self.channel.lock().repaired.extend(repaired.iter().map(|&i| self.index.books[i].id.clone()));
            self.channel.waker.wake();
        }
        (repaired, changed)
    }
}

/// Returns the indices processed and whether a cover changed. Unknown,
/// unavailable and already attempted books are skipped without a reply, so a
/// persistent failure cannot loop.
fn repair_covers(
    index: &mut LibraryIndex,
    ids: &[String],
    store: &Store,
    tile_sizes: &[(u32, u32)],
    stretch: bool,
    attempted: &mut HashSet<String>,
    errors: &mut Vec<String>,
) -> (Vec<usize>, bool) {
    let mut repaired = Vec::new();
    let mut changed = false;
    for id in ids {
        let Some(i) = index.books.iter().position(|b| &b.id == id && b.available) else { continue };
        if !attempted.insert(covers::key(&index.books[i], store.color_mode(), stretch)) {
            continue;
        }
        match covers::repair(&index.books[i], store, tile_sizes, stretch) {
            Ok(cover) if cover != index.books[i].cover => {
                index.books[i].cover = cover;
                changed = true;
            }
            Ok(_) => {}
            Err(e) => push_error(errors, format!("Couldn't cache cover: {e}")),
        }
        repaired.push(i);
    }
    (repaired, changed)
}

impl Channel {
    fn next_cover(&self, pending: &BTreeSet<usize>, id_indices: &HashMap<String, usize>, home: &[usize]) -> Next {
        let mut state = self.lock();
        while (state.paused || state.covers_paused > 0)
            && !state.stop
            && !state.requested
            && state.changes.is_empty()
            && state.mark_finished_requests.is_empty()
            && state.delete_requests.is_empty()
            && state.finished_request.is_none()
            && state.sleep_cover_request.is_none()
            && !state.home_requested
            && (state.paused || state.warm_request.is_none())
            && state.stretch_covers.is_none()
        {
            state = self.wait(state);
        }
        // Removing or adding shifts book indices, so stop this cover pass. Only
        // edits that asked for a scan pass trigger one.
        if !state.changes.is_empty() {
            if state.changes.iter().any(|(_, _, rescan)| *rescan) {
                state.requested = true;
            }
            return Next::Interrupted;
        }
        if state.stop
            || state.requested
            || !state.mark_finished_requests.is_empty()
            || !state.delete_requests.is_empty()
            || state.finished_request.is_some()
            || state.sleep_cover_request.is_some()
            || state.home_requested
            || (!state.paused && state.warm_request.is_some())
            || state.stretch_covers.is_some()
        {
            return Next::Interrupted;
        }
        if !state.repairs.is_empty() {
            return Next::Repairs;
        }
        let visible = state.priority.iter().filter_map(|id| id_indices.get(id).copied());
        let first = visible.chain(home.iter().copied()).find(|i| pending.contains(i));
        Next::Cover(first.unwrap_or_else(|| *pending.first().unwrap()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn application_requests_interrupt_before_during_and_after_paused_waits() {
        // The wait counter is incremented under the Condvar's mutex. Acquiring
        // that mutex with a new count proves the worker released it to park;
        // no timing sleep decides when to submit or supersede a request.
        for wait in ["cover", "fingerprint", "scan"] {
            for covers_only in [false, true] {
                if wait == "scan" && covers_only {
                    continue; // Scanning remains allowed during CoverPause.
                }
                for request in ["home", "finished", "warm", "edit", "stop"] {
                    if request == "warm" && (wait == "scan" || !covers_only) {
                        continue; // Reader pause deliberately defers warm work.
                    }
                    for arrival in ["before", "parked", "after wake"] {
                        let shared = Arc::new(SyncState {
                            state: Mutex::new(Shared {
                                paused: !covers_only,
                                covers_paused: usize::from(covers_only),
                                ..Default::default()
                            }),
                            wake: Condvar::new(),
                            applied: Condvar::new(),
                        });
                        let submit = |s: &mut Shared| match request {
                            "home" => s.home_requested = true,
                            "finished" => {
                                s.finished_request = Some(FinishedRequest {
                                    seq: 2,
                                    current: crate::library::finished::sample_book("current"),
                                    candidate: None,
                                })
                            }
                            "warm" => {
                                s.warm_request = Some(WarmRequest {
                                    seq: 2,
                                    navigation: Navigation::default(),
                                    per_page: 1,
                                    folder_preview: FolderPreview::Icon,
                                    need_states: true,
                                    known_ranks: None,
                                    sort: Sort::Title,
                                })
                            }
                            "edit" => s.changes.push((1, PathChange::Remove("/removed".into()), false)),
                            "stop" => s.stop = true,
                            _ => unreachable!(),
                        };
                        if arrival == "before" {
                            submit(&mut shared.state.lock().unwrap());
                        }
                        let thread_shared = shared.clone();
                        let (tx, rx) = std::sync::mpsc::channel();
                        let join = std::thread::spawn(move || {
                            let channel =
                                Channel { shared: thread_shared, waker: Waker::new(|| {}), waited: Default::default() };
                            let interrupted = match wait {
                                "cover" => matches!(
                                    channel.next_cover(&BTreeSet::from([0]), &HashMap::new(), &[]),
                                    Next::Interrupted
                                ),
                                "fingerprint" => channel.fingerprint_yield(),
                                "scan" => channel.yield_point(),
                                _ => unreachable!(),
                            };
                            tx.send(interrupted).unwrap();
                        });
                        if arrival != "before" {
                            let (mut s, timeout) = shared
                                .applied
                                .wait_timeout_while(shared.state.lock().unwrap(), Duration::from_secs(2), |s| {
                                    s.waits == 0
                                })
                                .unwrap();
                            assert!(!timeout.timed_out(), "{wait} never parked");
                            if arrival == "after wake" {
                                let count = s.waits;
                                shared.wake.notify_all(); // Spurious notification, then re-park.
                                let (again, timeout) = shared
                                    .applied
                                    .wait_timeout_while(s, Duration::from_secs(2), |s| s.waits == count)
                                    .unwrap();
                                assert!(!timeout.timed_out(), "{wait} never re-parked");
                                s = again;
                            }
                            submit(&mut s);
                            shared.wake.notify_all();
                        }
                        let result = rx.recv_timeout(Duration::from_secs(2));
                        {
                            let mut s = shared.state.lock().unwrap();
                            assert_eq!(s.paused, !covers_only);
                            assert_eq!(s.covers_paused, usize::from(covers_only));
                            s.stop = true;
                            shared.wake.notify_all();
                        }
                        join.join().unwrap();
                        assert!(result.unwrap_or_else(|e| panic!("{wait}/{request}/{arrival}: {e}")));
                    }
                }
            }
        }
    }

    #[test]
    fn reader_pause_keeps_superseded_warm_work_parked_until_resume() {
        for cover in [false, true] {
            let shared = Arc::new(SyncState {
                state: Mutex::new(Shared { paused: true, ..Default::default() }),
                wake: Condvar::new(),
                applied: Condvar::new(),
            });
            let other = shared.clone();
            let (tx, rx) = std::sync::mpsc::channel();
            let join = std::thread::spawn(move || {
                let channel = Channel { shared: other, waker: Waker::new(|| {}), waited: Default::default() };
                let interrupted = if cover {
                    matches!(channel.next_cover(&BTreeSet::from([0]), &HashMap::new(), &[]), Next::Interrupted)
                } else {
                    channel.fingerprint_yield()
                };
                tx.send(interrupted).unwrap();
            });
            let mut state = shared.state.lock().unwrap();
            for seq in [1, 2] {
                let count = state.waits;
                state.warm_request = Some(WarmRequest {
                    seq,
                    navigation: Navigation::default(),
                    per_page: 1,
                    folder_preview: FolderPreview::Icon,
                    need_states: true,
                    known_ranks: None,
                    sort: Sort::Title,
                });
                shared.wake.notify_all();
                let (again, timeout) =
                    shared.applied.wait_timeout_while(state, Duration::from_secs(2), |s| s.waits == count).unwrap();
                assert!(!timeout.timed_out());
                state = again;
                assert!(matches!(rx.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty)));
            }
            assert_eq!(state.warm_request.as_ref().unwrap().seq, 2);
            state.paused = false;
            shared.wake.notify_all();
            drop(state);
            let result = rx.recv_timeout(Duration::from_secs(2));
            {
                let mut s = shared.state.lock().unwrap();
                s.stop = true;
                shared.wake.notify_all();
            }
            join.join().unwrap();
            assert!(result.unwrap());
        }
    }

    #[test]
    fn finished_query_interrupts_paused_cover_wait_without_resuming_covers() {
        for covers_only in [false, true] {
            let shared = Arc::new(SyncState {
                state: Mutex::new(Shared {
                    paused: !covers_only,
                    covers_paused: usize::from(covers_only),
                    finished_request: Some(FinishedRequest {
                        seq: 1,
                        current: crate::library::finished::sample_book("current"),
                        candidate: None,
                    }),
                    ..Default::default()
                }),
                wake: Condvar::new(),
                applied: Condvar::new(),
            });
            let thread_shared = shared.clone();
            let (tx, rx) = std::sync::mpsc::channel();
            let join = std::thread::spawn(move || {
                let channel = Channel { shared: thread_shared, waker: Waker::new(|| {}), waited: Default::default() };
                let interrupted =
                    matches!(channel.next_cover(&BTreeSet::from([0]), &HashMap::new(), &[]), Next::Interrupted);
                tx.send(interrupted).unwrap();
            });
            let result = rx.recv_timeout(Duration::from_secs(1));
            // Always release/join the actual wait, even on the regressed path.
            {
                let mut state = shared.state.lock().unwrap();
                assert_eq!(state.paused, !covers_only);
                assert_eq!(state.covers_paused, usize::from(covers_only));
                state.stop = true;
                shared.wake.notify_all();
            }
            join.join().unwrap();
            assert!(result.unwrap());
        }
    }
}
