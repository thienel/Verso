//! Faults run the production Worker and atomic writer directly on this thread,
//! so the existing thread-local storage injector exercises real checkpoints.
use super::*;

fn fixture() -> (tempfile::TempDir, Worker, Arc<Fake>, Arc<Mutex<Config>>, Book) {
    let dir = tempfile::tempdir().unwrap();
    let path = State::path(dir.path());
    let state = State::load(&path).unwrap();
    state.save(&path).unwrap();
    let book = Book { id: "a".into(), path: dir.path().join("a.epub"), seen: None };
    std::fs::write(&book.path, b"synthetic book").unwrap();
    let config = Arc::new(Mutex::new(Config {
        on: true,
        preset: Preset::Other,
        address: "https://synthetic.invalid/root".into(),
        username: "reader".into(),
        key: "synthetic".into(),
        ..Config::default()
    }));
    let fake = Arc::new(Fake::default());
    let (settings, server, opened) = (config.clone(), fake.clone(), book.clone());
    let hooks = Hooks {
        credentials: None,
        wifi: None,
        config: Arc::new(move || lock(&settings).clone()),
        server: Box::new(move |_, device, _| Box::new(Handle(server.clone(), device.into()))),
        reach: Box::new(|_, _, _| Ok(None)),
        seen: Box::new(|_| None),
        opened_books: Box::new(move || {
            Some(vec![OpenedBook {
                id: opened.id.clone(),
                path: opened.path.clone(),
                local: Local { position: Position("/history".into()), progress: 1200, at: 1 },
            }])
        }),
    };
    let worker = Worker {
        path,
        state,
        loaded: true,
        hooks,
        authorization: None,
        wifi_generation: None,
        lease: None,
        uncertain: false,
        storage_failed: false,
        manual: false,
        request_conflict: None,
        active_account: None,
        dispatched: lock(&config).clone(),
        server: None,
        deadline: None,
        backoff: Backoff::default(),
        stopped: None,
        shared: Arc::new(Mutex::new(Shared::default())),
    };
    (dir, worker, fake, config, book)
}
fn local() -> Local {
    Local { position: Position("/presented".into()), progress: 5000, at: 2 }
}
fn result(worker: &Worker) -> Result<(), SyncError> {
    match &lock(&worker.shared).replies.back().unwrap().reply {
        Reply::Answered { result, .. } => result.clone(),
        _ => panic!("action result expected"),
    }
}
fn dispatch(worker: &mut Worker, config: &Mutex<Config>, job: Job) {
    worker.dispatched = lock(config).clone();
    worker.server = None;
    worker.job(job);
    worker.lease = None;
}

#[test]
fn no_consent_test_off_and_interrupted_consent_never_upload_or_infer_approval() {
    let (_dir, mut worker, fake, config, _) = fixture();
    dispatch(&mut worker, &config, Job::SyncNow { id: 1, open: None, page: None });
    assert_eq!(result(&worker), Err(SyncError::ConsentRequired));
    assert!(fake.requests().is_empty());
    let before = std::fs::read(&worker.path).unwrap();
    lock(&config).on = false;
    dispatch(&mut worker, &config, Job::Check { id: 2 });
    assert_eq!(result(&worker), Ok(()));
    assert_eq!(fake.requests(), ["check"]);
    assert_eq!(std::fs::read(&worker.path).unwrap(), before);
    assert!(!lock(&config).on && !worker.state.history_consent);
    assert!(!State::load(&worker.path).unwrap().history_consent, "restart/interrupted UI is not consent");
    lock(&config).on = true;
    dispatch(&mut worker, &config, Job::History { id: 3 });
    assert_eq!(result(&worker), Ok(()));
    dispatch(&mut worker, &config, Job::SyncNow { id: 4, open: None, page: None });
    assert_eq!(result(&worker), Ok(()));
    assert_eq!(fake.requests(), ["check", "GET a.epub", "PUT a.epub /history"]);
    let durable = State::load(&worker.path).unwrap();
    assert!(durable.history_consent && durable.backfilled && durable.last_success.is_some());
}

