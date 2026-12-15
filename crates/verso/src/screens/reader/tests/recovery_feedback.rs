//! Continuation acknowledges presentation, never a required write.
use super::*;
#[test]
fn annotation_continuation_retains_failure_and_reopens_exact_retry_without_looping() {
    let (mut r, _commands) = test_reader("i4fa-annotation");
    let t = Theme::for_dpi(150);
    r.shown = Some(test_page(1, 0));
    r.annotations.ready = true;
    r.annotations.apply(crate::annotations::worker::Reply::Saved(Err("storage unavailable".into())), 1, &mut |_| {});
    test_cx(&t, |cx| {
        r.on_background(cx);
        assert!(matches!(r.recovery.as_ref().unwrap().intent, recovery::Intent::Annotations));
        assert!(cx.toast.is_none());
        draw_reader(&mut r, &t);
        let stay = r.recovery.as_ref().unwrap().view.as_ref().unwrap().buttons[0].rect().center();
        r.on_gesture(Gesture::Down(stay), cx);
        r.on_gesture(Gesture::Tap(stay), cx);
        for _ in 0..4 {
            r.on_background(cx);
        }
        assert!(r.recovery.is_none() && r.unsaved() && r.annotations.save_deferred);
        draw_reader(&mut r, &t);
        let hit = r.unsaved_hit.unwrap();
        let rt = t.with_reference(crate::ui::layout::ReferenceViewport::new(r.screen));
        assert_eq!(hit.h, rt.px(44.));
        assert!(r.screen.contains_rect(&hit), "entire touch target is usable");
        let geometry = r.page_geometry(t.dpi);
        r.on_gesture(Gesture::Down(hit.center()), cx);
        r.on_gesture(Gesture::Tap(hit.center()), cx);
        assert!(matches!(r.recovery.as_ref().unwrap().intent, recovery::Intent::Annotations));
        draw_reader(&mut r, &t);
        let retry = r.recovery.as_ref().unwrap().view.as_ref().unwrap().buttons[1].rect().center();
        r.on_gesture(Gesture::Down(retry), cx);
        r.on_gesture(Gesture::Tap(retry), cx);
        assert!(r.annotations.pending && r.annotations.save_error.is_some());
        r.on_background(cx);
        assert!(r.recovery.is_none(), "pending retry cannot reopen previous failure");
        r.annotations.apply(crate::annotations::worker::Reply::Saved(Err("still unavailable".into())), 1, &mut |_| {});
        r.on_background(cx);
        assert!(r.recovery.is_some() && r.unsaved());
        r.annotations.apply(crate::annotations::worker::Reply::Saved(Ok(())), 1, &mut |_| {});
        r.recovery = None;
        r.on_background(cx);
        assert!(!r.unsaved());
        let after = r.page_geometry(t.dpi);
        assert_eq!((geometry.side, geometry.top, geometry.bottom), (after.side, after.top, after.bottom));
    });
}

#[test]
fn notes_recovery_owns_overlapping_bottom_targets_with_bars_on_or_off() {
    for bars in [false, true] {
        let (mut r, _) = test_reader(if bars { "notes-bars" } else { "notes-no-bars" });
        let t = Theme::for_dpi(150);
        r.shown = Some(test_page(1, 0));
        r.settings.page_layout = with_bars(false, bars).page_layout;
        r.annotations.ready = true;
        r.annotations.save_error = Some("save failed".into());
        let map = crate::document::PageMap::default();
        let numbering = crate::document::PageNumbering {
            map: &map,
            mode: crate::page_layout::PageNumbers::Screen,
            hidden: crate::reader::hidden::Hidden::none(),
        };
        let view = annotations::View::new(&t, r.screen, &r.annotations, numbering, None, None, &[], false);
        r.overlay = Overlay::Highlights(Box::new(view));
        draw_reader(&mut r, &t);
        assert!(r.unsaved_hit.is_none());
        let Overlay::Highlights(view) = &r.overlay else { panic!() };
        let hit = view.recovery.as_ref().unwrap().buttons[0].hit_rect();
        let point = crate::geom::Point::new(hit.right() - 4, hit.y + hit.h * 2 / 3);
        test_cx(&t, |cx| {
            r.on_gesture(Gesture::Down(point), cx);
            r.on_gesture(Gesture::Tap(point), cx);
        });
        assert!(r.recovery.is_none());
        assert!(matches!(&r.overlay,Overlay::Highlights(v) if v.error_shown));
    }
}

#[test]
fn render_recovery_retains_page_requires_explicit_action_and_retries_layout() {
    let (mut r, _commands) = test_reader("render-recovery");
    let t = Theme::for_dpi(150);
    r.shown = Some(test_page(1, 0));
    let settings = r.settings.typography.clone();
    test_cx(&t, |cx| {
        r.receive(Reply::Error { generation: 99, message: "stale".into() }, cx);
        assert!(r.error.is_none() && r.recovery.is_none());
        r.receive(Reply::Error { generation: 1, message: "Layout engine unavailable".into() }, cx);
        assert!(cx.toast.is_none());
        assert!(matches!(r.recovery.as_ref().unwrap().intent, recovery::Intent::Render));
        draw_reader(&mut r, &t);
        if let Ok(out) = std::env::var("I4FC_EVIDENCE") {
            let mut canvas = crate::gfx::Canvas::new(600, 800);
            let mut text = crate::gfx::TextRenderer::new();
            let mut icons = crate::gfx::IconRenderer::default();
            r.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut vec![]));
            crate::gfx::save_gray_png(&std::path::Path::new(&out).join("B-render.png"), 600, 800, canvas.gray_data())
                .unwrap();
        }
        let outside = crate::geom::Point::new(1, 1);
        r.on_gesture(Gesture::Down(outside), cx);
        r.on_gesture(Gesture::Tap(outside), cx);
        assert!(r.recovery.is_some(), "outside cannot acknowledge recovery");
        let keep = r.recovery.as_ref().unwrap().render.as_ref().unwrap().cancel.rect().center();
        r.on_gesture(Gesture::Down(keep), cx);
        r.on_gesture(Gesture::Tap(keep), cx);
        assert!(r.recovery.is_none() && r.error.is_some());
        assert_eq!(r.shown.as_ref().unwrap().number, 0);
        draw_reader(&mut r, &t);
        let hit = r.unsaved_hit.unwrap();
        assert!(r.screen.contains_rect(&hit));
        r.on_gesture(Gesture::Down(hit.center()), cx);
        r.on_gesture(Gesture::Tap(hit.center()), cx);
        draw_reader(&mut r, &t);
        let retry = r.recovery.as_ref().unwrap().render.as_ref().unwrap().delete.rect().center();
        r.on_gesture(Gesture::Down(retry), cx);
        r.on_gesture(Gesture::Tap(retry), cx);
        assert!(r.recovery.is_none() && r.layout.busy());
        assert_eq!(r.settings.typography, settings);
        assert!(r.error.is_some(), "pending is not successful resolution");
        assert_eq!(r.shown.as_ref().unwrap().number, 0);
    });
}
