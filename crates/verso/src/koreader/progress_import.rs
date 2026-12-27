//! One-way, progress-only Library import. The preview is revisioned consent,
//! separate from the legacy setup/annotation import and from network sync.
//! Sidecars and history are immutable inputs. Each write goes through the
//! position FIFO with exact state/source receipts; completed writes survive a
//! cancellation or later failure. No opened/status/statistics data is imported.
use super::{Progress, Seen};
use crate::annotations::lua;
use crate::document::Position;
use crate::library::collections::normalize;
use crate::library::format::{BookFormat, TextFiles};
use crate::library::worker::Worker;
use crate::library::{Book, Stamp};
use crate::platform::Waker;
use crate::store::{BookState, Store};
use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};

const MAX_SOURCE: u64 = 16 * 1024 * 1024;
// Bound to the actual crengine source compiled into this binary.
const DOM_VERSION: u64 = crengine_sys::DOM_VERSION_CURRENT;

/// The conditional write sent to the authoritative position FIFO. The complete
/// saved record is compared, so unknown fields and local status edits win too.
#[derive(Clone)]
pub struct WriteRequest {
    pub id: String,
    pub expected: serde_json::Value,
    /// The Store's all-reading-writes revision (the legacy name is deliberate).
    pub expected_book_saves: u64,
    pub(crate) expected_owner: crate::store::BookRevision,
    pub position: Position,
    pub progress: u32,
    pub source: Seen,
    pub source_read_at: u64,
    pub source_path: PathBuf,
    pub source_hash: String,
    pub history_path: PathBuf,
    pub history_hash: String,
    pub book_path: PathBuf,
    pub book_stamp: Stamp,
    pub scope: ScopeReceipt,
}

#[derive(Clone)]
pub struct ScopeReceipt {
    pub worker: Worker,
    pub roots: Vec<PathBuf>,
    pub text: TextFiles,
    pub revision: (u64, u64, bool),
}

/// Bounded source digest used again by the position owner immediately before
/// committing. A file revision never supplies the reading timestamp.
pub fn file_hash(path: &Path) -> Result<String> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)?.take(MAX_SOURCE + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= MAX_SOURCE, "Progress source is too large");
    Ok(format!("{:x}", Sha256::digest(&bytes)))
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Attention {
    Unreadable,
    SavedState,
    Malformed,
    UnsupportedVersion,
    AmbiguousIdentity,
    Incomparable,
    UntrustedTime,
    UnverifiableLocation,
    ActiveReader,
    ProtectedStatus,
}

impl Attention {
    pub fn id(&self) -> &'static str {
        match self {
            Self::Unreadable => "unreadable",
            Self::SavedState => "saved_state",
            Self::Malformed => "malformed",
            Self::UnsupportedVersion => "unsupported_version",
            Self::AmbiguousIdentity => "ambiguous_identity",
            Self::Incomparable => "incomparable",
            Self::UntrustedTime => "untrusted_time",
            Self::UnverifiableLocation => "unverifiable_location",
            Self::ActiveReader => "active_reader",
            Self::ProtectedStatus => "protected_status",
        }
    }
    pub fn label(&self) -> &'static str {
        match self {
            Self::Unreadable => "Unreadable progress files",
            Self::SavedState => "Unreadable saved reading state",
            Self::Malformed => "Malformed progress",
            Self::UnsupportedVersion => "Unsupported progress version",
            Self::AmbiguousIdentity => "Ambiguous book identity",
            Self::Incomparable => "Incomparable location",
            Self::UntrustedTime => "Missing or untrusted reading timestamp",
            Self::UnverifiableLocation => "Flowing location cannot be verified offline",
            Self::ActiveReader => "Open in Reader",
            Self::ProtectedStatus => "Finished, rereading or did not finish",
        }
    }
}

#[derive(Clone)]
struct Entry {
    book: Book,
    request: WriteRequest,
}

#[derive(Clone)]
pub struct Preview {
    pub checked: usize,
    pub unchanged: usize,
    pub attention: BTreeMap<Attention, usize>,
    pub roots: Vec<PathBuf>,
    pub incomplete: Vec<String>,
    text: TextFiles,
    worker_revision: (u64, u64, bool),
    reading_revision: u64,
    entries: Vec<Entry>,
}

impl Preview {
    pub fn scope_was_pending(&self) -> bool {
        self.worker_revision.2
    }
    pub fn ready(&self) -> usize {
        self.entries.len()
    }
    pub fn need_attention(&self) -> usize {
        self.attention.values().sum()
    }
    pub fn importable(&self) -> bool {
        self.ready() > 0 && self.incomplete.is_empty()
    }
    fn attention(&mut self, reason: Attention) {
        *self.attention.entry(reason).or_default() += 1;
    }
}

fn state_revision(state: &BookState) -> Result<serde_json::Value> {
    Ok(serde_json::to_value(state)?)
}

fn protected(state: &BookState) -> bool {
    state.finished || state.rereading || state.did_not_finish
}

