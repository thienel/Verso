//! Offers on open: KOReader's check and the server's position, the card
//! and the jumps it offers.

use super::*;
use crate::document::thread::LocateRequest;

fn koreader_progress(position: &str) -> crate::koreader::Progress {
    crate::koreader::Progress {
        position: Position(position.into()),
        percent: 0.6,
        status: crate::koreader::Status::Reading,
        modified: KOREADER_AT,
        status_day: None,
    }
}

/// A reader waiting for the KOReader check, its book open on page 1.
fn koreader_reader(name: &str, theme: &Theme) -> (Reader, std::sync::mpsc::Receiver<Command>) {
    opened_reader(name, theme, true)
}

/// A reader with its book open on page 1 of 20; `koreader`: waiting for
/// the KOReader check.
fn opened_reader(name: &str, theme: &Theme, koreader: bool) -> (Reader, std::sync::mpsc::Receiver<Command>) {
    let (mut r, commands) = test_reader(name);
    r.offer = offer::Check::new(&BookState::default(), koreader);
    test_cx(theme, |cx| {
        r.receive(
            Reply::Opened {
                contents_pending: false,
                generation: 1,
                metadata: Metadata::default(),
                toc: vec![],
                page_map: Default::default(),
                pages: 20,
                current: 0,
                part: 0,
                pdf: None,
                lost: false,
                flows: vec![],
                starts: vec![],
            },
            cx,
        );
        r.receive(Reply::Page(test_page(1, 0)), cx);
    });
    r.navigation_presented();
    r.settings.progress_sync = crate::sync::Config {
        on: true,
        preset: crate::sync::Preset::Other,
        address: "https://synthetic.invalid".into(),
        username: "reader".into(),
        key: "synthetic".into(),
        ..crate::sync::Config::default()
    };
    r.store.update_settings(|s| s.progress_sync = r.settings.progress_sync.clone()).unwrap();
    let injected =
        crate::sync::service::tests::setup_with(Some(crate::sync::Direction::Manual), Box::new(|_, _, _| Ok(None)));
    r.store = r.store.clone().with_sync(injected.service.clone());
    r.start_sync(std::path::Path::new("synthetic.epub"), &BookState::default());
    (r, commands)
}

/// Optional artifact from the actual Reader draw/decision owners. The page worker
/// remains the deterministic recording stub used by these failure regressions.
#[cfg(feature = "desktop")]
fn capture_decision(r: &mut Reader, theme: &Theme, name: &str) {
    let Some(root) = std::env::var_os("VERSO_I49CR01_EVIDENCE") else {
        return;
    };
    let root = std::path::PathBuf::from(root);
    std::fs::create_dir_all(&root).unwrap();
    for alternate in [false, true] {
        let mut canvas = crate::gfx::Canvas::new(600, 800);
        let mut text = crate::gfx::TextRenderer::new();
        let mut icons = crate::gfx::IconRenderer::default();
        if alternate {
            text.set_ui_font(Some((
                "Literata",
                std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/fonts/Literata-Regular.ttf")),
            )));
        }
        let mut hints = Vec::new();
        r.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, theme, &mut hints));
        let path = root.join(format!("{name}-{}.png", if alternate { "literata" } else { "inter" }));
        crate::gfx::save_gray_png(&path, 600, 800, canvas.gray_data()).unwrap();
        let state = serde_json::json!({"scope":"Actual production Reader/draw/decision and position FIFO; deterministic recording-stub page worker and injected failure reply, not a shipping-binary failure injection.","visible":r.card_visible(),"state":r.capture_state()});
        std::fs::write(path.with_extension("json"), serde_json::to_vec_pretty(&state).unwrap()).unwrap();
    }
}

fn locate_sent(commands: &std::sync::mpsc::Receiver<Command>) -> Option<(LocateRequest, Position)> {
    commands.try_iter().find_map(|c| match c {
        Command::Locate { request, position } => Some((request, position)),
        _ => None,
    })
}

/// When KOReader's position was saved in `koreader_progress`.
const KOREADER_AT: u64 = 1_763_800_000;

/// The server's record from a phone, a minute newer than KOReader's.
fn remote(position: Option<&str>, percent: f64) -> crate::sync::Remote {
    crate::sync::Remote {
        cached: false,
        time: crate::sync::RemoteTime::Unknown,
        position: position.map(|p| Position(p.into())),
        percent: Some(percent),
        device: "Phone".into(),
        device_id: "PHONE".into(),
        timestamp: KOREADER_AT + 60,
    }
}

fn seen_for(r: &Reader, remote: &crate::sync::Remote) -> crate::sync::Seen {
    let mut seen = crate::sync::Seen::of(remote);
    seen.account = r.settings.progress_sync.account_fingerprint();
    seen
}

fn sync_seen(r: &mut Reader) -> Option<crate::sync::Seen> {
    r.persistence.flush().unwrap();
    r.store.book("book").sync_seen
}

