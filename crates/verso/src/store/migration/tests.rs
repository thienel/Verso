//! Synthetic Kindle volumes only. Exercise the actual destination readers and
//! rollback at the same atomic boundaries used by the rest of the application.
use super::*;
use crate::annotations::Collection;
use crate::stats::store::{legacy_books, read_year};
use crate::store::{AtomicFault, Store, book_id_with_size, inject_atomic_fault};

struct Volume {
    _temp: tempfile::TempDir,
    data: PathBuf,
    source: PathBuf,
    book: PathBuf,
    id: String,
}
fn save(root: &Path, key: &str, value: Value) -> Result<()> {
    let path = root.join(key);
    fs::create_dir_all(path.parent().unwrap())?;
    fs::write(path, serde_json::to_vec(&value)?)?;
    Ok(())
}
fn value(path: &Path) -> Result<Value> {
    unique_json(&fs::read(path)?)
}

impl Volume {
    fn new() -> Result<Self> {
        let dir = tempfile::tempdir()?;
        let storage = dir.path().canonicalize()?.join("fixture-kindle/mnt/us");
        let source = storage.join("verso/data");
        let data = storage.join("verso-redesign/data");
        let book = storage.join("documents/Renamed.md");
        fs::create_dir_all(&data)?;
        fs::create_dir_all(book.parent().unwrap())?;
        fs::write(&book, b"# A unique story")?;
        let id = book_id_with_size(&book, fs::metadata(&book)?.len())?;
        let fp = source::digest("# A unique story");
        save(
            &source,
            "library.json",
            json!({"version":1,"books":[
            {"id":"old","annotation_id":"notes","fingerprint":fp,"path":"Missing.md"}]}),
        )?;
        save(
            &source,
            "books/old.json",
            json!({"position":"/body/p[1]","last_opened":100,"progress":3700,
            "finished":true,"status_at":90,"reading_mark":{"side":"left","y_bp":1750},
            "sync_seen":{"device_id":"forbidden"},"dictionary_set":"stories"}),
        )?;
        save(
            &source,
            "settings.json",
            json!({"typography":{"contrast":22,"spacing":2,"justify":false,
            "paragraph_spacing":90},"page_layout":{"two_pages":true},"future":{"mode":7,"api_key":"forbidden"},
            "daily_reading_goal_pages":20,"progress_sync":{"username":"forbidden"},"transfer_code":"forbidden",
            "setup_done":true,"developer":true,"wifi_auto":true,"library_folder":book.parent()}),
        )?;
        save(
            &source,
            "dictionaries.json",
            json!({"sets":[
            {"id":"default","name":"Default","languages":[],"dictionaries":[]},
            {"id":"stories","name":"Stories","languages":["en"],"dictionaries":[{"id":"absent.ifo","disabled":true}]}]}),
        )?;
        save(&source, "annotations/book-notes.json", json!({"version":1,"records":["one"],"sources":["removed"]}))?;
        save(
            &source,
            "annotations/one.json",
            json!({"version":1,"book":"notes","id":"one","fingerprint":fp,
            "range":{"start":"a","end":"b"},"created":"2025-01-01","quotation":"word","chapter":"I","note":"private"}),
        )?;
        save(
            &source,
            "stats/books.json",
            json!({"version":1,"seeded":true,"books":{"old":{"finished":true,
            "finished_dates":["2025-01-01","2025-01-01"]}}}),
        )?;
        save(
            &source,
            "stats/2025.json",
            json!({"version":1,"sessions":[{"id":1,"book_id":"old","date":"2025-01-01",
            "start":100,"end":140,"secs":40,"pages":3}]}),
        )?;
        Ok(Self { _temp: dir, data, source, book, id })
    }
    fn run(&self, action: Action) -> Result<Value> {
        Job { root: self.data.clone(), action, archive: None }.run()
    }
    fn apply(&self) -> Result<Value> {
        let review = self.run(Action::Preview)?;
        self.run(Action::Apply(review["review"].as_str().unwrap().into()))
    }
    fn state(&self) -> String {
        format!("books/{}.json", self.id)
    }
    fn archive(&self, report: &Value) -> Result<Snapshot> {
        Snapshot::load(&self.data.join(PRIVATE), report["archive"].as_str().unwrap())
    }
}