fn trusted_time(state: &BookState, at: u64) -> bool {
    let imported = state.extra.get("koreader_import_read_at").and_then(serde_json::Value::as_u64).unwrap_or(0);
    at > state.last_opened.max(state.status_at).max(imported)
}

struct Source {
    fields: BTreeMap<String, lua::Value>,
    progress: Option<Progress>,
    hash: String,
}

fn read_source(path: &Path, cancelled: &dyn Fn() -> bool) -> Result<Option<Source>> {
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(error) if super::absent(&error) => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let modified = super::seconds(&file.metadata()?)?;
    let mut bytes = Vec::new();
    file.take(MAX_SOURCE + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= MAX_SOURCE, "Progress source is too large");
    let fields = lua::fields_cancellable(
        &bytes,
        &["partial_md5_checksum", "cre_dom_version", "last_xpointer", "last_page", "percent_finished", "summary"],
        cancelled,
    )?;
    let progress = match super::progress_of(modified, &fields, super::is_paged(path)) {
        Some(super::Sidecar::Progress(progress)) => Some(progress),
        _ => None,
    };
    Ok(Some(Source { fields, progress, hash: format!("{:x}", Sha256::digest(&bytes)) }))
}

fn comparable(
    book: &Book,
    fields: &BTreeMap<String, lua::Value>,
    progress: &Progress,
) -> std::result::Result<(), Attention> {
    let expected =
        fields.get("partial_md5_checksum").and_then(lua::Value::string).ok_or(Attention::AmbiguousIdentity)?;
    let actual = crate::sync::kosync::partial_md5(&book.path).map_err(|_| Attention::AmbiguousIdentity)?;
    if expected != actual.0 {
        return Err(Attention::AmbiguousIdentity);
    }
    match BookFormat::from_path(&book.path) {
        Some(BookFormat::Epub | BookFormat::Fb2 | BookFormat::Text) => {
            let version = match fields.get("cre_dom_version") {
                Some(lua::Value::Scalar(version)) => version.parse::<u64>().ok(),
                _ => None,
            };
            if version != Some(DOM_VERSION) {
                return Err(Attention::UnsupportedVersion);
            }
            // A native XPointer, never a percentage or another engine's page.
            if !native_xpointer(&progress.position.0) {
                return Err(Attention::Incomparable);
            }
        }
        Some(BookFormat::Pdf | BookFormat::Comic) => {
            if !progress.position.0.starts_with("pdf:") {
                return Err(Attention::Incomparable);
            }
        }
        _ => return Err(Attention::Incomparable),
    }
    Ok(())
}

/// Both legacy and normalized native serializations use these node/index/text
/// forms. This establishes format comparability, not offline DOM resolution.
fn native_xpointer(position: &str) -> bool {
    let Some(path) = position.strip_prefix('/') else { return false };
    let mut nodes = path.split('/').enumerate();
    nodes.all(|(i, segment)| {
        let (segment, offset) = match segment.rsplit_once('.') {
            Some((node, offset)) => {
                if offset.is_empty() || !offset.bytes().all(|c| c.is_ascii_digit()) {
                    return false;
                }
                (node, true)
            }
            None => (segment, false),
        };
        let name = if let Some(indexed) = segment.strip_suffix(']') {
            let Some((name, index)) = indexed.rsplit_once('[') else { return false };
            if index.parse::<u32>().ok().is_none_or(|index| index == 0) {
                return false;
            }
            name
        } else {
            segment
        };
        if i == 0 {
            return name == "body" && !offset;
        }
        if name == "text()" {
            return true;
        }
        !offset
            && !name.is_empty()
            && name.bytes().enumerate().all(|(i, c)| {
                c.is_ascii_alphabetic() || c == b'_' || (i > 0 && (c.is_ascii_digit() || matches!(c, b':' | b'-')))
            })
    })
}

/// Takes a complete current scope from the existing Library worker. Unavailable
/// roots are reported separately; they never become an empty successful scope.
pub fn prepare(store: &Store, worker: &Worker, open: Option<&str>, cancelled: &dyn Fn() -> bool) -> Result<Preview> {
    prepare_at(store, worker, open, &super::bulk::history_path().unwrap_or_default(), cancelled)
}

