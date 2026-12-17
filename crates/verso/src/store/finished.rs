//! Ordered Finished protocol. The entire module is test-only until admission
//! and all status, projection and removal owners can switch together.
use super::{BookState, BookWrite, Store, acknowledge_directory, atomic, frozen, read_authority};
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

enum Change<'a> {
    Reader(super::position::Status),
    Library(bool, u64),
    Dnf(u64),
    Import(&'a crate::koreader::Sidecar, Option<u64>, Option<&'a str>),
}

/// Owned by the caller through acknowledgement. An uncertain first write
/// keeps its allocated event, previous projection and original source claim.
struct Operation {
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
                    } else if modified == 0 {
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
        // Keep untouched raw fields, including formatting and future metadata.
        let prior = json!(old);
        for (key, value) in json!(new).as_object().unwrap() {
            if prior.get(key) != Some(value) {
                if let (Some(object), Some(fields)) = (after[key].as_object_mut(), value.as_object()) {
                    for (k, v) in fields {
                        object.insert(k.clone(), v.clone());
                    }
                } else {
                    after[key] = value.clone();
                }
            }
        }
        for key in prior.as_object().unwrap().keys() {
            if json!(new).get(key).is_none() {
                after.as_object_mut().unwrap().remove(key);
            }
        }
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
            let result = publish(&path, &self.after);
            if result.is_ok() || read_authority(&path)?.as_ref() == Some(&self.after) {
                lock.status_claim(&path);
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

    fn retry(&mut self, store: &Store, lock: &mut BookWrite) -> Result<()> {
        self.write(store, lock)?;
        Record::drain(store, lock, &self.book)
    }
}