#[test]
fn review_is_read_only_and_import_uses_content_and_separate_annotation_ids() -> Result<()> {
    let v = Volume::new()?;
    let original = fs::read(v.source.join("settings.json"))?;
    let review = v.run(Action::Preview)?;
    assert_eq!(fs::read_dir(&v.data)?.count(), 0);
    assert_eq!(review["report"]["matched_books"], 1);
    let report = super::super::position::Writer::stock_import(Job {
        root: v.data.clone(),
        action: Action::Apply(review["review"].as_str().unwrap().into()),
        archive: None,
    })?;
    assert_eq!(report["applied"], true);
    let store = Store::at(v.data.clone());
    let state = store.book_checked(&v.id)?;
    assert_eq!(state.progress, 3700);
    assert!(state.sync_seen.is_none());
    assert_eq!(state.dictionary_set.as_deref(), Some("stories"));
    assert_eq!(state.extra["reading_mark"]["y_bp"], 1750);
    let marks = Collection::load(&store, &v.id)?;
    assert_eq!(marks.records[0].note.as_deref(), Some("private"));
    assert!(marks.manifest.sources.contains("removed"));
    assert_eq!(legacy_books(&v.data.join("stats/books.json"))?.books[&v.id].finished_dates.len(), 2);
    assert_eq!(read_year(&v.data, 2025).sessions[0].book_id, v.id);
    let settings = store.settings();
    assert!(!settings.setup_done && !settings.developer);
    assert_eq!(settings.typography.line_spacing, 140);
    assert_eq!(settings.typography.alignment, crate::document::Alignment::Left);
    assert_eq!(settings.typography.contrast, 16);
    assert_eq!(settings.library_folders.unwrap(), [v.book.parent().unwrap()]);
    assert_eq!(fs::read(v.source.join("settings.json"))?, original);
    assert!(!v.source.join("settings.drawer-v1.original.json").exists());
    assert_eq!(fs::read(&v.book)?, b"# A unique story");
    Ok(())
}

#[test]
fn unrelated_edits_retain_raw_future_preferences_and_exclude_services() -> Result<()> {
    let v = Volume::new()?;
    save(&v.source, "sync-state.json", json!({"something":"forbidden"}))?;
    save(
        &v.source,
        "calibre.json",
        json!({"device_info":"forbidden","usb_adopted":"forbidden",
        "books":{"sync.epub":{"file":"Story.epub","metadata":{"series":"Orbit","password":"forbidden"}}}}),
    )?;
    save(
        &v.source,
        "catalogs.json",
        json!({"version":1,"catalogs":[
        {"id":"local","name":"Stories","preset":"read","password":"forbidden",
        "url":"https://example.invalid/forbidden","username":"forbidden"}]}),
    )?;
    let report = v.apply()?;
    let saved = v.archive(&report)?;
    assert!(!serde_json::to_string(&saved)?.contains("forbidden"));
    assert_eq!(saved.get("calibre.json").unwrap()["books"]["sync.epub"]["metadata"]["series"], "Orbit");
    assert_eq!(
        saved.get("catalogs.json").unwrap()["catalogs"][0],
        json!({"id":"local","name":"Stories","preset":"read"})
    );
    for file in ["calibre.json", "catalogs.json"] {
        assert!(!v.data.join(file).exists());
        assert!(transaction::current(&v.data, file).is_err());
    }
    assert_eq!(saved.get("settings.json").unwrap()["future"], json!({"mode":7}));
    let store = Store::at(v.data.clone());
    store.update_settings(|s| s.dark_mode = true)?;
    let raw = value(&v.data.join("settings.json"))?;
    assert_eq!(raw["typography"]["contrast"], 22);
    assert_eq!(raw["typography"]["paragraph_spacing"], 90);
    assert_eq!(raw["page_layout"]["two_pages"], true);
    assert_eq!(raw["daily_reading_goal_pages"], 20);
    assert!(raw.get("progress_sync").is_none() && raw.get("transfer_code").is_none());
    Ok(())
}