fn prepare_at(
    store: &Store,
    worker: &Worker,
    open: Option<&str>,
    history_path: &Path,
    cancelled: &dyn Fn() -> bool,
) -> Result<Preview> {
    let roots = store.library_folders();
    let text = store.settings().text_files();
    let worker_revision = worker.progress_import_revision();
    let index = worker.current();
    let reading_revision = store.reading_revision();
    let mut preview = Preview {
        checked: 0,
        unchanged: 0,
        attention: BTreeMap::new(),
        roots,
        incomplete: Vec::new(),
        text,
        worker_revision,
        reading_revision,
        entries: Vec::new(),
    };
    if worker_revision.2
        || !reading_revision.is_multiple_of(2)
        || !index.scan_complete
        || index.scan_scope.as_ref() != Some(&crate::library::home::LibraryScope::new(&preview.roots, text))
    {
        preview.incomplete.push("Library scan is pending or its scope changed. Retry after it finishes.".into());
    }
    for root in &preview.roots {
        if let Err(error) = std::fs::read_dir(root) {
            preview.incomplete.push(format!("{}: {error}", root.display()));
        }
    }
    if !index.uncertain_paths.is_empty() {
        preview.incomplete.push(format!(
            "{} {} could not be checked.",
            index.uncertain_paths.len(),
            if index.uncertain_paths.len() == 1 { "folder" } else { "folders" }
        ));
    }
    let history_hash = file_hash(history_path).ok();
    let history = super::history(history_path, cancelled).unwrap_or_default();
    let history: HashMap<_, _> = history.into_iter().map(|(path, time)| (normalize(&path), time)).collect();
    let mut books: BTreeMap<&str, Vec<&Book>> = BTreeMap::new();
    for book in &index.books {
        if book.available
            && preview.roots.iter().any(|root| book.path.starts_with(root))
            && BookFormat::listed(&book.path, &text, || Some(book.stamp.size))
            && super::metadata_path(&book.path).is_some()
        {
            books.entry(&book.id).or_default().push(book);
        }
    }
    for (_, aliases) in books {
        ensure!(!cancelled(), "Preview cancelled");
        preview.checked += 1;
        let book = aliases[0];
        if aliases.iter().any(|other| other.path != book.path) {
            preview.attention(Attention::AmbiguousIdentity);
            continue;
        }
        let source_path = super::metadata_path(&book.path).expect("eligible adapter");
        let source = match read_source(&source_path, cancelled) {
            Ok(Some(source)) => source,
            Ok(None) => {
                preview.unchanged += 1;
                continue;
            }
            Err(error) => {
                preview.attention(if error.downcast_ref::<std::io::Error>().is_some() {
                    Attention::Unreadable
                } else {
                    Attention::Malformed
                });
                continue;
            }
        };
        let Some(progress) = source.progress else {
            if source.fields.contains_key("last_xpointer") || source.fields.contains_key("last_page") {
                preview.attention(Attention::Malformed);
            } else {
                preview.unchanged += 1;
            }
            continue;
        };
        if open == Some(book.id.as_str()) {
            preview.attention(Attention::ActiveReader);
            continue;
        }
        let (state, expected_owner) = match store.open_book_state(&book.id) {
            Ok(state) => state,
            Err(_) => {
                preview.attention(Attention::SavedState);
                continue;
            }
        };
        if book.metadata_pending || book.error.is_some() {
            preview.attention(Attention::Incomparable);
            continue;
        }
        if let Err(reason) = comparable(book, &source.fields, &progress) {
            preview.attention(reason);
            continue;
        }
        if state.position == progress.position
            || state.koreader_seen.as_ref().is_some_and(|seen| seen.position == progress.position)
        {
            preview.unchanged += 1;
            continue;
        }
        if protected(&state) {
            preview.attention(Attention::ProtectedStatus);
            continue;
        }
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |time| time.as_secs());
        let at = history.get(&normalize(&book.path)).copied().filter(|&at| at > 0 && at <= now);
        let Some(source_read_at) = at else {
            preview.attention(Attention::UntrustedTime);
            continue;
        };
        let Some(history_hash) = &history_hash else {
            preview.attention(Attention::UntrustedTime);
            continue;
        };
        if !state.position.0.is_empty() && !trusted_time(&state, source_read_at) {
            preview.unchanged += 1;
            continue;
        }
        if file_hash(&source_path).ok().as_ref() != Some(&source.hash)
            || file_hash(history_path).ok().as_ref() != Some(history_hash)
            || std::fs::metadata(&book.path).ok().and_then(|meta| crate::library::worker::stamp(&meta).ok()).as_ref()
                != Some(&book.stamp)
        {
            preview.attention(Attention::Incomparable);
            continue;
        }
        // The existing document open path performs full pagination without a
        // bounded cancellation/resource contract. Its restore also permits
        // compatibility recovery. Syntax is not proof of an exact DOM location;
        // never launch that engine or authorize a changed flowing write here.
        if matches!(BookFormat::from_path(&book.path), Some(BookFormat::Epub | BookFormat::Fb2 | BookFormat::Text)) {
            preview.attention(Attention::UnverifiableLocation);
            continue;
        }
        preview.entries.push(Entry {
            book: book.clone(),
            request: WriteRequest {
                id: book.id.clone(),
                expected: state_revision(&state)?,
                expected_book_saves: reading_revision,
                expected_owner,
                position: progress.position.clone(),
                progress: progress.progress(),
                source: progress.seen(),
                source_read_at,
                source_path,
                source_hash: source.hash,
                history_path: history_path.to_owned(),
                history_hash: history_hash.clone(),
                book_path: book.path.clone(),
                book_stamp: book.stamp.clone(),
                scope: ScopeReceipt {
                    worker: worker.clone(),
                    roots: preview.roots.clone(),
                    text,
                    revision: worker_revision,
                },
            },
        });
    }
    if store.reading_revision() != reading_revision || worker.progress_import_revision() != worker_revision {
        preview.incomplete.push("Library or reading state changed during preview. Prepare a new preview.".into());
        preview.entries.clear();
        // These were checked but are now unavailable, not unchanged.
        let accounted = preview.unchanged + preview.need_attention();
        *preview.attention.entry(Attention::Incomparable).or_default() += preview.checked - accounted;
    }
    debug_assert_eq!(preview.checked, preview.ready() + preview.unchanged + preview.need_attention());
    Ok(preview)
}

