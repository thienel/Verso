//! I4.5 production-owner boundaries: copied preferences, body gestures,
//! relayout restoration and original-range ownership. StarDict files are read
//! by the real dictionary worker; provider tests elsewhere use local boundaries.
use super::*;
#[test]
fn legacy_placement_keeps_its_raw_boolean_and_absent_default() {
    use crate::store::Settings;
    let absent: Settings = serde_json::from_str("{}").unwrap();
    assert!(absent.dictionary_at_bottom && Settings::default().dictionary_at_bottom);
    for fixed in [false, true] {
        let settings: Settings = serde_json::from_value(serde_json::json!({"dictionary_at_bottom":fixed})).unwrap();
        assert_eq!(settings.dictionary_at_bottom, fixed);
        let saved = serde_json::to_value(settings).unwrap();
        assert_eq!(saved["dictionary_at_bottom"], fixed);
        assert!(saved.get("lookup_position").is_none(), "no changed schema or downgrade loss");
    }
}
fn swipe(l: &mut Lookup, from: Point, dir: Direction, t: &Theme, s: Rect) {
    cx(t, s, |cx| {
        l.on_gesture(&Gesture::Down(from), cx);
        l.on_gesture(&Gesture::Swipe { dir, from, to: s.center() }, cx);
    });
}
#[test]
fn collection_gestures_keep_initial_body_axis_and_topmost_picker_ownership() {
    let (root, store) = fixture();
    let worker = Rc::new(Worker::new(store, Waker::new(|| {})));
    let t = Theme::for_dpi(300);
    let s = Rect::new(0, 0, 1236, 1648);
    let mut text = TextRenderer::new();
    let mut l = Lookup::new("boxes", worker.clone(), &t, s, None, Default::default(), Tabs::offline(Tab::Dictionary));
    wait(&mut l, &t, s);
    draw_hints(&mut l, &t, s, &mut text);
    while l.paginating() {
        l.on_idle(&mut text);
    }
    let at = l.body.center();
    l.pagination_swipe = crate::store::PaginationSwipe::Horizontal;
    swipe(&mut l, at, Direction::Up, &t, s);
    assert_eq!(l.pager.page, 0);
    l.pagination_swipe = crate::store::PaginationSwipe::Both;
    swipe(&mut l, at, Direction::Up, &t, s);
    assert_eq!(l.pager.page, 1);
    assert_eq!(l.tab(), Tab::Dictionary);
    let header = l.heading.center();
    swipe(&mut l, header, Direction::Left, &t, s);
    assert_eq!(l.pager.page, 1);
    l.open_picker(&t);
    draw_hints(&mut l, &t, s, &mut text);
    let at = l.picker.as_ref().unwrap().list.body_rect().center();
    swipe(&mut l, at, Direction::Up, &t, s);
    assert_eq!(l.picker.as_ref().unwrap().pager.page, 1);
    assert_eq!(l.pager.page, 1);
    draw_hints(&mut l, &t, s, &mut text);
    let point = |v: serde_json::Value| {
        let a = v.as_array().unwrap();
        Point::new(
            a[0].as_i64().unwrap() as i32 + a[2].as_i64().unwrap() as i32 / 2,
            a[1].as_i64().unwrap() as i32 + a[3].as_i64().unwrap() as i32 / 2,
        )
    };
    let counter = point(l.picker.as_ref().unwrap().navigation.capture()["counter"].clone());
    tap(&mut l, counter, &t, s);
    draw_hints(&mut l, &t, s, &mut text);
    assert!(l.picker.as_ref().unwrap().navigation.active());
    let field = point(l.picker.as_ref().unwrap().navigation.capture()["field"].clone());
    tap(&mut l, field, &t, s);
    cx(&t, s, |cx| {
        l.on_text_input(&TextInput::Clear, cx);
        l.on_text_input(&TextInput::Insert("3".into()), cx);
        l.on_text_input(&TextInput::Submit, cx);
    });
    l.place(&t);
    assert_eq!(l.picker.as_ref().unwrap().list.page, 2);
    assert_eq!(l.pager.page, 1);
    // First outside tap collapses the child bar, then the next dismisses its picker.
    tap(&mut l, Point::new(1, 1), &t, s);
    assert!(l.picker.is_some());
    let outside = Point::new(1, 1);
    tap(&mut l, outside, &t, s);
    assert!(l.picker.is_none());
    assert_eq!(l.pager.page, 1);
    l.start_editing();
    l.place(&t);
    swipe(&mut l, at, Direction::Up, &t, s);
    assert_eq!(l.pager.page, 1);
    assert_eq!(l.query, "boxes");
    drop(l);
    drop(worker);
    let _ = fs::remove_dir_all(root);
}
#[test]
fn relayout_restores_history_draft_and_dictionary_logical_origin() {
    let (root, store) = fixture();
    let worker = Rc::new(Worker::new(store, Waker::new(|| {})));
    let t = Theme::for_dpi(300);
    let portrait = Rect::new(0, 0, 1236, 1648);
    let landscape = Rect::new(0, 0, 1648, 1236);
    let mut text = TextRenderer::new();
    let mut l =
        Lookup::new("boxes", worker.clone(), &t, portrait, None, Default::default(), Tabs::offline(Tab::Dictionary));
    wait(&mut l, &t, portrait);
    draw_hints(&mut l, &t, portrait, &mut text);
    while l.paginating() {
        l.on_idle(&mut text);
    }
    l.pager.page = 2;
    let origin = l.content_origin().unwrap();
    let resume = l.resume();
    drop(l);
    let mut l =
        Lookup::restore(resume, worker.clone(), &t, landscape, Default::default(), Tabs::offline(Tab::Dictionary));
    wait(&mut l, &t, landscape);
    draw_hints(&mut l, &t, landscape, &mut text);
    assert_eq!(Lookup::origin_page(l.pages.as_ref().unwrap(), origin), Some(l.pager.page));
    l.open_picker(&t);
    draw_hints(&mut l, &t, landscape, &mut text);
    l.picker.as_mut().unwrap().list.page = 2;
    let first = l.picker.as_ref().unwrap().list.paging().range(2).start;
    let resume = l.resume();
    drop(l);
    let mut l =
        Lookup::restore(resume, worker.clone(), &t, portrait, Default::default(), Tabs::offline(Tab::Dictionary));
    wait(&mut l, &t, portrait);
    draw_hints(&mut l, &t, portrait, &mut text);
    let p = l.picker.as_ref().unwrap();
    assert!(p.list.paging().range(p.list.page).contains(&first));
    l.picker = None;
    l.look_up_word("box".into(), None);
    wait(&mut l, &t, landscape);
    l.start_editing();
    l.field.set_value("draft\nwith paragraph");
    l.place(&t);
    let resume = l.resume();
    drop(l);
    let mut l =
        Lookup::restore(resume, worker.clone(), &t, portrait, Default::default(), Tabs::offline(Tab::Dictionary));
    assert_eq!(l.depth(), 1);
    assert!(!l.original && l.keyboard.visible);
    assert_eq!(l.field.value(), "draft\nwith paragraph");
    cx(&t, portrait, |cx| l.on_text_input(&TextInput::Dismiss, cx));
    l.go_back();
    assert_eq!(l.query, "boxes");
    assert!(l.original);
    assert_eq!(l.depth(), 0);
    // Trimming history never manufactures a new original-selection owner.
    for i in 0..30 {
        l.look_up_word(format!("visit{i}"), None);
    }
    assert_eq!(l.depth(), 24);
    while l.depth() > 0 {
        l.go_back();
    }
    l.place(&t);
    assert!(!l.original && !l.allows_handles());
    assert!(l.actions.iter().all(|b| !b.rect().is_empty() && !b.enabled));
    // Returning to the same spelling through a new query never restores range ownership.
    l.look_up_word("boxes".into(), None);
    l.place(&t);
    assert!(!l.original && l.actions.iter().all(|b| !b.enabled));
    drop(l);
    drop(worker);
    let _ = fs::remove_dir_all(root);
}
#[test]
fn request_diagnostics_redact_queries_passages_and_keys() {
    use crate::online::Request;
    let requests = [
        Request::Wikipedia { edition: Edition::ENGLISH, query: "private query".into() },
        Request::Article { edition: Edition::ENGLISH, title: "private title".into() },
        Request::Translate {
            text: "private passage".into(),
            source: None,
            target: "de".into(),
            provider: Provider::DeepL,
            api_key: crate::store::credentials::TranslationAccess::synthetic(Some("private credential")),
        },
    ];
    for request in requests {
        let debug = format!("{request:?}");
        assert!(!debug.contains("private"));
        assert!(debug.contains("redacted"));
    }
}

