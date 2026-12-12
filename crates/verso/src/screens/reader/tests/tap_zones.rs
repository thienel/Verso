//! Approved tap mapping through the actual Reader dispatcher, not diagram fixtures.
use super::*;
use crate::geom::Point;
use crate::reader::{TapZones, Zone};

#[test]
fn oriented_dispatch_preserves_menu_position_and_all_preset_boundaries() {
    let theme = Theme::for_dpi(150);
    for screen in [Rect::new(0, 0, 600, 800), Rect::new(0, 0, 800, 600)] {
        let (mut r, commands) = test_reader(if screen.w < screen.h { "tap-portrait" } else { "tap-landscape" });
        r.screen = screen;
        r.pages = 20;
        r.annotations.ready = true;
        r.layout = LayoutState::Idle { trying: false };
        r.cache.insert(test_page(1, 4), (5, 0));
        r.cache.insert(test_page(1, 5), (5, 0));
        r.cache.insert(test_page(1, 6), (5, 0));
        let drawer = TapZones::drawer(screen);
        let menu = TapZones::menu(screen);
        let mut points = vec![screen.center(), Point::new(10, screen.h / 2), Point::new(screen.w - 10, screen.h / 2)];
        for region in [drawer, menu] {
            points.extend([
                region.center(),
                Point::new(region.x, region.y),
                Point::new(region.right() - 1, region.bottom() - 1),
                Point::new(region.x - 1, region.center().y),
                Point::new(region.right(), region.center().y),
            ]);
        }
        points.extend([
            Point::new(drawer.center().x, drawer.bottom()),
            Point::new(menu.center().x, menu.y - 1),
            Point::new(10, 10),
            Point::new(screen.w - 10, screen.h - 10),
        ]);
        for zones in TapZones::ALL {
            for bookmark in [true, false] {
                r.settings.tap_zones = zones;
                r.settings.bookmark_corner = bookmark;
                let back = zones.back(screen, false);
                let mut cases = points.clone();
                cases.extend([
                    Point::new(back.x, screen.h / 2),
                    Point::new(back.right() - 1, screen.h / 2),
                    Point::new(back.right(), screen.h / 2),
                ]);
                let square = crate::reader::bookmark_corner(screen, theme.mm(crate::reader::BOOKMARK_CORNER_MM));
                cases.extend([
                    square.center(),
                    Point::new(square.x, square.y),
                    Point::new(square.x - 1, square.y),
                    Point::new(square.center().x, square.bottom()),
                ]);
                for p in cases.into_iter().filter(|p| screen.contains(*p)) {
                    r.overlay = Overlay::None;
                    r.annotations.bookmark_request = None;
                    r.back = (!bookmark).then(|| Origin {
                        position: Position("retained-origin".into()),
                        page: 3,
                        generation: 1,
                    });
                    let return_before = r.back.as_ref().map(|o| o.position.clone());
                    r.target = 5;
                    r.shown = Some(test_page(1, 5));
                    r.navigation_presented();
                    let before = r.last_presented.as_ref().unwrap().position.clone();
                    let anchor = r.anchor.clone();
                    let expected = if bookmark && square.contains(p) {
                        Zone::Bookmark
                    } else if drawer.contains(p) {
                        Zone::TopDrawer
                    } else if menu.contains(p) {
                        Zone::Menu
                    } else if back.contains(p) {
                        Zone::Back
                    } else {
                        Zone::Forward
                    };
                    // Bookmark has its existing guarded Opening request while annotations load.
                    let mut action = Action::None;
                    test_cx(&theme, |cx| {
                        cx.screen = screen;
                        r.on_gesture(Gesture::Down(p), cx);
                        action = r.on_gesture(Gesture::Tap(p), cx);
                    });
                    let label = format!("{screen:?}/{zones:?}/bookmark={bookmark}/{p:?}/{expected:?}");
                    match expected {
                        Zone::TopDrawer => assert!(matches!(action, Action::OpenTopDrawer), "{label}"),
                        Zone::Menu => assert!(matches!(r.overlay, Overlay::Menu(_)), "{label}"),
                        Zone::Back => assert_eq!(r.target, 4, "{label}"),
                        Zone::Forward => assert_eq!(r.target, 6, "{label}"),
                        Zone::Bookmark => {
                            assert_eq!(r.target, 5, "{label}");
                            assert!(commands.try_iter().any(|c| matches!(c, Command::Opening(_))), "{label}");
                        }
                    }
                    if matches!(expected, Zone::Menu | Zone::TopDrawer) {
                        assert_eq!(r.target, 5, "{label}");
                        assert_eq!(r.shown.as_ref().unwrap().number, 5, "{label}");
                        assert_eq!(r.anchor, anchor, "{label}");
                        assert_eq!(r.last_presented.as_ref().unwrap().position, before, "{label}");
                        assert_eq!(r.back.as_ref().map(|o| o.position.clone()), return_before, "{label}");
                        assert!(
                            commands.try_iter().all(|c| !matches!(c, Command::Page { .. } | Command::Position { .. })),
                            "{label}"
                        );
                        if expected == Zone::Menu {
                            // The old center is an outside tap: only dismiss this menu.
                            tap_at(&mut r, &theme, screen.center());
                            assert!(matches!(r.overlay, Overlay::None), "{label}");
                            assert_eq!(r.target, 5, "{label}");
                        }
                    }
                    let _ = commands.try_iter().count();
                }
            }
        }
        let _ = std::fs::remove_dir_all(settings_path(&r).parent().unwrap());
    }
}

