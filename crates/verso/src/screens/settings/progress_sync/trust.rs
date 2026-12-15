//! Exact-origin consent using the measured, paginated native decision owner.
use crate::geom::Rect;
use crate::screens::{EventCx, dictionaries::confirm::Confirmation};
use crate::store::Store;
use crate::sync::service::RedirectChallenge;
use crate::ui::gesture::Gesture;
use crate::ui::theme::Theme;
use crate::ui::widget::DrawCx;

pub(super) struct TrustSheet {
    pub challenge: RedirectChallenge,
    view: Confirmation<()>,
    mode: crate::store::PaginationSwipe,
}
impl TrustSheet {
    pub fn new(challenge: RedirectChallenge, t: &Theme, screen: Rect, store: &Store) -> Result<Self, String> {
        let message = format!(
            "Destination: {}\n\nTrust permits future Sync credential transmission to this exact origin for the saved account. Other hosts and ports still require confirmation. Cancel sends no credentials to this destination.",
            challenge.origin
        );
        let view = Confirmation::new(t, screen, (), "Trust redirect destination?", message);
        Ok(Self { challenge, view, mode: store.settings().pagination_swipe })
    }
    pub fn draw(&mut self, cx: &mut DrawCx) {
        self.view.draw_reference(cx);
    }
    pub fn gesture(&mut self, g: &Gesture, cx: &mut EventCx) -> Option<bool> {
        self.view.reference_gesture(g, cx, self.mode)
    }
    pub fn input(&mut self, input: &crate::platform::TextInput, cx: &mut EventCx) -> bool {
        self.view.input(input, cx)
    }
    pub fn key(&mut self, key: crate::platform::KeyAction, cx: &mut EventCx) {
        self.view.key(key, cx);
    }
    pub fn tick(&mut self, cx: &mut EventCx) {
        self.view.tick(cx);
    }
    pub fn deadline(&self) -> Option<std::time::Instant> {
        self.view.deadline()
    }
    #[cfg(feature = "desktop")]
    pub fn capture(&self) -> serde_json::Value {
        serde_json::json!({"kind":"redirect-trust","origin":self.challenge.origin,"trust":super::super::shell::rect_json(self.view.delete.rect()),"cancel":super::super::shell::rect_json(self.view.cancel.rect()),"decision":self.view.capture()})
    }
}
