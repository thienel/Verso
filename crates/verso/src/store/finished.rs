//! Ordered Finished protocol under BookWrite. Production activation is
//! controlled at Store construction, never by the contents of an input record.
use super::{BookState, BookWrite, Store, acknowledge_directory, atomic, frozen, read_authority};
use crate::lock::MutexExt;
use crate::{
    library::{Book, files},
    stats::{
        Day,
        store::{Finish, ledger},
    },
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs::File, io::Read, path::Path};

#[cfg(test)]
mod tests;

pub(crate) fn acknowledge(path: &Path) -> Result<()> {
    ensure!(!frozen(path) && verso_update::identity::writable(path), "Unavailable authority");
    File::open(path)?.sync_all()?;
    let parent = path.parent().context("Missing directory")?;
    acknowledge_directory(parent)?;
    // The incumbent atomic owner tolerates unsupported directory sync.
    // Require positive acknowledgement here, including a newly created folder.
    File::open(parent)?.sync_all()?;
    File::open(parent.parent().context("Missing namespace")?)?.sync_all()?;
    Ok(())
}

pub(crate) fn publish(path: &Path, value: &Value) -> Result<()> {
    ensure!(!frozen(path), "Frozen namespace");
    atomic(path, value)?;
    acknowledge(path)
}

pub(crate) fn validate_stream(stream: &str) -> Result<()> {
    ensure!(
        stream.len() == 32 && stream.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
        "Bad stream"
    );
    Ok(())
}

#[derive(Clone, Debug, Deserialize, Serialize)]
struct Origin {
    occurred_at: Option<u64>,
    utc_offset_minutes: Option<i16>,
    local_day: Option<String>,
}

/// Captured by the producer before queuing. Even an unknown offset must
/// stay unknown on retry after a change to the machine timezone.
#[derive(Clone, Copy, Debug)]
pub(crate) struct OriginalTime {
    pub(crate) at: u64,
    minutes: Option<i16>,
}
impl From<u64> for OriginalTime {
    fn from(at: u64) -> Self {
        Self { at, minutes: crate::clock::utc_offset(at).and_then(|sec| i16::try_from(sec / 60).ok()) }
    }
}

impl Origin {
    fn at(at: u64, minutes: Option<i16>) -> Result<Self> {
        ensure!((1..=253402300799).contains(&at), "Invalid original time");
        let day = minutes.map(|m| Day::of(at, i32::from(m) * 60).to_string());
        Ok(Self { occurred_at: Some(at), utc_offset_minutes: minutes, local_day: day })
    }

    fn validate(&self) -> Result<()> {
        if let Some(day) = &self.local_day {
            ensure!(
                day.len() == 10 && day.is_ascii() && Day::parse(day).is_some_and(|d| d.to_string() == *day),
                "Invalid day"
            );
        }
        if let Some(at) = self.occurred_at {
            ensure!(Self::at(at, self.utc_offset_minutes)?.local_day == self.local_day, "Inconsistent day");
        }
        if let Some(offset) = self.utc_offset_minutes {
            ensure!(self.occurred_at.is_some() && (-720..=840).contains(&offset), "Invalid offset");
        }
        Ok(())
    }
}

