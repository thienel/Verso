use super::*;
use crate::{
    library::LibraryIndex,
    platform::storage::WriterAdmission,
    store::{AtomicFault as Fault, inject_atomic_fault as fail, position::Status},
};
use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf};

const AT: u64 = 1_797_465_600;
const ID: &str = "7";
struct Fixture {
    _dir: tempfile::TempDir,
    store: Store,
    book: Book,
    state: PathBuf,
    stats: PathBuf,
}

impl Fixture {
    fn new() -> Result<Self> {
        let dir = tempfile::tempdir()?;
        let root = dir.path().join("data");
        let store = Store::at(root.clone());
        let mut book = crate::library::selection_tests::book(7);
        book.path = dir.path().join("a.epub");
        fs::write(&book.path, b"book")?;
        book.fingerprint = format!("{:x}", Sha256::digest(b"book"));
        let state = store.book_path(ID);
        let stats = root.join("stats/books.json");
        let f = Self { _dir: dir, store, book, state, stats };
        f.index()?;
        publish(&f.state, &json!({"position":"/p","format":{"nested":[1, true]}}))?;
        Ok(f)
    }
    fn index(&self) -> Result<()> {
        self.store.save_library(&LibraryIndex { books: vec![self.book.clone()], ..LibraryIndex::default() })
    }
    fn snapshot(&self, case: &str, stage: &str) -> Value {
        let hash = |p: &Path| fs::read(p).ok().map(|b| format!("{:x}", Sha256::digest(b)));
        let value = json!({"state":hash(&self.state),"ledger":hash(&self.stats),"source":hash(&self.book.path)});
        eprintln!("I52R04 {}", json!({"case":case,"stage":stage,"observed":value}));
        value
    }
    fn state(&self) -> Value {
        read_authority(&self.state).unwrap().unwrap()
    }
    fn books(&self) -> Value {
        read_authority(&self.stats).unwrap().unwrap()
    }
    fn row(&self) -> Value {
        self.books()["books"][ID].clone()
    }
    fn op(&self, lock: &BookWrite, c: Change<'_>) -> Result<Operation> {
        Operation::prepare(&self.store, lock, &self.book, c, Origin::at(AT, Some(420))?)
    }
    fn finish(&self, lock: &BookWrite) -> Result<Operation> {
        self.op(lock, Change::Reader(Status::Finished(AT)))
    }
    fn run(&self, lock: &mut BookWrite, c: Change<'_>) -> Result<Operation> {
        let mut op = self.op(lock, c)?;
        op.retry(&self.store, lock)?;
        Ok(op)
    }
    fn restart(&self) -> Result<()> {
        let store = Store::at(self.store.root());
        let lock = store.lock_books();
        let book = store.library_to_edit()?.books.into_iter().find(|b| b.id == ID).context("Orphan")?;
        Record::drain(&store, &lock, &book)
    }
    fn delete(&self, lock: &mut BookWrite) -> Result<()> {
        let selected = files::Identity::read(&self.book.path)?;
        files::protect_book_source(&self.book.path, &self.store)?;
        Record::drain(&self.store, lock, &self.book)?;
        selected.validate()?;
        fs::remove_file(&self.book.path)?;
        crate::store::acknowledge_removal(&self.book.path)?;
        files::delete_sidecar(&self.book.path)?;
        fs::remove_file(&self.state)?;
        lock.removed(&self.state);
        crate::store::acknowledge_removal(&self.state)
    }
    fn settled(&self) {
        assert_eq!(self.state()["finish_protocol"]["pending"], json!([]));
        assert_eq!(self.state()["format"]["nested"], json!([1, true]));
        assert_eq!(self.row()["finish_stream"]["last_sequence"], 1);
        assert_eq!(self.row()["finish_stream"]["events"][0]["occurred_at"], AT);
        assert_eq!(self.row()["finished_dates"], json!([Day::of(AT, 25200).to_string()]));
    }
}

#[test]
fn state_failure_keeps_original_allocation() -> Result<()> {
    for fault in [Fault::Write, Fault::Sync, Fault::Rename, Fault::PostRename, Fault::DirectorySync] {
        let f = Fixture::new()?;
        let mut lock = f.store.lock_books();
        let mut op = f.finish(&lock)?;
        let before = f.snapshot("A", "before");
        fail(f.state.clone(), fault);
        assert!(op.retry(&f.store, &mut lock).is_err());
        let after = f.snapshot("A", "failed");
        assert!(!f.stats.exists());
        if matches!(fault, Fault::PostRename | Fault::DirectorySync) {
            assert_eq!(f.state(), op.after);
        } else {
            assert_eq!(before, after);
        }
        op.retry(&f.store, &mut lock)?;
        f.settled();
        assert_eq!(f.row()["finish_stream"]["events"], op.after["finish_protocol"]["pending"]);
        f.snapshot("A", "retry");
    }
    Ok(())
}