#[test]
fn all_atomic_fault_stages_prevent_dispatch_and_post_rename_requires_restart() {
    use crate::store::{AtomicFault, inject_atomic_fault};
    for stage in [
        AtomicFault::Write,
        AtomicFault::Sync,
        AtomicFault::Rename,
        AtomicFault::PostRename,
        AtomicFault::DirectorySync,
    ] {
        let (_dir, mut worker, fake, config, book) = fixture();
        worker.state.for_login(&lock(&config).account_fingerprint());
        worker.save().unwrap();
        inject_atomic_fault(worker.path.clone(), stage);
        assert!(!worker.queue(&lock(&config), &book, local()));
        assert!(fake.requests().is_empty());
        assert!(worker.state.pending.contains_key("a"));
        let uncertain = matches!(stage, AtomicFault::PostRename | AtomicFault::DirectorySync);
        assert_eq!(worker.uncertain, uncertain);
        if uncertain {
            assert_eq!(worker.save(), Err(SyncError::Storage));
            dispatch(&mut worker, &config, Job::SyncNow { id: 1, open: None, page: None });
            assert!(fake.requests().is_empty(), "readback is not acknowledgement");
        } else {
            worker.save().unwrap();
            assert!(State::load(&worker.path).unwrap().pending.contains_key("a"));
        }
    }
}

#[test]
fn endpoint_account_key_changes_keep_queues_and_history_bound_to_their_owner() {
    let (_dir, mut worker, fake, config, book) = fixture();
    lock(&config).send = Direction::Manual;
    dispatch(&mut worker, &config, Job::History { id: 1 });
    dispatch(
        &mut worker,
        &config,
        Job::Push { book: book.clone(), local: local(), trigger: Trigger::Close, battery: None },
    );
    let account = worker.state.account.clone();
    lock(&config).username = "second".into();
    dispatch(&mut worker, &config, Job::SyncNow { id: 2, open: None, page: None });
    assert_eq!(result(&worker), Err(SyncError::ConsentRequired));
    assert!(fake.requests().is_empty() && worker.state.pending.is_empty());
    assert!(worker.state.retained[&account].pending.contains_key("a"));
    lock(&config).username = "reader".into();
    lock(&config).key = "replacement".into();
    dispatch(&mut worker, &config, Job::SyncNow { id: 3, open: None, page: None });
    assert_eq!(result(&worker), Ok(()));
    assert!(worker.state.history_consent && worker.state.pending.is_empty());
    assert_eq!(fake.requests(), ["GET a.epub", "PUT a.epub /presented"]);
    assert!(State::load(&worker.path).unwrap().last_success.is_some());
}

#[test]
fn stale_put_ack_is_not_attributed_to_new_account_and_old_pending_survives() {
    let (_dir, mut worker, fake, config, book) = fixture();
    dispatch(&mut worker, &config, Job::History { id: 0 });
    let settings = config.clone();
    *lock(&fake.after_request) = Some(Box::new(move |request| {
        if request.starts_with("PUT") {
            lock(&settings).username = "replacement".into();
        }
    }));
    dispatch(&mut worker, &config, Job::Push { book, local: local(), trigger: Trigger::Close, battery: None });
    assert_eq!(fake.requests(), ["GET a.epub", "PUT a.epub /presented"]);
    let durable = State::load(&worker.path).unwrap();
    assert!(durable.pending.contains_key("a") && durable.pushed.is_empty() && durable.last_success.is_none());
    *lock(&fake.after_request) = None;
    dispatch(&mut worker, &config, Job::SyncNow { id: 1, open: None, page: None });
    assert_eq!(result(&worker), Err(SyncError::ConsentRequired));
    assert_eq!(fake.requests().len(), 2, "new account sends none of the prior work");
}

#[test]
fn saved_credential_generation_fences_off_on_and_account_aba() {
    let dir = tempfile::tempdir().unwrap();
    let store = crate::store::Store::at(dir.path().join("data"));
    store.update_settings(|s| s.progress_sync.on = true).unwrap();
    let old = store.credential_authorization();
    store.update_settings(|s| s.progress_sync.on = false).unwrap();
    store.update_settings(|s| s.progress_sync.on = true).unwrap();
    assert!(!old.current());
    let old = store.credential_authorization();
    store.update_settings(|s| s.progress_sync.username = "second".into()).unwrap();
    store.update_settings(|s| s.progress_sync.username.clear()).unwrap();
    assert!(!old.current());
}