pub(crate) fn validate_event(e: &Value, id: &str, stream: &str, seq: u64) -> Result<()> {
    ensure!(
        seq > 0 && e["book_id"] == id && e["sequence"] == seq && e["id"] == format!("{stream}:{seq}"),
        "Wrong event identity"
    );
    for key in ["occurred_at", "utc_offset_minutes", "local_day", "undoes"] {
        ensure!(e.get(key).is_some(), "Incomplete event");
    }
    serde_json::from_value::<Origin>(e.clone())?.validate()?;
    ensure!(e["kind"] == "finish" || e["kind"] == "unfinish", "Invalid event kind");
    ensure!(
        e["undoes"].is_null() || (e["kind"] == "unfinish" && seq > 1 && e["undoes"] == format!("{stream}:{}", seq - 1)),
        "Invalid Undo reference"
    );
    Ok(())
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct Protocol {
    version: u64,
    pub(crate) stream_id: String,
    pub(crate) next_sequence: u64,
    pub(crate) current_finish: Option<String>,
    pub(crate) pending: Vec<Value>,
    #[serde(flatten)]
    extra: BTreeMap<String, Value>,
}
impl Protocol {
    fn new() -> Result<Self> {
        let mut bytes = [0u8; 16];
        File::open("/dev/urandom")?.read_exact(&mut bytes)?;
        Ok(Self {
            version: 1,
            stream_id: format!("{:032x}", u128::from_be_bytes(bytes)),
            next_sequence: 1,
            current_finish: None,
            pending: vec![],
            extra: BTreeMap::new(),
        })
    }
    fn decode(raw: &Value, id: &str, state: &BookState) -> Result<Option<Self>> {
        if raw.get("version").is_none() && raw.get("finish_protocol").is_none() {
            return Ok(None);
        }
        let body = &raw["finish_protocol"];
        ensure!(
            raw["version"] == 1
                && body.get("current_finish").is_some()
                && raw["finished"].is_boolean()
                && raw["status_at"].is_u64(),
            "Unsupported BookState"
        );
        let p: Self = serde_json::from_value(body.clone())?;
        validate_stream(&p.stream_id)?;
        ensure!(p.version == 1 && p.next_sequence > 0 && p.pending.len() <= 1, "Invalid protocol");
        let seq = p.next_sequence - 1;
        ensure!(
            p.current_finish.is_some() == (seq > 0 && state.finished && !state.rereading),
            "Missing or unexpected Undo identity"
        );
        if let Some(current) = &p.current_finish {
            ensure!(
                seq > 0 && *current == format!("{}:{seq}", p.stream_id) && state.finished && !state.rereading,
                "Ineligible Undo"
            );
        }
        if let Some(event) = p.pending.first() {
            validate_event(event, id, &p.stream_id, seq)?;
            ensure!(
                (event["kind"] == "finish") == state.finished
                    && !state.rereading
                    && (!state.finished || p.current_finish.as_deref() == event["id"].as_str())
                    && (event["occurred_at"].is_null() || event["occurred_at"] == state.status_at),
                "Pending/status mismatch"
            );
        }
        Ok(Some(p))
    }

    fn append(&mut self, effect: Finish, origin: Origin) -> Result<()> {
        origin.validate()?;
        let seq = self.next_sequence;
        self.next_sequence = seq.checked_add(1).context("Sequence exhausted")?;
        let id = format!("{}:{seq}", self.stream_id);
        let mut event = json!(origin);
        event["book_id"] = json!(effect.id);
        event["sequence"] = json!(seq);
        event["id"] = json!(id);
        event["kind"] = json!(if effect.finished { "finish" } else { "unfinish" });
        event["undoes"] = if effect.finished { Value::Null } else { json!(self.current_finish.take()) };
        self.current_finish = effect.finished.then_some(id);
        self.pending.push(event);
        Ok(())
    }
}

// Process-local proof of a specific post-unlink acknowledgement failure.
// A restart, replacement, reassignment or intervening edit invalidates it.
pub(super) struct UnlinkReceipt {
    path: std::path::PathBuf,
    fingerprint: String,
    revision: super::BookRevision,
    raw: Value,
}

struct Record {
    raw: Value,
    state: BookState,
    protocol: Option<Protocol>,
}

impl Record {
    fn read(store: &Store, book: &Book) -> Result<Self> {
        ensure!(!store.live_data_edited() && !frozen(&store.root()), "Unavailable namespace");
        let index = store.library_to_edit()?;
        let checked = files::checked_source(&index, &book.id, &book.path)?;
        ensure!(
            checked.available
                && !checked.metadata_pending
                && !checked.fingerprint.is_empty()
                && checked.fingerprint == book.fingerprint,
            "Identity recovery required"
        );
        ensure!(!book.id.contains(['/', '\\']) && book.id != "." && book.id != "..", "Invalid book ID");
        let source = files::Identity::read(&book.path)?;
        ensure!(
            std::fs::symlink_metadata(&book.path)?.is_file()
                && crate::library::worker::fingerprint(&book.path, &|| false)? == checked.fingerprint,
            "Source changed"
        );
        source.validate()?;
        let raw = read_authority(&store.book_path(&book.id))?.unwrap_or_else(|| json!({}));
        let state: BookState = serde_json::from_value(raw.clone())?;
        ensure!(!(state.finished && state.did_not_finish) && (!state.rereading || state.finished), "Invalid status");
        let protocol = Protocol::decode(&raw, &book.id, &state)?;
        Ok(Self { raw, state, protocol })
    }

    fn history(&self, store: &Store, lock: &BookWrite, book: &Book, commit: bool) -> Result<()> {
        ledger::reconcile(lock, &store.root(), book, self.protocol.as_ref(), self.state.finished, commit)
    }

    fn apply(&self, store: &Store, lock: &BookWrite, book: &Book) -> Result<()> {
        if self.protocol.is_some() {
            acknowledge(&store.book_path(&book.id))?;
        }
        self.history(store, lock, book, true)
    }

    fn cleanup(&self, store: &Store, lock: &BookWrite, book: &Book) -> Result<()> {
        let Some(expected) = self.protocol.as_ref().and_then(|p| p.pending.first()) else { return Ok(()) };
        let mut current = Self::read(store, book)?;
        ensure!(current.raw["finish_protocol"]["pending"] == json!([expected]), "Pending changed");
        // A fresh read plus positive ledger acknowledgement is required even
        // if the position owner changed unrelated fields between stages.
        current.apply(store, lock, book)?;
        current.raw["finish_protocol"]["pending"] = json!([]);
        publish(&store.book_path(&book.id), &current.raw)
    }

    fn drain(store: &Store, lock: &BookWrite, book: &Book) -> Result<()> {
        let record = Self::read(store, book)?;
        record.apply(store, lock, book)?;
        record.cleanup(store, lock, book)
    }
}

pub(crate) enum Change<'a> {
    Reader(super::position::Status),
    Library(bool, u64),
    Dnf(u64),
    Import(&'a crate::koreader::Sidecar, Option<u64>, Option<&'a str>),
}