fn koreader_seen(r: &mut Reader) -> Option<crate::koreader::Seen> {
    r.persistence.flush().unwrap();
    r.store.book("book").koreader_seen
}

#[test]
fn koreader_card_offers_a_newer_position_and_stay_here_records_it() {
    let theme = Theme::for_dpi(150);
    let (mut r, commands) = koreader_reader("koreader-stay", &theme);
    assert!(r.busy(), "waiting for the I/O thread");
    test_cx(&theme, |cx| r.koreader_checked(Ok(Some((crate::koreader::OnOpen::Offer, koreader_progress("/k")))), cx));
    let (request, position) = locate_sent(&commands).expect("the book thread is asked for the page");
    assert_eq!((request.generation, position.0.as_str()), (1, "/k"));
    assert!(r.busy() && r.offer.card().is_none());
    test_cx(&theme, |cx| r.receive(Reply::Located { request, found: Some((9, 4500)) }, cx));
    let card = r.offer.card().expect("the card is up");
    assert_eq!(card.title, "p. 10 · 45%");
    assert!(card.detail.ends_with("ahead of this page"), "{}", card.detail);
    assert!(!r.busy());
    assert!(r.card_visible());
    // The card covers the page: nothing is timed under it.
    let at = Moment::now();
    r.track_reading(at);
    r.stats.stop(Moment { mono: at.mono + Duration::from_secs(30), unix: at.unix + 30 });
    assert!(r.stats.sittings().is_empty());
    draw_reader(&mut r, &theme);
    let (stay, _) = r.offer.card().unwrap().buttons();
    tap_at(&mut r, &theme, stay.center());
    assert!(r.offer.card().is_none());
    assert_eq!(r.shown.as_ref().unwrap().number, 0, "staying here");
    assert!(commands.try_iter().all(|c| !matches!(c, Command::Position { .. })));
    assert_eq!(koreader_seen(&mut r), Some(koreader_progress("/k").seen()));
    remove_store("koreader-stay");
}

#[test]
fn koreader_card_go_there_jumps_with_the_way_back() {
    let theme = Theme::for_dpi(150);
    let (mut r, commands) = koreader_reader("koreader-go", &theme);
    test_cx(&theme, |cx| r.koreader_checked(Ok(Some((crate::koreader::OnOpen::Offer, koreader_progress("/k")))), cx));
    let (request, _) = locate_sent(&commands).unwrap();
    test_cx(&theme, |cx| r.receive(Reply::Located { request, found: Some((9, 4500)) }, cx));
    let (_, go) = r.offer.card().unwrap().buttons();
    tap_at(&mut r, &theme, go.center());
    assert!(r.offer.card().is_none());
    let (position, jump) = commands
        .try_iter()
        .find_map(|c| match c {
            Command::Position { position, jump, .. } => Some((position, jump)),
            _ => None,
        })
        .expect("Go there jumps");
    assert_eq!(position.0, "/k");
    test_cx(&theme, |cx| r.receive(Reply::Jumped { jump, page: test_page(1, 9) }, cx));
    assert_eq!(r.shown.as_ref().unwrap().number, 9);
    assert_eq!(koreader_seen(&mut r), None, "render is not presentation");
    r.after_present();
    assert!(r.back.is_some());
    assert_eq!(r.back_label(), "p. 1");
    assert_eq!(koreader_seen(&mut r), Some(koreader_progress("/k").seen()));
    remove_store("koreader-go");
}

#[test]
fn koreader_page_turns_before_and_after_the_reply() {
    use crate::geom::Point;
    let theme = Theme::for_dpi(150);
    // Before: nothing shown and nothing recorded, so the next open asks again.
    let (mut r, commands) = koreader_reader("koreader-turn-before", &theme);
    test_cx(&theme, |cx| r.koreader_checked(Ok(Some((crate::koreader::OnOpen::Offer, koreader_progress("/k")))), cx));
    let (request, _) = locate_sent(&commands).unwrap();
    r.cache.insert(test_page(1, 1), (0, 0));
    tap_at(&mut r, &theme, Point::new(590, 400));
    assert_eq!(r.shown.as_ref().unwrap().number, 1);
    test_cx(&theme, |cx| r.receive(Reply::Located { request, found: Some((9, 4500)) }, cx));
    assert!(r.offer.card().is_none() && !r.busy());
    assert_eq!(koreader_seen(&mut r), None);
    remove_store("koreader-turn-before");
    // After: the outside tap means Stay here and is consumed.
    let (mut r, commands) = koreader_reader("koreader-turn-after", &theme);
    test_cx(&theme, |cx| r.koreader_checked(Ok(Some((crate::koreader::OnOpen::Offer, koreader_progress("/k")))), cx));
    let (request, _) = locate_sent(&commands).unwrap();
    test_cx(&theme, |cx| r.receive(Reply::Located { request, found: Some((9, 4500)) }, cx));
    assert!(r.offer.card().is_some());
    r.cache.insert(test_page(1, 1), (0, 0));
    tap_at(&mut r, &theme, Point::new(590, 100));
    assert_eq!(r.shown.as_ref().unwrap().number, 0, "dismissal never turns the page");
    assert!(r.offer.card().is_none());
    assert_eq!(koreader_seen(&mut r), Some(koreader_progress("/k").seen()));
    remove_store("koreader-turn-after");
    // A page button, and the menu, count as Stay here too.
    let (mut r, commands) = koreader_reader("koreader-menu", &theme);
    test_cx(&theme, |cx| r.koreader_checked(Ok(Some((crate::koreader::OnOpen::Offer, koreader_progress("/k")))), cx));
    let (request, _) = locate_sent(&commands).unwrap();
    test_cx(&theme, |cx| r.receive(Reply::Located { request, found: Some((9, 4500)) }, cx));
    tap_at(&mut r, &theme, Point::new(300, 100));
    assert!(matches!(r.overlay, Overlay::None) && r.offer.card().is_none());
    assert_eq!(koreader_seen(&mut r), Some(koreader_progress("/k").seen()));
    remove_store("koreader-menu");
}

