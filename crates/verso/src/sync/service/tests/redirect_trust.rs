//! Shipping constructor, real loopback protocol, protected profile/trust writer.
use super::*;
use crate::net::tests::{Reply as HttpReply, Server as HttpServer};
use crate::store::credentials::{KeyChange, SyncProfileEdit};

fn profile(store: &crate::store::Store, address: &str, user: &str) {
    store
        .save_sync_profile(
            store.settings_saves(),
            SyncProfileEdit {
                preset: Preset::Other,
                address: address.into(),
                username: user.into(),
                password: KeyChange::Replace("synthetic password".into()),
            },
        )
        .unwrap();
}
fn production(store: &crate::store::Store) -> Arc<Service> {
    let (_, wifi) = crate::platform::wifi::tests::FakeRadio::auto_keeper();
    Service::new(store.clone(), wifi)
}
fn check(service: &Service) -> Result<(), SyncError> {
    let id = service.ask(Asker::Settings, Ask::Check);
    service.wait_idle();
    service.answer(id).unwrap()
}
fn grant(store: &crate::store::Store, service: &Service) -> Result<u64, anyhow::Error> {
    let c = service.redirect_challenge().expect("real request raises a scoped challenge");
    store.save_sync_redirect_trust(c.revision, &c.authorization, &c.config.account_fingerprint(), Some(&c.origin))
}
#[test]
fn shipping_test_off_trust_cancel_persist_restart_revoke_and_stale_profile() {
    let dir = tempfile::tempdir().unwrap();
    let store = crate::store::Store::at(dir.path().join("data"));
    let target = HttpServer::answering(|_| HttpReply::Ok(br#"{"authorized":"OK"}"#.to_vec()));
    let destination = format!("{}/users/auth", target.base);
    let entry = HttpServer::answering(move |_| HttpReply::Redirect(destination.clone()));
    profile(&store, &entry.base, "reader");
    let service = production(&store);
    assert!(service.available());
    assert_eq!(check(&service), Err(SyncError::RedirectTrustRequired(target.base.clone())));
    assert!(target.requests.lock().unwrap().is_empty());
    service.cancel_redirect();
    assert!(store.settings().progress_sync.redirect_origins.is_empty());
    assert_eq!(check(&service), Err(SyncError::RedirectTrustRequired(target.base.clone())));
    grant(&store, &service).unwrap();
    assert_eq!(check(&service), Ok(()));
    assert_eq!(target.request(0).header("x-auth-user"), Some("reader"));
    assert!(!store.settings().progress_sync.on);
    let durable = State::load(&State::path(&store.root())).unwrap();
    assert!(durable.pending.is_empty() && !durable.history_consent);
    let reopened = crate::store::Store::at(store.root());
    let restarted = production(&reopened);
    assert_eq!(check(&restarted), Ok(()));
    let (config, auth, revision) = store.sync_authorized_snapshot();
    store.save_sync_redirect_trust(revision, &auth, &config.account_fingerprint(), None).unwrap();
    assert_eq!(check(&service), Err(SyncError::RedirectTrustRequired(target.base.clone())));
    let stale = service.redirect_challenge().unwrap();
    profile(&store, &entry.base, "second");
    assert!(
        store
            .save_sync_redirect_trust(
                stale.revision,
                &stale.authorization,
                &stale.config.account_fingerprint(),
                Some(&stale.origin)
            )
            .is_err()
    );
    assert!(store.settings().progress_sync.redirect_origins.is_empty());
    assert_eq!(target.requests.lock().unwrap().len(), 2, "cancel, revoke and stale sheet sent nothing");
    assert_eq!(check(&service), Err(SyncError::RedirectTrustRequired(target.base.clone())));
    grant(&store, &service).unwrap();
    profile(&store, &entry.base, "second");
    assert!(
        store.settings().progress_sync.redirect_origins.is_empty(),
        "same-account credential replacement revokes trust"
    );
}
#[test]
fn every_origin_requires_its_own_grant_and_failed_saves_never_authorize() {
    use crate::store::{AtomicFault, inject_atomic_fault};
    for stage in [AtomicFault::Write, AtomicFault::Rename, AtomicFault::PostRename, AtomicFault::DirectorySync] {
        let dir = tempfile::tempdir().unwrap();
        let store = crate::store::Store::at(dir.path().join("data"));
        let last = HttpServer::answering(|_| HttpReply::Ok(br#"{"authorized":"OK"}"#.to_vec()));
        let final_url = last.base.clone();
        let middle = HttpServer::answering(move |_| HttpReply::Redirect(final_url.clone()));
        let middle_url = middle.base.clone();
        let entry = HttpServer::answering(move |_| HttpReply::Redirect(middle_url.clone()));
        profile(&store, &entry.base, "reader");
        let service = production(&store);
        assert_eq!(check(&service), Err(SyncError::RedirectTrustRequired(middle.base.clone())));
        inject_atomic_fault(store.root().join("settings.json"), stage);
        assert!(grant(&store, &service).is_err());
        assert!(store.settings().progress_sync.redirect_origins.is_empty());
        assert!(middle.requests.lock().unwrap().is_empty() && last.requests.lock().unwrap().is_empty());
        if matches!(stage, AtomicFault::PostRename | AtomicFault::DirectorySync) {
            assert!(!store.credential_authorization().current());
            continue;
        }
        grant(&store, &service).unwrap();
        assert_eq!(check(&service), Err(SyncError::RedirectTrustRequired(last.base.clone())));
        assert!(last.requests.lock().unwrap().is_empty());
        grant(&store, &service).unwrap();
        assert_eq!(check(&service), Ok(()));
    }
}
#[test]
fn trust_never_changes_original_put_replay_or_allows_downgrade() {
    let target = HttpServer::answering(|_| HttpReply::Ok(br#"{"authorized":"OK"}"#.to_vec()));
    let url = target.base.clone();
    let entry = HttpServer::answering(move |_| HttpReply::Answer(307, format!("Location: {url}\r\n"), vec![]));
    let client = crate::net::Client::new(Duration::from_secs(1), Duration::from_secs(2), false);
    let reply =
        client.put_json_trusted(&entry.base, &[("x-auth-key", "synthetic")], b"{}", 100, &|| true, &|_| true).unwrap();
    assert_eq!(reply.status, 307);
    assert!(target.requests.lock().unwrap().is_empty());
    // Resolver/transport reject the downgrade BEFORE either a socket or a trust challenge.
    assert!(matches!(
        crate::net::authorized_redirect("https://trusted.test/a", "http://trusted.test/b", &|_| true),
        Err(crate::net::FetchError::Insecure(_))
    ));
}

#[test]
fn unassigned_recovery_is_read_only_offline_and_restartable_without_ownership_transfer() {
    let dir = tempfile::tempdir().unwrap();
    let store = crate::store::Store::at(dir.path().join("data"));
    let mut original = State::load(&State::path(&store.root())).unwrap();
    let local = Local { position: Position("legacy-original-anchor".into()), progress: 2345, at: 100 };
    original.pending.insert("book".into(), local.clone());
    original.save(&State::path(&store.root())).unwrap();
    let bytes = std::fs::read(State::path(&store.root())).unwrap();
    let service = production(&store);
    assert!(service.send(Job::InspectRetained));
    assert!(service.send(Job::InspectRetained));
    service.wait_idle();
    assert!(!service.inspecting_retained(), "all inspections settle only after summary publication");
    assert_eq!(service.queue_summary().legacy_records, 1);
    assert_eq!(service.request_legacy_recovery("book"), 1);
    assert_eq!(service.take_legacy_recovery("book"), Some(local.clone()));
    assert_eq!(
        std::fs::read(State::path(&store.root())).unwrap(),
        bytes,
        "inspection/selection never rewrites raw data"
    );
    store.update_settings(|s| s.progress_sync.on = true).unwrap();
    assert_eq!(service.request_legacy_recovery("book"), 0, "local recovery requires Off");
    store.update_settings(|s| s.progress_sync.on = false).unwrap();
    let reopened = crate::store::Store::at(store.root());
    let restarted = production(&reopened);
    restarted.send(Job::InspectRetained);
    restarted.wait_idle();
    assert_eq!(restarted.request_legacy_recovery("book"), 1);
    assert_eq!(restarted.take_legacy_recovery("book"), Some(local));
    assert_eq!(State::load(&State::path(&store.root())).unwrap(), original);
}

#[test]
fn fresh_manual_request_after_cancel_keeps_the_current_book_with_real_store_authorization() {
    let dir = tempfile::tempdir().unwrap();
    let store = crate::store::Store::at(dir.path().join("data"));
    let server = HttpServer::answering(|request| {
        if request.method == "PUT" {
            HttpReply::Ok(br#"{"timestamp":1}"#.to_vec())
        } else if request.path.ends_with("/users/auth") {
            HttpReply::Ok(br#"{"authorized":"OK"}"#.to_vec())
        } else {
            HttpReply::Ok(b"{}".to_vec())
        }
    });
    profile(&store, &server.base, "reader");
    store.update_settings(|s| s.progress_sync.on = true).unwrap();
    let path = dir.path().join("synthetic.epub");
    std::fs::write(&path, b"synthetic book").unwrap();
    let service = production(&store);
    let (config, authorization, _) = store.sync_authorized_snapshot();
    service.set_open_for_reader(Book { id: "book".into(), path, seen: None }, 2, &config, Some(&authorization));
    service.set_page(2, Local { position: Position("/presented".into()), progress: 1234, at: 10 });
    service.cancel();
    assert!(!authorization.current());
    let id = service.ask(Asker::Settings, Ask::SyncNow);
    service.wait_idle();
    assert_eq!(service.answer(id), Some(Ok(())));
    let requests = server.requests.lock().unwrap();
    assert_eq!(
        requests.iter().filter(|r| r.method == "PUT").count(),
        1,
        "fresh explicit action includes presented book"
    );
    assert_eq!(requests.iter().filter(|r| r.method == "GET").count(), 2, "preflight and current-book pull");
    assert!(!State::load(&State::path(&store.root())).unwrap().history_consent);
}