#[test]
fn archived_data_replays_after_stock_removal_and_missing_book_returns() -> Result<()> {
    let v = Volume::new()?;
    let moved = v._temp.path().join("away");
    fs::rename(&v.book, &moved)?;
    let report = v.apply()?;
    assert!(!v.data.join(v.state()).exists());
    fs::rename(&v.source, v._temp.path().join("gone"))?;
    fs::rename(moved, &v.book)?;
    let saved = v.run(Action::Archives)?;
    assert_eq!(saved["archives"], json!([report["archive"]]));
    let replay = |action| {
        Job { root: v.data.clone(), action, archive: Some(saved["archives"][0].as_str().unwrap().into()) }.run()
    };
    let preview = replay(Action::Preview)?;
    replay(Action::Apply(preview["review"].as_str().unwrap().into()))?;
    assert_eq!(value(&v.data.join(v.state()))?["progress"], 3700);
    assert_eq!(replay(Action::Preview)?["changes"], 0);
    Ok(())
}

#[test]
fn existing_progress_local_settings_and_deleted_notes_win_on_repeat() -> Result<()> {
    let v = Volume::new()?;
    save(&v.data, &v.state(), json!({"progress":8500,"last_opened":200}))?;
    save(&v.data, "settings.json", json!({"typography":{"contrast":1},"hostname":"reader","setup_done":true}))?;
    save(
        &v.data,
        "stats/2025.json",
        json!({"version":1,"sessions":[{"id":1,"book_id":"local","date":"2025-01-02","start":200,"end":230}]}),
    )?;
    let result = v.apply()?;
    assert!(result["report"]["conflicts"].as_u64().unwrap() >= 2);
    let kept = Store::at(v.data.clone()).book_checked(&v.id)?;
    assert_eq!(kept.progress, 8500);
    assert!(!kept.finished);
    let local = value(&v.data.join("settings.json"))?;
    assert_eq!(local["typography"]["contrast"], 1);
    assert_eq!(local["hostname"], "reader");
    let manifest = v.data.join(format!("annotations/book-{}.json", v.id));
    let mut m = value(&manifest)?;
    m["records"] = json!([]);
    fs::write(&manifest, m.to_string())?;
    assert_eq!(v.apply()?["changes"], 0);
    assert!(Collection::load(&Store::at(v.data.clone()), &v.id)?.records.is_empty());
    let sessions = read_year(&v.data, 2025).sessions;
    assert_eq!(sessions.len(), 2);
    assert_ne!(sessions[0].id, sessions[1].id);
    Ok(())
}

#[test]
fn incompatible_versions_and_views_stay_replayable_without_blocking_startup() -> Result<()> {
    for raw in [json!({"version":99,"new":5}), json!({"pdf":{"view":"grid"},"position":"pdf:4.1"})] {
        let v = Volume::new()?;
        save(&v.source, "books/old.json", raw.clone())?;
        save(&v.source, "annotations/one.json", json!({"version":2,"new":"field"}))?;
        save(&v.source, "stats/books.json", json!({"version":2,"books":{}}))?;
        let result = v.apply()?;
        let saved = v.archive(&result)?;
        assert_eq!(saved.get("books/old.json").unwrap(), raw);
        assert_eq!(saved.get("annotations/one.json").unwrap()["new"], "field");
        assert_eq!(saved.get("stats/books.json").unwrap()["version"], 2);
        assert!(!v.data.join(v.state()).exists() && !v.data.join("stats/books.json").exists());
        assert_eq!(read_year(&v.data, 2025).sessions.len(), 1);
        let _owner = storage::WriterAdmission::acquire(&v.data)?;
    }
    Ok(())
}

#[test]
fn changed_source_destination_or_physical_book_invalidates_review() -> Result<()> {
    for which in 0..3 {
        let v = Volume::new()?;
        let review = v.run(Action::Preview)?;
        match which {
            0 => save(&v.source, "books/old.json", json!({"progress":1}))?,
            1 => save(&v.data, &v.state(), json!({"progress":5}))?,
            _ => fs::write(&v.book, b"another edition")?,
        }
        assert!(v.run(Action::Apply(review["review"].as_str().unwrap().into())).is_err());
        assert!(!v.data.join(PRIVATE).exists());
    }
    Ok(())
}