// Only an explicit retry from the same producer may reuse an unpublished
// allocation. The caller must first revalidate the user selection or import
// preview. No scan, shutdown hook or unrelated writer may run this request.
#[derive(PartialEq)]
pub(super) enum Request {
    Library(bool),
    Dnf,
    Import(crate::koreader::Sidecar, Option<u64>, Option<String>),
}

pub(super) type RetainedStatus = std::sync::Arc<std::sync::Mutex<BTreeMap<String, (Request, Operation)>>>;

/// Owned by the caller through acknowledgement. An uncertain first write
/// keeps its allocated event, previous projection and original source claim.
pub(super) struct Operation {
    book: Book,
    source: files::Identity,
    removal: u64,
    status: u64,
    before: Value,
    after: Value,
    legacy_undo: bool,
}
impl Operation {
    fn prepare(store: &Store, lock: &BookWrite, book: &Book, change: Change<'_>, origin: Origin) -> Result<Self> {
        use super::position::Status;
        let source = files::Identity::read(&book.path)?;
        Record::drain(store, lock, book)?;
        let record = Record::read(store, book)?;
        let old = record.state;
        let mut new = old.clone();
        let mut origin = origin;
        let history = match change {
            Change::Reader(Status::Finished(at)) | Change::Library(true, at) => new.mark_finished(true, at),
            Change::Reader(Status::Unfinished(at)) | Change::Library(false, at) => new.mark_finished(false, at),
            Change::Reader(Status::Rereading) => {
                new.rereading = new.finished;
                false
            }
            Change::Reader(Status::Resumed(at)) => {
                new.mark_did_not_finish(false, at);
                false
            }
            Change::Dnf(at) => {
                new.mark_did_not_finish(true, at);
                false
            }
            Change::Import(sidecar, opened, original_day) => {
                new = crate::koreader::import(&old, sidecar, opened).state.context("No import")?;
                // summary.modified is a local date. Its parsed midnight is
                // used by the incumbent status reducer, never as an event time.
                if let Some((modified, _)) = sidecar.completed() {
                    let day = match sidecar {
                        crate::koreader::Sidecar::Progress(p) => p.status_day,
                        crate::koreader::Sidecar::Complete { status_day, .. } => *status_day,
                        _ => None,
                    };
                    origin = if day.is_some() {
                        // The preview must retain the original calendar text.
                        // Never reinterpret parsed midnight in the retry zone.
                        let literal = original_day.context("Missing original KOReader day")?;
                        Origin { occurred_at: None, utc_offset_minutes: None, local_day: Some(literal.to_owned()) }
                    } else if modified < crate::stats::FINISHES_SINCE {
                        Origin { occurred_at: None, utc_offset_minutes: None, local_day: None }
                    } else {
                        Origin::at(modified, origin.utc_offset_minutes)?
                    };
                }
                true
            }
        };
        ensure!(
            old.finished != new.finished
                || old.status_at != new.status_at
                || old.rereading != new.rereading
                || old.did_not_finish != new.did_not_finish,
            "No status transition"
        );
        let effect = history.then(|| Finish::between(&book.id, &old, &new, |_| None)).flatten();
        let legacy_undo = effect.as_ref().is_some_and(|f| {
            !f.finished && !old.rereading && record.protocol.as_ref().is_none_or(|p| p.current_finish.is_none())
        });
        let mut protocol = match record.protocol {
            Some(p) => p,
            None => Protocol::new()?,
        };
        if old.rereading || new.rereading || new.did_not_finish && !history {
            protocol.current_finish = None;
        }
        if let Some(effect) = effect {
            ensure!(origin.occurred_at.is_none_or(|t| t == new.status_at), "Wrong operation time");
            protocol.append(effect, origin)?;
        }
        let mut after = record.raw.clone();
        merge_fields(&mut after, &json!(old), &json!(new));
        after["version"] = json!(1);
        after["finished"] = json!(new.finished);
        after["status_at"] = json!(new.status_at);
        after["finish_protocol"] = json!(protocol);
        let revision = lock.revision(&store.book_path(&book.id));
        Ok(Self {
            book: book.clone(),
            source,
            removal: revision.removal,
            status: revision.status,
            before: record.raw,
            after,
            legacy_undo,
        })
    }