#[test]
fn history_failure_blocks_next_status_and_delete_until_ack() -> Result<()> {
    let f = Fixture::new()?;
    let mut lock = f.store.lock_books();
    let mut op = f.finish(&lock)?;
    f.snapshot("B", "before");
    fail(f.stats.clone(), Fault::Write);
    assert!(op.retry(&f.store, &mut lock).is_err());
    assert_eq!(f.state(), op.after);
    let pending = f.snapshot("B", "pending");
    for c in [Change::Reader(Status::Rereading), Change::Dnf(AT), Change::Library(false, AT)] {
        fail(f.stats.clone(), Fault::Rename);
        assert!(f.op(&lock, c).is_err());
    }
    fail(f.stats.clone(), Fault::Sync);
    assert!(f.delete(&mut lock).is_err());
    assert_eq!(pending, f.snapshot("B", "blocked"));
    op.retry(&f.store, &mut lock)?;
    f.settled();
    f.snapshot("B", "retry");
    Ok(())
}

#[test]
fn ledger_lost_ack_requires_real_reack_even_after_restart() -> Result<()> {
    for fault in [Fault::PostRename, Fault::DirectorySync] {
        let f = Fixture::new()?;
        f.snapshot("C", "before");
        {
            let mut lock = f.store.lock_books();
            let mut op = f.finish(&lock)?;
            fail(f.stats.clone(), fault);
            assert!(op.retry(&f.store, &mut lock).is_err());
            assert_eq!(f.state(), op.after);
            assert_eq!(f.row()["finish_stream"]["last_sequence"], 1);
        }
        let lost = f.snapshot("C", "published");
        fail(f.stats.parent().unwrap().to_owned(), Fault::DirectorySync);
        assert!(f.restart().is_err(), "an equal ledger still needs acknowledgement");
        assert_eq!(lost, f.snapshot("C", "reack_failed"));
        f.restart()?;
        f.settled();
        assert_eq!(lost["ledger"], f.snapshot("C", "recovered")["ledger"]);
    }
    Ok(())
}

#[test]
fn replay_after_each_publication_and_intervening_position() -> Result<()> {
    for (case, ledger) in [("D", false), ("E", true)] {
        let f = Fixture::new()?;
        f.snapshot(case, "before");
        {
            let mut lock = f.store.lock_books();
            f.finish(&lock)?.write(&f.store, &mut lock)?;
            if ledger {
                Record::read(&f.store, &f.book)?.apply(&f.store, &lock, &f.book)?;
            }
            let mut raw = f.state();
            raw["position"] = json!("/new");
            raw["finish_protocol"]["extra"] = json!({"future":true});
            publish(&f.state, &raw)?;
        }
        f.snapshot(case, "cut");
        let pending = f.state();
        f.restart()?;
        f.settled();
        assert_eq!(f.state()["position"], "/new");
        assert_eq!(f.state()["finish_protocol"]["extra"]["future"], true);
        let after = f.snapshot(case, "recovered");
        for _ in 0..3 {
            publish(&f.state, &pending)?;
            assert_eq!(f.snapshot("F", "restored")["ledger"], after["ledger"]);
            f.restart()?;
            assert_eq!(f.snapshot("F", "replayed"), after);
        }
    }
    Ok(())
}

#[test]
fn failed_cleanup_preserves_uncertainty_and_exact_payload() -> Result<()> {
    for fault in [Fault::Rename, Fault::DirectorySync] {
        let f = Fixture::new()?;
        let mut lock = f.store.lock_books();
        let mut op = f.finish(&lock)?;
        op.write(&f.store, &mut lock)?;
        let record = Record::read(&f.store, &f.book)?;
        record.apply(&f.store, &lock, &f.book)?;
        let before = f.snapshot("cleanup", "before");
        fail(f.state.clone(), fault);
        assert!(record.cleanup(&f.store, &lock, &f.book).is_err());
        assert_eq!(f.state()["finish_protocol"]["pending"] == json!([]), fault == Fault::DirectorySync);
        assert_eq!(before["ledger"], f.snapshot("cleanup", "failed")["ledger"]);
        fail(f.state.parent().unwrap().to_owned(), Fault::DirectorySync);
        assert!(op.retry(&f.store, &mut lock).is_err());
        op.retry(&f.store, &mut lock)?;
        f.settled();
        f.snapshot("cleanup", "retry");
    }
    Ok(())
}