#[test]
fn query_editor_rejects_over_limit_submissions_without_replacing_the_valid_visit() {
    let (root, store) = fixture();
    let worker = Rc::new(Worker::new(store, Waker::new(|| {})));
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1236, 1648);
    for (tab, limit) in
        [(Tab::Wikipedia, crate::online::QUERY_LIMIT), (Tab::Translate, crate::online::translate::TEXT_LIMIT)]
    {
        let mut l = Lookup::new("boxes", worker.clone(), &t, screen, None, Default::default(), Tabs::offline(tab));
        l.start_editing();
        cx(&t, screen, |cx| {
            l.on_text_input(&TextInput::Clear, cx);
            l.on_text_input(&TextInput::Insert("x".repeat(limit + 1)), cx);
            l.on_text_input(&TextInput::Submit, cx);
        });
        assert_eq!(l.query, "boxes");
        assert_eq!(l.depth(), 0);
        assert!(l.keyboard.visible && l.editor_error.is_some());
        assert_eq!(l.field.value().chars().count(), limit + 1);
    }
    drop(worker);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn measured_lookup_rows_keep_normal_rows_compact_and_status_labels_complete() {
    use crate::ui::widgets::Row;
    let screen = Rect::new(0, 0, 360, 480);
    let t = Theme::for_dpi(300).with_reference(crate::ui::layout::ReferenceViewport::new(screen));
    let mut picker = super::super::picker::DictionaryPicker::new();
    picker.set_rows(
        vec![
            Row::new("Webster's Unabridged"),
            Row::new("A full dictionary name that needs two lines").sub("Unavailable; open Manage dictionaries"),
            Row::new("WordNet"),
        ],
        "English reading",
    );
    picker.screen = screen;
    picker.place(Rect::new(0, 0, 280, 300), &t);
    let mut canvas = Canvas::new(360, 480);
    let mut text = TextRenderer::new();
    let mut icons = crate::gfx::IconRenderer::default();
    let mut hints = vec![];
    picker.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut hints), "");
    let rows = picker.list.visible().collect::<Vec<_>>();
    assert_eq!(rows[0].1.h, 44);
    assert!(rows[1].1.h > 44);
    assert_eq!(rows[2].1.h, 44);
    assert_eq!(picker.pager.pages, 1);
    assert!(picker.capture()["pagination"]["counter"].as_array().unwrap().iter().all(|v| v == 0));
    // Measured status rows can have more pages than the fixed 44px estimate.
    // Repeated placement must not clamp their page through that old estimate.
    picker.set_rows(
        (0..12)
            .map(|i| {
                Row::new(format!("Source {i}")).sub("Searching for a matching definition in the current dictionary")
            })
            .collect(),
        "English reading",
    );
    picker.place(Rect::new(0, 0, 280, 300), &t);
    picker.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut hints), "");
    let last = picker.list.page_count() - 1;
    assert!(last > 2);
    picker.list.page = last;
    picker.place(Rect::new(0, 0, 280, 300), &t);
    assert_eq!(picker.list.page, last);
}