#[test]
fn protected_only_sync_restores_protected_status_after_restart() {
    let (_dir, mut worker, fake, config, book) = fixture();
    lock(&fake.records).insert(
        "a.epub".into(),
        Remote {
            cached: false,
            time: crate::sync::RemoteTime::Unknown,
            position: Some(Position("/remote".into())),
            percent: Some(0.7),
            device: "Phone".into(),
            device_id: "PHONE".into(),
            timestamp: 500,
        },
    );
    dispatch(&mut worker, &config, Job::History { id: 1 });
    dispatch(&mut worker, &config, Job::SyncNow { id: 2, open: Some((book, 1)), page: Some(local()) });
    assert_eq!(result(&worker), Err(SyncError::ServerNewer));
    assert_eq!(lock(&worker.shared).status.last.as_ref().unwrap().1, Err(SyncError::ServerNewer));
    let durable = State::load(&worker.path).unwrap();
    assert_eq!(durable.last_result.as_ref().unwrap().1, Err(SyncError::ServerNewer));
    assert!(durable.pushed.is_empty() && fake.requests().iter().all(|r| !r.starts_with("PUT")));
    worker.state = durable;
    worker.active_account = None;
    // A network-free new job models service activation after restart.
    lock(&config).check = Direction::Manual;
    dispatch(
        &mut worker,
        &config,
        Job::Pull {
            book: Book { id: "a".into(), path: _dir.path().join("a.epub"), seen: None },
            generation: 2,
            trigger: Trigger::Open,
            battery: None,
        },
    );
    assert_eq!(lock(&worker.shared).status.last.as_ref().unwrap().1, Err(SyncError::ServerNewer));
}

#[test]
fn cancelled_request_keeps_its_lease_until_quiescence_and_cannot_push_or_retry() {
    let (_dir, mut worker, fake, config, book) = fixture();
    let keeper = Arc::new(Keeper::new(crate::platform::wifi::tests::FakeRadio::new(true), false));
    worker.hooks.wifi = Some(keeper.clone());
    worker.wifi_generation = Some(keeper.generation());
    worker.state.for_login(&lock(&config).account_fingerprint());
    assert!(worker.queue(&lock(&config), &book, local()));
    worker.lease = keeper.request("synthetic sync", keeper.generation(), false);
    let shutdown = Arc::new(Mutex::new(None));
    let id = shutdown.clone();
    let wifi = keeper.clone();
    *lock(&fake.after_request) = Some(Box::new(move |request| {
        if request.starts_with("GET") {
            *lock(&id) = wifi.begin_shutdown();
        }
    }));
    let config = lock(&config).clone();
    assert!(worker.send_one(&config, "a", &Key("a.epub".into()), None, None).is_err());
    let id = lock(&shutdown).unwrap();
    assert_eq!(fake.requests(), ["GET a.epub"]);
    assert!(!keeper.wait_quiescent(id, Duration::ZERO), "invalidated socket retains lease");
    worker.lease = None;
    assert!(keeper.wait_quiescent(id, Duration::from_secs(1)));
    assert!(worker.state.pending.contains_key("a"));
    assert!(!worker.profile_current(&config), "old retry cannot borrow a new radio epoch");
}

#[test]
fn failed_test_before_first_sync_persists_auth_stop_without_history_or_upload() {
    let (_dir, mut worker, fake, config, book) = fixture();
    lock(&config).on = false;
    *lock(&fake.error) = Some(SyncError::Unauthorized);
    dispatch(&mut worker, &config, Job::Check { id: 1 });
    assert_eq!(result(&worker), Err(SyncError::Unauthorized));
    let durable = State::load(&worker.path).unwrap();
    assert!(durable.auth_stopped && !durable.history_consent && durable.pending.is_empty());
    assert!(durable.last_success.is_none() && durable.last_result.is_none());
    worker.state = durable;
    worker.active_account = None;
    worker.stopped = None;
    lock(&config).on = true;
    *lock(&fake.error) = None;
    dispatch(&mut worker, &config, Job::Push { book, local: local(), trigger: Trigger::Close, battery: None });
    assert_eq!(fake.requests(), ["check"], "restart preserves authentication stop");
    dispatch(&mut worker, &config, Job::Check { id: 2 });
    assert_eq!(result(&worker), Ok(()));
    assert!(!State::load(&worker.path).unwrap().auth_stopped);
}