#[test]
fn exact_and_near_links_keep_both_menu_regions_before_page_dispatch() {
    let theme = Theme::for_dpi(150);
    let (mut r, commands) = test_reader("tap-links");
    r.pages = 20;
    r.layout = LayoutState::Idle { trying: false };
    for region in [TapZones::drawer(r.screen), TapZones::menu(r.screen)] {
        for near in [false, true] {
            r.target = 5;
            r.overlay = Overlay::None;
            r.link_pending = None;
            let p = region.center();
            let rect = Rect::new(p.x - 5, p.y - 5, 10, 10);
            let mut page = (*test_page(1, 5)).clone();
            page.links = vec![(7, rect)];
            r.shown = Some(Arc::new(page));
            let tap = if near { Point::new(rect.right() + 1, p.y) } else { p };
            tap_at(&mut r, &theme, tap);
            assert!(commands.try_iter().any(|c| matches!(c, Command::Link(_))));
            assert_eq!(r.target, 5);
            assert!(matches!(r.overlay, Overlay::None));
        }
    }
    let _ = std::fs::remove_dir_all(settings_path(&r).parent().unwrap());
}

#[test]
fn annotations_selection_and_long_press_retain_both_menu_regions() {
    use crate::document::{Selection, TextRange};
    let theme = Theme::for_dpi(150);
    let (mut r, commands) = test_reader("tap-precedence");
    r.pages = 20;
    r.layout = LayoutState::Idle { trying: false };
    r.annotations.ready = true;
    r.annotations.collection.add(crate::annotations::Annotation {
        version: 1,
        kind: crate::annotations::Kind::Highlight,
        style: crate::annotations::Style::Underline,
        color: crate::annotations::Color::Blue,
        id: "tap-precedence".into(),
        book: "book".into(),
        fingerprint: String::new(),
        range: TextRange { start: Position("a".into()), end: Position("b".into()) },
        quotation: "words".into(),
        created: String::new(),
        chapter: String::new(),
        note: None,
        provenance: None,
    });
    for region in [TapZones::drawer(r.screen), TapZones::menu(r.screen)] {
        let p = region.center();
        let rect = Rect::new(p.x - 10, p.y - 10, 20, 20);
        r.target = 5;
        r.overlay = Overlay::None;
        let mut page = (*test_page(1, 5)).clone();
        page.annotations = vec![(0, vec![rect])];
        r.shown = Some(Arc::new(page));
        tap_at(&mut r, &theme, p);
        assert!(matches!(r.overlay, Overlay::Highlights(_)));
        assert_eq!(r.target, 5);
        r.overlay = Overlay::None;
        r.shown = Some(test_page(1, 5));
        r.selection.selected = Some(Selection {
            range: TextRange { start: Position("a".into()), end: Position("b".into()) },
            text: "words".into(),
            rects: vec![Rect::new(50, 300, 100, 20)],
            start_page: 5,
            start_visible: true,
            end_visible: true,
            start_rtl: false,
            end_rtl: false,
            context: None,
        });
        tap_at(&mut r, &theme, p);
        assert!(matches!(r.overlay, Overlay::None));
        assert_eq!(r.target, 5, "dismiss selection without turning or opening menus");
        r.selection.clear();
        test_cx(&theme, |cx| {
            r.on_gesture(Gesture::Down(p), cx);
            assert!(matches!(r.on_gesture(Gesture::LongPress(p), cx), Action::None));
        });
        assert!(
            commands.try_iter().any(|c| matches!(c, Command::Select { .. })),
            "long press retains native selection owner"
        );
        assert!(matches!(r.overlay, Overlay::None));
        assert_eq!(r.target, 5);
        r.selection.clear();
    }
    let _ = std::fs::remove_dir_all(settings_path(&r).parent().unwrap());
}
