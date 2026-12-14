//! The public manual path consumes one ephemeral decision; Fake replaces only HTTP.
use super::*;

fn conflict() -> (Setup, LocalConflict) {
    let t = setup(Some(Direction::Manual));
    let local = Local { position: Position("/local42".into()), progress: 4200, at: 1 };
    t.record("PHONE", 0);
    {
        let mut records = lock(&t.fake.records);
        let r = records.get_mut("a.epub").unwrap();
        r.percent = Some(0.65);
    }
    t.service.set_open(t.book.clone(), 7);
    t.service.set_page(7, local);
    assert_eq!(t.sync_now(), Err(SyncError::ServerNewer));
    let c = t.service.local_conflict().expect("manual conflict for the open page");
    assert!(t.fake.requests().iter().all(|r| !r.starts_with("PUT")));
    (t, c)
}

#[test]
fn manual_local_resolution_sends_only_the_reviewed_book_and_acknowledges_exact_version() {
    let (t, c) = conflict();
    // An unrelated book must not inherit the manual decision.
    t.record_for("b.epub", "OTHER", 0);
    let b = Book { id: "b".into(), path: t.file("b.epub"), seen: None };
    t.service.send(Job::Push { book: b, local: c.local.clone(), trigger: Trigger::Close, battery: None });
    t.service.wait_idle();
    let id = t.service.resolve_local(c.clone()).unwrap();
    assert!(t.service.resolve_local(c).is_none(), "one-shot admission");
    t.service.wait_idle();
    assert_eq!(t.service.answer(id), Some(Ok(())));
    let state = t.state();
    assert!(!state.pending.contains_key("a"));
    assert!(state.pending.contains_key("b"));
    assert_eq!(state.acknowledged["a"].percent, Some(0.42));
    assert_eq!(lock(&t.fake.records)["a.epub"].position.as_ref().unwrap().0, "/local42");
    assert!(t.fake.requests().iter().all(|r| !r.starts_with("PUT b.epub")));
    assert!(t.service.local_conflict().is_none());
}

#[test]
fn cancel_and_changed_account_book_or_local_candidate_never_authorize_put() {
    for change in ["cancel", "account", "book", "local", "off"] {
        let (t, c) = conflict();
        match change {
            "cancel" => t.service.dismiss_local_conflict(),
            "account" => lock(&t.config).username = "other".into(),
            "book" => t.service.closed(7),
            "local" => t.service.set_page(7, Local { position: Position("/changed".into()), ..c.local.clone() }),
            "off" => lock(&t.config).on = false,
            _ => unreachable!(),
        }
        assert!(t.service.resolve_local(c).is_none(), "{change}");
        assert!(t.state().pending.contains_key("a"));
        assert!(t.fake.requests().iter().all(|r| !r.starts_with("PUT")));
    }
}

#[test]
fn remote_change_and_failed_put_keep_pending_and_need_fresh_decision() {
    for changed in [true, false] {
        let (t, c) = conflict();
        if changed {
            lock(&t.fake.records).get_mut("a.epub").unwrap().position = Some(Position("/changed".into()));
        } else {
            lock(&t.fake.push_errors).insert("a.epub".into(), SyncError::Status(503));
        }
        let id = t.service.resolve_local(c).unwrap();
        t.service.wait_idle();
        assert_eq!(
            t.service.answer(id),
            Some(Err(if changed { SyncError::ServerNewer } else { SyncError::Status(503) }))
        );
        assert!(t.state().pending.contains_key("a"));
        assert!(t.state().acknowledged.is_empty());
        assert!(t.service.local_conflict().is_none());
        if changed {
            assert!(t.fake.requests().iter().all(|r| !r.starts_with("PUT")));
        }
    }
}

#[test]
fn automatic_send_never_creates_manual_consent_even_after_further_reading() {
    let t = setup(Some(Direction::Automatic));
    t.record("PHONE", 0);
    t.push("/local42");
    t.push("/local43");
    assert!(t.service.local_conflict().is_none());
    assert!(t.fake.requests().iter().all(|r| !r.starts_with("PUT")));
    assert_eq!(t.state().pending["a"].position.0, "/local43");
}

