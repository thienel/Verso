//! Bounded, read-only Finished queries on the existing Library thread, including
//! while Reader pauses scan/cover/warm work. One coalescing request/result. No
//! index clone, directory enumeration, source metadata parse or derived Home read.
//! Published Series/Author/physical-folder membership precedes Library fallback;
//! only visited members are ranked. Oversized pools or missing published groups
//! cannot establish global ranking or complete Library knowledge.
//! Limits: 1024 index records, 64 roots, 8 MiB inspected metadata, 16 state reads
//! per batch, 256 KiB/state, 64 KiB/metadata record (64 creators/subjects),
//! two bounded cached PNGs and a 1.5 s cooperative deadline. Blocking filesystem
//! calls cannot be preempted. Exhaustion retains verified cards, never completion.
use super::*;
use crate::library::finished::{Selection, Selector};

pub const BOOK_LIMIT: usize = 1024;
const METADATA_LIMIT: usize = 8 * 1024 * 1024;
const BATCH: usize = 16;

#[derive(Clone)]
pub struct FinishedRequest {
    pub seq: u64,
    pub current: Book,
    /// Revalidate exactly this destination after the required save, never reselect.
    pub candidate: Option<Book>,
}
#[derive(Clone, PartialEq, Eq)]
pub struct Receipt {
    publication: u64,
    status_generation: u64,
    revision: u64,
    rescan: u64,
    roots: Vec<PathBuf>,
    text: TextFiles,
    saves: u64,
}
pub struct FinishedReply {
    pub seq: u64,
    pub current: String,
    pub completed: Option<Book>,
    pub selection: Selection,
    pub candidate: Option<Book>,
    pub reads: usize,
    pub inspected: usize,
    pub elapsed: Duration,
    pub covers: Vec<Option<covers::CoverImage>>,
    receipt: Receipt,
}
fn receipt(state: &Shared, store: &Store) -> Receipt {
    Receipt {
        publication: state.publication,
        status_generation: state.status_generation,
        revision: state.revision,
        rescan: state.rescans,
        roots: state.wanted.iter().take(65).cloned().collect(),
        text: state.wanted_text_files,
        saves: store.reading_revision(),
    }
}
impl Worker {
    pub fn request_finished(&self, mut request: FinishedRequest) -> u64 {
        let mut state = self.state();
        state.finished_seq = state.finished_seq.wrapping_add(1);
        request.seq = state.finished_seq;
        state.finished_request = Some(request);
        state.finished_reply = None;
        self.inner.shared.wake.notify_all();
        state.finished_seq
    }
    pub fn cancel_finished(&self, seq: u64) {
        let mut state = self.state();
        if state.finished_seq == seq {
            state.finished_seq = state.finished_seq.wrapping_add(1);
            state.finished_request = None;
            state.finished_reply = None;
        }
    }
    pub fn take_finished(&self, seq: u64, store: &Store) -> Option<FinishedReply> {
        let mut state = self.state();
        let mut reply = state.finished_reply.take_if(|r| r.seq == seq)?;
        if !reply.receipt.saves.is_multiple_of(2) || reply.receipt != receipt(&state, store) {
            // Never expose stale cards or an obsolete complete-universe claim.
            reply.selection = Selection { incomplete: true, ..Default::default() };
            reply.candidate = None;
            reply.completed = None;
        }
        Some(reply)
    }
    pub fn finished_is_current(&self, reply: &FinishedReply, store: &Store) -> bool {
        reply.receipt.saves.is_multiple_of(2) && reply.receipt == receipt(&self.state(), store)
    }
}
fn metadata_bytes(book: &Book) -> usize {
    let m = &book.metadata;
    [
        &book.id,
        &book.legacy_id,
        &book.annotation_id,
        &book.fingerprint,
        &m.title,
        &m.subtitle,
        &m.title_sort,
        &m.authors,
        &m.author_sort,
        &m.series,
        &m.series_index,
        &m.language,
        &m.identifier,
    ]
    .iter()
    .map(|s| s.len())
    .sum::<usize>()
        + book.path.as_os_str().len()
        + m.creators.iter().map(|c| c.name.len() + c.sort.len()).sum::<usize>()
        + m.subjects.iter().map(String::len).sum::<usize>()
        + m.cover.as_ref().map_or(0, String::len)
        + book.error.as_ref().map_or(0, String::len)
        + match &book.cover {
            Cover::Ready(key) | Cover::Unavailable(key) => key.len(),
            Cover::Pending => 0,
        }
}
fn available(book: &Book) -> bool {
    book.available
        && !book.metadata_pending
        && book.error.is_none()
        && std::fs::File::open(&book.path).is_ok()
        && std::fs::metadata(&book.path).is_ok_and(|m| m.is_file() && stamp(&m).is_ok_and(|s| s == book.stamp))
}
fn query_exhausted(started: Instant, reads: usize, bytes: usize) -> bool {
    started.elapsed() >= Duration::from_millis(1500) || reads >= BOOK_LIMIT || bytes > METADATA_LIMIT
}

