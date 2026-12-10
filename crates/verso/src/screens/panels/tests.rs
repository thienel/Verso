//! Representative host ownership, restoration, fit and damage regressions.
use super::*;
use crate::geom::Point;
use crate::gfx::{Canvas, IconRenderer};
use crate::ui::damage::FrameDiff;

fn tap(p: &mut Panels, at: Point, t: &Theme, text: &mut TextRenderer) {
    p.gesture(&Gesture::Down(at), t);
    p.gesture(&Gesture::Tap(at), t);
    if !p.placed {
        p.layout(t, text);
    }
}

#[test]
fn keyboard_dismisses_one_layer_and_cancellation_keeps_the_draft() {
    let (t, mut text) = (Theme::for_dpi(300), TextRenderer::new());
    let mut p = Panels::new(Rect::new(0, 0, 1236, 1648), Kind::Folder);
    p.layout(&t, &mut text);
    p.input(TextInput::Insert(" draft".into()));
    p.layout(&t, &mut text);
    let edit = p.field.state();
    let outside = Point::new(20, 20);
    p.gesture(&Gesture::Down(outside), &t);
    p.gesture(&Gesture::Cancel(outside), &t);
    assert!(p.state.keyboard && !p.state.closed);
    tap(&mut p, outside, &t, &mut text);
    assert!(!p.state.keyboard && !p.state.closed);
    assert_eq!(p.field.state(), edit);
    tap(&mut p, outside, &t, &mut text);
    assert!(p.state.closed);
    assert_eq!(p.field.state(), edit, "canceling doesn't commit or erase fixture state");
}

#[test]
fn child_return_and_rotation_restore_parent_draft_cursor_selection_and_pending_state() {
    let (t, mut text) = (Theme::for_dpi(300), TextRenderer::new());
    let mut p = Panels::new(Rect::new(0, 0, 1236, 1648), Kind::Shell);
    p.field.edit(&TextInput::Left);
    p.layout(&t, &mut text);
    let draft = p.field.state();
    let at = p.buttons[0].rect().center();
    tap(&mut p, at, &t, &mut text);
    assert!(p.state.child);
    let at = p.buttons[0].rect().center();
    tap(&mut p, at, &t, &mut text);
    assert!(p.state.selected);
    let resume = p.snapshot();
    let mut turned = Panels::resume(Rect::new(0, 0, 1648, 1236), resume.clone());
    turned.layout(&t, &mut text);
    assert_eq!(turned.snapshot(), resume, "relayout emits no semantic action");
    let at = Point::new(turned.bounds.right() - t.with_reference(ReferenceViewport::new(turned.bounds)).px(38.0), 60);
    tap(&mut turned, at, &t, &mut text);
    assert!(!turned.state.child && !turned.state.closed && turned.state.selected);
    assert_eq!(turned.field.state(), draft);
    assert_eq!(turned.shell.as_ref().unwrap().title, "Page layout");
}

#[test]
fn recovery_ignores_outside_and_retry_remains_pending_until_owner_completion() {
    let (t, mut text) = (Theme::for_dpi(300), TextRenderer::new());
    let mut p = Panels::new(Rect::new(0, 0, 1648, 1236), Kind::Recovery);
    p.layout(&t, &mut text);
    tap(&mut p, Point::new(20, 200), &t, &mut text);
    assert!(!p.state.closed && !p.state.pending);
    let retry = p.buttons[1].rect().center();
    tap(&mut p, retry, &t, &mut text);
    assert!(p.state.pending && p.buttons.iter().all(|b| !b.enabled));
    let resume = p.snapshot();
    let mut turned = Panels::resume(Rect::new(0, 0, 1236, 1648), resume.clone());
    turned.layout(&t, &mut text);
    assert_eq!(turned.snapshot(), resume);
    let retry = turned.buttons[1].rect().center();
    tap(&mut turned, retry, &t, &mut text);
    assert!(turned.state.pending && !turned.state.closed, "disabled retry never queues another action");
    // Inject failed worker completion: the fixture never invents a timer-based success.
    turned.state.pending = false;
    turned.layout(&t, &mut text);
    assert!(turned.buttons[1].enabled && !turned.state.closed);
    assert_eq!(turned.field.state(), resume.edit);
}

