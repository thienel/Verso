//! R01 admission rules at the existing App owner, independent of renderer pixels.
use super::*;

struct Local {
    room: Rc<Cell<bool>>,
    revision: Rc<Cell<u64>>,
    recovery: Rc<Cell<bool>>,
}
impl Screen for Local {
    fn draw(&mut self, cx: &mut DrawCx) {
        cx.canvas.fill(crate::ui::theme::PAPER);
    }
    fn on_gesture(&mut self, _: Gesture, _: &mut EventCx) -> Action {
        Action::None
    }
    fn notice_context(&self) -> u64 {
        self.revision.get()
    }
    fn owns_save_recovery(&self) -> bool {
        self.recovery.get()
    }
    fn notice_area(&self, screen: Rect, _: &Theme) -> Rect {
        if self.room.get() { screen } else { Rect { h: 1, ..screen } }
    }
}
type LocalState = (Rc<Cell<bool>>, Rc<Cell<u64>>, Rc<Cell<bool>>);

fn local(app: &mut App) -> LocalState {
    let state = (Rc::new(Cell::new(false)), Rc::new(Cell::new(1)), Rc::new(Cell::new(false)));
    app.apply(Action::Push(Box::new(Local {
        room: state.0.clone(),
        revision: state.1.clone(),
        recovery: state.2.clone(),
    })));
    state
}
fn message(app: &mut App, text: &str) {
    app.with_screen(|_, cx| {
        cx.contextual_toast(text, None);
        Action::None
    });
}
#[test]
fn deferred_notice_rechecks_instance_and_semantic_revision() {
    for navigation in [false, true] {
        let mut app = book_app(false);
        let (room, revision, _) = local(&mut app);
        message(&mut app, "Enter a valid page");
        app.frame();
        assert!(app.notice_fit_suspended);
        if navigation {
            // Same screen type/name, distinct actual instance.
            local(&mut app);
            app.apply(Action::Pop);
        } else {
            revision.set(2); // Worker changes the bounds without any input.
        }
        room.set(true);
        app.needs_redraw = true;
        app.frame();
        assert!(app.toast.is_none(), "obsolete instruction is not readmitted");
    }
}
#[test]
fn relevant_fit_suspended_notice_replacement_and_brief_expiry() {
    let mut app = book_app(false);
    let (room, _, _) = local(&mut app);
    message(&mut app, "Old instruction");
    app.frame();
    app.on_tick(Instant::now() + Duration::from_secs(10));
    assert!(app.toast.is_some());
    message(&mut app, "Current instruction");
    room.set(true);
    app.frame();
    assert_eq!(app.toast.as_ref().unwrap().text, "Current instruction");
    assert!(!app.toast_rect.is_empty());
    let due = app.toast.as_ref().unwrap().until;
    assert!(due > Instant::now() + Duration::from_secs(2));
    app.on_tick(due);
    assert!(app.toast.is_none(), "ordinary notice never becomes permanent");
}
#[test]
fn recovery_resume_preserves_relevant_instruction_and_discards_changed_context() {
    for changed in [false, true] {
        let mut app = book_app(false);
        let (room, revision, recovery) = local(&mut app);
        room.set(true);
        message(&mut app, "Current local instruction");
        recovery.set(true);
        app.on_background();
        app.frame();
        app.on_tick(Instant::now() + Duration::from_secs(10));
        assert!(app.toast.is_some());
        if changed {
            revision.set(2);
        }
        recovery.set(false);
        app.needs_redraw = true; // The real recovery owner redraws when it settles.
        app.on_background();
        app.frame();
        assert_eq!(app.toast.is_some(), !changed);
        if !changed {
            assert!(!app.toast_rect.is_empty());
        }
    }
}
#[test]
fn confirmed_receipt_survives_pop_and_cannot_replace_independent_terminal_result() {
    let mut app = book_app(false);
    let (room, _, _) = local(&mut app);
    room.set(true);
    app.terminal_notice = Some((false, Toast::new("Independent report saved", None, Instant::now())));
    app.with_screen(|_, cx| {
        cx.receipt("Folder added", None);
        Action::Pop
    });
    assert_eq!(app.toast.as_ref().unwrap().text, "Folder added");
    assert_eq!(app.terminal_notice.as_ref().unwrap().1.text, "Independent report saved");
    // Expiring the terminal leaves the valid cross-screen ordinary receipt.
    app.terminal_notice = None;
    app.frame();
    assert!(!app.toast_rect.is_empty());
    let due = app.toast.as_ref().unwrap().until;
    app.on_tick(due);
    assert!(app.toast.is_none());
}
#[test]
fn new_local_input_obsoletes_deferred_instruction_without_affecting_receipt() {
    for receipt in [false, true] {
        let mut app = book_app(false);
        local(&mut app);
        app.with_screen(|_, cx| {
            if receipt {
                cx.receipt("Folder added", None);
            } else {
                cx.contextual_toast("Enter page", None);
            }
            Action::None
        });
        app.frame();
        app.on_text_input(&TextInput::Insert("2".into()));
        assert_eq!(app.toast.is_some(), receipt);
    }
}