#[test]
fn testing_another_account_or_replacement_key_never_borrows_old_auth_stop() {
    for failure in [SyncError::Forbidden, SyncError::Network("synthetic failure".into())] {
        let (_dir, mut worker, fake, config, _) = fixture();
        *lock(&fake.error) = Some(SyncError::Unauthorized);
        dispatch(&mut worker, &config, Job::Check { id: 1 });
        let original = worker.state.account.clone();
        lock(&config).username = "second".into();
        *lock(&fake.error) = Some(failure.clone());
        dispatch(&mut worker, &config, Job::Check { id: 2 });
        assert_eq!(result(&worker), Err(failure.clone()));
        assert!(!worker.state.auth_stopped && worker.stopped.is_none());
        assert!(worker.state.retained[&original].auth_stopped);
        *lock(&fake.error) = Some(SyncError::Unauthorized);
        dispatch(&mut worker, &config, Job::Check { id: 3 });
        assert!(worker.state.auth_stopped);
        lock(&config).key = "replacement".into();
        *lock(&fake.error) = Some(failure.clone());
        dispatch(&mut worker, &config, Job::Check { id: 4 });
        assert!(!worker.state.auth_stopped && worker.stopped.is_none(), "old key cannot stop replacement");
        assert!(!worker.state.history_consent);
    }
}

#[test]
fn declined_history_keeps_old_records_private_but_opted_in_current_reading_can_sync() {
    let (_dir, mut worker, fake, config, book) = fixture();
    let historical = local();
    worker.state.pending.insert("historical".into(), historical);
    worker.state.pending_keys.insert("historical".into(), Key("history.epub".into()));
    // Activate first, then simulate a retained same-account historical queue.
    worker.activate(&lock(&config));
    worker.state.pending.insert("historical".into(), local());
    worker.state.pending_keys.insert("historical".into(), Key("history.epub".into()));
    let presented = Local { position: Position("/new-reading".into()), progress: 4567, at: 200 };
    dispatch(
        &mut worker,
        &config,
        Job::Push { book: book.clone(), local: presented, trigger: Trigger::Close, battery: None },
    );
    assert_eq!(fake.requests(), ["GET a.epub", "PUT a.epub /new-reading"]);
    assert!(!worker.state.history_consent && worker.state.pending.contains_key("historical"));
    assert!(State::load(&worker.path).unwrap().pending.contains_key("historical"));
    // No-work manual sync neither fabricates consent nor needs one.
    let (_dir, mut worker, fake, config, _) = fixture();
    worker.hooks.opened_books = Box::new(|| Some(Vec::new()));
    dispatch(&mut worker, &config, Job::SyncNow { id: 77, open: None, page: None });
    assert_eq!(result(&worker), Ok(()));
    assert!(!worker.state.history_consent);
    assert_eq!(fake.requests(), ["check"], "no-work explicit sync verifies connection without uploading");
}

#[test]
fn declining_history_does_not_block_manual_current_reading_and_open_book_check() {
    let (_dir, mut worker, fake, config, book) = fixture();
    lock(&config).send = Direction::Manual;
    lock(&config).check = Direction::Manual;
    let path = book.path.clone();
    worker.hooks.opened_books =
        Box::new(move || Some(vec![OpenedBook { id: "old-history".into(), path: path.clone(), local: local() }]));
    dispatch(
        &mut worker,
        &config,
        Job::SyncNow {
            id: 1,
            open: Some((book.clone(), 1)),
            page: Some(Local { position: Position("/current-explicit".into()), progress: 4500, at: 10 }),
        },
    );
    assert_eq!(result(&worker), Err(SyncError::ConsentRequired));
    assert_eq!(fake.requests(), ["GET a.epub", "PUT a.epub /current-explicit", "GET a.epub"]);
    assert!(!worker.state.history_consent && !worker.state.backfilled);
    assert!(!worker.state.pending.contains_key("old-history") && worker.state.pending.is_empty());
}