#[test]
fn candidate_or_credentials_changed_during_recheck_fences_the_confirmed_put() {
    for local_change in [false, true] {
        let (t, c) = conflict();
        let config = t.config.clone();
        let service = Arc::downgrade(&t.service);
        let local = c.local.clone();
        *lock(&t.fake.after_request) = Some(Box::new(move |what| {
            if what.starts_with("GET") {
                if local_change {
                    service
                        .upgrade()
                        .unwrap()
                        .set_page(7, Local { position: Position("/different".into()), ..local.clone() });
                } else {
                    lock(&config).key = "replacement".into();
                }
            }
        }));
        let id = t.service.resolve_local(c).unwrap();
        t.service.wait_idle();
        assert!(t.service.answer(id).unwrap().is_err());
        assert!(t.fake.requests().iter().all(|r| !r.starts_with("PUT")));
        assert!(t.state().pending.contains_key("a"));
    }
}

#[test]
fn unrelated_fatal_failure_cannot_hide_the_open_book_decision_or_reuse_stale_refusal() {
    let (t, _) = conflict();
    t.service.dismiss_local_conflict();
    let b = Book { id: "b".into(), path: t.file("b.epub"), seen: None };
    t.service.send(Job::Push {
        book: b,
        local: Local { position: Position("/b".into()), progress: 1000, at: 1 },
        trigger: Trigger::Close,
        battery: None,
    });
    t.service.wait_idle();
    lock(&t.fake.push_errors).insert("b.epub".into(), SyncError::Status(503));
    assert_eq!(t.sync_now(), Err(SyncError::Status(503)));
    let c = t.service.local_conflict().expect("fresh open-book protection survives unrelated failure");
    let id = t.service.resolve_local(c).unwrap();
    t.service.wait_idle();
    assert_eq!(t.service.answer(id), Some(Ok(())));
    assert!(t.state().pending.contains_key("b"));
    // A later failed GET cannot promote the old refused cache to new consent.
    lock(&t.fake.error).replace(SyncError::Status(503));
    assert_eq!(t.sync_now(), Err(SyncError::Status(503)));
    assert!(t.service.local_conflict().is_none());
}

#[test]
#[cfg(feature = "desktop")]
fn local_resolution_confirmation_uses_real_fonts_and_preserves_long_references() {
    use crate::geom::Rect;
    use crate::gfx::{Canvas, IconRenderer, TextRenderer};
    use crate::screens::dictionaries::confirm::Confirmation;
    use crate::ui::{theme::Theme, widget::DrawCx};
    let (t, mut c) = conflict();
    c.local_reference = Some("Print p. 123456789012345678901234567890 · 42%".into());
    c.remote_reference = Some("Screen p. 987654321098765432109876543210 · 65%".into());
    c.config.username = "synthetic-long-account-".repeat(12);
    c.config.address = format!("https://synthetic.invalid/{}", "long-reference-destination/".repeat(12));
    let message = c.comparison_message();
    assert!(
        message.contains(c.local_reference.as_ref().unwrap()) && message.contains(c.remote_reference.as_ref().unwrap())
    );
    for (w, h, orientation) in [(600, 800, "portrait"), (800, 600, "landscape")] {
        for family in ["inter", "literata"] {
            let theme = Theme::for_dpi(150);
            let mut text = TextRenderer::new();
            if family == "literata" {
                assert!(text.set_ui_font(Some((
                    "Literata",
                    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/fonts/Literata-Regular.ttf"))
                ))));
            }
            let mut sheet =
                Confirmation::new(&theme, Rect::new(0, 0, w, h), c.clone(), "Sync current position?", message.clone());
            let mut canvas = Canvas::new(w as u32, h as u32);
            let mut icons = IconRenderer::default();
            let mut hints = Vec::new();
            sheet.draw_reference(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &theme, &mut hints));
            let state = sheet.capture();
            assert!(state["pages"].as_u64().unwrap() > 1);
            assert!(state["pagination"]["fit_error"].is_null());
            assert_eq!(state["pagination"]["row_fit_error"], false);
            if let Some(root) = std::env::var_os("VERSO_I49CR02_EVIDENCE") {
                let path = PathBuf::from(root).join(format!("confirmation-{orientation}-{family}.png"));
                crate::gfx::save_gray_png(&path, w as u32, h as u32, canvas.gray_data()).unwrap();
                let state = serde_json::json!({"scope":"Actual shipping Confirmation/reference draw and native font measurement, synthetic long-reference token; separate from shipping binary workflow receipt.","state":state});
                std::fs::write(path.with_extension("json"), serde_json::to_vec_pretty(&state).unwrap()).unwrap();
            }
        }
    }
    drop(t);
}