#[test]
fn positions_without_a_card_are_recorded() {
    let theme = Theme::for_dpi(150);
    // On the page shown: KOReader's, and the server's by position or by
    // its percentage alone (no lookup).
    let (mut r, commands) = koreader_reader("koreader-same-page", &theme);
    test_cx(&theme, |cx| r.koreader_checked(Ok(Some((crate::koreader::OnOpen::Offer, koreader_progress("/k")))), cx));
    let (request, _) = locate_sent(&commands).unwrap();
    test_cx(&theme, |cx| r.receive(Reply::Located { request, found: Some((0, 0)) }, cx));
    assert!(r.offer.card().is_none() && !r.busy());
    assert_eq!(koreader_seen(&mut r), Some(koreader_progress("/k").seen()));
    remove_store("koreader-same-page");
    for (name, phone) in
        [("server-same-page", remote(Some("page-0"), 0.02)), ("server-same-percent", remote(None, 0.0))]
    {
        let (mut r, commands) = opened_reader(name, &theme, false);
        test_cx(&theme, |cx| r.offer_server(phone.clone(), 0, cx));
        if let Some((request, _)) = locate_sent(&commands) {
            test_cx(&theme, |cx| r.receive(Reply::Located { request, found: Some((0, 200)) }, cx));
        }
        assert!(r.offer.card().is_none() && !r.busy(), "{name}");
        assert_eq!(
            sync_seen(&mut r),
            None,
            "equivalent page suppresses navigation without authorizing an unrelated anchor overwrite: {name}"
        );
        remove_store(name);
    }
    // Exactly where Verso opened: recorded without asking the book thread.
    let (mut r, commands) = koreader_reader("koreader-record", &theme);
    test_cx(&theme, |cx| {
        r.koreader_checked(Ok(Some((crate::koreader::OnOpen::Record, koreader_progress("page-0")))), cx)
    });
    assert!(locate_sent(&commands).is_none() && !r.busy());
    assert_eq!(koreader_seen(&mut r), Some(koreader_progress("page-0").seen()));
    remove_store("koreader-record");
    // A relayout before the reply drops the check: nothing recorded.
    let (mut r, commands) = koreader_reader("koreader-relayout", &theme);
    test_cx(&theme, |cx| r.koreader_checked(Ok(Some((crate::koreader::OnOpen::Offer, koreader_progress("/k")))), cx));
    let (request, _) = locate_sent(&commands).unwrap();
    r.changed();
    assert!(r.offer.busy(), "candidate retained for the next layout");
    test_cx(&theme, |cx| r.receive(Reply::Located { request, found: Some((9, 4500)) }, cx));
    assert!(r.offer.card().is_none());
    assert_eq!(koreader_seen(&mut r), None);
    remove_store("koreader-relayout");
    // The read arriving before the book opens waits for it.
    let (mut r, commands) = test_reader("koreader-early");
    r.offer = offer::Check::new(&BookState::default(), true);
    test_cx(&theme, |cx| r.koreader_checked(Ok(Some((crate::koreader::OnOpen::Offer, koreader_progress("/k")))), cx));
    assert!(locate_sent(&commands).is_none() && r.busy());
    test_cx(&theme, |cx| {
        r.receive(
            Reply::Opened {
                contents_pending: false,
                generation: 1,
                metadata: Metadata::default(),
                toc: vec![],
                page_map: Default::default(),
                pages: 20,
                current: 0,
                part: 0,
                pdf: None,
                lost: false,
                flows: vec![],
                starts: vec![],
            },
            cx,
        )
    });
    assert!(locate_sent(&commands).is_some());
    remove_store("koreader-early");
}