    fn write(&mut self, store: &Store, lock: &mut BookWrite) -> Result<()> {
        let path = store.book_path(&self.book.id);
        let revision = lock.revision(&path);
        ensure!(revision.removal == self.removal && revision.status == self.status, "Superseded status");
        self.source.validate()?;
        let current = Record::read(store, &self.book)?;
        current.history(store, lock, &self.book, false)?;
        let status_keys = ["version", "finish_protocol", "finished", "status_at", "rereading", "did_not_finish"];
        if status_keys.iter().all(|k| current.raw.get(*k) == self.before.get(*k)) {
            // A position-only publication while the first write was failing
            // cannot transfer ownership of the status. Preserve every field
            // outside this operation's actual edit, reject overlapping edits.
            let mut merged = current.raw.clone();
            for key in self.before.as_object().unwrap().keys().chain(self.after.as_object().unwrap().keys()) {
                if self.before.get(key) != self.after.get(key) {
                    ensure!(current.raw.get(key) == self.before.get(key), "Changed field conflict");
                    if let Some(v) = self.after.get(key) {
                        merged[key] = v.clone();
                    } else {
                        merged.as_object_mut().unwrap().remove(key);
                    }
                }
            }
            // The delta belongs to the original operation, not to the
            // unrelated fields observed during a failed publication attempt.
            self.before = current.raw;
            self.after = merged;
            let state: BookState = serde_json::from_value(self.after.clone())?;
            Protocol::decode(&self.after, &self.book.id, &state)?;
            store.book_reads_revision.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
            let result = publish(&path, &self.after);
            store.book_reads_revision.fetch_add(1, std::sync::atomic::Ordering::Release);
            if result.is_ok() || read_authority(&path)?.as_ref() == Some(&self.after) {
                lock.published(&path, &current.state, &state);
                lock.status_claim(&path);
                store.book_saves.fetch_add(1, std::sync::atomic::Ordering::Release);
                self.status = lock.revision(&path).status;
            }
            result?;
        } else {
            let mut clean = self.after.clone();
            clean["finish_protocol"]["pending"] = json!([]);
            for key in status_keys {
                ensure!(
                    current.raw.get(key) == self.after.get(key) || current.raw.get(key) == clean.get(key),
                    "Stale operation"
                );
            }
            acknowledge(&path)?;
        }
        Ok(())
    }