/// Existing publication-owned membership is visited before Library enumeration.
/// Both membership visits and retained distinct positions are capped at 1024.
fn discovery_order(state: &Shared, index: Option<&LibraryIndex>, current: &Book) -> Vec<usize> {
    let Some(index) = index else { return Vec::new() };
    let mut order = Vec::new();
    let mut seen = HashSet::new();
    let mut visits = 0;
    let mut add = |items: &mut dyn Iterator<Item = usize>| {
        for i in items.take(BOOK_LIMIT - visits) {
            visits += 1;
            if seen.insert(i) {
                order.push(i);
            }
        }
    };
    if let Some(groups) = &state.finished_groups {
        if let Some(group) = groups::explicit_series_key(current)
            .and_then(|key| state.finished_series.get(&key))
            .and_then(|i| groups.series.get(*i))
        {
            let start = super::super::finished::index(current).map_or(0, |n| {
                group.books.partition_point(|i| {
                    index
                        .books
                        .get(*i)
                        .filter(|b| b.metadata.series_index.len() <= 64 * 1024)
                        .and_then(|b| sort::parse_number(&b.metadata.series_index))
                        .is_some_and(|v| v <= (n, 0))
                })
            });
            add(&mut group.books[start..].iter().copied());
        }
        for (name, _) in groups::creators(current).into_iter().take(64) {
            if let Some(group) =
                state.finished_authors.get(&groups::author_key(name)).and_then(|i| groups.authors.get(*i))
            {
                add(&mut group.all_books());
            }
        }
    }
    if let Some(folder) = current.path.parent().and_then(|p| state.finished_collections.as_ref()?.folders.get(p)) {
        add(&mut folder.indices.iter().copied());
    }
    add(&mut (0..index.books.len()));
    order
}

