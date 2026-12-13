//! Frozen drawer composition, reference scaling and truthful optional readings.

use super::*;
use crate::ui::layout::ReferenceViewport;

fn rows(l: &DrawerLayout) -> Vec<Vec<Rect>> {
    let mut rows: Vec<Vec<Rect>> = Vec::new();
    for &r in &l.tiles {
        match rows.last_mut() {
            Some(row) if row[0].y == r.y => row.push(r),
            _ => rows.push(vec![r]),
        }
    }
    rows
}

#[test]
fn approved_counts_and_lighting_fit_complete_rows_at_native_scales() {
    let expected_p =
        [vec![], vec![1], vec![2], vec![3], vec![4], vec![3, 2], vec![3, 3], vec![4, 3], vec![4, 4], vec![3, 3, 3]];
    let expected_l = [
        vec![],
        vec![1],
        vec![2],
        vec![3],
        vec![2, 2],
        vec![3, 2],
        vec![3, 3],
        vec![3, 2, 2],
        vec![3, 3, 2],
        vec![3, 3, 3],
    ];
    for (dpi, w, h) in
        [(300, 1236, 1648), (300, 1648, 1236), (167, 600, 800), (167, 800, 600), (300, 1860, 2480), (300, 2480, 1860)]
    {
        let screen = Rect::new(0, 0, w, h);
        let v = ReferenceViewport::new(screen);
        let t = Theme::for_dpi(dpi).with_reference(v);
        for count in 0..=9 {
            for lights in 0..=2 {
                let l = DrawerLayout::new(&t, screen, lights, count, false, false);
                let wide = w > h;
                let actual = rows(&l);
                assert_eq!(
                    actual.iter().map(Vec::len).collect::<Vec<_>>(),
                    if wide { &expected_l[count] } else { &expected_p[count] }.clone()
                );
                assert_eq!(l.panel.y, screen.y);
                assert!(screen.contains_rect(&l.panel));
                if wide {
                    assert_eq!(l.panel, v.rect(192., 0., 288., 360.));
                } else {
                    assert_eq!(l.panel.w, screen.w);
                }
                assert_eq!(l.sliders.len(), lights);
                for pair in l.sliders.windows(2) {
                    assert_eq!(pair[0].x, pair[1].x);
                    assert_eq!(pair[0].bottom(), pair[1].y);
                }
                for row in actual {
                    assert_eq!(row.first().unwrap().x, l.panel.x + t.px(16.));
                    assert!((row.last().unwrap().right() - (l.panel.right() - t.px(16.))).abs() <= 1);
                    for (i, a) in row.iter().enumerate() {
                        assert!((a.h - t.px(56.)).abs() <= 1);
                        assert!(l.panel.contains_rect(a));
                        assert!(a.bottom() <= l.handle.y);
                        for b in &row[i + 1..] {
                            assert!(a.intersect(b).is_none());
                            assert!((a.w - b.w).abs() <= 1);
                        }
                    }
                }
                assert_eq!(l.handle.center().x, l.panel.center().x);
                assert!(l.panel.contains_rect(&l.handle));
            }
        }
    }
}

#[test]
fn reference_panel_heights_header_and_slider_columns_match_frozen_contract() {
    let t = Theme::for_dpi(300);
    let p = Rect::new(0, 0, 360, 480);
    assert_eq!(DrawerLayout::new(&t, p, 2, 4, false, false).panel.h, 207);
    assert_eq!(DrawerLayout::new(&t, p, 2, 9, false, false).panel.h, 331);
    assert_eq!(DrawerLayout::new(&t, p, 0, 0, false, false).panel.h, 53);
    let screen = Rect::new(0, 0, 480, 360);
    let t = t.with_reference(ReferenceViewport::new(screen));
    let l = DrawerLayout::new(&t, screen, 2, 9, false, false);
    assert_eq!(l.status.h, 44);
    assert_eq!(l.sliders[0], Rect::new(208, 48, 256, 44));
    let parts = row_parts(&t, l.sliders[0], true);
    assert_eq!(parts.slider, Rect::new(292, 48, 140, 44));
    assert_eq!(parts.value, Rect::new(440, 48, 24, 44));
    let grid_bottom = l.tiles.last().unwrap().bottom();
    assert_eq!(grid_bottom, 322);
    assert_eq!(grid_bottom + 8, 330, "minimal content includes the complete handle band");
    // Canonical browser devices have a 358px interior inside their 1px
    // frame: 358 - 8 - 322 = 28px. Native has no browser frame, so its
    // full-height 360px panel retains two additional pixels of breathing.
    assert_eq!(358 - 8 - grid_bottom, 28);
    assert_eq!(l.panel.bottom() - 8 - grid_bottom, 30);
    assert_eq!(l.handle, Rect::new(320, 355, 32, 3));
}

