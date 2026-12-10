//! Changed-host physical fit and whole-group checks.

use super::*;
use crate::ui::fit::{Parts, check};

#[test]
fn measured_hosts_preserve_type_whole_groups_and_separate_targets() {
    let mut text = TextRenderer::new();
    for custom in [false, true] {
        if custom {
            let font = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts/Literata-Regular.ttf");
            assert!(text.set_ui_font(Some(("Literata", &font))));
        }
        for (w, h, dpi) in crate::ui::fit::FOUNDATION_SCREENS {
            let t = Theme::for_dpi(dpi);
            let bounds = Rect::new(0, 0, w, h);
            for inherited in [false, true] {
                let s = Specimen::layout(&t, bounds, &mut text, w > h, inherited);
                let adjustment = s.adjustment;
                for group in &s.groups {
                    let mut targets = Vec::new();
                    if group.contains(&0) {
                        targets.extend(s.toggles.iter().map(|c| c.cell));
                        targets.extend(s.choices.iter().map(Button::hit_rect));
                    }
                    if group.contains(&1)
                        && let Some(list) = &s.selectors
                    {
                        targets.extend(list.visible().map(|(_, r)| r));
                    }
                    if let Some(a) = &s.alignment {
                        targets.extend(a.segments());
                    }
                    let (less, value, more) = s.stepper.parts();
                    targets.extend([less, more]);
                    assert_eq!(value.w, t.mm(12.8));
                    if !s.footer.is_empty() {
                        targets.extend(s.navigation.segments());
                    } else {
                        // The approved rail intentionally meets the screen edge.
                        // It remains inside the panel with full, disjoint targets.
                        for r in s.navigation.segments() {
                            assert!(s.panel.contains_rect(&r));
                            assert!(r.w >= t.control_target() && r.h >= t.control_target());
                            assert!(targets.iter().all(|other| r.intersect(other).is_none()));
                        }
                    }
                    if s.groups.len() > 1 {
                        targets.extend([s.previous.rect(), s.next.rect()]);
                    }
                    let p = Parts::new("I2.2 controls", s.panel, targets);
                    let errors = check(&t, bounds, &p);
                    assert!(errors.is_empty(), "custom={custom}: {}", errors.join("\n"));
                }
                for (label, style, r) in &s.group_lines {
                    assert!(
                        text.width(label, *style) <= r.w as f32,
                        "passive label {label} must reserve its action width"
                    );
                }
                for c in &s.toggles {
                    assert!(
                        ToggleCell::measured_width(c.label, &t, &mut text) <= c.cell.w,
                        "{} custom={custom} {w}x{h}",
                        c.label
                    );
                }
                for b in &s.choices {
                    assert!(b.measured_width(&mut text, &t) <= b.rect().w, "{} custom={custom} {w}x{h}", b.label);
                }
                for (label, style, r) in &s.lines {
                    // Prose is intentionally occluded; control lines must be complete.
                    if s.panel.contains_rect(r) {
                        let (tw, th) = text.measure(label, *style, Some(r.w as f32));
                        assert!(
                            text.width(label, *style) <= r.w as f32 && tw <= r.w as f32 && th <= r.h as f32,
                            "{label} {w}x{h} custom={custom} needs {tw}x{th} in {r:?}"
                        );
                    }
                }
                assert_eq!(s.adjustment, adjustment, "group/pager visibility never changes reservation");
                eprintln!(
                    "{w}x{h}@{dpi} custom={custom} inherited={inherited}: panel={:?} adjustment={:?} group_pages={} target={} visual={} stepper={:?}",
                    s.panel,
                    s.adjustment,
                    s.groups.len(),
                    t.control_target(),
                    t.control_height(),
                    Stepper::control_size(&t)
                );
            }
        }
    }
}

#[test]
fn group_navigation_and_contextual_overrides_keep_adjustment_independent() {
    let mut text = TextRenderer::new();
    let t = Theme::for_dpi(167);
    let mut small = Specimen::layout(&t, Rect::new(0, 0, 600, 800), &mut text, false, false);
    let before = (small.adjustment, small.stepper.rect());
    assert!(
        !small.gesture(&Gesture::Tap(crate::geom::Point::new(0, 0))),
        "unrelated input must not invalidate the host"
    );
    let next = small.next.rect().center();
    small.gesture(&Gesture::Down(next));
    small.gesture(&Gesture::Tap(next));
    assert_eq!(small.group, 1);
    assert_eq!(small.selectors.as_ref().unwrap().visible().count(), 4);
    assert_eq!(before, (small.adjustment, small.stepper.rect()));
    let t = Theme::for_dpi(300);
    let mut format = Specimen::layout(&t, Rect::new(0, 0, 1648, 1236), &mut text, true, true);
    assert!(format.stepper.can_less && format.stepper.can_more);
    assert!(format.choices.iter().all(|b| !b.enabled));
    let switch = format.toggles[1].cell.center();
    format.gesture(&Gesture::Down(switch));
    format.gesture(&Gesture::Tap(switch));
    assert!(format.choices.iter().all(|b| b.enabled));
    assert_eq!(format.alignment.as_ref().unwrap().disabled, vec![0, 1]);
}