#[test]
fn dictionary_match_counter_is_centered_between_real_icon_controls_and_grows_for_exact_values() {
    let (root, store) = fixture();
    let worker = Rc::new(Worker::new(store, Waker::new(|| {})));
    for (w, h) in [(360, 480), (480, 360), (1236, 1648)] {
        let screen = Rect::new(0, 0, w, h);
        let t = Theme::for_dpi(300);
        let theme = t.with_reference(crate::ui::layout::ReferenceViewport::new(screen));
        let mut text = TextRenderer::new();
        let mut lookup =
            Lookup::new("boxes", worker.clone(), &t, screen, None, Default::default(), Tabs::offline(Tab::Dictionary));
        wait(&mut lookup, &t, screen);
        let template = lookup.matches[0].clone();
        for count in [9, 68, 999, 12000] {
            lookup.matches = (0..count)
                .map(|i| {
                    let mut m = template.clone();
                    m.dictionary = format!("source{i}");
                    m
                })
                .collect();
            let mut previous = None;
            for current in [1, 9, 10, 111, count].into_iter().filter(|n| *n <= count) {
                lookup.selected = Some(format!("source{}", current - 1));
                draw_hints(&mut lookup, &t, screen, &mut text);
                let r = lookup.hit_count;
                let label = format!("{current} / {count}");
                let style = theme.text(crate::ui::theme::TypeRole::Secondary).size(theme.px_f32(11.)).tabular_numbers();
                assert!(text.width(&label, style) <= r.w as f32);
                let a = lookup.previous.rect();
                let b = lookup.next.rect();
                assert!((2 * r.center().x - a.center().x - b.center().x).abs() <= 2);
                assert_eq!((a.w, b.w), (theme.px(44.), theme.px(44.)));
                if let Some(old) = previous {
                    assert_eq!(old, r);
                }
                previous = Some(r);
                println!(
                    "P01_MATCH {}",
                    serde_json::json!({"viewport":[w,h],"count":count,"current":current,"counter":[r.x,r.w],"previous_center":a.center().x,"next_center":b.center().x,"text_width":text.width(&label,style)})
                );
            }
        }
    }
    drop(worker);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn settings_reconciliation_preserves_dictionary_visit_and_translation_target() {
    let (root, store) = fixture();
    let worker = Rc::new(Worker::new(store, Waker::new(|| {})));
    let t = Theme::for_dpi(300);
    let s = Rect::new(0, 0, 1236, 1648);
    let mut tabs = Tabs::offline(Tab::Dictionary);
    tabs.set_languages(Languages::for_test(None, Some("de")));
    let mut lookup = Lookup::new("boxes", worker.clone(), &t, s, None, Default::default(), tabs);
    wait(&mut lookup, &t, s);
    let mut text = TextRenderer::new();
    draw_hints(&mut lookup, &t, s, &mut text);
    while lookup.paginating() {
        lookup.on_idle(&mut text);
    }
    let identity = (lookup.query.clone(), lookup.selected.clone(), lookup.pager.page, lookup.content_origin());
    let settings = crate::store::Settings {
        translate_provider: crate::store::TranslateProvider::DeepL,
        deepl_api_key: Some("synthetic-disposable:fx".into()),
        dictionary_at_bottom: !lookup.fixed,
        ..Default::default()
    };
    lookup.settings_changed(
        &settings,
        crate::store::credentials::TranslationAccess::synthetic(Some("synthetic-disposable:fx")),
        &t,
    );
    assert_eq!((lookup.query.clone(), lookup.selected.clone(), lookup.pager.page, lookup.content_origin()), identity);
    assert_eq!(lookup.tabs.languages().target, Some("de"));
    assert_eq!(lookup.tabs.languages().provider, crate::store::TranslateProvider::DeepL);
    assert_eq!(lookup.fixed, settings.dictionary_at_bottom);
    assert!(!lookup.tabs.waiting(), "Settings must not start an inactive online tab");
    drop(lookup);
    drop(worker);
    let _ = fs::remove_dir_all(root);
}