#[test]
fn fixed_header_is_independent_of_caller_widgets_and_network_state() {
    for screen in [Rect::new(0, 0, 360, 480), Rect::new(0, 0, 480, 360)] {
        let t = Theme::for_dpi(300).with_reference(ReferenceViewport::new(screen));
        for book in [None, Some(TopDrawerBook { title: "An open book".into(), searchable: true })] {
            let mut d = TopDrawer::new(
                &t,
                screen,
                Orientation::Portrait,
                false,
                None,
                LightRange::default(),
                net(Some(true), false),
                vec![],
                book,
                Instant::now(),
            );
            let home = d.back_rect().unwrap();
            let settings = d.settings_rect().unwrap();
            let panel = d.rect();
            assert_eq!(home, Rect::new(panel.x + 3, 0, 44, 44));
            assert_eq!(settings, Rect::new(panel.right() - 47, 0, 44, 44));
            assert!(home.intersect(&settings).is_none());
            assert_eq!(tap(&mut d, home.center()), Some(DrawerEvent::CloseBook));
            assert_eq!(tap(&mut d, settings.center()), Some(DrawerEvent::Settings));
            let header = d.layout.status;
            d.set_net(&t, net(Some(true), true), Instant::now());
            assert_eq!(d.layout.status, header, "running SSH never moves centered clock/header");
        }
    }
}

#[test]
fn lighting_readings_can_arrive_in_stages_without_resetting_existing_levels() {
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 360, 480);
    let mut d = TopDrawer::new(
        &t,
        screen,
        Orientation::Portrait,
        false,
        None,
        LightRange::default(),
        net(None, false),
        vec![],
        None,
        Instant::now(),
    );
    assert!(d.layout.sliders.is_empty());
    assert!(d.set_frontlight(&t, Frontlight { brightness: 0, warmth: None }));
    assert_eq!(d.layout.sliders.len(), 1);
    assert!(d.set_frontlight(&t, Frontlight { brightness: 8, warmth: Some(9) }));
    assert_eq!(d.layout.sliders.len(), 2);
    assert_eq!(d.light.as_ref().unwrap().value, 0., "late warmth does not replace an existing brightness value");
    assert_eq!(d.warmth.as_ref().unwrap().value, 9.);
    assert!(!d.set_frontlight(&t, Frontlight { brightness: 1, warmth: None }));
    assert_eq!(d.warmth.as_ref().unwrap().value, 9.);
}

#[test]
fn rendering_keeps_underlying_pixels_and_clock_center_with_optional_battery() {
    for (w, h) in [(360, 480), (480, 360)] {
        let t = Theme::for_dpi(300);
        for dark in [false, true] {
            let mut d = TopDrawer::new(
                &t,
                Rect::new(0, 0, w, h),
                Orientation::Portrait,
                dark,
                Some(LIGHT),
                LightRange::default(),
                net(None, false),
                vec![Tile::DarkMode, Tile::Orientation, Tile::Refresh],
                None,
                Instant::now(),
            );
            for battery in [
                None,
                Some(crate::platform::Battery { percent: 0, charging: false }),
                Some(crate::platform::Battery { percent: 82, charging: true }),
            ] {
                let mut canvas = Canvas::new(w as u32, h as u32);
                canvas.fill(0x77);
                let (mut text, mut icons, mut hints) = (TextRenderer::new(), IconRenderer::default(), Vec::new());
                let mut cx = DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut hints);
                cx.battery = battery;
                d.draw(&mut cx);
                let outside = if w > h { Point::new(10, h / 2) } else { Point::new(w / 2, h - 10) };
                assert_eq!(canvas.gray_data()[(outside.y * w + outside.x) as usize], 0x77);
                let value = d.capture_state();
                let clock = value["clock"]["rect"].as_array().unwrap();
                assert_eq!(
                    clock[0].as_i64().unwrap() * 2 + clock[2].as_i64().unwrap(),
                    d.layout.panel.center().x as i64 * 2
                );
            }
        }
    }
}