#[test]
fn exact_undo_distinct_rereads_and_dnf() -> Result<()> {
    let f = Fixture::new()?;
    let mut lock = f.store.lock_books();
    f.snapshot("G", "before");
    for change in [
        Change::Library(true, AT),
        Change::Reader(Status::Unfinished(AT)),
        Change::Reader(Status::Finished(AT)),
        Change::Reader(Status::Rereading),
        Change::Library(true, AT),
        Change::Reader(Status::Rereading),
        Change::Library(false, AT),
        Change::Library(true, AT),
        Change::Dnf(AT),
        Change::Reader(Status::Resumed(AT)),
    ] {
        f.run(&mut lock, change)?;
    }
    let row = f.row();
    let events = row["finish_stream"]["events"].as_array().unwrap();
    assert_eq!(events.len(), 6);
    assert_eq!(events[1]["undoes"], events[0]["id"]);
    assert_eq!(events[4]["undoes"], Value::Null);
    assert_ne!(events[2]["id"], events[3]["id"]);
    assert_eq!(row["finished_dates"].as_array().unwrap().len(), 3);
    assert_eq!(row["finished"], false);
    assert!(f.state()["finish_protocol"]["current_finish"].is_null());
    f.snapshot("G", "after");
    Ok(())
}

#[test]
fn move_with_intent_delete_then_reuse_needs_recovery() -> Result<()> {
    let mut f = Fixture::new()?;
    let mut lock = f.store.lock_books();
    let mut op = f.finish(&lock)?;
    op.write(&f.store, &mut lock)?;
    let before = f.snapshot("H", "before");
    let moved = f.book.path.with_file_name("renamed.epub");
    files::rename_free(&f.book.path, &moved)?;
    f.book.path = moved;
    f.index()?;
    assert_eq!(before, f.snapshot("H", "renamed"));
    assert!(op.retry(&f.store, &mut lock).is_err());
    fail(f.stats.clone(), Fault::Sync);
    assert!(f.delete(&mut lock).is_err(), "failed drain must block unlink");
    assert_eq!(before, f.snapshot("H", "blocked"));
    f.delete(&mut lock)?;
    assert!(!f.state.exists() && !f.book.path.exists());
    let after = f.snapshot("H", "deleted");
    fs::write(&f.book.path, b"book")?;
    f.index()?;
    assert!(f.finish(&lock).is_err());
    assert!(op.retry(&f.store, &mut lock).is_err());
    assert_eq!(after["ledger"], f.snapshot("H", "reenrollment_refused")["ledger"]);
    assert_eq!(f.row()["finish_stream"]["last_sequence"], 1);
    Ok(())
}

#[test]
fn migration_retains_duplicate_legacy_history_and_raw_metadata() -> Result<()> {
    for fault in [Fault::Rename, Fault::PostRename] {
        let f = Fixture::new()?;
        let mut lock = f.store.lock_books();
        let dates = json!(["2026-12-17", "2025-03-19", "2026-12-17"]);
        publish(
            &f.stats,
            &json!({"version":1,"seeded":true,"x":[1],"books":{ID:{"title":"T","authors":"A","finished":true,"finished_dates":dates,"future":{"a":1}}}}),
        )?;
        let mut state = f.state();
        state["finished"] = json!(true);
        state["status_at"] = json!(AT);
        publish(&f.state, &state)?;
        let backup = f.stats.with_extension("json.bad");
        fs::write(&backup, b"prior recovery bytes")?;
        let before = f.snapshot("I", "before");
        let mut op = f.op(&lock, Change::Library(false, AT))?;
        assert!(op.legacy_undo);
        fail(f.stats.clone(), fault);
        assert!(op.retry(&f.store, &mut lock).is_err());
        assert_eq!(before["ledger"] == f.snapshot("I", "interrupted")["ledger"], fault == Fault::Rename);
        drop(lock);
        f.restart()?;
        let row = f.row();
        assert_eq!(f.books()["version"], 2);
        assert_eq!(f.books()["x"], json!([1]));
        assert_eq!(row["future"], json!({"a":1}));
        assert_eq!(row["legacy_finished_dates"], dates);
        assert_eq!(row["finished_dates"], json!(["2025-03-19", "2026-12-17", "2026-12-17"]));
        assert_eq!(row["finish_stream"]["events"][0]["undoes"], Value::Null);
        assert_eq!(row["title"], "T");
        crate::store::preservation_evidence("r04-migration-backup", b"prior recovery bytes", &fs::read(backup)?);
        f.snapshot("I", "retry");
    }
    Ok(())
}