#[test]
fn ambiguous_fingerprint_and_unsupported_record_do_not_leak_into_live_data() -> Result<()> {
    let v = Volume::new()?;
    fs::copy(&v.book, v.book.with_file_name("Copy.md"))?;
    fs::write(v.source.join("reading-speed.json"), [0xff])?;
    fs::write(v.source.join("settings.json"), r#"{"setup_done":true,"setup_done":false}"#)?;
    let result = v.apply()?;
    assert_eq!(result["report"]["matched_books"], 0);
    assert_eq!(result["invalid"], 2);
    assert!(!v.data.join("settings.json").exists() && !v.data.join(v.state()).exists());
    assert!(v.archive(&result)?.get("books/old.json").is_some());
    Ok(())
}

#[test]
fn restore_is_byte_exact_and_rejects_subsequent_edits_before_any_write() -> Result<()> {
    let v = Volume::new()?;
    let prior = " { \"dark_mode\": true }\n";
    fs::write(v.data.join("settings.json"), prior)?;
    fs::write(v.data.join("opened.json"), "{}")?;
    let result = v.apply()?;
    let undo = || v.run(Action::Restore(result["review"].as_str().unwrap().into()));
    let after = fs::read(v.data.join(v.state()))?;
    save(&v.data, &v.state(), json!({"progress":9900}))?;
    assert!(undo().is_err());
    assert_eq!(read_year(&v.data, 2025).sessions.len(), 1);
    assert!(!v.data.join("opened.json").exists());
    fs::write(v.data.join(v.state()), after)?;
    undo()?;
    assert_eq!(fs::read_to_string(v.data.join("settings.json"))?, prior);
    assert_eq!(fs::read_to_string(v.data.join("opened.json"))?, "{}");
    assert!(!v.data.join(v.state()).exists());
    Ok(())
}

#[test]
fn failed_publication_rolls_back_and_interrupted_undo_recovers_on_startup() -> Result<()> {
    let v = Volume::new()?;
    let marker = v.data.join(PRIVATE).join(PENDING);
    inject_atomic_fault(v.data.join("stats/books.json"), AtomicFault::Rename);
    assert!(v.apply().is_err());
    assert!(!v.data.join(v.state()).exists() && !marker.exists());
    let report = v.apply()?;
    let token = report["review"].as_str().unwrap();
    // Simulate a crash after applying only a prefix of the reviewed files.
    fs::write(&marker, token)?;
    fs::remove_file(v.data.join("stats/books.json"))?;
    let mut owner = storage::WriterAdmission::acquire(&v.data)?;
    assert!(startup(&v.data, &mut owner, None)?.is_none());
    assert!(!marker.exists() && !v.data.join(v.state()).exists());
    assert!(!v.data.join("settings.json").exists());
    Ok(())
}

#[test]
fn unsafe_paths_and_changed_archives_are_refused() -> Result<()> {
    use std::os::unix::fs::symlink;
    let v = Volume::new()?;
    let result = v.apply()?;
    let archive = result["archive"].as_str().unwrap();
    fs::write(v.data.join(PRIVATE).join(format!("settings.json.{archive}.source")), "{}")?;
    assert!(v.archive(&result).is_err());
    assert!(storage::protect_namespace_source(&v.data.join(PRIVATE), &v.data).is_err());
    assert!(Snapshot::load(&v.data.join(PRIVATE), "../outside").is_err());
    assert!(transaction::current(&v.data, "books/../../outside.json").is_err());
    symlink(v.data.join("settings.json"), v.source.join("reading-speed.json"))?;
    assert!(v.run(Action::Preview).is_err());
    Ok(())
}
#[test]
fn newer_source_position_keeps_newer_local_status_and_unrelated_preferences() -> Result<()> {
    let v = Volume::new()?;
    save(
        &v.data,
        &v.state(),
        json!({"last_opened":50,"position":"/earlier","progress":1500,"status_at":150,
        "finished":false,"pinned_at":123,"local_pref":"preserve"}),
    )?;
    v.apply()?;
    let state = value(&v.data.join(v.state()))?;
    assert_eq!(state["progress"], 3700);
    assert_eq!(state["position"], "/body/p[1]");
    assert_eq!(state["status_at"], 150);
    assert_eq!(state["finished"], false);
    assert_eq!(state["pinned_at"], 123);
    assert_eq!(state["local_pref"], "preserve");
    assert!(!v.data.join("stats/books.json").exists());
    assert_eq!(v.apply()?["changes"], 0);
    Ok(())
}

#[test]
fn startup_defaults_allow_import_while_completed_setup_keeps_local_choices() -> Result<()> {
    for done in [false, true] {
        let v = Volume::new()?;
        let mut local = json!(crate::store::Settings::default());
        local["setup_done"] = json!(done);
        save(&v.data, "settings.json", local.clone())?;
        v.apply()?;
        let imported = value(&v.data.join("settings.json"))?;
        if done {
            assert_eq!(imported["typography"]["contrast"], local["typography"]["contrast"]);
        } else {
            assert_eq!(imported["typography"]["contrast"], 22);
        }
        assert_eq!(imported["setup_done"], done);
    }
    Ok(())
}

#[test]
fn archive_is_required_even_when_the_source_has_only_future_data() -> Result<()> {
    let v = Volume::new()?;
    fs::rename(&v.source, v._temp.path().join("unused"))?;
    save(&v.source, "books/new.json", json!({"version":51,"chapters":[1,2,3]}))?;
    let review = v.run(Action::Preview)?;
    let archive = review["archive"].as_str().unwrap();
    let path = v.data.join(PRIVATE).join(format!("settings.json.{archive}.source"));
    inject_atomic_fault(path.clone(), AtomicFault::Sync);
    assert!(v.apply().is_err());
    assert!(!path.exists());
    let result = v.apply()?;
    assert_eq!(result["changes"], 0);
    assert_eq!(v.archive(&result)?.get("books/new.json").unwrap()["chapters"], json!([1, 2, 3]));
    Ok(())
}
#[test]
fn fixed_layout_import_checks_document_pages_and_view_before_adopting_positions() -> Result<()> {
    for fixture in ["text.pdf", "webp.cbz"] {
        let v = Volume::new()?;
        let file = v.book.with_file_name(fixture);
        fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(fixture), &file)?;
        let fingerprint = crate::library::worker::fingerprint_for_test(&file)?;
        save(&v.source, "library.json", json!({"version":1,"books":[{"id":"fixed","fingerprint":fingerprint}]}))?;
        for (anchor, view, expected) in [
            ("pdf:0", json!({"view":"page"}), 1),
            ("pdf:0.1", json!({"view":"page"}), 0),
            ("pdf:999999", json!({"view":"width"}), 0),
            ("pdf:0", json!({"view":"grid"}), 0),
            ("pdf:0", json!({"panels":true}), 0),
            ("pdf:0", json!({"direction":"rtl"}), 0),
        ] {
            save(&v.source, "books/fixed.json", json!({"position":anchor,"pdf":view}))?;
            assert_eq!(v.run(Action::Preview)?["report"]["positions"], expected, "{fixture} {anchor} {view}");
        }
        let saved = v.archive(&v.apply()?)?;
        assert_eq!(saved.get("books/fixed.json").unwrap()["pdf"]["direction"], "rtl");
    }
    Ok(())
}
#[test]
fn confirmed_preview_survives_shutdown_as_a_result_and_a_reusable_copy() -> Result<()> {
    let v = Volume::new()?;
    let mut writer = storage::WriterAdmission::acquire(&v.data)?;
    assert!(available(&v.data));
    let live = sources(&v.data)?.remove(0);
    assert!(!live.saved());
    let store = Store::at(v.data.clone());
    let mut review = preview(&store, &live, &|| false)?;
    assert_eq!(review.report.matched_books, 1);
    assert_eq!(review.report.reading_seconds, 40);
    assert!(review.report.preferences);
    assert!(!review.report.deferred.is_empty());
    assert!(!v.data.join(PRIVATE).exists());
    let context = store.dictionary_context();
    let request = review.confirm(&live, &store);
    drop(store);
    assert!(request.wait_for_shutdown(std::time::Duration::ZERO).is_err());
    drop(context);
    finish(&v.data, &mut writer, request)?;
    assert_eq!(take_outcome(&v.data), Some(Outcome::Imported));
    assert_eq!(take_outcome(&v.data), None);
    assert_eq!(value(&v.data.join(v.state()))?["progress"], 3700);
    fs::rename(&v.source, v._temp.path().join("removed"))?;
    assert!(available(&v.data));
    let saved = sources(&v.data)?;
    assert_eq!(saved.len(), 1);
    assert!(saved[0].saved());
    let replay = preview(&Store::at(v.data.clone()), &saved[0], &|| false)?;
    assert_eq!(replay.changes, 0);
    assert_eq!(replay.report.reading_seconds, 0);
    assert!(!replay.report.preferences);
    assert_eq!(replay.archive, review.archive);
    Ok(())
}