#[test]
fn an_imported_position_not_in_the_book_says_so() {
    let theme = Theme::for_dpi(150);
    let opened = |lost| Reply::Opened {
        contents_pending: false,
        generation: 1,
        metadata: Metadata::default(),
        toc: vec![],
        page_map: Default::default(),
        pages: 20,
        current: 0,
        part: 0,
        pdf: None,
        lost,
        flows: vec![],
        starts: vec![],
    };
    let toast_for = |saved: &BookState, lost: bool| {
        let (mut r, _commands) = test_reader("koreader-lost");
        r.offer = offer::Check::new(saved, false);
        let mut toast = None;
        r.receive(
            opened(lost),
            &mut EventCx {
                theme: &theme,
                screen: Rect::new(0, 0, 600, 800),
                now: Instant::now(),
                toast: &mut toast,
                forced: &mut vec![],
                needs_redraw: &mut false,
                swipe: &mut None,
                battery: None,
                dark: false,
            },
        );
        toast.map(|t| t.text)
    };
    let imported = BookState {
        position: Position("/k".into()),
        koreader_seen: Some(koreader_progress("/k").seen()),
        ..Default::default()
    };
    assert_eq!(toast_for(&imported, true).as_deref(), Some(offer::LOST));
    assert_eq!(toast_for(&imported, false), None, "found");
    let own = BookState { position: Position("/v".into()), ..imported.clone() };
    assert_eq!(toast_for(&own, true), None, "Verso's own position falls back quietly, as before");
    remove_store("koreader-lost");
}

#[test]
fn the_koreader_check_runs_on_the_io_thread_only_when_the_setting_is_on() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Book.epub");
    std::fs::write(&path, b"book bytes").unwrap();
    std::fs::create_dir(dir.path().join("Book.sdr")).unwrap();
    std::fs::write(dir.path().join("Book.sdr/metadata.epub.lua"), "return { last_xpointer = '/k' }").unwrap();
    for on in [false, true] {
        let name = format!("koreader-setting-{on}");
        let (mut r, _commands) = test_reader(&name);
        r.settings.koreader_progress = on;
        let mut book = crate::library::selection_tests::book(1);
        book.path = path.clone();
        r.annotations(book, &BookState::default());
        assert_eq!(r.offer.busy(), on);
        // Everything the I/O thread sends up to the annotations it loads.
        let mut replies = vec![];
        let deadline = Instant::now() + Duration::from_secs(5);
        while !replies.iter().any(|r| matches!(r, crate::annotations::worker::Reply::Loaded(_))) {
            assert!(Instant::now() < deadline, "the I/O thread didn't load");
            replies.extend(r.annotations.service.as_ref().unwrap().drain());
            std::thread::sleep(Duration::from_millis(2));
        }
        let checked = replies.iter().find_map(|r| match r {
            crate::annotations::worker::Reply::Koreader(result) => Some(result.clone()),
            _ => None,
        });
        if on {
            let (found, progress) = checked.expect("checked first").unwrap().unwrap();
            assert_eq!((found, progress.position.0.as_str()), (crate::koreader::OnOpen::Offer, "/k"));
            assert!(matches!(replies[0], crate::annotations::worker::Reply::Koreader(_)));
        } else {
            assert!(checked.is_none(), "off: the sidecar isn't looked at");
        }
        drop(r);
        remove_store(&name);
    }
}

#[test]
fn a_server_offer_shows_the_card_while_on_the_opened_page() {
    use crate::geom::Point;
    let theme = Theme::for_dpi(150);
    let phone = remote(Some("/s"), 0.45);
    let (mut r, commands) = opened_reader("server-card", &theme, false);
    test_cx(&theme, |cx| r.offer_server(phone.clone(), 0, cx));
    let (request, position) = locate_sent(&commands).expect("the book thread is asked for the page");
    assert_eq!(position.0, "/s");
    test_cx(&theme, |cx| r.receive(Reply::Located { request, found: Some((9, 4500)) }, cx));
    assert_eq!(r.offer.card().expect("the card is up").title, "p. 10 · 45%");
    assert!(r.card_visible());
    draw_reader(&mut r, &theme);
    let (stay, _) = r.offer.card().unwrap().buttons();
    tap_at(&mut r, &theme, stay.center());
    assert!(r.offer.card().is_none());
    assert_eq!(sync_seen(&mut r), None, "decline is session-only and grants no overwrite authorization");
    remove_store("server-card");
    // After a page turn, or a wake, the pill offers it, unrecorded.
    for (name, woke) in [("server-turned", false), ("server-woke", true)] {
        let (mut r, commands) = opened_reader(name, &theme, false);
        if woke {
            r.sync_on_wake();
        } else {
            r.cache.insert(test_page(1, 1), (0, 0));
            tap_at(&mut r, &theme, Point::new(590, 400));
        }
        test_cx(&theme, |cx| r.offer_server(phone.clone(), 0, cx));
        assert!(r.offer.card().is_none(), "{name}");
        assert_eq!(r.sync.pulled.as_ref().map(|(remote, _)| remote), Some(&phone), "{name}");
        let (request, position) = locate_sent(&commands).expect("the pill's page is looked up");
        assert_eq!(position.0, "/s", "{name}");
        test_cx(&theme, |cx| r.receive(Reply::Located { request, found: Some((9, 4500)) }, cx));
        assert!(r.pill_visible(), "{name}");
        assert_eq!(r.pill_label(), "Reading position available", "{name}");
        assert_eq!(sync_seen(&mut r), None, "{name}");
        remove_store(name);
    }
}