#[test]
fn representative_profiles_fit_and_only_panel_damage_changes_on_keyboard_dismissal() {
    let mut text = TextRenderer::new();
    for (w, h, dpi) in
        [(600, 800, 167), (800, 600, 167), (1236, 1648, 300), (1648, 1236, 300), (1860, 2480, 300), (2480, 1860, 300)]
    {
        let t = Theme::for_dpi(dpi);
        let bounds = Rect::new(0, 0, w, h);
        for kind in [Kind::Note, Kind::Folder, Kind::Recovery, Kind::Shell] {
            let mut p = Panels::new(bounds, kind);
            p.layout(&t, &mut text);
            assert!(p.conflict.is_none(), "{w}x{h} {kind:?}: {:?}", p.conflict);
            let panel = p.shell.as_ref().unwrap().rect();
            for (i, b) in p.buttons.iter().enumerate() {
                assert!(panel.contains(b.rect().center()));
                for other in &p.buttons[i + 1..] {
                    assert!(b.rect().intersect(&other.rect()).is_none());
                }
            }
            if p.state.keyboard {
                assert!(p.keyboard.rect().bottom() <= bounds.bottom() && p.keyboard.rect().y > bounds.y);
                assert!(p.field_rect.bottom() <= p.keyboard.rect().y);
            }
        }
    }
    let t = Theme::for_dpi(167);
    let mut p = Panels::new(Rect::new(0, 0, 600, 800), Kind::Folder);
    let (mut icons, mut hints) = (IconRenderer::default(), Vec::new());
    let mut canvas = Canvas::new(600, 800);
    p.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut hints));
    let old = canvas.gray_data().to_vec();
    let mut diff = FrameDiff::new(&canvas);
    diff.commit_full(&canvas);
    let top = p.shell.as_ref().unwrap().rect().y;
    p.input(TextInput::Dismiss);
    p.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut hints));
    let updates = diff.present(&mut canvas, &[], &hints, crate::platform::RefreshMode::Ui, &[]);
    assert!(
        updates.iter().all(|u| u.rect.y >= top / 16 * 16),
        "damage stays at the old/new panel union, rounded to tiles"
    );
    assert_eq!(
        &old[..(top * 600) as usize],
        &canvas.gray_data()[..(top * 600) as usize],
        "exposed content never reflows"
    );
    // A repeat of an unchanged static recovery frame has no animation or damage.
    let mut p = Panels::new(Rect::new(0, 0, 600, 800), Kind::Recovery);
    p.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut hints));
    let old = canvas.gray_data().to_vec();
    p.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut hints));
    assert_eq!(old, canvas.gray_data());
    diff.commit_full(&canvas);
    assert!(diff.present(&mut canvas, &[], &[], crate::platform::RefreshMode::Ui, &[]).is_empty());
}

#[test]
fn contextual_text_rotation_keeps_cursor_and_keyboard_mode_without_submitting() {
    let t = Theme::for_dpi(167);
    let mut text = TextRenderer::new();
    for kind in [Kind::Note, Kind::Folder] {
        let mut p = Panels::new(Rect::new(0, 0, 600, 800), kind);
        p.input(TextInput::Insert(" Яé".into()));
        p.input(TextInput::Left);
        p.keyboard.set_symbols(true);
        p.layout(&t, &mut text);
        let resume = p.snapshot();
        let mut turned = Panels::resume(Rect::new(0, 0, 800, 600), resume.clone());
        turned.layout(&t, &mut text);
        assert_eq!(turned.snapshot(), resume);
        assert!(!turned.state.closed && !turned.state.pending);
        if kind == Kind::Note {
            let at = turned.field_rect.center();
            tap(&mut turned, at, &t, &mut text);
            assert!(
                !turned.state.keyboard && !turned.state.closed,
                "non-action outside-keyboard tap only hides the keyboard"
            );
            let field = turned.field_rect.center();
            tap(&mut turned, field, &t, &mut text);
            assert!(turned.state.keyboard);
            let reference = t.with_reference(ReferenceViewport::new(turned.bounds));
            let close = Point::new(turned.bounds.right() - reference.px(24.0), reference.px(22.0));
            tap(&mut turned, close, &t, &mut text);
            assert!(turned.state.closed, "explicit header Close keeps its action while keyboard is visible");
            assert_eq!(turned.area.state(), resume.edit);
        }
    }
}

#[test]
fn custom_font_conflicts_are_reported_without_changing_fixed_composition() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts/Literata-Regular.ttf");
    let mut native = TextRenderer::new();
    let mut custom = TextRenderer::new();
    assert!(custom.set_ui_font(Some(("Literata", &path))));
    for (w, h, dpi) in
        [(600, 800, 167), (800, 600, 167), (1236, 1648, 300), (1648, 1236, 300), (1860, 2480, 300), (2480, 1860, 300)]
    {
        let t = Theme::for_dpi(dpi);
        let bounds = Rect::new(0, 0, w, h);
        for kind in [Kind::Note, Kind::Folder, Kind::Shell, Kind::Recovery] {
            let mut a = Panels::new(bounds, kind);
            let mut b = Panels::new(bounds, kind);
            a.layout(&t, &mut native);
            b.layout(&t, &mut custom);
            assert!(a.conflict.is_none(), "default Inter: {:?}", a.conflict);
            if kind != Kind::Recovery {
                assert_eq!(a.shell.as_ref().map(Sheet::rect), b.shell.as_ref().map(Sheet::rect));
                assert_eq!(a.field_rect, b.field_rect);
            }
            println!("{w}x{h} {kind:?} Literata conflict: {:?}", b.conflict);
            if b.conflict.is_some() {
                let before = b.snapshot();
                let at = b.buttons[0].rect().center();
                b.gesture(&Gesture::Down(at), &t);
                b.gesture(&Gesture::Tap(at), &t);
                assert_eq!(b.snapshot(), before, "an unsafe fit exposes no actions");
            }
        }
    }
}

#[test]
fn note_return_cannot_save_and_panel_save_tracks_blank_state() {
    let t = Theme::for_dpi(167);
    let mut text = TextRenderer::new();
    let mut p = Panels::new(Rect::new(0, 0, 600, 800), Kind::Note);
    p.input(TextInput::Clear);
    p.layout(&t, &mut text);
    assert!(!p.buttons[0].enabled);
    p.input(TextInput::Insert("\n".into()));
    p.layout(&t, &mut text);
    assert!(!p.state.closed && !p.buttons[0].enabled);
    p.input(TextInput::Insert("draft".into()));
    p.layout(&t, &mut text);
    p.input(TextInput::Submit);
    assert!(!p.state.closed && p.buttons[0].enabled);
    let before = p.area.state();
    p.input(TextInput::Dismiss);
    p.layout(&t, &mut text);
    assert_eq!(p.area.state(), before);
    let at = p.buttons[0].rect().center();
    tap(&mut p, at, &t, &mut text);
    assert!(p.state.closed);
}