#[test]
fn cancelled_and_stale_interactive_previews_cannot_change_books_or_queue_an_apply() -> Result<()> {
    let v = Volume::new()?;
    let mut writer = storage::WriterAdmission::acquire(&v.data)?;
    let live = sources(&v.data)?.remove(0);
    assert!(preview(&Store::at(v.data.clone()), &live, &|| true).is_err());
    assert_eq!(take_outcome(&v.data), None);
    let mut review = preview(&Store::at(v.data.clone()), &live, &|| false)?;
    save(&v.source, "books/old.json", json!({"progress":5000}))?;
    let request = review.confirm(&live, &Store::at(v.data.clone()));
    finish(&v.data, &mut writer, request)?;
    assert!(startup(&v.data, &mut writer, None)?.is_none());
    assert_eq!(take_outcome(&v.data), Some(Outcome::Changed));
    assert_eq!(take_outcome(&v.data), None);
    assert!(!v.data.join(v.state()).exists());
    assert!(sources(&v.data)?.iter().all(|source| !source.saved()));
    Ok(())
}

#[test]
fn first_launch_preview_waits_for_library_writes_and_holds_the_pause_through_shutdown() -> Result<()> {
    use crate::platform::Waker;
    use std::sync::{Mutex, mpsc};
    use std::time::Duration;

    let v = Volume::new()?;
    let mut writer = storage::WriterAdmission::acquire(&v.data)?;
    save(&v.data, "settings.json", json!({"library_folders":[v.book.parent()]}))?;
    let store = Store::at(v.data.clone());
    let live = sources(&v.data)?.remove(0);
    // Stop the Library on its first publication, before the cold scan
    // replaces the empty Home summary and seeds completion history.
    let (started, startup) = mpsc::channel();
    let (release, gate) = mpsc::channel();
    let gate = Mutex::new(Some(gate));
    let timeout = Duration::from_secs(10);
    let worker = store.library_worker(Waker::new(move || {
        if let Some(gate) = gate.lock().unwrap().take() {
            let _ = started.send(());
            let _ = gate.recv_timeout(timeout);
        }
    }));
    startup.recv_timeout(timeout)?;
    assert!(preview(&store, &live, &|| true).is_err());
    assert!(!worker.covers_paused());
    let context = store.dictionary_context();
    let source = live.clone();
    let (waiting, ready) = mpsc::sync_channel(1);
    let join = std::thread::spawn(move || {
        preview(&context, &source, &|| {
            let _ = waiting.try_send(());
            false
        })
    });
    ready.recv_timeout(timeout)?;
    assert!(worker.covers_paused());
    release.send(())?;
    let mut review = join.join().unwrap()?;
    assert!(worker.scanned().is_some());
    assert_eq!(review.report.positions, 1);
    assert!(worker.covers_paused());
    let later = preview(&store, &live, &|| false)?;
    drop(later);
    assert!(worker.covers_paused(), "a cancelled replacement cannot unpause the current preview");
    let request = review.confirm(&live, &store);
    drop(review);
    assert!(worker.covers_paused(), "closing the screen must not restart background writes");
    drop(worker);
    drop(store);
    finish(&v.data, &mut writer, request)?;
    assert_eq!(take_outcome(&v.data), Some(Outcome::Imported));
    assert_eq!(value(&v.data.join(v.state()))?["progress"], 3700);
    Ok(())
}