/// A reader turned to page 2 with the phone's position on page 10 in the
/// pill, drawn.
fn reader_with_pill(name: &str, theme: &Theme) -> (Reader, std::sync::mpsc::Receiver<Command>, crate::sync::Remote) {
    let phone = remote(Some("/s"), 0.45);
    let (mut r, commands) = opened_reader(name, theme, false);
    r.cache.insert(test_page(1, 1), (0, 0));
    tap_at(&mut r, theme, crate::geom::Point::new(590, 400));
    r.navigation_presented();
    test_cx(theme, |cx| r.offer_server(phone.clone(), 0, cx));
    let (request, _) = locate_sent(&commands).unwrap();
    test_cx(theme, |cx| r.receive(Reply::Located { request, found: Some((9, 4500)) }, cx));
    draw_reader(&mut r, theme);
    assert!(r.pill_visible());
    assert!(r.reading_bare(), "S08: passive position feedback preserves eligibility");
    (r, commands, phone)
}

#[test]
fn passive_position_entry_requires_a_decision_and_survives_page_turns() {
    use crate::geom::Point;
    let theme = Theme::for_dpi(150);
    // A tap jumps there, with the way back.
    let (mut r, commands, phone) = reader_with_pill("pill-go", &theme);
    let at = r.sync.rect.center();
    tap_at(&mut r, &theme, at);
    assert!(commands.try_iter().all(|c| !matches!(c, Command::Position { .. })), "passive entry never jumps");
    assert_eq!(sync_seen(&mut r), None, "opening a decision is not acceptance");
    assert!(!r.reading_bare(), "covering decision suspends eligibility");
    let (_, go) = r.offer.card().expect("entry opens decision").buttons();
    tap_at(&mut r, &theme, go.center());
    let (position, jump) = commands
        .try_iter()
        .find_map(|c| match c {
            Command::Position { position, jump, .. } => Some((position, jump)),
            _ => None,
        })
        .expect("the pill jumps");
    assert_eq!(position.0, "/s");
    test_cx(&theme, |cx| r.receive(Reply::Jumped { jump, page: test_page(1, 9) }, cx));
    assert_eq!(sync_seen(&mut r), None, "Go is not committed before presentation");
    r.after_present();
    assert!(r.sync.pill.is_none() && r.back.is_some());
    assert_eq!(r.back_label(), "p. 2");
    assert_eq!(sync_seen(&mut r), Some(seen_for(&r, &phone)));
    remove_store("pill-go");
    // The next page turn dismisses it.
    let (mut r, _commands, _phone) = reader_with_pill("pill-turn", &theme);
    r.cache.insert(test_page(1, 2), (1, 0));
    tap_at(&mut r, &theme, Point::new(590, 400));
    assert_eq!(r.shown.as_ref().unwrap().number, 2, "the page still turns");
    assert!(r.sync.pill.is_some() && r.sync.pulled.is_some());
    assert_eq!(sync_seen(&mut r), None, "page turn is not a decline or upload consent");
    remove_store("pill-turn");
}

#[test]
fn incomparable_sources_keep_the_current_decision_and_late_data_passive() {
    let theme = Theme::for_dpi(150);
    for timestamp in [0, KOREADER_AT - 60, KOREADER_AT, KOREADER_AT + 60, u64::MAX] {
        let name = format!("incomparable-{timestamp}");
        let (mut r, commands) = koreader_reader(&name, &theme);
        test_cx(&theme, |cx| {
            r.koreader_checked(Ok(Some((crate::koreader::OnOpen::Offer, koreader_progress("/k")))), cx)
        });
        let (request, position) = locate_sent(&commands).unwrap();
        assert_eq!(position.0, "/k");
        let phone = crate::sync::Remote { timestamp, ..remote(Some("/s"), 0.45) };
        test_cx(&theme, |cx| r.offer_server(phone.clone(), 0, cx));
        let (passive, position) = locate_sent(&commands).expect("independent passive lookup");
        assert_ne!(passive, request);
        assert_eq!(position.0, "/s");
        assert!(
            matches!(r.offer.waiting(), Some(offer::Source::Koreader(_))),
            "late data cannot replace active local lookup"
        );
        assert_eq!(r.sync.pulled.as_ref().map(|(r, _)| r), Some(&phone));
        test_cx(&theme, |cx| r.receive(Reply::Located { request, found: Some((5, 2500)) }, cx));
        assert_eq!(r.offer.card().unwrap().title, "p. 6 · 25%");
        test_cx(&theme, |cx| r.offer_answer(offer::Answer::Stay, Some(cx)));
        assert!(koreader_seen(&mut r).is_some());
        assert_eq!(sync_seen(&mut r), None, "decline grants no network overwrite authorization");
        remove_store(&name);
    }
}