#[derive(Clone, Debug, Default)]
pub struct Imported {
    pub imported: usize,
    pub unchanged: usize,
    pub skipped: usize,
    pub failed: usize,
    pub attention: BTreeMap<Attention, usize>,
    pub cancelled: bool,
    pub scope_changed: bool,
    pub errors: Vec<String>,
}

/// Each acknowledged FIFO write is independently durable. A failed or cancelled
/// suffix is retained for a new preview; retry never replays stale requests.
pub fn execute(
    store: &Store,
    worker: &Worker,
    preview: Preview,
    open: Option<&str>,
    cancelled: &dyn Fn() -> bool,
) -> Imported {
    let mut result = Imported {
        unchanged: preview.unchanged,
        skipped: preview.need_attention(),
        attention: preview.attention.clone(),
        ..Default::default()
    };
    let mut revision = preview.reading_revision;
    if !preview.importable() {
        result.skipped += preview.ready();
        result.errors.extend(preview.incomplete);
        return result;
    }
    let count = preview.entries.len();
    for (i, entry) in preview.entries.into_iter().enumerate() {
        if cancelled() {
            result.cancelled = true;
            result.skipped += count - i;
            break;
        }
        if worker.progress_import_revision() != preview.worker_revision
            || store.library_folders() != preview.roots
            || store.settings().text_files() != preview.text
        {
            result.scope_changed = true;
            result.skipped += count - i;
            result.errors.push("Library scope changed. Prepare a new preview.".into());
            break;
        }
        let current = worker.current();
        if open == Some(entry.book.id.as_str())
            || !current.books.iter().any(|book| {
                book.id == entry.book.id
                    && book.path == entry.book.path
                    && book.fingerprint == entry.book.fingerprint
                    && book.stamp == entry.book.stamp
                    && book.available
            })
        {
            result.skipped += 1;
            continue;
        }
        if store.reading_revision() != revision {
            result.skipped += count - i;
            result.errors.push("Local reading state changed. Prepare a new preview.".into());
            break;
        }
        let mut request = entry.request;
        request.expected_book_saves = revision;
        let writer = crate::store::position::Writer::for_import(store.clone(), request.id.clone(), Waker::new(|| {}));
        let outcome =
            writer.import_progress(request).and_then(|reply| reply.recv().context("Position owner stopped")?);
        match outcome {
            Ok(true) => {
                result.imported += 1;
                revision += 2;
            }
            Ok(false) => {
                result.skipped += 1;
            }
            Err(error) => {
                result.failed += 1;
                result.errors.push(format!("{}: {error:#}", entry.book.metadata.title));
            }
        }
    }
    result
}

pub enum Event {
    Preview(Result<Preview, String>),
    Imported(Imported),
}