impl Background {
    pub(super) fn finished_query(&self, request: FinishedRequest) {
        let started = Instant::now();
        #[cfg(test)]
        let started = self.channel.lock().finished_started_override.take().unwrap_or(started);
        let (token, index, complete) = {
            let state = self.channel.lock();
            let status = &state.query_status;
            let complete = !state.query_partial
                && !state.query_cached
                && !status.scanning
                && status.missing.is_empty()
                && status.errors.is_empty()
                && status.revision == state.revision
                && status.rescan == state.rescans
                && state.changes.is_empty()
                && state.roots.is_none()
                && state.text_files.is_none()
                && self.index_unread.is_none();
            (
                receipt(&state, &self.store),
                if state.changes.is_empty()
                    && state.roots.is_none()
                    && state.text_files.is_none()
                    && state.applied_revision == state.revision
                {
                    state.current.clone()
                } else {
                    None
                },
                complete,
            )
        };
        let mut reads = 0;
        let mut inspected = 0;
        let current_id = request.current.id.clone();
        // Resolve source metadata from this same snapshot, including a direct
        // open whose Reader only knew title/author. This extra identity pass is
        // capped at BOOK_LIMIT and never reads a source book or reading state.
        let mut completed = index
            .as_ref()
            .and_then(|index| {
                index.books.iter().take(BOOK_LIMIT).find(|b| {
                    b.id == current_id
                        && b.path == request.current.path
                        && (request.current.stamp == Stamp::default() || b.stamp == request.current.stamp)
                        && b.metadata.creators.len() <= 64
                        && b.metadata.subjects.len() <= 64
                        && metadata_bytes(b) <= 64 * 1024
                })
            })
            .cloned();
        let current = completed.clone().unwrap_or(request.current);

        let current_ok = current.metadata.creators.len() <= 64 && current.metadata.subjects.len() <= 64;
        let mut bytes = if current_ok { metadata_bytes(&current) } else { METADATA_LIMIT + 1 };
        let current_ok = current_ok && bytes <= 64 * 1024;
        let order =
            if current_ok { discovery_order(&self.channel.lock(), index.as_deref(), &current) } else { Vec::new() };
        let mut selector = if current_ok { Selector::new(current) } else { Selector::unverified(current) };
        let mut proof =
            complete && completed.is_some() && bytes <= 64 * 1024 && token.roots.len() <= 64 && !token.roots.is_empty();
        let mut incomplete = !proof;
        let mut current_finished = false;
        let mut universe = 0;
        let mut candidate = None;
        if let Some(index) = index.filter(|_| current_ok && token.saves.is_multiple_of(2)) {
            proof &= index.scan_complete
                && index.uncertain_paths.is_empty()
                && index.scan_scope.as_ref() == Some(&super::super::home::LibraryScope::new(&token.roots, token.text));
            incomplete |= !proof;
            // Root metadata only: no enumeration or global scanning.
            for root in token.roots.iter().take(64) {
                if !root.is_dir() || std::fs::read_dir(root).is_err() {
                    proof = false;
                    incomplete = true;
                }
            }
            for position in order {
                let Some(book) = index.books.get(position) else { continue };
                let state = self.channel.lock();
                if state.stop || state.finished_seq != request.seq {
                    return;
                }
                let stale = receipt(&state, &self.store) != token;
                drop(state);
                if book.metadata.creators.len() > 64 || book.metadata.subjects.len() > 64 {
                    incomplete = true;
                    proof = false;
                    break;
                }
                bytes = bytes.saturating_add(metadata_bytes(book));
                if stale
                    || bytes > METADATA_LIMIT
                    || metadata_bytes(book) > 64 * 1024
                    || query_exhausted(started, reads, bytes)
                    || token.roots.len() > 64
                {
                    incomplete = true;
                    proof = false;
                    break;
                }
                inspected += 1;
                // Old entries outside the watched universe do not count.
                if !token.roots.iter().any(|r| book.path.starts_with(r))
                    || !BookFormat::listed(&book.path, &token.text, || Some(book.stamp.size))
                {
                    continue;
                }
                universe += 1;
                if !available(book) {
                    incomplete = true;
                    proof = false;
                    continue;
                }
                let saved = self.store.recommendation_state(&book.id);
                reads += 1;
                match saved {
                    Ok(saved) => {
                        let state = saved.unwrap_or_default(); // checked genuine absence only
                        proof &= state.done() && !state.did_not_finish;
                        if book.id == current_id {
                            current_finished = state.done() && !state.did_not_finish;
                        }
                        selector.visit(book, &state);
                        if request
                            .candidate
                            .as_ref()
                            .is_some_and(|b| b.id == book.id && b.path == book.path && b.stamp == book.stamp)
                            && !state.done()
                            && !state.did_not_finish
                            && book.id != current_id
                        {
                            candidate = Some(book.clone());
                        }
                    }
                    Err(_) => {
                        incomplete = true;
                        proof = false;
                    }
                }
                if reads % BATCH == 0 {
                    std::thread::yield_now();
                }
            }
            if index.books.len() > BOOK_LIMIT || inspected < index.books.len().min(BOOK_LIMIT) {
                incomplete = true;
                proof = false;
            }
        } else {
            proof = false;
            incomplete = true;
        }
        let mut selection = selector.finish();
        selection.incomplete = incomplete;
        selection.all_finished = proof && universe > 0 && current_finished;
        let covers = selection
            .books
            .iter()
            .map(|book| {
                if started.elapsed() >= Duration::from_millis(1500) {
                    return None;
                }
                match &book.cover {
                    Cover::Ready(key) => covers::load_small(&self.store, key).ok(),
                    _ => None,
                }
            })
            .collect();
        let mut state = self.channel.lock();
        if state.stop || state.finished_seq != request.seq {
            return;
        }
        if receipt(&state, &self.store) != token {
            selection = Selection { incomplete: true, ..Default::default() };
            candidate = None;
            completed = None;
        }
        state.finished_reply = Some(FinishedReply {
            seq: request.seq,
            current: current_id,
            completed,
            selection,
            candidate,
            reads,
            inspected,
            elapsed: started.elapsed(),
            covers,
            receipt: token,
        });
        drop(state);
        self.channel.waker.wake();
    }
}

