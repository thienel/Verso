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
            api_key: Some("private credential".into()),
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