/// Cancellation is cooperative between books. Dropping a UI page never joins a
/// disk worker on the main thread; an in-flight atomic book write may complete.
pub struct Job {
    cancel: Arc<AtomicBool>,
    events: Receiver<Event>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Job {
    pub fn prepare(store: Store, worker: Worker, open: Option<String>, waker: Waker) -> Self {
        Self::spawn(waker, move |cancel| {
            Event::Preview(
                prepare(&store, &worker, open.as_deref(), &|| cancel.load(Ordering::Acquire))
                    .map_err(|error| format!("{error:#}")),
            )
        })
    }
    pub fn import(store: Store, worker: Worker, preview: Preview, open: Option<String>, waker: Waker) -> Self {
        Self::spawn(waker, move |cancel| {
            Event::Imported(execute(&store, &worker, preview, open.as_deref(), &|| cancel.load(Ordering::Acquire)))
        })
    }
    fn spawn(waker: Waker, work: impl FnOnce(&AtomicBool) -> Event + Send + 'static) -> Self {
        let (tx, events) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let thread = std::thread::Builder::new()
            .name("verso-progress-import".into())
            .spawn(move || {
                let event = work(&flag);
                let _ = tx.send(event);
                waker.wake();
            })
            .ok();
        Self { cancel, events, thread }
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Release);
    }
    pub fn events(&self) -> impl Iterator<Item = Event> + '_ {
        self.events.try_iter()
    }
    pub fn finished(&self) -> bool {
        self.thread.as_ref().is_none_or(std::thread::JoinHandle::is_finished)
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancel();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture {
        worker: Worker,
        store: Store,
        history: PathBuf,
        root: PathBuf,
        paged: bool,
        _dir: tempfile::TempDir,
    }

    impl Fixture {
        fn new(names: &[&str]) -> Result<Self> {
            Self::build(names, false)
        }
        fn fixed(names: &[&str]) -> Result<Self> {
            Self::build(names, true)
        }
        fn build(names: &[&str], paged: bool) -> Result<Self> {
            let dir = tempfile::tempdir()?;
            let root = dir.path().join("books");
            std::fs::create_dir(&root)?;
            let store = Store::at(dir.path().join("data"));
            store.save_library_folders(vec![root.clone()])?;
            store.update_settings(|s| s.text_files_min_kb = 0)?;
            let mut history = String::from("return {\n");
            for (i, name) in names.iter().enumerate() {
                let path = root.join(format!("{name}.{}", if paged { "pdf" } else { "txt" }));
                if paged {
                    let mut bytes =
                        std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/text.pdf"))?;
                    bytes.extend_from_slice(format!("\n% isolated {name}\n").as_bytes());
                    std::fs::write(&path, bytes)?;
                } else {
                    std::fs::write(&path, format!("{name}\n\nAn isolated book for progress import.\n"))?;
                }
                let source = super::super::metadata_path(&path).unwrap();
                std::fs::create_dir_all(source.parent().unwrap())?;
                let checksum = crate::sync::kosync::partial_md5(&path)?.0;
                std::fs::write(
                    source,
                    format!(
                        "return {{ {}, percent_finished=0.5, partial_md5_checksum='{checksum}', cre_dom_version={DOM_VERSION} }}",
                        if paged { "last_page=2" } else { "last_xpointer='/body/p[2]'" }
                    ),
                )?;
                history.push_str(&format!("[{}]={{file={:?}, time=1000}},\n", i + 1, path.to_string_lossy()));
            }
            history.push('}');
            let history_path = dir.path().join("history.lua");
            std::fs::write(&history_path, history)?;
            let worker = store.library_worker(Waker::new(|| {}));
            let started = std::time::Instant::now();
            loop {
                let index = worker.current();
                // The scan publishes books before the cover pass finishes fingerprinting
                // them. A new fingerprint between preview and import invalidates consent.
                if !worker.progress_import_revision().2
                    && !worker.status_snapshot().working
                    && index.scan_complete
                    && index.books.iter().filter(|b| b.available).count() == names.len()
                {
                    break;
                }
                ensure!(started.elapsed() < std::time::Duration::from_secs(10), "fixture scan did not finish");
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Ok(Self { worker, store, history: history_path, root, paged, _dir: dir })
        }
        fn preview(&self) -> Result<Preview> {
            prepare_at(&self.store, &self.worker, None, &self.history, &|| false)
        }
        fn book(&self, name: &str) -> Book {
            self.worker
                .current()
                .books
                .iter()
                .find(|b| b.path == self.root.join(format!("{name}.{}", if self.paged { "pdf" } else { "txt" })))
                .unwrap()
                .clone()
        }
        fn sidecar(&self, name: &str) -> PathBuf {
            super::super::metadata_path(&self.book(name).path).unwrap()
        }
    }

    #[test]
    fn preview_counts_are_disjoint_and_do_not_use_mtime_or_percent_for_newer() -> Result<()> {
        let fixture =
            Fixture::new(&["ready", "older", "equal", "missing", "malformed", "version", "untrusted", "identity"])?;
        for (name, position, at) in [("older", "/body/p[1]", 2000), ("equal", "/body/p[2]", 900)] {
            let book = fixture.book(name);
            fixture.store.save_book(
                &book.id,
                &BookState { position: Position(position.into()), last_opened: at, ..Default::default() },
            )?;
        }
        std::fs::remove_file(fixture.sidecar("missing"))?;
        std::fs::write(fixture.sidecar("malformed"), "return { last_xpointer=evil() }")?;
        let version = fixture.sidecar("version");
        std::fs::write(&version, std::fs::read_to_string(&version)?.replace(&DOM_VERSION.to_string(), "20240114"))?;
        let identity = fixture.sidecar("identity");
        std::fs::write(&identity, "return {last_xpointer='/body/p[2]', partial_md5_checksum='wrong'}")?;
        let history = std::fs::read_to_string(&fixture.history)?;
        let line = history.lines().filter(|line| !line.contains("untrusted.txt")).collect::<Vec<_>>().join("\n");
        std::fs::write(&fixture.history, line)?;
        let before = fixture.store.reading_revision();
        let preview = fixture.preview()?;
        assert!(preview.incomplete.is_empty(), "{:?}", preview.incomplete);
        assert_eq!((preview.checked, preview.ready(), preview.unchanged, preview.need_attention()), (8, 0, 3, 5));
        assert_eq!(fixture.store.reading_revision(), before, "preview writes nothing");
        assert_eq!(preview.attention.get(&Attention::UnverifiableLocation), Some(&1));
        assert_eq!(preview.attention.get(&Attention::Malformed), Some(&1));
        assert_eq!(preview.attention.get(&Attention::UnsupportedVersion), Some(&1));
        assert_eq!(preview.attention.get(&Attention::UntrustedTime), Some(&1));
        assert_eq!(preview.attention.get(&Attention::AmbiguousIdentity), Some(&1));
        Ok(())
    }

    #[test]
    fn actual_fifo_import_preserves_non_position_state_and_repeat_is_unchanged() -> Result<()> {
        let fixture = Fixture::fixed(&["ready"])?;
        let book = fixture.book("ready");
        let mut state = BookState {
            position: Position("pdf:0".into()),
            last_opened: 900,
            pinned_at: 800,
            hidden_from_continue: true,
            ..Default::default()
        };
        state.extra.insert("future".into(), serde_json::json!({"kept":true}));
        fixture.store.save_book(&book.id, &state)?;
        // The production Library scan seeds legacy statistics names after its
        // idle publication. Establish that legitimate baseline under its real
        // lock, then require import to leave every statistics byte untouched.
        crate::stats::store::sync_books(&fixture.store, &fixture.worker.current(), &|| false)?;
        let statistics = std::fs::read(fixture.store.root().join("stats/books.json"))?;
        let stats_files = std::fs::read_dir(fixture.store.root().join("stats"))?.count();
        let opened = std::fs::read(fixture.store.root().join("opened.json")).ok();
        let source = std::fs::read(fixture.sidecar("ready"))?;
        let preview = fixture.preview()?;
        assert_eq!(preview.ready(), 1);
        let result = execute(&fixture.store, &fixture.worker, preview, None, &|| false);
        assert_eq!((result.imported, result.skipped, result.failed), (1, 0, 0), "{:?}", result);
        let mut after = fixture.store.book_checked(&book.id)?;
        assert_eq!(after.position, Position("pdf:1".into()));
        assert_eq!(after.extra.remove("koreader_import_read_at"), Some(1000.into()));
        after.position = state.position.clone();
        after.progress = state.progress;
        after.koreader_seen = state.koreader_seen.clone();
        assert_eq!(serde_json::to_value(after)?, serde_json::to_value(state)?);
        assert_eq!(std::fs::read(fixture.sidecar("ready"))?, source);
        assert_eq!(
            std::fs::read(fixture.store.root().join("stats/books.json"))?,
            statistics,
            "no statistics history changes"
        );
        assert_eq!(
            std::fs::read_dir(fixture.store.root().join("stats"))?.count(),
            stats_files,
            "no fabricated session/year files"
        );
        assert_eq!(std::fs::read(fixture.store.root().join("opened.json")).ok(), opened, "no recent/opened changes");
        let repeat = fixture.preview()?;
        assert_eq!((repeat.ready(), repeat.unchanged), (0, 1));
        Ok(())
    }

    #[test]
    fn conflicts_stale_sources_scope_and_cancel_are_revalidated() -> Result<()> {
        let fixture = Fixture::fixed(&["first", "second"])?;
        let preview = fixture.preview()?;
        let result = execute(&fixture.store, &fixture.worker, preview, None, &|| true);
        assert!(result.cancelled);
        assert_eq!((result.imported, result.skipped), (0, 2));
        let preview = fixture.preview()?;
        fixture.store.save_book(&fixture.book("first").id, &BookState { finished: true, ..Default::default() })?;
        let result = execute(&fixture.store, &fixture.worker, preview, None, &|| false);
        assert_eq!((result.imported, result.skipped), (0, 2));
        let preview = fixture.preview()?;
        std::fs::write(fixture.sidecar("second"), "return {last_page=3}")?;
        let result = execute(&fixture.store, &fixture.worker, preview, None, &|| false);
        assert_eq!((result.imported, result.skipped), (0, 2));
        let preview = fixture.preview()?;
        fixture.worker.rescan();
        let result = execute(&fixture.store, &fixture.worker, preview, None, &|| false);
        assert_eq!(result.imported, 0);
        Ok(())
    }

    #[test]
    fn active_reader_protected_status_and_incomplete_roots_never_write() -> Result<()> {
        let fixture = Fixture::fixed(&["open", "finished", "ready"])?;
        fixture.store.save_book(
            &fixture.book("finished").id,
            &BookState { finished: true, rereading: true, ..Default::default() },
        )?;
        let preview =
            prepare_at(&fixture.store, &fixture.worker, Some(&fixture.book("open").id), &fixture.history, &|| false)?;
        assert_eq!((preview.ready(), preview.need_attention()), (1, 2));
        assert_eq!(preview.attention.get(&Attention::ActiveReader), Some(&1));
        assert_eq!(preview.attention.get(&Attention::ProtectedStatus), Some(&1));
        let open = fixture.book("open");
        let result = execute(&fixture.store, &fixture.worker, preview, Some(&open.id), &|| false);
        assert_eq!(result.imported, 1);
        assert!(fixture.store.book(&open.id).position.0.is_empty());
        assert!(!fixture.store.book(&fixture.book("ready").id).position.0.is_empty());
        fixture.store.save_library_folders(vec![fixture.root.join("missing")])?;
        let preview = fixture.preview()?;
        assert!(!preview.incomplete.is_empty());
        assert!(!preview.importable());
        Ok(())
    }

    #[test]
    fn cancellation_keeps_acknowledged_prefix_and_write_failure_retries_fresh() -> Result<()> {
        let fixture = Fixture::fixed(&["first", "second"])?;
        let calls = std::sync::atomic::AtomicUsize::new(0);
        let result = execute(&fixture.store, &fixture.worker, fixture.preview()?, None, &|| {
            calls.fetch_add(1, Ordering::Relaxed) > 0
        });
        assert_eq!((result.imported, result.skipped, result.cancelled), (1, 1, true));
        let preview = fixture.preview()?;
        assert_eq!((preview.ready(), preview.unchanged), (1, 1));
        let id = preview.entries[0].book.id.clone();
        let blocked = fixture.store.root().join("books").join(format!("{id}.json.tmp"));
        std::fs::create_dir_all(&blocked)?;
        let old = fixture.store.book_checked(&id)?;
        let result = execute(&fixture.store, &fixture.worker, preview, None, &|| false);
        assert_eq!((result.imported, result.failed), (0, 1), "{:?}", result);
        assert_eq!(serde_json::to_value(fixture.store.book_checked(&id)?)?, serde_json::to_value(old)?);
        std::fs::remove_dir(blocked)?;
        let result = execute(&fixture.store, &fixture.worker, fixture.preview()?, None, &|| false);
        assert_eq!(result.imported, 1, "{:?}", result);
        assert_eq!(fixture.preview()?.unchanged, 2);
        Ok(())
    }

    #[test]
    fn independent_handle_aba_and_recreated_state_reject_old_consent() -> Result<()> {
        for recreate in [false, true] {
            let fixture = Fixture::fixed(&["book"])?;
            let id = fixture.book("book").id;
            fixture.store.save_book(&id, &BookState::default())?;
            let preview = fixture.preview()?;
            assert_eq!(preview.ready(), 1);
            let other = Store::at(fixture.store.root().join("./"));
            if recreate {
                other.remove_book(&id)?;
            } else {
                other.save_book(&id, &BookState { position: Position("different".into()), ..Default::default() })?;
            }
            other.save_book(&id, &BookState::default())?;
            let path = other.book_path(&id);
            let before = std::fs::read(&path)?;
            let result = execute(&fixture.store, &fixture.worker, preview, None, &|| false);
            assert_eq!((result.imported, result.skipped), (0, 1), "{result:?}");
            crate::store::preservation_evidence("r01-progress-consent-aba", &before, &std::fs::read(&path)?);
        }
        Ok(())
    }

    #[test]
    fn a_reader_acquired_after_consent_wins_at_the_position_owner() -> Result<()> {
        let fixture = Fixture::fixed(&["book"])?;
        let preview = fixture.preview()?;
        let id = fixture.book("book").id;
        let _reader = crate::store::position::Writer::new(fixture.store.clone(), id.clone(), Waker::new(|| {}));
        let result = execute(&fixture.store, &fixture.worker, preview, None, &|| false);
        assert_eq!((result.imported, result.skipped), (0, 1));
        assert!(fixture.store.book(&id).position.0.is_empty());
        Ok(())
    }

    #[test]
    fn original_epub_resolvable_and_nonexistent_locations_are_never_authorized_by_syntax() -> Result<()> {
        let fixture = Fixture::new(&[])?;
        let path = fixture.root.join("selection.epub");
        std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/selection.epub"), &path)?;
        let position = "/body[1]/DocFragment[1]/body[1]/p[5]/text()[1].6200";
        assert!(native_xpointer(position));
        for invalid in ["body/p[2]", "/body//p[2]", "/body[0]/p[2]", "/body/p[-1]", "/body/p[1].4", "/body/text().x"] {
            assert!(!native_xpointer(invalid), "{invalid}");
        }
        let source = super::super::metadata_path(&path).unwrap();
        std::fs::create_dir_all(source.parent().unwrap())?;
        let checksum = crate::sync::kosync::partial_md5(&path)?.0;
        std::fs::write(
            &source,
            format!(
                "return {{last_xpointer='{position}',percent_finished=0.78,partial_md5_checksum='{checksum}',cre_dom_version={DOM_VERSION}}}"
            ),
        )?;
        std::fs::write(&fixture.history, format!("return {{{{file={:?},time=1000}}}}", path.to_string_lossy()))?;
        fixture.worker.rescan();
        let started = std::time::Instant::now();
        while fixture.worker.progress_import_revision().2
            || fixture.worker.current().books.iter().all(|book| book.path != path)
        {
            ensure!(started.elapsed() < std::time::Duration::from_secs(10), "native fixture scan did not finish");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let id = fixture.worker.current().books.iter().find(|book| book.path == path).unwrap().id.clone();
        // This original fixture location is covered by the native Reader's
        // indexed-selection tests; preview still cannot prove it offline.
        let state = BookState {
            position: Position(position.replace(".6200", ".6199")),
            last_opened: 900,
            ..Default::default()
        };
        fixture.store.save_book(&id, &state)?;
        let before = std::fs::read(fixture.store.root().join("books").join(format!("{id}.json")))?;
        for candidate in [position, "/body/p[999999]"] {
            let original = std::fs::read_to_string(&source)?;
            let mut fields = original.clone();
            let start = fields.find("last_xpointer='").unwrap() + "last_xpointer='".len();
            let end = start + fields[start..].find('\'').unwrap();
            fields.replace_range(start..end, candidate);
            std::fs::write(&source, fields)?;
            for _ in 0..2 {
                let preview = fixture.preview()?;
                assert_eq!(preview.ready(), 0);
                assert_eq!(preview.attention.get(&Attention::UnverifiableLocation), Some(&1));
                let result = execute(&fixture.store, &fixture.worker, preview, None, &|| false);
                assert_eq!(result.imported, 0);
                assert_eq!(std::fs::read(fixture.store.root().join("books").join(format!("{id}.json")))?, before);
            }
        }
        let document = std::fs::read(&path)?;
        std::fs::write(&path, b"different document revision")?;
        assert_eq!(fixture.preview()?.attention.get(&Attention::AmbiguousIdentity), Some(&1));
        std::fs::write(&path, document)?;
        let history = std::fs::read(&fixture.history)?;
        for time in [0, u64::MAX] {
            std::fs::write(&fixture.history, format!("return {{{{file={:?},time={time}}}}}", path.to_string_lossy()))?;
            assert_eq!(fixture.preview()?.attention.get(&Attention::UntrustedTime), Some(&1));
        }
        std::fs::write(&fixture.history, history)?;
        assert!(prepare_at(&fixture.store, &fixture.worker, None, &fixture.history, &|| true).is_err());
        // Source size and Lua-parser limits cannot authorize a location either.
        std::fs::File::create(&source)?.set_len(MAX_SOURCE + 1)?;
        assert_eq!(fixture.preview()?.attention.get(&Attention::Malformed), Some(&1));
        std::fs::write(&source, format!("return {{ {} }}", "nested={".repeat(300)))?;
        assert_eq!(fixture.preview()?.attention.get(&Attention::Malformed), Some(&1));
        Ok(())
    }

    /// Deterministic scheduler checkpoint from the D7-L1 reproduction.
    pub(crate) struct ImportProbe {
        pub dir: tempfile::TempDir,
        pub store: Store,
        pub worker: Worker,
        pub job: Job,
        pub id: String,
        pub entered: mpsc::Receiver<()>,
        pub resume: mpsc::Sender<()>,
        pub done: mpsc::Receiver<Imported>,
    }

    impl Job {
        pub(crate) fn d7_probe(waker: Waker) -> Result<ImportProbe> {
            let f = Fixture::fixed(&["book", "second"])?;
            let preview = f.preview()?;
            ensure!(preview.ready() == 2, "probe must have two consented imports");
            let id = preview.entries[0].book.id.clone();
            let store = f.store.clone();
            let worker = f.worker.clone();
            let (entered_tx, entered) = mpsc::channel();
            let (resume, resume_rx) = mpsc::channel();
            let (done_tx, done) = mpsc::channel();
            let job = Self::spawn(waker, move |cancel| {
                let first = std::cell::Cell::new(true);
                let result = execute(&store, &worker, preview, None, &|| {
                    let sampled = cancel.load(Ordering::Acquire);
                    if first.replace(false) {
                        entered_tx.send(()).unwrap();
                        resume_rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap();
                    }
                    sampled
                });
                done_tx.send(result.clone()).unwrap();
                Event::Imported(result)
            });
            Ok(ImportProbe { dir: f._dir, store: f.store, worker: f.worker, job, id, entered, resume, done })
        }

        pub(crate) fn paused_preview(waker: Waker) -> (Self, mpsc::Sender<()>) {
            let (resume, rx) = mpsc::channel();
            let job = Self::spawn(waker, move |_| {
                rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap();
                Event::Preview(Err("isolated preview read failure".into()))
            });
            (job, resume)
        }

        pub(crate) fn stopped_without_result() -> Self {
            let (_, events) = mpsc::channel();
            Self { cancel: Arc::new(AtomicBool::new(false)), events, thread: None }
        }
    }
}