#[test]
fn a_percentage_only_remote_locates_by_progress() {
    let theme = Theme::for_dpi(150);
    let phone = remote(None, 0.62);
    let (mut r, commands) = opened_reader("server-percent", &theme, false);
    test_cx(&theme, |cx| r.offer_server(phone.clone(), 0, cx));
    assert!(locate_sent(&commands).is_none(), "nothing to look up");
    let card = r.offer.card().expect("the card is up");
    assert_eq!((card.title.as_str(), card.page), ("p. 13 · 62%", 12));
    // Go there turns to that page, with the way back.
    test_cx(&theme, |cx| r.offer_answer(offer::Answer::Go, Some(cx)));
    assert!(commands.try_iter().all(|c| !matches!(c, Command::Position { .. })));
    assert_eq!(r.target, 12);
    assert!(r.back.is_some());
    assert_eq!(sync_seen(&mut r), None, "target render has not arrived");
    test_cx(&theme, |cx| r.receive(Reply::Page(test_page(1, 12)), cx));
    assert_eq!(sync_seen(&mut r), None, "render is not presentation");
    r.after_present();
    r.persistence.flush().unwrap();
    r.offer_presented();
    assert_eq!(sync_seen(&mut r), Some(seen_for(&r, &phone)));
    remove_store("server-percent");
}