#[test]
fn unsupported_inaccessible_frozen_and_ambiguous_records_are_unchanged() -> Result<()> {
    let f = Fixture::new()?;
    let lock = f.store.lock_books();
    let initial = f.state();
    for (case, path, bad) in [
        ("J", &f.state, r#"{"version":2}"#),
        ("J", &f.stats, r#"{"version":3,"books":{}}"#),
        ("K", &f.state, r#"{"version":1,"version":1}"#),
        ("K", &f.stats, r#"{"version":1,"books":{"a":{"finished_dates":["2025-02-29"]}}}"#),
        ("K", &f.stats, r#"{"version":1,"books":"bad"}"#),
        ("K", &f.state, "{"),
    ] {
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(path, bad)?;
        let old = f.snapshot(case, "before");
        assert!(f.finish(&lock).is_err());
        assert_eq!(old, f.snapshot(case, "refused"));
        fs::remove_file(path)?;
        publish(&f.state, &initial)?;
        assert!(f.finish(&lock).is_ok());
        f.snapshot(case, "repair");
    }
    fs::create_dir(&f.stats)?;
    assert!(f.finish(&lock).is_err());
    fs::remove_dir(&f.stats)?;
    let mut permissions = fs::metadata(f.stats.parent().unwrap())?.permissions();
    let prior = permissions.clone();
    permissions.set_readonly(true);
    fs::set_permissions(f.stats.parent().unwrap(), permissions)?;
    drop(lock);
    let mut lock = f.store.lock_books();
    let mut op = f.finish(&lock)?;
    f.snapshot("K", "readonly");
    let result = op.retry(&f.store, &mut lock);
    fs::set_permissions(f.stats.parent().unwrap(), prior)?;
    if unsafe { libc::geteuid() } != 0 {
        assert!(result.is_err());
        assert_eq!(op.after, f.state());
    }
    f.snapshot("K", "permission_result");
    op.retry(&f.store, &mut lock)?;
    f.settled();
    let old = f.snapshot("K", "repaired");
    f.store.freeze();
    assert!(f.finish(&lock).is_err());
    assert_eq!(old, f.snapshot("K", "frozen"));
    Ok(())
}

#[test]
fn legacy_writer_rejects_first_intent_and_migrated_history() -> Result<()> {
    let f = Fixture::new()?;
    drop(WriterAdmission::acquire(&f.store.root())?);
    let mut lock = f.store.lock_books();
    f.finish(&lock)?.write(&f.store, &mut lock)?;
    let before = f.snapshot("L", "pending");
    assert!(WriterAdmission::acquire(&f.store.root()).is_err());
    assert!(f.store.remove_book_locked(&mut lock, ID).is_err());
    assert_eq!(before, f.snapshot("L", "refused"));
    Record::drain(&f.store, &lock, &f.book)?;
    f.settled();
    f.delete(&mut lock)?;
    let before = f.snapshot("L", "ledger_only");
    assert!(WriterAdmission::acquire(&f.store.root()).is_err());
    assert!(crate::stats::store::record_finished(&f.store.root(), &[]).is_err());
    assert_eq!(before, f.snapshot("L", "ledger_refused"));
    Ok(())
}

#[test]
fn stale_retry_after_later_transition_and_status_aba() -> Result<()> {
    let f = Fixture::new()?;
    let mut lock = f.store.lock_books();
    let mut op = f.finish(&lock)?;
    fail(f.state.clone(), Fault::Write);
    assert!(op.retry(&f.store, &mut lock).is_err());
    f.snapshot("M", "unpublished");
    lock.status_claim(&f.state);
    assert!(op.retry(&f.store, &mut lock).is_err(), "same bytes cannot restore status ownership");
    let mut op = f.finish(&lock)?;
    fail(f.stats.clone(), Fault::Write);
    assert!(op.retry(&f.store, &mut lock).is_err());
    f.run(&mut lock, Change::Library(false, AT))?;
    let after = f.snapshot("M", "later");
    assert!(op.retry(&f.store, &mut lock).is_err());
    assert_eq!(after, f.snapshot("M", "stale"));
    assert_eq!(f.row()["finished_dates"], json!([]));
    assert_eq!(f.row()["finish_stream"]["last_sequence"], 2);
    Ok(())
}

#[test]
fn invalid_payload_identity_order_and_projection_are_not_repaired_by_replay() -> Result<()> {
    let f = Fixture::new()?;
    let mut lock = f.store.lock_books();
    f.finish(&lock)?.write(&f.store, &mut lock)?;
    let pending = f.state();
    Record::read(&f.store, &f.book)?.apply(&f.store, &lock, &f.book)?;
    let books = f.books();
    let event = "/finish_protocol/pending/0/";
    for (key, value) in [
        ("book_id", json!("other")),
        ("id", json!("wrong:01")),
        ("sequence", json!(2)),
        ("kind", json!("later")),
        ("undoes", json!("orphan")),
        ("occurred_at", json!(u64::MAX)),
        ("utc_offset_minutes", json!(900)),
        ("local_day", json!("2026-02-29")),
        ("utc_offset_minutes", json!(419)),
    ] {
        let mut raw = pending.clone();
        *raw.pointer_mut(&format!("{event}{key}")).unwrap() = value;
        publish(&f.state, &raw)?;
        let before = f.snapshot("conflict", key);
        assert!(Record::drain(&f.store, &lock, &f.book).is_err(), "{key}");
        assert_eq!(before, f.snapshot("conflict", "refused"));
    }
    publish(&f.state, &pending)?;
    for (key, value) in
        [("stream_id", json!("00000000000000000000000000000000")), ("last_sequence", json!(8)), ("events", json!([]))]
    {
        let mut raw = books.clone();
        raw["books"][ID]["finish_stream"][key] = value;
        publish(&f.stats, &raw)?;
        let before = f.snapshot("ledger", key);
        assert!(Record::drain(&f.store, &lock, &f.book).is_err());
        assert_eq!(before, f.snapshot("ledger", "refused"));
    }
    publish(&f.stats, &books)?;
    Record::drain(&f.store, &lock, &f.book)?;
    f.settled();
    let old = f.state();
    f.run(&mut lock, Change::Library(false, AT))?;
    let final_state = f.state();
    publish(&f.state, &old)?;
    assert!(f.finish(&lock).is_err(), "cursor ahead of restored state");
    publish(&f.state, &final_state)?;
    fs::remove_file(&f.stats)?;
    assert!(f.finish(&lock).is_err(), "missing prior ledger");
    Ok(())
}

#[test]
fn original_koreader_day_or_unknown_zone_survives_restart() -> Result<()> {
    for origin in [
        Origin::at(AT, None)?,
        Origin { occurred_at: None, utc_offset_minutes: None, local_day: Some("2026-12-16".into()) },
    ] {
        let f = Fixture::new()?;
        let mut lock = f.store.lock_books();
        let sidecar = crate::koreader::Sidecar::Complete {
            modified: AT,
            status_day: origin.local_day.as_deref().and_then(crate::clock::LocalDateTime::midnight),
        };
        let mut op = Operation::prepare(
            &f.store,
            &lock,
            &f.book,
            Change::Import(&sidecar, None, origin.local_day.as_deref()),
            Origin::at(AT - 1, None)?,
        )?;
        f.snapshot("KOReader", "before");
        op.write(&f.store, &mut lock)?;
        drop(lock);
        f.restart()?;
        let row = f.row();
        let e = &row["finish_stream"]["events"][0];
        assert_eq!(e["occurred_at"], json!(origin.occurred_at));
        assert_eq!(e["local_day"], json!(origin.local_day));
        assert_eq!(row["finished_dates"], json!(origin.local_day.into_iter().collect::<Vec<_>>()));
        f.snapshot("KOReader", "after");
    }
    Ok(())
}

#[test]
fn orphan_or_replaced_source_stops_replay() -> Result<()> {
    let f = Fixture::new()?;
    let mut lock = f.store.lock_books();
    f.finish(&lock)?.write(&f.store, &mut lock)?;
    drop(lock);
    let before = f.snapshot("orphan", "before");
    f.store.save_library(&LibraryIndex::default())?;
    assert!(f.restart().is_err());
    assert_eq!(before, f.snapshot("orphan", "missing"));
    f.index()?;
    fs::write(&f.book.path, b"fake")?;
    assert!(f.restart().is_err());
    fs::write(&f.book.path, b"book")?;
    f.restart()?;
    f.settled();
    f.snapshot("orphan", "repaired");
    Ok(())
}

#[test]
fn process_exit_between_publications() -> Result<()> {
    use std::process::Command;
    if let Ok(stage) = std::env::var("VERSO_R04_TEST_CUT") {
        // No caller-supplied path. The child creates its own temporary namespace.
        let f = Fixture::new()?;
        let mut lock = f.store.lock_books();
        f.finish(&lock)?.write(&f.store, &mut lock)?;
        if stage == "ledger" {
            Record::read(&f.store, &f.book)?.apply(&f.store, &lock, &f.book)?;
        }
        eprintln!("R04_DISPOSABLE {}", f._dir.path().display());
        std::process::exit(86);
    }
    for stage in ["state", "ledger"] {
        let dir = tempfile::tempdir()?;
        let output = Command::new(std::env::current_exe()?)
            .args(["--exact", "store::finished::tests::process_exit_between_publications", "--nocapture"])
            .env("TMPDIR", dir.path())
            .env("VERSO_R04_TEST_CUT", stage)
            .output()?;
        assert_eq!(output.status.code(), Some(86));
        let stderr = String::from_utf8(output.stderr)?;
        let path = PathBuf::from(
            stderr.lines().find_map(|s| s.strip_prefix("R04_DISPOSABLE ")).context("No child namespace")?,
        );
        ensure!(
            path.parent() == Some(dir.path()) && path.file_name().unwrap().to_string_lossy().starts_with(".tmp"),
            "Not a child fixture"
        );
        let store = Store::at(path.join("data"));
        let book = store.library_to_edit()?.books.remove(0);
        ensure!(book.path == path.join("a.epub"), "Wrong source");
        let state = store.book_path(ID);
        let stats = store.root().join("stats/books.json");
        let f = Fixture { store, book, state, stats, _dir: dir };
        assert_eq!(f.stats.exists(), stage == "ledger");
        f.snapshot("process_exit", stage);
        let intent = f.state()["finish_protocol"]["pending"].clone();
        f.restart()?;
        f.settled();
        assert_eq!(intent, f.row()["finish_stream"]["events"]);
        f.snapshot("process_exit", "recovered");
    }
    Ok(())
}

#[test]
fn retry_rebases_only_status_and_missing_exact_undo_is_not_legacy() -> Result<()> {
    let f = Fixture::new()?;
    let mut lock = f.store.lock_books();
    let mut op = f.finish(&lock)?;
    let intent = op.after["finish_protocol"]["pending"].clone();
    fail(f.state.clone(), Fault::Rename);
    assert!(op.retry(&f.store, &mut lock).is_err());
    let mut newer = f.state();
    newer["position"] = json!("/later");
    publish(&f.state, &newer)?;
    fail(f.state.clone(), Fault::Rename);
    assert!(op.retry(&f.store, &mut lock).is_err());
    op.retry(&f.store, &mut lock)?;
    assert_eq!(f.row()["finish_stream"]["events"], intent);
    assert_eq!(f.row()["title"], f.book.metadata.title);
    assert_eq!(f.state()["position"], "/later");
    let mut stripped = f.state();
    stripped["finish_protocol"]["current_finish"] = Value::Null;
    publish(&f.state, &stripped)?;
    let before = f.snapshot("undo", "missing");
    assert!(f.op(&lock, Change::Library(false, AT)).is_err());
    assert_eq!(before, f.snapshot("undo", "refused"));
    Ok(())
}

#[test]
fn metadata_and_unknown_time_never_invent_a_date() -> Result<()> {
    let f = Fixture::new()?;
    let mut lock = f.store.lock_books();
    assert!(f.op(&lock, Change::Library(false, AT)).is_err());
    assert!(f.state().get("version").is_none());
    let origin = Origin { occurred_at: None, utc_offset_minutes: None, local_day: None };
    let mut op = Operation::prepare(&f.store, &lock, &f.book, Change::Library(true, 0), origin)?;
    op.retry(&f.store, &mut lock)?;
    assert!(f.row()["finish_stream"]["events"][0]["occurred_at"].is_null());
    assert_eq!(f.row()["finished_dates"], json!([]));
    assert_eq!(f.row()["finished"], true);
    Ok(())
}