#[test]
fn a_queued_presented_event_survives_sleep_epoch_and_account_cancellation_without_a_socket() {
    let (_dir, mut worker, fake, config, book) = fixture();
    let keeper = Arc::new(Keeper::new(crate::platform::wifi::tests::FakeRadio::new(true), false));
    worker.hooks.wifi = Some(keeper.clone());
    worker.wifi_generation = Some(keeper.generation());
    worker.dispatched = lock(&config).clone();
    let account = worker.dispatched.account_fingerprint();
    keeper.sleep();
    worker.job(Job::Push { book: book.clone(), local: local(), trigger: Trigger::Sleep, battery: None });
    assert!(fake.requests().is_empty());
    let saved = State::load(&worker.path).unwrap();
    assert_eq!(saved.account, account);
    assert_eq!(saved.pending.get("a"), Some(&local()));
    let manual = Local { position: Position("/manual-presented".into()), progress: 5500, at: 15 };
    worker.job(Job::SyncNow { id: 98, open: Some((book.clone(), 1)), page: Some(manual.clone()) });
    assert_eq!(State::load(&worker.path).unwrap().pending.get("a"), Some(&manual));
    assert!(fake.requests().is_empty());
    assert!(result(&worker).is_err(), "cancelled manual completion cannot claim success");
    // Another queued old-account reading event remains its own even if the
    // saved account changes before worker admission.
    lock(&config).username = "other".into();
    let later = Local { position: Position("/later-presented".into()), progress: 6000, at: 20 };
    worker.job(Job::Push { book, local: later.clone(), trigger: Trigger::Close, battery: None });
    assert!(fake.requests().is_empty());
    assert_eq!(State::load(&worker.path).unwrap().pending.get("a"), Some(&later));
    worker.wifi_generation = Some(keeper.generation());
    dispatch(&mut worker, &config, Job::Check { id: 99 });
    let saved = State::load(&worker.path).unwrap();
    assert_ne!(saved.account, account);
    assert!(saved.pending.is_empty());
    assert_eq!(saved.retained[&account].pending.get("a"), Some(&later));
    assert!(fake.requests().is_empty());
}

#[test]
fn local_resolution_storage_barrier_and_restart_preserve_work_without_permission() {
    use crate::store::{AtomicFault, inject_atomic_fault};
    for fault in [
        AtomicFault::Write,
        AtomicFault::Sync,
        AtomicFault::Rename,
        AtomicFault::PostRename,
        AtomicFault::DirectorySync,
    ] {
        let (_dir, mut worker, fake, config, book) = fixture();
        let local = local();
        {
            let mut shared = lock(&worker.shared);
            shared.open = Some((book.clone(), 1));
            shared.page = Some((1, local.clone()));
        }
        lock(&fake.records).insert(
            "a.epub".into(),
            Remote {
                cached: false,
                time: crate::sync::RemoteTime::Unknown,
                position: Some(Position("/remote65".into())),
                percent: Some(0.65),
                device: "Phone".into(),
                device_id: "PHONE".into(),
                timestamp: 0,
            },
        );
        dispatch(&mut worker, &config, Job::History { id: 1 });
        dispatch(&mut worker, &config, Job::SyncNow { id: 2, open: Some((book.clone(), 1)), page: Some(local) });
        let c = lock(&worker.shared).conflict.take().unwrap();
        inject_atomic_fault(worker.path.clone(), fault);
        dispatch(&mut worker, &config, Job::Resolve { id: 3, conflict: Box::new(c) });
        assert_eq!(result(&worker), Err(SyncError::Storage));
        assert!(fake.requests().iter().all(|r| !r.starts_with("PUT")));
        let restarted = State::load(&worker.path).unwrap();
        assert!(restarted.pending.contains_key("a"));
        assert!(restarted.acknowledged.is_empty());
        assert!(!std::fs::read_to_string(&worker.path).unwrap().contains("conflict"), "no persisted permission");
    }
}

#[test]
fn local_resolution_cancelled_authorization_never_recaptures_a_fresh_token() {
    let (_dir, mut worker, fake, config, book) = fixture();
    let store = crate::store::Store::at(_dir.path().join("store"));
    store.update_settings(|s| s.progress_sync = lock(&config).clone()).unwrap();
    worker.authorization = Some(store.credential_authorization());
    worker.hooks.credentials = Some(store.clone());
    let page = local();
    {
        let mut shared = lock(&worker.shared);
        shared.open = Some((book.clone(), 1));
        shared.page = Some((1, page.clone()));
    }
    lock(&fake.records).insert(
        "a.epub".into(),
        Remote {
            cached: false,
            time: crate::sync::RemoteTime::Unknown,
            position: Some(Position("/remote65".into())),
            percent: Some(0.65),
            device: "Phone".into(),
            device_id: "PHONE".into(),
            timestamp: 0,
        },
    );
    dispatch(&mut worker, &config, Job::History { id: 1 });
    dispatch(&mut worker, &config, Job::SyncNow { id: 2, open: Some((book, 1)), page: Some(page) });
    let conflict = lock(&worker.shared).conflict.take().unwrap();
    store.cancel_sync_requests();
    assert!(!conflict.authorization.as_ref().unwrap().current());
    // Even a fresh dispatch token cannot renew the old confirmation.
    worker.authorization = Some(store.credential_authorization());
    dispatch(&mut worker, &config, Job::Resolve { id: 3, conflict: Box::new(conflict) });
    assert!(result(&worker).is_err());
    assert!(fake.requests().iter().all(|r| !r.starts_with("PUT")));
    assert!(State::load(&worker.path).unwrap().pending.contains_key("a"));
}