#[test]
fn failed_go_retry_and_return_commit_only_matching_presented_and_saved_pages() {
    let theme = Theme::for_dpi(150);
    let (mut r, commands) = opened_reader("server-go-retry", &theme, false);
    let phone = remote(Some("/s"), 0.92);
    test_cx(&theme, |cx| r.offer_server(phone.clone(), 0, cx));
    let (request, _) = locate_sent(&commands).unwrap();
    test_cx(&theme, |cx| r.receive(Reply::Located { request, found: Some((9, 4500)) }, cx));
    assert_eq!(r.offer.card().unwrap().title, "p. 10 · 45%", "located percentage overrides remote report");
    test_cx(&theme, |cx| r.offer_answer(offer::Answer::Go, Some(cx)));
    let jump = r.jump;
    assert_eq!(sync_seen(&mut r), None);
    test_cx(&theme, |cx| {
        r.receive(Reply::JumpFailed { generation: 1, jump, message: "synthetic failed presentation".into() }, cx)
    });
    assert_eq!(r.last_presented.as_ref().unwrap().number, 0);
    assert_eq!(r.back.as_ref().unwrap().page, 0);
    assert!(r.offer.card().unwrap().failed);
    #[cfg(feature = "desktop")]
    capture_decision(&mut r, &theme, "B-failed-go-retry");
    assert_eq!(r.offer.card().unwrap().title, "p. 10 · 45%");
    assert_eq!(sync_seen(&mut r), None);
    test_cx(&theme, |cx| r.offer_answer(offer::Answer::Go, Some(cx)));
    let jump = r.jump;
    test_cx(&theme, |cx| r.receive(Reply::Jumped { jump, page: test_page(1, 9) }, cx));
    assert_eq!(sync_seen(&mut r), None);
    // Required position failure prevents an exact record from becoming upload authority.
    let tmp = r.store.root().join("books/book.json.tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    r.after_present();
    assert!(r.persistence.flush().is_err());
    r.offer_presented();
    assert!(r.store.book("book").sync_seen.is_none());
    assert!(r.back.is_some());
    std::fs::remove_dir(tmp).unwrap();
    r.flush_position().unwrap();
    r.offer_presented();
    r.persistence.flush().unwrap();
    r.offer_presented();
    assert_eq!(sync_seen(&mut r), Some(seen_for(&r, &phone)));
    // Return's original anchor remains after a failed return and clears after presentation only.
    test_cx(&theme, |cx| r.go_back(cx));
    let jump = r.jump;
    test_cx(&theme, |cx| {
        r.receive(Reply::JumpFailed { generation: 1, jump, message: "synthetic failed Return".into() }, cx)
    });
    assert_eq!(r.last_presented.as_ref().unwrap().number, 9);
    assert_eq!(r.back.as_ref().unwrap().page, 0);
    test_cx(&theme, |cx| r.go_back(cx));
    let jump = r.jump;
    test_cx(&theme, |cx| r.receive(Reply::Jumped { jump, page: test_page(1, 0) }, cx));
    assert!(r.back.is_some());
    r.after_present();
    assert!(r.back.is_none());
    drop(r);
    remove_store("server-go-retry");
}

#[test]
fn decline_rotation_and_stale_account_never_authorize_remote_overwrite() {
    let theme = Theme::for_dpi(150);
    let (mut r, commands) = opened_reader("server-rotate-decline", &theme, false);
    let phone = remote(Some("/s"), 0.45);
    test_cx(&theme, |cx| r.offer_server(phone.clone(), 0, cx));
    let (request, _) = locate_sent(&commands).unwrap();
    test_cx(&theme, |cx| r.receive(Reply::Located { request, found: Some((9, 4500)) }, cx));
    let resume = r.sync_offer_resume();
    r.offer = offer::Check::new(&BookState::default(), false);
    r.restore_sync_offer(resume.as_ref());
    r.cache.reset(2);
    r.shown = Some(test_page(2, 0));
    r.offer.shown(2, 0);
    test_cx(&theme, |cx| r.offer_locate(cx));
    let (request, _) = locate_sent(&commands).unwrap();
    test_cx(&theme, |cx| r.receive(Reply::Located { request, found: Some((12, 6000)) }, cx));
    assert_eq!(r.offer.card().unwrap().title, "p. 13 · 60%");
    test_cx(&theme, |cx| r.offer_answer(offer::Answer::Stay, Some(cx)));
    r.sync_on_wake();
    test_cx(&theme, |cx| r.offer_server(phone.clone(), 0, cx));
    assert!(r.offer.card().is_none() && r.sync.pulled.is_none());
    assert_eq!(sync_seen(&mut r), None);
    // A different candidate can be selected, but profile change invalidates the in-flight Go.
    let changed = remote(Some("/changed"), 0.7);
    r.sync.woke = false;
    test_cx(&theme, |cx| r.offer_server(changed, 0, cx));
    let (request, _) = locate_sent(&commands).unwrap();
    test_cx(&theme, |cx| r.receive(Reply::Located { request, found: Some((14, 7000)) }, cx));
    test_cx(&theme, |cx| r.offer_answer(offer::Answer::Go, Some(cx)));
    let jump = r.jump;
    r.store.update_settings(|s| s.progress_sync.username = "other account".into()).unwrap();
    test_cx(&theme, |cx| r.receive(Reply::Jumped { jump, page: test_page(2, 14) }, cx));
    r.after_present();
    assert_eq!(r.last_presented.as_ref().unwrap().number, 0);
    assert_eq!(sync_seen(&mut r), None);
    drop(r);
    remove_store("server-rotate-decline");
}

#[test]
fn retained_local_recovery_uses_reader_decision_and_return_without_sync_authorization() {
    let theme = Theme::for_dpi(150);
    let (mut r, commands) = opened_reader("retained-reader", &theme, false);
    r.store.update_settings(|s| s.progress_sync.on = false).unwrap();
    let config = r.store.settings().progress_sync;
    r.sync_config_changed(&config);
    let local = crate::sync::Local { position: Position("/retained-anchor".into()), progress: 6500, at: 100 };
    r.offer.recover_at(Some((1, 0)));
    r.offer.offer(offer::Source::Retained(local));
    test_cx(&theme, |cx| r.offer_locate(cx));
    let (request, anchor) = locate_sent(&commands).unwrap();
    assert_eq!(anchor.0, "/retained-anchor");
    test_cx(&theme, |cx| r.receive(Reply::Located { request, found: Some((9, 4500)) }, cx));
    assert_eq!(r.last_presented.as_ref().unwrap().number, 0, "selection never navigates");
    assert!(r.card_visible());
    #[cfg(feature = "desktop")]
    capture_decision(&mut r, &theme, "C-retained-local-off");
    r.store.update_settings(|s| s.progress_sync.on = true).unwrap();
    assert!(!r.card_visible(), "local recovery cannot surface an unusable decision while Sync is On");
    #[cfg(feature = "desktop")]
    capture_decision(&mut r, &theme, "C-retained-local-on-hidden");
    r.store.update_settings(|s| s.progress_sync.on = false).unwrap();
    assert!(r.card_visible());
    test_cx(&theme, |cx| r.offer_answer(offer::Answer::Go, Some(cx)));
    let jump = r.jump;
    test_cx(&theme, |cx| r.receive(Reply::Jumped { jump, page: test_page(1, 9) }, cx));
    assert_eq!(r.store.book("book").position, Position::default(), "render not saved");
    r.after_present();
    r.persistence.flush().unwrap();
    assert_eq!(r.store.book("book").position.0, "page-9");
    assert!(r.store.book("book").sync_seen.is_none());
    assert!(!r.store.settings().progress_sync.on && !r.sync_authorized());
    assert_eq!(r.back.as_ref().unwrap().page, 0);
    drop(r);
    remove_store("retained-reader");
}

#[test]
fn same_screen_distinct_anchor_keeps_a_reachable_decision_and_local_time_is_bound_to_its_anchor() {
    let theme = Theme::for_dpi(150);
    let (mut r, commands) = opened_reader("same-screen-decision", &theme, false);
    let phone = remote(Some("/different-anchor-on-same-screen"), 0.01);
    test_cx(&theme, |cx| r.offer_server(phone, 0, cx));
    let (request, _) = locate_sent(&commands).unwrap();
    test_cx(&theme, |cx| r.receive(Reply::Located { request, found: Some((0, 200)) }, cx));
    assert!(r.offer.card().is_some(), "different anchor is not equivalent merely because raster matches");
    assert_eq!(r.sync_offer_capture()["card"]["local_time"], "Verso · Current position");
    test_cx(&theme, |cx| r.offer_answer(offer::Answer::Stay, Some(cx)));
    let source = remote(Some("/late"), 0.5);
    r.sync_on_wake();
    test_cx(&theme, |cx| r.offer_server(source.clone(), 0, cx));
    let resume = r.sync_offer_resume();
    r.offer = offer::Check::default();
    r.sync.pulled = None;
    r.restore_sync_offer(resume.as_ref());
    assert!(r.offer.card().is_none() && r.offer.waiting().is_none());
    assert_eq!(r.sync.pulled.as_ref().map(|(s, _)| s), Some(&source));
    // Keep an active local decision, independent passive data, and deferred local candidate.
    r.offer.offer(offer::Source::Koreader(koreader_progress("/first")));
    r.offer.offer(offer::Source::Koreader(koreader_progress("/deferred")));
    let resume = r.sync_offer_resume();
    r.offer = offer::Check::default();
    r.sync.pulled = None;
    r.restore_sync_offer(resume.as_ref());
    assert!(matches!(r.offer.waiting(),Some(offer::Source::Koreader(p)) if p.position.0=="/first"));
    assert_eq!(r.sync_offer_resume(), resume, "active, passive and deferred owners survive together");
    assert_eq!(r.sync.pulled.as_ref().map(|(s, _)| s), Some(&source));
    drop(r);
    remove_store("same-screen-decision");
}

#[test]
fn wake_candidate_on_the_same_screen_still_opens_a_decision_for_a_different_anchor() {
    let theme = Theme::for_dpi(150);
    let (mut r, commands) = opened_reader("passive-same-screen", &theme, false);
    r.sync_on_wake();
    test_cx(&theme, |cx| r.offer_server(remote(Some("/same-screen-other-anchor"), 0.01), 0, cx));
    let (request, _) = locate_sent(&commands).unwrap();
    test_cx(&theme, |cx| r.receive(Reply::Located { request, found: Some((0, 100)) }, cx));
    assert!(r.pill_visible() && r.offer.card().is_none());
    test_cx(&theme, |cx| r.pill_shown(cx));
    assert!(r.pill_visible());
    draw_reader(&mut r, &theme);
    let at = r.sync.rect.center();
    tap_at(&mut r, &theme, at);
    assert!(r.offer.card().is_some());
    assert_eq!(sync_seen(&mut r), None);
    drop(r);
    remove_store("passive-same-screen");
}

#[test]
fn an_earlier_save_acknowledgement_cannot_authorize_a_different_remote_candidate() {
    let theme = Theme::for_dpi(150);
    let (mut r, _) = opened_reader("bound-acceptance", &theme, false);
    let first = remote(Some("/first"), 0.2);
    assert!(!r.record_sync_seen(&first));
    r.persistence.flush().unwrap();
    let second = remote(Some("/second"), 0.4);
    let tmp = r.store.root().join("books/book.json.tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    assert!(!r.record_sync_seen(&second), "the completed first barrier cannot acknowledge second");
    r.persistence.flush().unwrap();
    assert!(!r.record_sync_seen(&second), "second durable write failed");
    assert_eq!(r.store.book("book").sync_seen, Some(seen_for(&r, &first)));
    std::fs::remove_dir(tmp).unwrap();
    drop(r);
    remove_store("bound-acceptance");
}

#[test]
fn rotation_does_not_restore_a_decision_already_committed_by_the_position_fifo() {
    let theme = Theme::for_dpi(150);
    let (mut r, commands) = opened_reader("accepted-rotation", &theme, false);
    let phone = remote(Some("/accepted-anchor"), 0.45);
    test_cx(&theme, |cx| r.offer_server(phone.clone(), 0, cx));
    let (request, _) = locate_sent(&commands).unwrap();
    test_cx(&theme, |cx| r.receive(Reply::Located { request, found: Some((9, 4500)) }, cx));
    test_cx(&theme, |cx| r.offer_answer(offer::Answer::Go, Some(cx)));
    let jump = r.jump;
    test_cx(&theme, |cx| r.receive(Reply::Jumped { jump, page: test_page(1, 9) }, cx));
    r.after_present();
    r.persistence.flush().unwrap();
    // Relayout may snapshot before the Reader consumes its successful async ack.
    let resume = r.sync_offer_resume();
    assert!(resume.is_some());
    r.offer = offer::Check::default();
    r.restore_sync_offer(resume.as_ref());
    assert!(r.offer.waiting().is_none() && r.offer.card().is_none());
    assert_eq!(r.store.book("book").sync_seen, Some(seen_for(&r, &phone)));
    drop(r);
    remove_store("accepted-rotation");
}
