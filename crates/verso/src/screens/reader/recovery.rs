//! Required-save recovery on the existing Reader. The I2.3 view never owns writes;
//! retries re-enter the same close/flush barriers with the retained in-memory state.
use super::*;
use crate::ui::layout::ReferenceViewport;
use crate::ui::widgets::recovery::Recovery;

pub(super) enum Intent {
    Reading,
    Annotations,
    Close(Leave),
    Barrier,
    /// Save before covering with Settings while retaining Reader-owned drafts.
    Settings,
    Rebuild,
}

pub(super) struct SaveRecovery {
    pub(super) intent: Intent,
    pub(super) view: Option<Recovery>,
}

impl Reader {
    pub(super) fn unsaved(&self) -> bool {
        self.annotations.save_error.is_some()
            || self.required_save_failed
            || self.save_error.is_some()
            || (self.settings_save_pending && self.settings_save_at.is_none())
    }

    pub(super) fn show_save_recovery(&mut self, intent: Intent) {
        let cancel = Gesture::Cancel(crate::geom::Point::new(-1, -1));
        match &mut self.overlay {
            Overlay::Text(sheet) => {
                let _ = sheet.on_gesture(&cancel, &mut self.settings.typography);
            }
            Overlay::Menu(menu) => {
                let _ = menu.on_gesture(&cancel, false);
            }
            _ => {}
        }
        self.stats.pause(Moment::now());
        self.recovery = Some(SaveRecovery { intent, view: None });
        self.worker.waker().wake();
    }

    pub(super) fn recovery_draw(&mut self, cx: &mut DrawCx) {
        let Some(state) = &mut self.recovery else { return };
        let title = if matches!(state.intent, Intent::Annotations) {
            "Couldn't save annotations"
        } else if matches!(state.intent, Intent::Reading) {
            if self.save_error.is_none() && !self.required_save_failed && self.settings_save_pending {
                "Couldn't save text settings"
            } else {
                // The FIFO reports an untyped failure: position, status, view or
                // another required book write may have failed.
                "Couldn't finish saving"
            }
        } else {
            "Couldn't save before closing"
        };
        // The first failed required operation is not necessarily a position write,
        // and an I/O error is not necessarily full storage. Do not invent a cause.
        let body = "Your changes could not be saved. The book stays open to keep them. Check device storage, then retry saving.";
        let stay =
            if matches!(state.intent, Intent::Reading | Intent::Annotations) { "Keep reading" } else { "Stay in book" };
        if state.view.is_none() {
            state.view = Recovery::new(self.screen, cx.theme, cx.text, title, body, 1, stay);
        }
        let Some(view) = &mut state.view else {
            log::error!("recovery panel does not fit the configured UI font");
            return;
        };
        let theme = cx.theme.with_reference(ReferenceViewport::new(self.screen));
        let mut hints = Vec::new();
        let mut draw = DrawCx::new(cx.canvas, cx.text, cx.icons, &theme, &mut hints);
        view.sheet.draw(&mut draw);
        if !Recovery::body(&mut draw, &view.sheet, view.areas, title, body, &[("Changes", "Not saved")]) {
            log::error!("recovery feedback does not fit the configured UI font");
        }
        for button in &view.buttons {
            button.draw(&mut draw);
        }
        view.sheet.draw_border(&mut draw);
        for hint in hints {
            cx.hint(hint.rect, hint.mode);
        }
    }

    pub(super) fn recovery_gesture(&mut self, g: &Gesture, cx: &mut EventCx) -> Action {
        let choice = self.recovery.as_mut().and_then(|r| r.view.as_mut()).and_then(|v| v.gesture(g));
        cx.redraw();
        match choice {
            Some(0) => {
                self.annotations.save_deferred = true;
                self.recovery = None;
                Action::None
            }
            Some(1) => {
                let state = self.recovery.take().expect("recovery choice");
                match state.intent {
                    Intent::Annotations => {
                        self.annotations.save();
                        Action::None
                    }
                    Intent::Close(leave) => self.leave_book(leave, cx),
                    Intent::Settings => {
                        if self.save_for_relayout().is_err() {
                            self.show_save_recovery(Intent::Settings);
                        }
                        Action::None
                    }
                    Intent::Rebuild => {
                        if self.save_for_relayout().is_err() {
                            self.show_save_recovery(Intent::Rebuild);
                        }
                        Action::None
                    }
                    intent => match self.save_all_and_dictionary() {
                        Ok(()) => Action::None,
                        Err(_) => {
                            self.show_save_recovery(intent);
                            Action::None
                        }
                    },
                }
            }
            _ => Action::None,
        }
    }
}