    pub(super) fn retry(&mut self, store: &Store, lock: &mut BookWrite) -> Result<()> {
        self.write(store, lock)?;
        Record::drain(store, lock, &self.book)
    }
}

pub(crate) fn decode_book(id: &str, raw: Value) -> Result<BookState> {
    let state: BookState = serde_json::from_value(raw.clone())?;
    ensure!(!(state.finished && state.did_not_finish) && (!state.rereading || state.finished), "Invalid book status");
    Protocol::decode(&raw, id, &state)?;
    Ok(state)
}

// Apply only the typed delta to the latest raw projection. A change in one
// nested field must not normalize unrelated future fields or defaults.
fn merge_fields(raw: &mut Value, old: &Value, new: &Value) {
    if old == new {
        return;
    }
    if let (Some(dst), Some(before), Some(after)) = (raw.as_object_mut(), old.as_object(), new.as_object()) {
        for key in before.keys().filter(|k| !after.contains_key(*k)) {
            dst.remove(key);
        }
        for (k, v) in after {
            if before.get(k) == Some(v) {
                continue;
            }
            if let (Some(current), Some(prior)) = (dst.get_mut(k), before.get(k)) {
                merge_fields(current, prior, v);
            } else {
                dst.insert(k.clone(), v.clone());
            }
        }
    } else {
        *raw = new.clone();
    }
}

fn same_status(a: &BookState, b: &BookState) -> bool {
    a.finished == b.finished
        && a.status_at == b.status_at
        && a.rereading == b.rereading
        && a.did_not_finish == b.did_not_finish
}

pub(super) fn write_fields(path: &Path, old: &BookState, new: &BookState) -> Result<()> {
    ensure!(
        same_status(old, new)
            && ["version", "finish_protocol"].iter().all(|key| old.extra.get(*key) == new.extra.get(*key)),
        "Use the ordered status writer"
    );
    let mut raw = read_authority(path)?.unwrap_or_else(|| json!({}));
    merge_fields(&mut raw, &json!(old), &json!(new));
    super::atomic(path, &raw)
}

impl Store {
    pub(crate) fn durable_finished(&self) -> bool {
        self.durable_finished
    }

    pub(super) fn check_enrollments(&self, index: &crate::library::LibraryIndex) -> Result<()> {
        let prior = self.library_to_edit()?;
        let rows = |books: &[Book]| -> Result<BTreeMap<String, String>> {
            let mut identities = BTreeMap::new();
            for book in books {
                ensure!(
                    super::valid_record_id(&book.id)
                        && identities.insert(book.id.clone(), book.fingerprint.clone()).is_none(),
                    "Ambiguous Library identity"
                );
            }
            Ok(identities)
        };
        let old = rows(&prior.books)?;
        let next = rows(&index.books)?;
        for id in old.keys().chain(next.keys()) {
            if old.get(id) != next.get(id) {
                let state = self.book_checked(id)?;
                ensure!(
                    !state.extra.contains_key("finish_protocol"),
                    "Cannot transfer Finished history to a different enrollment. Restore the original source and rescan."
                );
            }
        }
        Ok(())
    }

    pub(crate) fn unlink_admitted(&self, lock: &BookWrite, id: &str, path: &Path) -> Result<()> {
        let removed = match std::fs::remove_file(path) {
            Ok(()) => true,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
            Err(e) => return Err(e.into()),
        };
        let result = super::acknowledge_removal(path);
        if removed
            && result.is_err()
            && let Some(clean) = lock.drained.get(&self.book_path(id))
        {
            let index = self.library_to_edit()?;
            let row = files::checked_source(&index, id, path)?;
            self.pending_unlinks.lock_unpoisoned().insert(
                id.into(),
                UnlinkReceipt {
                    path: path.into(),
                    fingerprint: row.fingerprint.clone(),
                    revision: lock.revision(&self.book_path(id)),
                    raw: clean.clone(),
                },
            );
        }
        result
    }

