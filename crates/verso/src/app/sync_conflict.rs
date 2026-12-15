//! Manual single-book conflict consent on the incumbent measured, paginated sheet.
use super::*;
use crate::screens::dictionaries::confirm::Confirmation;

impl App {
    pub(super) fn poll_sync_conflict(&mut self) {
        let conflict = self.services.as_ref().and_then(|s| s.store.sync_started()).and_then(|s| s.local_conflict());
        if self.sync_confirmation.as_ref().is_some_and(|s| Some(&s.target) != conflict.as_ref()) {
            self.sync_confirmation = None;
            self.needs_redraw = true;
        }
        if self.stack.iter().any(|s| s.owns_save_recovery()) {
            if self.sync_confirmation.take().is_some() {
                self.needs_redraw = true;
            }
            return;
        }
        if self.sync_confirmation.is_some()
            || self.usb_prompt.is_some()
            || self.exit_prompt.is_some()
            || !self.notices.is_empty()
            || self.stack.last().is_some_and(|s| s.owns_save_recovery())
        {
            return;
        }
        if let Some(conflict) = conflict {
            let message = conflict.comparison_message();
            self.sync_confirmation = Some(Box::new(Confirmation::new(
                &self.theme,
                self.canvas.bounds(),
                conflict,
                "Sync current position?",
                message,
            )));
            self.drawer = None;
            self.toast = None;
            self.needs_redraw = true;
        }
    }
    pub(super) fn sync_conflict_gesture(&mut self, g: &Gesture) -> bool {
        let Some(mut sheet) = self.sync_confirmation.take() else {
            return false;
        };
        let mut decision = None;
        let mode = self.services.as_ref().map(|s| s.store.settings().pagination_swipe).unwrap_or_default();
        self.with_screen(|_, cx| {
            decision = sheet.reference_gesture(g, cx, mode);
            Action::None
        });
        match decision {
            Some(true) => {
                self.syncing = self.services.as_ref().and_then(|s| s.store.sync().resolve_local(sheet.into_target()));
                if self.syncing.is_none() {
                    self.with_screen(|_, cx| {
                        cx.contextual_toast("Position changed. Sync now again to review.", None);
                        Action::None
                    });
                }
            }
            Some(false) => {
                if let Some(s) = &self.services {
                    s.store.sync().dismiss_local_conflict();
                }
            }
            None => self.sync_confirmation = Some(sheet),
        }
        self.needs_redraw = true;
        true
    }
}
