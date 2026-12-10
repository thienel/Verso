//! Fidelity, hit safety and native-font conflicts at the same canonical sizes.

use super::*;

const DEVICES: [(i32, i32, u32); 6] =
    [(1236, 1648, 300), (1648, 1236, 300), (600, 800, 167), (800, 600, 167), (1860, 2480, 300), (2480, 1860, 300)];

#[test]
fn frozen_composition_is_consistent_and_targets_are_disjoint_across_devices() {
    let mut text = TextRenderer::new();
    for custom in [false, true] {
        if custom {
            let font = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts/Literata-Regular.ttf");
            assert!(text.set_ui_font(Some(("Literata", &font))));
        }
        for (w, h, dpi) in DEVICES {
            let base = Theme::for_dpi(dpi);
            let bounds = Rect::new(0, 0, w, h);
            for inherited in [false, true] {
                let mut s = Specimen::layout(&base, bounds, &mut text, w > h, inherited);
                let t = s.theme.clone();
                let v = s.viewport;
                let mut targets: Vec<Rect> =
                    s.toggles.iter().map(|c| c.cell).chain(s.choices.iter().map(Button::hit_rect)).collect();
                if let Some(list) = &s.selectors {
                    assert_eq!(list.paging().pages(), 1, "no device-dependent extra group/page");
                    assert_eq!(list.visible().count(), 4);
                    targets.extend(list.visible().map(|(_, r)| r));
                }
                if let Some(a) = &s.alignment {
                    targets.extend(a.segments());
                }
                let (less, value, more) = s.stepper.parts();
                targets.extend([less, more]);
                targets.extend(s.navigation.segments());
                for (i, r) in targets.iter().enumerate() {
                    assert!(!r.is_empty() && s.panel.contains_rect(r), "{w}×{h} {r:?} leaves panel {:?}", s.panel);
                    assert!(
                        targets[i + 1..].iter().all(|other| r.intersect(other).is_none()),
                        "{w}×{h} overlapping target {r:?}"
                    );
                }
                let panel_measure = if w > h { s.panel.w } else { s.panel.h } as f32 / v.scale;
                assert!((panel_measure - if w > h { 288.0 } else { 265.0 }).abs() < 1.0);
                assert!((s.stepper.rect().w as f32 / v.scale - 140.0).abs() < 1.0);
                assert!((less.w as f32 / v.scale - 40.0).abs() < 1.0);
                assert_eq!(value.w, t.px(44.0));
                assert!((s.adjustment.h - t.px(if w > h { 62.0 } else { 56.0 })).abs() <= 1);
                assert!((s.footer.h - if w > h { 0 } else { t.px(44.0) }).abs() <= 1);
                let expected_conflict = custom && matches!((w, h), (1236, 1648) | (600, 800) | (800, 600));
                assert_eq!(!s.conflicts.is_empty(), expected_conflict, "{w}×{h} custom={custom}: {:?}", s.conflicts);
                if expected_conflict {
                    assert!(!s.gesture(&Gesture::Down(s.stepper.parts().0.center())));
                }
                eprintln!(
                    "{w}×{h}@{dpi} custom={custom} inherited={inherited}: panel={:?} logical={panel_measure:.3}; stepper={:?}; selector target={:.2}mm, stepper target={:.2}mm; conflicts={:?}",
                    s.panel,
                    s.stepper.rect(),
                    t.px(36.0) as f32 * 25.4 / dpi as f32,
                    less.h as f32 * 25.4 / dpi as f32,
                    s.conflicts
                );
            }
        }
    }
}

#[test]
fn contextual_overrides_preserve_geometry_and_independent_adjustment() {
    let mut text = TextRenderer::new();
    let t = Theme::for_dpi(300);
    let mut s = Specimen::layout(&t, Rect::new(0, 0, 1648, 1236), &mut text, true, true);
    assert!(s.conflicts.is_empty(), "{:?}", s.conflicts);
    let before = (s.panel, s.adjustment, s.stepper.rect());
    assert!(!s.gesture(&Gesture::Tap(crate::geom::Point::new(0, 0))));
    assert!(s.stepper.can_less && s.stepper.can_more);
    assert!(s.choices.iter().all(|b| !b.enabled));
    let p = s.toggles[1].cell.center();
    s.gesture(&Gesture::Down(p));
    s.gesture(&Gesture::Tap(p));
    assert!(s.choices.iter().all(|b| b.enabled));
    assert_eq!(s.alignment.as_ref().unwrap().disabled, vec![0, 1]);
    assert_eq!(before, (s.panel, s.adjustment, s.stepper.rect()));
}