    /// Called by every physical mutation before unlink, move or rename.
    /// Keep a receipt only for this exact clean record and this guard lifetime.
    pub(crate) fn admit_book_mutation(&self, lock: &mut BookWrite, book: &Book) -> Result<()> {
        let state = self.book_checked(&book.id)?;
        if !self.durable_finished {
            if book.fingerprint.len() == 64
                && !std::fs::symlink_metadata(&book.path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
            {
                files::verify_status_source(book)?;
            }
            return Ok(());
        }
        let path = self.book_path(&book.id);
        ensure!(!lock.reading(&path), "Close the Reader before changing this source");
        if state.extra.contains_key("finish_protocol") {
            if std::fs::symlink_metadata(&book.path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) {
                let pending = self.pending_unlinks.lock_unpoisoned();
                let receipt =
                    pending.get(&book.id).context("Missing original source. Retain the reading state for recovery.")?;
                ensure!(
                    receipt.path == book.path
                        && receipt.fingerprint == book.fingerprint
                        && lock.owns(&path, receipt.revision)
                        && read_authority(&path)?.as_ref() == Some(&receipt.raw),
                    "This deletion no longer owns the record"
                );
                let protocol = Protocol::decode(&receipt.raw, &book.id, &state)?.context("Missing protocol")?;
                ensure!(protocol.pending.is_empty(), "Pending history cannot be removed");
                acknowledge(&path)?;
                ledger::reconcile(lock, &self.root(), book, Some(&protocol), state.finished, true)?;
                lock.drained.insert(path, receipt.raw.clone());
                return Ok(());
            }
            self.pending_unlinks.lock_unpoisoned().remove(&book.id);
            Record::drain(self, lock, book).context("History incomplete. Preserve this book and retry.")?;
            let clean = read_authority(&path)?.context("Missing reconciled book")?;
            ensure!(clean["finish_protocol"]["pending"] == json!([]), "Unacknowledged Finished history");
            lock.drained.insert(path, clean);
        } else {
            files::verify_status_source(book)?;
            ledger::reconcile(lock, &self.root(), book, None, state.finished, false)?;
        }
        Ok(())
    }

    /// Background Library pass. Only durable index members may be replayed.
    /// An indexed path alone never authorizes orphan adoption.
    pub(crate) fn replay_history(
        &self,
        index: &crate::library::LibraryIndex,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<()> {
        if !self.durable_finished {
            return Ok(());
        }
        let ids = self.book_state_ids().context("Cannot enumerate pending history")?;
        let snapshot = ledger::replay_snapshot(&self.root(), true)?;
        let mut first_error = None;
        for id in ids {
            if cancelled() {
                break;
            }
            let result = (|| -> Result<()> {
                let lock = self.lock_books();
                let Some(raw) = read_authority(&self.book_path(&id))? else { return Ok(()) };
                if raw.get("finish_protocol").is_none() && raw.get("version").is_none() {
                    return Ok(());
                }
                let state = decode_book(&id, raw)?;
                let row =
                    index.books.iter().find(|b| b.id == id).context("History needs its original Library entry")?;
                let book = files::checked_source(index, &id, &row.path)?;
                if state.extra["finish_protocol"]["pending"] == json!([])
                    && ledger::agrees(snapshot.as_ref(), &id, &state)
                {
                    // A crash may follow the cleanup rename but precede its
                    // acknowledgement. A clean projection cannot prove sync.
                    return acknowledge(&self.book_path(&id));
                }
                Record::drain(self, &lock, book).context("Could not reconcile history. Restore the source and rescan.")
            })();
            if let Err(e) = result {
                log::warn!("History recovery for {id}: {e:#}");
                first_error.get_or_insert_with(|| e.context(format!("Book {id} needs history recovery")));
            }
        }
        first_error.map_or(Ok(()), Err)
    }

    pub(crate) fn drain_history(&self, lock: &BookWrite, book: &Book) -> Result<()> {
        ensure!(self.durable_finished, "Protocol writer unavailable");
        Record::drain(self, lock, book)
    }

    pub(crate) fn import_checked(
        &self,
        lock: &mut BookWrite,
        book: &Book,
        next: &BookState,
        change: Change<'_>,
    ) -> Result<()> {
        ensure!(self.durable_finished && !lock.reading(&self.book_path(&book.id)), "Import unavailable");
        let old = self.book_checked(&book.id)?;
        if same_status(&old, next) {
            // Position-only imports preserve even an outstanding intent.
            let current = Record::read(self, book)?;
            current.history(self, lock, book, false)?;
            self.write_book(lock, &book.id, next)?;
            self.book_saves.fetch_add(1, std::sync::atomic::Ordering::Release);
        } else {
            self.change_status(lock, book, change, next.status_at)?;
        }
        self.bulk_saves.fetch_add(1, std::sync::atomic::Ordering::Release);
        Ok(())
    }

    pub(super) fn ack_status(&self, lock: &mut BookWrite, book: &Book) -> Result<()> {
        Record::drain(self, lock, book)?;
        lock.status_claim(&self.book_path(&book.id));
        Ok(())
    }

    pub(crate) fn change_status(
        &self,
        lock: &mut BookWrite,
        book: &Book,
        change: Change<'_>,
        at: impl Into<OriginalTime>,
    ) -> Result<BookState> {
        ensure!(self.durable_finished, "Protocol writer unavailable");
        let before = self.book_checked(&book.id)?;
        let mut desired = before.clone();
        let changed = match &change {
            Change::Library(value, when) => desired.mark_finished(*value, *when),
            Change::Dnf(when) => desired.mark_did_not_finish(true, *when),
            _ => true,
        };
        if !changed {
            self.ack_status(lock, book)?;
            self.retained_status.lock_unpoisoned().remove(&book.id);
            return self.book_checked(&book.id);
        }
        let request = match &change {
            Change::Library(finished, _) => Request::Library(*finished),
            Change::Dnf(_) => Request::Dnf,
            Change::Import(sidecar, opened, day) => {
                Request::Import((*sidecar).clone(), *opened, day.map(str::to_owned))
            }
            Change::Reader(_) => anyhow::bail!("Reader must use its position FIFO"),
        };
        let revision = lock.revision(&self.book_path(&book.id));
        let prior = {
            let mut retained = self.retained_status.lock_unpoisoned();
            let matches = retained.get(&book.id).is_some_and(|(kind, op)| {
                *kind == request
                    && op.book.path == book.path
                    && op.book.fingerprint == book.fingerprint
                    && revision.removal == op.removal
                    && revision.status == op.status
            });
            if matches { retained.remove(&book.id) } else { None }
        };
        let mut op = match prior {
            Some((_, previous)) => previous,
            None => Operation::start(self, lock, book, change, at.into())?,
        };
        if let Err(error) = op.retry(self, lock) {
            self.retained_status.lock_unpoisoned().insert(book.id.clone(), (request, op));
            return Err(error);
        }
        self.retained_status.lock_unpoisoned().remove(&book.id);
        if op.legacy_undo {
            log::info!("Legacy completion history retained for {}", book.id);
        }
        self.book_checked(&book.id)
    }
}

impl Operation {
    pub(super) fn start(
        store: &Store,
        lock: &BookWrite,
        book: &Book,
        change: Change<'_>,
        time: OriginalTime,
    ) -> Result<Self> {
        let OriginalTime { at, minutes } = time;
        ensure!(store.durable_finished, "Protocol writer unavailable");
        let origin = if at < crate::stats::FINISHES_SINCE {
            Origin { occurred_at: None, utc_offset_minutes: None, local_day: None }
        } else {
            Origin::at(at, minutes)?
        };
        let source = Record::read(store, book)?;
        source.history(store, lock, book, false)?;
        if source.protocol.is_none() {
            ledger::seed_legacy(store, lock)?;
        }
        Self::prepare(store, lock, book, change, origin)
    }
}