#[cfg(test)]
pub(crate) fn fixture_reply(selection: Selection) -> FinishedReply {
    FinishedReply {
        seq: 1,
        current: "current".into(),
        completed: None,
        selection,
        candidate: None,
        reads: 0,
        inspected: 0,
        elapsed: Duration::ZERO,
        covers: Vec::new(),
        receipt: Receipt {
            publication: 0,
            status_generation: 0,
            revision: 0,
            rescan: 0,
            roots: Vec::new(),
            text: TextFiles::default(),
            saves: 0,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{finished::sample_book, home::LibraryScope};
    fn wait(mut ready: impl FnMut() -> bool) {
        let until = Instant::now() + Duration::from_secs(5);
        while !ready() {
            assert!(Instant::now() < until, "query timed out");
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    struct Fixture {
        worker: Worker,
        store: Store,
        books: Vec<Book>,
        root: tempfile::TempDir,
    }
    impl Fixture {
        fn new() -> Self {
            let root = tempfile::tempdir().unwrap();
            let library = root.path().join("Library");
            std::fs::create_dir_all(&library).unwrap();
            for i in 0..4 {
                std::fs::write(
                    library.join(format!("Book {i}.md")),
                    format!("# Book {i}\n\nOriginal query fixture {i}."),
                )
                .unwrap();
            }
            let store = Store::at(root.path().join("state"));
            let worker = Worker::new(store.clone(), vec![library], Waker::new(|| {}));
            wait(|| {
                let s = worker.state();
                !s.query_status.scanning && !s.query_status.working
            });
            worker.pause(true);
            let books = worker.current().books.clone();
            Self { root, store, worker, books }
        }
        fn query(&self, candidate: Option<Book>) -> FinishedReply {
            let seq =
                self.worker.request_finished(FinishedRequest { seq: 0, current: self.books[0].clone(), candidate });
            let mut reply = None;
            wait(|| {
                reply = self.worker.take_finished(seq, &self.store);
                reply.is_some()
            });
            reply.unwrap()
        }
        fn all_finished(&self) {
            for b in &self.books {
                self.store.save_book(&b.id, &BookState { finished: true, ..Default::default() }).unwrap();
            }
        }
    }
    #[test]
    fn paused_query_checks_absence_corruption_hidden_rereading_and_dnf_without_warmup() {
        let f = Fixture::new();
        f.worker.warm(WarmRequest {
            seq: 23,
            navigation: Navigation::default(),
            per_page: 8,
            folder_preview: FolderPreview::default(),
            need_states: true,
            known_ranks: None,
            sort: Sort::default(),
        });
        let r = f.query(None);
        assert!(f.worker.paused());
        assert_eq!(r.selection.books.len(), 2, "checked absence is Unread");
        assert_eq!((r.inspected, r.reads), (4, 4));
        assert!(!r.selection.incomplete && !r.selection.all_finished);
        assert!(f.worker.state().warm_request.is_some() && f.worker.take_warm().is_none());
        f.store
            .save_book(
                &f.books[1].id,
                &BookState { hidden_from_continue: true, finished: true, rereading: true, ..Default::default() },
            )
            .unwrap();
        f.store.save_book(&f.books[2].id, &BookState { did_not_finish: true, ..Default::default() }).unwrap();
        let path = f.store.root().join("books").join(format!("{}.json", f.books[3].id));
        std::fs::write(&path, b"{corrupt").unwrap();
        let r = f.query(None);
        assert_eq!(r.selection.books.iter().map(|b| b.id.as_str()).collect::<Vec<_>>(), [f.books[1].id.as_str()]);
        assert!(r.selection.incomplete && !r.selection.all_finished);
        assert_eq!(std::fs::read(&path).unwrap(), b"{corrupt", "query never quarantines corruption");
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        assert!(f.query(None).selection.incomplete, "an unreadable state path cannot become Unread");
        assert!(path.is_dir(), "read-only query leaves the unreadable record in place");
        std::fs::remove_dir(&path).unwrap();
        std::fs::write(&path, vec![b' '; 256 * 1024 + 1]).unwrap();
        let bounded = f.query(None);
        assert!(bounded.selection.incomplete);
        assert!(bounded.selection.books.iter().all(|b| b.id != f.books[3].id), "oversized state is excluded");
    }
    #[test]
    fn completion_requires_complete_scope_durable_current_and_every_native_state() {
        let f = Fixture::new();
        f.all_finished();
        assert!(f.query(None).selection.all_finished);
        for state in [
            BookState::default(),
            BookState { did_not_finish: true, ..Default::default() },
            BookState { finished: true, rereading: true, ..Default::default() },
        ] {
            f.store.save_book(&f.books[0].id, &state).unwrap();
            assert!(!f.query(None).selection.all_finished);
        }
        f.all_finished();
        {
            f.worker.state().query_partial = true;
        }
        assert!(!f.query(None).selection.all_finished);
        {
            let mut s = f.worker.state();
            s.query_partial = false;
            s.query_cached = true;
        }
        assert!(!f.query(None).selection.all_finished);
        {
            let mut s = f.worker.state();
            s.query_cached = false;
            s.query_status.missing.push(f.root.path().join("offline"));
        }
        assert!(!f.query(None).selection.all_finished);
        {
            f.worker.state().query_status.missing.clear();
        }
        std::fs::remove_file(&f.books[1].path).unwrap();
        let r = f.query(None);
        assert!(r.selection.incomplete && !r.selection.all_finished);
    }
    #[test]
    fn replies_reject_save_mutation_roots_rescan_and_cancel_generations() {
        let f = Fixture::new();
        let r = f.query(None);
        assert!(f.worker.finished_is_current(&r, &f.store));
        f.store.save_book(&f.books[0].id, &BookState::default()).unwrap();
        assert!(!f.worker.finished_is_current(&r, &f.store));
        let r = f.query(None);
        f.store.set_finished(&[f.books[1].id.clone()], true, &|_| None);
        assert!(!f.worker.finished_is_current(&r, &f.store), "management batches invalidate query states");
        let r = f.query(None);
        f.store.save_books(&[(f.books[2].id.clone(), BookState::default())], &mut |_, _| {});
        assert!(!f.worker.finished_is_current(&r, &f.store), "bulk imports invalidate query states");
        let r = f.query(None);
        f.worker.rescan();
        assert!(!f.worker.finished_is_current(&r, &f.store));
        let r = f.query(None);
        f.worker.set_roots(vec![f.root.path().join("different")]);
        assert!(!f.worker.finished_is_current(&r, &f.store));
        let seq = f.worker.request_finished(FinishedRequest { seq: 0, current: f.books[0].clone(), candidate: None });
        f.worker.cancel_finished(seq);
        assert!(f.worker.take_finished(seq, &f.store).is_none());
    }
    #[test]
    fn bounded_work_and_exact_candidate_revalidation_reject_deleted_or_stale_identity() {
        let f = Fixture::new();
        assert_eq!(f.query(Some(f.books[1].clone())).candidate.as_ref().map(|b| &b.id), Some(&f.books[1].id));
        std::fs::remove_file(&f.books[1].path).unwrap();
        assert!(f.query(Some(f.books[1].clone())).candidate.is_none());
        let mut stale = f.books[2].clone();
        stale.id = "old-id".into();
        assert!(f.query(Some(stale)).candidate.is_none());
        {
            let mut s = f.worker.state();
            let mut index = LibraryIndex {
                scan_complete: true,
                scan_scope: Some(LibraryScope::new(&s.wanted, s.wanted_text_files)),
                ..Default::default()
            };
            index.books = (0..BOOK_LIMIT + 1).map(|i| sample_book(&format!("outside-{i}"))).collect();
            s.finished_groups = None;
            s.finished_collections = None;
            s.current = Some(Arc::new(index));
            s.publication += 1;
        }
        let r = f.query(None);
        assert_eq!(r.inspected, BOOK_LIMIT);
        assert!(r.selection.incomplete && !r.selection.all_finished);
        assert!(r.reads <= BOOK_LIMIT);
    }
    #[test]
    fn late_priority_members_precede_library_prefix_and_exhaustion_stays_partial() {
        let mut f = Fixture::new();
        f.books[0].metadata.series = "Saga".into();
        f.books[0].metadata.series_index = "1".into();
        f.books[0].metadata.authors = "Ann".into();
        let mut index = LibraryIndex { books: vec![f.books[0].clone()], ..Default::default() };
        for i in 0..1100 {
            let mut b = f.books[1].clone();
            b.id = format!("prefix-{i}");
            b.path = b.path.parent().unwrap().join("Other").join(format!("{i}.md"));
            index.books.push(b);
        }
        let mut series = f.books[1].clone();
        series.metadata.series = "Saga".into();
        series.metadata.series_index = "2".into();
        let mut author = f.books[2].clone();
        author.metadata.authors = "Ann".into();
        index.books.extend([series.clone(), author.clone(), f.books[3].clone()]);
        let tree = Arc::new(Collections::from_index(&index, &f.worker.state().wanted));
        let groups = Arc::new(Groups::build(&index, &tree));
        {
            let mut state = f.worker.state();
            state.finished_series = groups.series.iter().enumerate().map(|(i, g)| (g.key.clone(), i)).collect();
            state.finished_authors = groups.authors.iter().enumerate().map(|(i, g)| (g.key.clone(), i)).collect();
            state.finished_groups = Some(groups);
            state.finished_collections = Some(tree);
            state.current = Some(Arc::new(index));
            state.publication += 1;
        }
        let r = f.query(None);
        assert_eq!(r.selection.books.iter().map(|b| &b.id).collect::<Vec<_>>(), [&series.id, &author.id]);
        assert!(r.selection.incomplete && !r.selection.all_finished);
        assert!(r.selection.series.is_some() && r.selection.author.is_some());
        // An unreadable high-priority member cannot create a shortcut.
        std::fs::create_dir_all(f.store.root().join("books")).unwrap();
        std::fs::write(f.store.root().join("books").join(format!("{}.json", series.id)), b"bad").unwrap();
        let r = f.query(None);
        assert!(r.selection.series.is_none());
        assert!(r.selection.books.iter().any(|b| b.id == f.books[3].id), "late physical-folder fallback is reachable");
        {
            let mut s = f.worker.state();
            let index = LibraryIndex {
                books: (0..1100)
                    .map(|i| {
                        let mut b = f.books[1].clone();
                        b.id = format!("read-budget-{i}");
                        b
                    })
                    .collect(),
                ..Default::default()
            };
            s.finished_groups = None;
            s.finished_collections = None;
            s.current = Some(Arc::new(index));
            s.publication += 1;
        }
        let exhausted = f.query(None);
        assert_eq!(exhausted.reads, BOOK_LIMIT);
        assert!(exhausted.selection.incomplete && !exhausted.selection.all_finished);
        f.worker.state().finished_started_override = Some(Instant::now() - Duration::from_millis(1501));
        let timed_out = f.query(None);
        assert_eq!(timed_out.reads, 0);
        assert!(timed_out.selection.incomplete && !timed_out.selection.all_finished);
        assert!(
            timed_out.selection.books.is_empty()
                && timed_out.selection.series.is_none()
                && timed_out.selection.author.is_none()
        );
        assert!(query_exhausted(Instant::now() - Duration::from_millis(1501), 0, 0));
        assert!(query_exhausted(Instant::now(), BOOK_LIMIT, 0));
        assert!(query_exhausted(Instant::now(), 0, METADATA_LIMIT + 1));
    }
}