#[test]
fn local_resolution_transport_guard_fences_book_and_page_between_redirect_hops() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicBool, Ordering};
    for change in ["none", "book", "local"] {
        let (_dir, mut worker, fake, config, book) = fixture();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        lock(&config).address = format!("http://{}", listener.local_addr().unwrap());
        let page = local();
        {
            let mut shared = lock(&worker.shared);
            shared.open = Some((book.clone(), 1));
            shared.page = Some((1, page.clone()));
        }
        lock(&fake.records).insert(
            "a.epub".into(),
            Remote {
                cached: false,
                time: crate::sync::RemoteTime::Unknown,
                position: Some(Position("/remote65".into())),
                percent: Some(0.65),
                device: "Phone".into(),
                device_id: "PHONE".into(),
                timestamp: 0,
            },
        );
        dispatch(&mut worker, &config, Job::History { id: 1 });
        dispatch(&mut worker, &config, Job::SyncNow { id: 2, open: Some((book, 1)), page: Some(page) });
        let conflict = lock(&worker.shared).conflict.take().unwrap();
        let shared = worker.shared.clone();
        let done = Arc::new(AtomicBool::new(false));
        let finished = done.clone();
        let server = std::thread::spawn(move || {
            let mut requests = Vec::new();
            let until = Instant::now() + Duration::from_secs(5);
            while Instant::now() < until {
                let (mut socket, _) = match listener.accept() {
                    Ok(connection) => connection,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        if finished.load(Ordering::Acquire) {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(2));
                        continue;
                    }
                    Err(e) => panic!("{e}"),
                };
                socket.set_nonblocking(false).unwrap();
                socket.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
                let mut bytes = Vec::new();
                let mut buffer = [0; 4096];
                loop {
                    let n = socket.read(&mut buffer).unwrap();
                    if n == 0 {
                        break;
                    }
                    bytes.extend_from_slice(&buffer[..n]);
                    if let Some(end) = bytes.windows(4).position(|b| b == b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&bytes[..end]);
                        let length = head
                            .lines()
                            .find_map(|l| {
                                l.to_ascii_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|n| n.trim().parse::<usize>().unwrap())
                            })
                            .unwrap_or(0);
                        if bytes.len() >= end + 4 + length {
                            break;
                        }
                    }
                }
                let request = String::from_utf8_lossy(&bytes).lines().next().unwrap().to_owned();
                requests.push(request);
                let response = if requests.len() == 1 {
                    match change {
                        "book" => lock(&shared).open = None,
                        "local" => lock(&shared).page.as_mut().unwrap().1.position = Position("/changed".into()),
                        _ => {}
                    }
                    "HTTP/1.1 302 Found\r\nLocation: /redirected\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        .to_owned()
                } else {
                    let body = if requests.last().unwrap().starts_with("PUT") {
                        r#"{"timestamp":1}"#
                    } else {
                        r#"{"progress":"/remote65","percentage":0.65,"device":"Phone","device_id":"PHONE","timestamp":0}"#
                    };
                    format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
                };
                socket.write_all(response.as_bytes()).unwrap();
            }
            requests
        });
        worker.hooks.server = Box::new(|config, device, _| Box::new(crate::sync::kosync::Kosync::new(config, device)));
        dispatch(&mut worker, &config, Job::Resolve { id: 3, conflict: Box::new(conflict) });
        done.store(true, Ordering::Release);
        let requests = server.join().unwrap();
        if change == "none" {
            assert_eq!(result(&worker), Ok(()));
            assert_eq!(requests.len(), 3, "control follows GET redirect then PUT: {requests:?}");
            assert!(requests[2].starts_with("PUT"));
        } else {
            assert!(result(&worker).is_err());
            assert_eq!(requests.len(), 1, "{change}: no redirected GET or PUT after the decision changes");
            assert!(State::load(&worker.path).unwrap().pending.contains_key("a"));
        }
    }
}
