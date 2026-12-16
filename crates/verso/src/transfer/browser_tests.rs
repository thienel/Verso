//! Opt-in browser verification against production Session/API/server owners.
//! Only this test binary accepts filesystem fault controls, on disposable storage.
use super::*;
use crate::annotations::{Annotation, Collection};
use crate::document::{Position, TextRange};
use device::fake::{Net, NetRadio, device, free_port};
use serde_json::json;
use std::fs;
use std::path::PathBuf;

#[test]
#[ignore = "interactive browser evidence; set VERSO_B2_BROWSER to an empty disposable directory"]
fn browser_production_owners() {
    let out = PathBuf::from(std::env::var_os("VERSO_B2_BROWSER").expect("disposable output directory"));
    assert!(out.is_dir() && fs::read_dir(&out).unwrap().next().is_none());
    let root = out.join("storage");
    let app = root.join("verso-redesign");
    let books = app.join("books");
    fs::create_dir_all(&books).unwrap();
    fs::write(books.join("A.md"), "# A book\n\nA disposable book.\n").unwrap();
    fs::write(books.join("B.md"), "# B book\n\nAnother disposable book.\n").unwrap();
    for dir in ["data/exports", "data/dictionaries", "fonts", "sleep", "data/reports"] {
        fs::create_dir_all(app.join(dir)).unwrap();
    }
    fs::write(app.join("fonts/.hidden"), "hidden fixture").unwrap();
    let store = Store::at(app.join("data"));
    store.save_library_folders(vec![books.clone()]).unwrap();
    let worker = store.library_worker(Waker::new(|| {}));
    let deadline = Instant::now() + Duration::from_secs(10);
    while worker.current().books.len() != 2 {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    }
    for (i, book) in worker.current().books.iter().enumerate() {
        let mut collection = Collection::load(&store, &book.annotation_id).unwrap();
        collection.add(Annotation {
            version: 1,
            kind: crate::annotations::Kind::Highlight,
            style: Default::default(),
            color: Default::default(),
            id: format!("b2-{i}"),
            book: book.annotation_id.clone(),
            fingerprint: "synthetic".into(),
            range: TextRange { start: Position("a".into()), end: Position("b".into()) },
            quotation: "Disposable browser export evidence".into(),
            created: "2026-12-16".into(),
            chapter: String::new(),
            note: None,
            provenance: None,
        });
        collection.commit(&store, &book.annotation_id).unwrap();
    }
    let corrupt_book = worker.current().books.iter().find(|b| b.path.ends_with("B.md")).unwrap().annotation_id.clone();
    let manifest = store.annotation_dir().join(format!("book-{corrupt_book}.json"));
    let original_manifest = fs::read(&manifest).unwrap();
    let net = Arc::new(Mutex::new(Net { address: Some(Ipv4Addr::LOCALHOST), ..Net::default() }));
    let wifi = Arc::new(wifi::Keeper::new(Arc::new(NetRadio(net.clone())), false));
    let mut dev = device(&net, out.join("markers"));
    fs::create_dir_all(&dev.markers).unwrap();
    dev.listen = ([127, 0, 0, 1], free_port()).into();
    dev.local_names = vec!["127.0.0.1".into()];
    dev.files_root = root.clone();
    dev.storage = root;
    dev.wifi = wifi;
    dev.code = Some("4827".into());
    let url = format!("http://127.0.0.1:{}", dev.listen.port());
    let mut session = Session::start(Arc::new(dev), store, worker, Waker::new(|| {}), "verso".into(), false);
    while session.snapshot().phase != Phase::Ready {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    }
    fs::write(out.join("ready.json"), json!({"url":url,"code":"4827","books":books,"app":app}).to_string()).unwrap();
    let mut report_release = None;
    let mut report_started = None;
    let deadline = Instant::now() + Duration::from_secs(1800);
    while Instant::now() < deadline {
        if let Ok(command) = fs::read_to_string(out.join("command")) {
            fs::remove_file(out.join("command")).unwrap();
            let command = command.trim();
            if let Some(name) = command.strip_prefix("fail-report:").or_else(|| command.strip_prefix("hold-report:")) {
                assert!(crate::report::export::kind(name).is_some());
                let fail = command.starts_with("fail-report:");
                let (started, release) = crate::report::export::intercept(&app.join("reports").join(name), fail);
                if fail {
                    release.store(true, std::sync::atomic::Ordering::SeqCst);
                }
                report_started = Some(started);
                report_release = Some(release);
            }
            if command == "release-report"
                && let Some(release) = report_release.take()
            {
                release.store(true, std::sync::atomic::Ordering::SeqCst);
            }
            if command == "stop" {
                break;
            }
            if command == "reopen" {
                let deadline = Instant::now() + Duration::from_secs(10);
                while !session.close() {
                    assert!(Instant::now() < deadline);
                    std::thread::sleep(Duration::from_millis(10));
                }
                assert!(session.restart());
                while session.snapshot().phase != Phase::Ready {
                    assert!(Instant::now() < deadline);
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
            if command == "corrupt-export" {
                fs::write(&manifest, b"{broken").unwrap();
            }
            if command == "fail-export-write" {
                books::fail_export_write(app.join("data"));
            }
            if command == "repair-export" {
                fs::write(&manifest, &original_manifest).unwrap();
            }
            if let Some(path) = command.strip_prefix("fail-sync:") {
                let path = app.join(path);
                assert!(path.starts_with(&app) && !path.components().any(|c| c == std::path::Component::ParentDir));
                server::fail_post_publish_sync(path);
            }
            fs::write(out.join("ack"), command).unwrap();
        }
        if report_started.as_ref().is_some_and(|started| started.load(std::sync::atomic::Ordering::SeqCst)) {
            fs::write(out.join("report-started"), "ready").unwrap();
            report_started = None;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    while !session.close() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    }
    fs::write(
        out.join("closed.json"),
        json!({"library_changed":session.library_changed(),"dictionaries_changed":session.dictionaries_changed()})
            .to_string(),
    )
    .unwrap();
}
